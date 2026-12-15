//! The Apple ID account behind lossless playback: session restore, sign-in with
//! verification codes, resend, cancel, sign-out and the account's tokens.
//!
//! [`Account`] is a state machine over the native calls ([`Native`]): one restore or sign-in
//! at a time, the code step and its resend window, the sign-in attempt limiter, and a
//! sign-out that waits for native calls to return before it deletes anything. It reports
//! its state to the app as [`LosslessStatus`] and each sign-in call's result as a
//! [`DrmAuthStep`].

use crate::signin::{self, Failure, FailureKind, Login, Secret};
use crate::{Ask, Error, FairPlay, Paths, SIGN_IN_CANCELLED, session, signout};
use lyra_core::{DrmAccount, DrmAuthStep, LosslessStatus};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

/// What a native start returns: the session (None from test doubles), or why it failed.
pub(crate) type Started = Result<Option<Arc<FairPlay>>, Error>;

/// The native calls, behind a trait so the state machine runs in tests without the library.
pub(crate) trait Native: Send + Sync {
    /// Session reuse without `login`, a sign-in with it ([`crate::start_session`]). Blocks;
    /// `Ask` is called on the native thread when Apple wants a verification code.
    fn start(&self, paths: &Paths, login: Option<(&Login, Ask)>) -> Started;
}

struct Library;

impl Native for Library {
    fn start(&self, paths: &Paths, login: Option<(&Login, Ask)>) -> Started {
        crate::start_session(paths, login).map(Some)
    }
}

/// Every wait in the account flow. Tests shorten them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Timing {
    /// How long a sign-in waits for the code the user types.
    pub(crate) code_wait: Duration,
    /// A whole sign-in, the code wait included ([`Inner::watch_sign_in`]).
    pub(crate) auth_timeout: Duration,
    /// How long one `sign_in`, `submit_code` or `resend_code` call waits for the next step
    /// before it returns a timeout; the sign-in itself goes on.
    pub(crate) step_wait: Duration,
    /// How long the password stays for "Send a new code" after a rejected or expired code.
    pub(crate) resend_window: Duration,
    /// How long a sign-out waits for a sign-in or restore to return.
    pub(crate) sign_out_wait: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            code_wait: Duration::from_secs(5 * 60),
            auth_timeout: Duration::from_secs(7 * 60),
            step_wait: Duration::from_secs(60),
            resend_window: Duration::from_secs(10 * 60),
            sign_out_wait: Duration::from_secs(15),
        }
    }
}

const RUNNING: &str = "a sign-in is already running";
const NO_STORED_SIGN_IN: &str = "sign in again to request a new code";
const NO_CHALLENGE: &str = "no authentication challenge pending";
const FINISH_SIGN_OUT: &str = "Finish signing out first, then sign in again.";
const STEP_TIMEOUT: &str = "Timed out waiting for Apple Account verification";
const AUTH_TIMEOUT: &str = "sign-in timed out: deadline exceeded";
const CODE_WRONG: &str = "That code didn't work";
const CODE_EXPIRED: &str = "The code expired";

/// Where the Apple ID sign-in stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Auth {
    LoggedOut,
    LoggingIn,
    Challenging,
    LoggedIn,
    Failed,
}

/// Whether FairPlay is running for the account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fp {
    Unknown,
    Ready,
    Failed,
}

/// The account state the app's [`LosslessStatus`] is computed from.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    auth: Auth,
    fairplay: Fp,
    /// A saved session could not be restored.
    broken: bool,
    /// Why the last sign-in failed; kept while `auth` is Failed.
    failure: Option<Failure>,
    message: String,
}

impl Snapshot {
    fn signed_out() -> Snapshot {
        Snapshot {
            auth: Auth::LoggedOut,
            fairplay: Fp::Unknown,
            broken: false,
            failure: None,
            message: String::new(),
        }
    }

    /// An authentication change: a new failure replaces the old one, and leaving the failed
    /// state clears it.
    fn set_auth(&mut self, auth: Auth, failure: Option<Failure>, message: &str) {
        self.auth = auth;
        if failure.is_some() {
            self.failure = failure;
        } else if auth != Auth::Failed {
            self.failure = None;
        }
        self.message = message.to_owned();
    }

    fn active(&self) -> bool {
        self.fairplay == Fp::Ready
    }

    /// A saved session is signed in and FairPlay is starting.
    fn restoring(&self) -> bool {
        !self.active()
            && self.failure.is_none()
            && self.auth == Auth::LoggedIn
            && self.fairplay == Fp::Unknown
            && !self.broken
    }

    /// What the app shows: active, restoring, or why not, most specific reason first.
    fn lossless_status(&self) -> LosslessStatus {
        let active = self.active();
        let restoring = self.restoring();
        let detail = if active {
            "FairPlay ready (ALAC / Hi-Res Lossless)".to_owned()
        } else if let Some(f) = &self.failure {
            match f.message.trim() {
                "" => "FairPlay sign-in failed".to_owned(),
                m => m.to_owned(),
            }
        } else if restoring {
            "Restoring your Apple ID session".to_owned()
        } else if self.auth == Auth::Challenging {
            "Waiting for two-factor verification code".to_owned()
        } else if self.auth == Auth::LoggingIn {
            "Signing in to Apple Account".to_owned()
        } else if !self.message.trim().is_empty() {
            self.message.trim().to_owned()
        } else {
            "Not signed in to FairPlay DRM".to_owned()
        };
        LosslessStatus {
            available: true,
            active,
            restoring,
            detail,
        }
    }
}

/// The native call in progress. One at a time: FairPlay starts and sign-ins are serialized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Job {
    Restore,
    SignIn(u64),
}

/// Whether sessions may be started or reused, given the sign-outs in progress or on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gate {
    Open,
    /// A sign-out owns the session.
    SigningOut,
    /// A sign-out request on disk still has to be completed.
    Pending,
}

/// A verification code Apple asked for, waiting for the user.
struct Challenge {
    id: u64,
    reply: Option<Secret>,
}

struct State {
    snap: Snapshot,
    fairplay: Option<Arc<FairPlay>>,
    job: Option<Job>,
    /// The latest sign-in attempt's number.
    attempt: u64,
    /// The latest attempt has not reported its outcome yet.
    signing_in: bool,
    /// The attempt that hit the whole-sign-in timeout (its native call still runs).
    timed_out: Option<u64>,
    /// The attempt a resend ended at its code wait, to start over.
    superseded: Option<u64>,
    /// What the attempt reported: the step its callers return.
    outcome: Option<(u64, DrmAuthStep)>,
    /// The password, while a sign-in runs and for the resend window after a rejected or
    /// expired code.
    held: Option<Login>,
    /// Invalidates a resend-window timer when the password is replaced or forgotten.
    retain_gen: u64,
    /// Cancelled: code requests fail at once until the next sign-in.
    aborted: bool,
    saw_code: bool,
    code_expired: bool,
    /// Numbers each code request.
    seq: u64,
    challenge: Option<Challenge>,
    gate: Gate,
}

impl State {
    /// Forgets the password and the code step's flags.
    fn forget(&mut self) {
        self.held = None;
        self.saw_code = false;
        self.code_expired = false;
        self.retain_gen += 1;
    }

    /// Cancels: forget the password, end a code wait, refuse further code requests.
    fn abort(&mut self) {
        self.forget();
        self.aborted = true;
    }

    fn sign_in_running(&self) -> bool {
        matches!(self.job, Some(Job::SignIn(_)))
    }
}

struct Inner {
    paths: Paths,
    native: Box<dyn Native>,
    timing: Timing,
    state: Mutex<State>,
    changed: Condvar,
    /// One sign-out at a time.
    sign_out: Mutex<()>,
}

/// The process's Apple ID account and FairPlay session: what the app's DRM calls drive.
///
/// Calls block their caller (sign-in up to a minute, sign-out up to ~15 s); run them off
/// the UI thread. Native work runs on its own threads. Never logs a password, code or token.
pub struct Account {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Account")
            .field("base_dir", &self.inner.paths.base_dir)
            .finish_non_exhaustive()
    }
}

/// Signed in on disk: the session-ready marker exists and no sign-out is pending.
fn has_session(base_dir: &Path) -> bool {
    base_dir.join(session::SESSION_READY).is_file() && !signout::has_pending(base_dir)
}

/// The text a native failure is classified by: Apple's own wording when it gave some.
fn reason(e: &Error) -> String {
    match e {
        Error::Native(why) => why.clone(),
        e => e.to_string(),
    }
}

fn lock(m: &Mutex<State>) -> MutexGuard<'_, State> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Account {
    /// The account for one process (create one: FairPlay and its session lock are per
    /// process). Cheap: reads only whether a session is saved.
    pub fn new(paths: Paths) -> Arc<Account> {
        Account::with(paths, Box::new(Library), Timing::default())
    }

    pub(crate) fn with(paths: Paths, native: Box<dyn Native>, timing: Timing) -> Arc<Account> {
        let mut snap = Snapshot::signed_out();
        if has_session(&paths.base_dir) {
            // A saved session reads as signed in before it starts.
            snap.auth = Auth::LoggedIn;
        }
        Arc::new(Account {
            inner: Arc::new(Inner {
                paths,
                native,
                timing,
                state: Mutex::new(State {
                    snap,
                    fairplay: None,
                    job: None,
                    attempt: 0,
                    signing_in: false,
                    timed_out: None,
                    superseded: None,
                    outcome: None,
                    held: None,
                    retain_gen: 0,
                    aborted: false,
                    saw_code: false,
                    code_expired: false,
                    seq: 0,
                    challenge: None,
                    gate: Gate::Open,
                }),
                changed: Condvar::new(),
                sign_out: Mutex::new(()),
            }),
        })
    }

    /// Completes a sign-out left on disk, then, if a saved session exists, starts FairPlay
    /// on a background thread (~10 s); [`Account::status`] reports restoring until then.
    /// Idempotent while restoring or active; after a failure it tries again. Call it once at
    /// startup.
    pub fn restore(self: &Arc<Self>) {
        self.inner.restore();
    }

    /// Lossless readiness as the app shows it.
    pub fn status(&self) -> LosslessStatus {
        lock(&self.inner.state).snap.lossless_status()
    }

    /// The FairPlay session, only while it is active (signed in and started).
    pub fn fairplay(&self) -> Option<Arc<FairPlay>> {
        let st = lock(&self.inner.state);
        if st.snap.active() {
            st.fairplay.clone()
        } else {
            None
        }
    }

    /// Signs in with an Apple ID and password (also when a session is active: another
    /// account, or one that expired). Blocks until Done, NeedsCode or Failed, at most about
    /// a minute; a sign-in still running then continues and [`Account::status`] follows it.
    pub fn sign_in(self: &Arc<Self>, apple_id: &str, password: &str) -> DrmAuthStep {
        if apple_id.is_empty() || password.is_empty() {
            return DrmAuthStep::Failed("email and password required".into());
        }
        if let Some(left) = signin::paused_for(&self.inner.paths.base_dir) {
            return DrmAuthStep::Failed(signin::paused_message(left));
        }
        self.inner.authenticate(Login {
            email: Secret::new(apple_id),
            password: Secret::new(password),
        })
    }

    /// Answers the verification code Apple asked for. A wrong code gives NeedsCode (Apple
    /// asked again) or CodeRetry{expired: false}; a code for a wait that already ended gives
    /// CodeRetry{expired: true} while "Send a new code" can still work.
    pub fn submit_code(&self, code: &str) -> DrmAuthStep {
        self.inner.submit_code(code)
    }

    /// Asks Apple for a new code by signing in again with the password held from the code
    /// step; the password is never asked for or returned. A code wait in progress is ended
    /// first (no code is sent, so Apple counts no wrong attempt).
    pub fn resend_code(&self) -> DrmAuthStep {
        self.inner.resend_code()
    }

    /// Ends a sign-in waiting for a code and forgets the password. Does not sign out.
    pub fn cancel_sign_in(&self) {
        self.inner.cancel_sign_in();
    }

    /// Signs the account out: ends a sign-in, drops the session and removes the account
    /// files (mpl_db/, MUSIC_TOKEN, STOREFRONT_ID, session-ready, key files, ...). The device
    /// identity stays, so signing in again here normally needs no code. Stop playback first:
    /// decryptors already handed out keep working until dropped.
    pub fn sign_out(&self) -> lyra_core::Result<()> {
        self.inner.sign_out()
    }

    /// The signed-in account's Media-User-Token and numeric storefront ID, read fresh (the
    /// session may refresh them). `Unauthorized` when no account is signed in.
    pub fn account(&self) -> lyra_core::Result<DrmAccount> {
        let base = &self.inner.paths.base_dir;
        if !has_session(base) {
            return Err(lyra_core::Error::Unauthorized);
        }
        let token = session::read_trimmed(&base.join("MUSIC_TOKEN"))
            .ok_or(lyra_core::Error::Unauthorized)?;
        let storefront = session::read_trimmed(&base.join("STOREFRONT_ID"))
            .map(|raw| session::normalize_storefront(&raw).to_owned())
            .unwrap_or_default();
        Ok(DrmAccount {
            media_user_token: token,
            storefront_id: storefront,
        })
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    fn base(&self) -> &Path {
        &self.paths.base_dir
    }

    fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
        thread::Builder::new().name(name.into()).spawn(f).map(drop)
    }

    /// Completes a sign-out request on disk. Called with no native call running.
    fn complete_sign_out(&self, st: &mut State) -> std::io::Result<()> {
        match signout::complete(self.base()) {
            Ok(done) => {
                st.gate = Gate::Open;
                if done.is_some() {
                    log::info!("completed a pending sign-out");
                    st.fairplay = None;
                    st.snap = Snapshot::signed_out();
                }
                Ok(())
            }
            Err(e) => {
                st.gate = Gate::Pending;
                log::warn!("a pending sign-out is not complete: {e}");
                Err(e)
            }
        }
    }

    fn restore(self: &Arc<Self>) {
        let mut st = self.lock();
        if st.job.is_some() || st.snap.active() || st.gate == Gate::SigningOut {
            return;
        }
        if (st.gate == Gate::Pending || signout::has_pending(self.base()))
            && self.complete_sign_out(&mut st).is_err()
        {
            return;
        }
        if !has_session(self.base()) {
            if st.snap.auth == Auth::LoggedIn {
                st.snap = Snapshot::signed_out();
            }
            return;
        }
        st.job = Some(Job::Restore);
        st.snap = Snapshot {
            auth: Auth::LoggedIn,
            ..Snapshot::signed_out()
        };
        drop(st);
        self.changed.notify_all();

        let inner = self.clone();
        let run = move || {
            let result = inner.native.start(&inner.paths, None);
            inner.finish_restore(result);
        };
        if let Err(e) = Inner::spawn("lyra-fairplay-restore", run) {
            self.finish_restore(Err(Error::Io(e)));
        }
    }

    fn finish_restore(&self, result: Started) {
        let mut st = self.lock();
        st.job = None;
        match result {
            Ok(fairplay) => {
                if fairplay.is_some() {
                    st.fairplay = fairplay;
                }
                st.snap = Snapshot {
                    auth: Auth::LoggedIn,
                    fairplay: Fp::Ready,
                    ..Snapshot::signed_out()
                };
            }
            Err(e) => {
                let why = reason(&e);
                log::warn!("FairPlay session restore failed: {why}");
                st.snap = Snapshot {
                    auth: Auth::Failed,
                    fairplay: Fp::Failed,
                    broken: true,
                    failure: None,
                    message: format!("session restore failed: {why}"),
                };
            }
        }
        self.after_job(&mut st);
        drop(st);
        self.changed.notify_all();
    }

    /// A sign-out that could not wait for the native call finishes now.
    fn after_job(&self, st: &mut State) {
        if st.gate == Gate::Pending && st.job.is_none() {
            let _ = self.complete_sign_out(st);
            st.fairplay = None;
            st.snap = Snapshot::signed_out();
        }
    }

    /// One sign-in at a time, through the sign-out gate, then the native sign-in on its own
    /// thread; waits for the first step.
    fn authenticate(self: &Arc<Self>, login: Login) -> DrmAuthStep {
        let mut st = self.lock();
        if st.signing_in || st.sign_in_running() {
            return DrmAuthStep::Failed(RUNNING.into());
        }
        if st.gate == Gate::SigningOut || (st.gate == Gate::Pending && st.job.is_some()) {
            return self.refuse_for_sign_out(&mut st);
        }
        // A restore still loading FairPlay finishes first: one native start at a time.
        st = self
            .changed
            .wait_timeout_while(st, self.timing.auth_timeout, |s| {
                s.job == Some(Job::Restore)
            })
            .unwrap_or_else(PoisonError::into_inner)
            .0;
        if st.job.is_some() || st.signing_in {
            return DrmAuthStep::Failed(RUNNING.into());
        }
        if st.gate == Gate::SigningOut
            || ((st.gate == Gate::Pending || signout::has_pending(self.base()))
                && self.complete_sign_out(&mut st).is_err())
        {
            return self.refuse_for_sign_out(&mut st);
        }

        st.attempt += 1;
        let attempt = st.attempt;
        st.signing_in = true;
        st.outcome = None;
        st.timed_out = None;
        st.superseded = None;
        // Hold this sign-in's password, replacing any earlier one.
        st.forget();
        st.held = Some(login.clone());
        st.aborted = false;
        st.snap.broken = false;
        st.snap.set_auth(Auth::LoggingIn, None, "signing in");
        st.job = Some(Job::SignIn(attempt));
        let after = st.seq;
        drop(st);
        self.changed.notify_all();

        let inner = self.clone();
        let run = move || {
            let weak: Weak<Inner> = Arc::downgrade(&inner);
            let ask: Ask = Arc::new(move |kind: &str| {
                weak.upgrade()
                    .map(|inner| inner.answer(kind, attempt))
                    .unwrap_or_default()
            });
            let result = inner.native.start(&inner.paths, Some((&login, ask)));
            drop(login);
            inner.finish_sign_in(attempt, result);
        };
        if let Err(e) = Inner::spawn("lyra-fairplay-signin", run) {
            self.finish_sign_in(attempt, Err(Error::Io(e)));
        }
        let inner = self.clone();
        let watchdog = move || inner.watch_sign_in(attempt);
        if let Err(e) = Inner::spawn("lyra-fairplay-signin-timeout", watchdog) {
            log::warn!("sign-in runs without a timeout: {e}");
        }

        self.wait_step(self.lock(), attempt, after)
    }

    /// A sign-in while a sign-out runs or is incomplete is refused.
    fn refuse_for_sign_out(&self, st: &mut State) -> DrmAuthStep {
        st.snap.set_auth(Auth::Failed, None, FINISH_SIGN_OUT);
        self.changed.notify_all();
        DrmAuthStep::Failed(FINISH_SIGN_OUT.into())
    }

    /// The [`Ask`] of attempt `attempt`: Apple wants a verification code.
    /// Announces it, then blocks until a code is submitted, the sign-in is cancelled or
    /// superseded, or the code wait ends. Returns the code's digits, or "" (cancels).
    fn answer(&self, kind: &str, attempt: u64) -> String {
        if kind != "2fa" {
            log::warn!("Apple asked for {kind:?} during a sign-in; cancelling it");
            return String::new();
        }
        let ended = |s: &State| {
            s.aborted
                || s.attempt != attempt
                || s.superseded == Some(attempt)
                || s.timed_out == Some(attempt)
        };
        let mut st = self.lock();
        if ended(&st) || st.challenge.is_some() {
            return String::new();
        }
        st.saw_code = true;
        st.seq += 1;
        let id = st.seq;
        st.challenge = Some(Challenge { id, reply: None });
        st.snap.set_auth(Auth::Challenging, None, "");
        self.changed.notify_all();

        let deadline = Instant::now() + self.timing.code_wait;
        loop {
            if let Some(reply) = st.challenge.as_mut().and_then(|c| c.reply.take()) {
                st.challenge = None;
                // Drop the challenge while Apple checks the code.
                st.snap.set_auth(Auth::LoggingIn, None, "");
                drop(st);
                self.changed.notify_all();
                return signin::verification_digits(reply.expose());
            }
            if ended(&st) {
                st.challenge = None;
                return String::new();
            }
            let now = Instant::now();
            if now >= deadline {
                // The wait ran out (not a cancel): a new code can be requested.
                st.saw_code = true;
                st.code_expired = true;
                st.challenge = None;
                return String::new();
            }
            st = self
                .changed
                .wait_timeout(st, deadline - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// What a sign-in call returns: the next step of `attempt` after code request
    /// `after`: a newer code request, the attempt's outcome, or a timeout.
    fn wait_step(&self, mut st: MutexGuard<'_, State>, attempt: u64, after: u64) -> DrmAuthStep {
        let deadline = Instant::now() + self.timing.step_wait;
        loop {
            if st.attempt == attempt
                && st
                    .challenge
                    .as_ref()
                    .is_some_and(|c| c.id > after && c.reply.is_none())
            {
                return DrmAuthStep::NeedsCode;
            }
            if let Some((a, step)) = &st.outcome
                && *a == attempt
            {
                return step.clone();
            }
            let now = Instant::now();
            if now >= deadline {
                return DrmAuthStep::Failed(STEP_TIMEOUT.into());
            }
            st = self
                .changed
                .wait_timeout(st, deadline - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Ends a sign-in that takes longer than the whole-sign-in timeout. The native call
    /// cannot be interrupted: it finishes in the background, and a late success still
    /// activates the session.
    fn watch_sign_in(self: &Arc<Self>, attempt: u64) {
        let st = self.lock();
        let (mut st, _) = self
            .changed
            .wait_timeout_while(st, self.timing.auth_timeout, |s| {
                s.job == Some(Job::SignIn(attempt))
            })
            .unwrap_or_else(PoisonError::into_inner);
        if st.job != Some(Job::SignIn(attempt))
            || st.outcome.as_ref().is_some_and(|o| o.0 == attempt)
        {
            return;
        }
        log::warn!("sign-in did not finish in {:?}", self.timing.auth_timeout);
        st.timed_out = Some(attempt);
        st.signing_in = false;
        let step = self.fail_step(&mut st, AUTH_TIMEOUT);
        st.outcome = Some((attempt, step));
        drop(st);
        self.changed.notify_all();
    }

    /// The native sign-in returned: publish its outcome.
    fn finish_sign_in(self: &Arc<Self>, attempt: u64, result: Started) {
        let mut st = self.lock();
        if st.job == Some(Job::SignIn(attempt)) {
            st.job = None;
        }
        let late = st.timed_out == Some(attempt);
        if st.attempt == attempt {
            st.signing_in = false;
        }
        match result {
            Ok(fairplay) => {
                if let Err(e) = session::write_session_ready(self.base()) {
                    log::warn!("could not write the session-ready marker: {e}");
                }
                signin::note_outcome(self.base(), true, None);
                if fairplay.is_some() {
                    st.fairplay = fairplay;
                }
                st.snap.fairplay = Fp::Ready;
                st.snap.broken = false;
                st.snap.set_auth(Auth::LoggedIn, None, "login successful");
                st.forget();
                if late {
                    log::info!("sign-in finished after the timeout; the session is active");
                } else {
                    st.outcome = Some((attempt, DrmAuthStep::Done));
                }
            }
            Err(e) if late => log::warn!("sign-in finished after the timeout: {}", reason(&e)),
            Err(_) if st.superseded == Some(attempt) => {
                // A resend ended the code wait; it starts the next attempt with the password.
                st.outcome = Some((attempt, DrmAuthStep::Failed(SIGN_IN_CANCELLED.into())));
            }
            Err(e) => {
                let step = self.fail_step(&mut st, &reason(&e));
                st.outcome = Some((attempt, step));
            }
        }
        self.after_job(&mut st);
        drop(st);
        self.changed.notify_all();
    }

    /// The step a failed attempt reports.
    fn fail_step(self: &Arc<Self>, st: &mut State, why: &str) -> DrmAuthStep {
        if why == SIGN_IN_CANCELLED {
            // The code wait ran out, and the user did not cancel.
            let expired = st.code_expired && !st.aborted;
            st.code_expired = false;
            if expired {
                if self.keep_for_resend(st, Failure::new(FailureKind::CodeExpired, CODE_EXPIRED)) {
                    return DrmAuthStep::CodeRetry { expired: true };
                }
                st.forget();
                return DrmAuthStep::Failed(SIGN_IN_CANCELLED.into());
            }
            // Nobody failed: no code was given. Back to signed out, without a failure.
            st.forget();
            st.snap.set_auth(Auth::LoggedOut, None, "sign-in cancelled");
            return DrmAuthStep::Failed(SIGN_IN_CANCELLED.into());
        }
        if st.saw_code
            && signin::code_retryable(why)
            && self.keep_for_resend(st, Failure::new(FailureKind::CodeRejected, CODE_WRONG))
        {
            // Not a wrong password: not counted toward the pause, and the password stays.
            return DrmAuthStep::CodeRetry { expired: false };
        }
        let f = signin::classify(why);
        signin::note_outcome(self.base(), false, Some(f.kind));
        st.forget();
        let message = f.message.clone();
        st.snap.set_auth(Auth::Failed, Some(f), &message);
        DrmAuthStep::Failed(message)
    }

    /// Holds the password for the resend window and
    /// publishes why the attempt stays on the code step. False if it was already forgotten.
    fn keep_for_resend(self: &Arc<Self>, st: &mut State, f: Failure) -> bool {
        if st.held.is_none() || st.aborted {
            return false;
        }
        st.retain_gen += 1;
        let generation = st.retain_gen;
        let inner = Arc::downgrade(self);
        let window = self.timing.resend_window;
        let forget = move || {
            let Some(inner) = inner.upgrade() else { return };
            let st = inner.lock();
            let (mut st, _) = inner
                .changed
                .wait_timeout_while(st, window, |s| s.retain_gen == generation)
                .unwrap_or_else(PoisonError::into_inner);
            if st.retain_gen == generation {
                st.forget();
            }
        };
        if let Err(e) = Inner::spawn("lyra-fairplay-resend-window", forget) {
            log::warn!("cannot keep the password for a new code: {e}");
            return false;
        }
        let message = f.message.clone();
        st.snap.set_auth(Auth::Failed, Some(f), &message);
        true
    }

    fn submit_code(&self, code: &str) -> DrmAuthStep {
        let code = code.trim();
        if code.is_empty() {
            return DrmAuthStep::Failed("reply required".into());
        }
        let mut st = self.lock();
        let attempt = st.attempt;
        if let Some(c) = st.challenge.as_mut()
            && c.reply.is_none()
        {
            c.reply = Some(Secret::new(code));
            let id = c.id;
            self.changed.notify_all();
            return self.wait_step(st, attempt, id);
        }
        // The wait for this code already ended: report it as expired while a new code can
        // still be requested.
        if !st.signing_in && st.held.is_some() {
            DrmAuthStep::CodeRetry { expired: true }
        } else {
            DrmAuthStep::Failed(NO_CHALLENGE.into())
        }
    }

    fn resend_code(self: &Arc<Self>) -> DrmAuthStep {
        let mut st = self.lock();
        if st.signing_in && st.challenge.as_ref().is_some_and(|c| c.reply.is_none()) {
            // End the code wait without a code (Apple counts no attempt) and start over.
            st.superseded = Some(st.attempt);
            self.changed.notify_all();
        }
        if st.superseded == Some(st.attempt) || (!st.signing_in && st.sign_in_running()) {
            st = self
                .changed
                .wait_timeout_while(st, self.timing.step_wait, |s| s.sign_in_running())
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        if st.signing_in || st.sign_in_running() {
            return DrmAuthStep::Failed(RUNNING.into());
        }
        let Some(login) = st.held.clone() else {
            return DrmAuthStep::Failed(NO_STORED_SIGN_IN.into());
        };
        drop(st);
        if let Some(left) = signin::paused_for(self.base()) {
            return DrmAuthStep::Failed(signin::paused_message(left));
        }
        self.authenticate(login)
    }

    fn cancel_sign_in(&self) {
        let mut st = self.lock();
        st.abort();
        self.changed.notify_all();
        if st.signing_in {
            // The attempt reports "sign-in cancelled" when its native call returns.
            return;
        }
        if st.job != Some(Job::Restore) {
            st.snap.broken = false;
            st.snap.set_auth(Auth::LoggedOut, None, "sign-in cancelled");
        }
    }

    /// Account sign-out: record the request durably, end a sign-in and wait for
    /// native calls to return, drop the session, delete the account files.
    fn sign_out(&self) -> lyra_core::Result<()> {
        let _one = self.sign_out.lock().unwrap_or_else(PoisonError::into_inner);
        let mut st = self.lock();
        let prev = st.gate;
        st.gate = Gate::SigningOut;
        if let Err(e) = signout::mark_pending(self.base(), signout::Scope::Account) {
            st.gate = prev;
            return Err(lyra_core::Error::Engine(format!("record sign-out: {e}")));
        }
        st.abort();
        self.changed.notify_all();
        st = self
            .changed
            .wait_timeout_while(st, self.timing.sign_out_wait, |s| s.job.is_some())
            .unwrap_or_else(PoisonError::into_inner)
            .0;
        st.fairplay = None;
        st.snap = Snapshot::signed_out();
        st.gate = Gate::Pending;
        self.changed.notify_all();
        if st.job.is_some() {
            // Never delete under native code. The request stays on disk: it is completed
            // when that call returns, or by the next restore.
            return Err(lyra_core::Error::Engine(
                "sign-out finishes when the sign-in in progress ends: a sign-in did not finish"
                    .into(),
            ));
        }
        self.complete_sign_out(&mut st)
            .map_err(|e| lyra_core::Error::Engine(format!("clear session: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::TempDir;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    const CODE: &str = "123456";
    const PASSWORD: &str = "s3cret-pw";
    type Script = dyn Fn(Option<(&Login, Ask)>, &Path) -> Started + Send + Sync;

    struct Mock {
        script: Box<Script>,
        calls: Arc<AtomicUsize>,
    }

    impl Native for Mock {
        fn start(&self, paths: &Paths, login: Option<(&Login, Ask)>) -> Started {
            self.calls.fetch_add(1, Ordering::SeqCst);
            (self.script)(login, &paths.base_dir)
        }
    }

    fn paths(dir: &Path) -> Paths {
        Paths {
            library: dir.join("libhybris-core.so"),
            linker_dir: dir.join("hybris-linker"),
            lib64_dir: dir.join("lib64"),
            base_dir: dir.join("files"),
        }
    }

    fn fast() -> Timing {
        Timing {
            code_wait: Duration::from_secs(10),
            auth_timeout: Duration::from_secs(20),
            step_wait: Duration::from_secs(10),
            resend_window: Duration::from_secs(30),
            sign_out_wait: Duration::from_secs(5),
        }
    }

    fn account(
        t: &TempDir,
        timing: Timing,
        script: impl Fn(Option<(&Login, Ask)>, &Path) -> Started + Send + Sync + 'static,
    ) -> (Arc<Account>, Arc<AtomicUsize>) {
        fs::create_dir_all(t.0.join("files")).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let mock = Mock {
            script: Box::new(script),
            calls: calls.clone(),
        };
        (Account::with(paths(&t.0), Box::new(mock), timing), calls)
    }

    /// What the native library writes on a successful sign-in.
    fn write_tokens(base: &Path) {
        fs::create_dir_all(base).unwrap();
        fs::write(base.join("MUSIC_TOKEN"), "mut-token\n").unwrap();
        fs::write(base.join("STOREFRONT_ID"), "143441-2,31\n").unwrap();
        fs::create_dir_all(base.join("mpl_db")).unwrap();
        fs::write(base.join("mpl_db/accounts.sqlitedb"), "db").unwrap();
    }

    fn saved_session(base: &Path) {
        write_tokens(base);
        fs::write(base.join("session-ready"), "1").unwrap();
        fs::write(base.join("device-id"), "0123456789abcdef\n").unwrap();
    }

    /// Apple's 2FA flow: asks for a code, accepts CODE, rejects anything else with Apple's
    /// wording (or asks again when `reprompt`), and "" cancels.
    fn two_factor(
        reprompt: bool,
        seen: Arc<Mutex<Vec<String>>>,
    ) -> impl Fn(Option<(&Login, Ask)>, &Path) -> Started + Send + Sync {
        move |login, base| {
            let (login, ask) = login.expect("a sign-in");
            assert_eq!(login.password.expose(), PASSWORD);
            loop {
                let code = ask("2fa");
                seen.lock().unwrap().push(code.clone());
                if code.is_empty() {
                    return Err(Error::Native(SIGN_IN_CANCELLED.into()));
                }
                if code == CODE {
                    write_tokens(base);
                    return Ok(None);
                }
                if !reprompt {
                    return Err(Error::Native(
                        "Your verification code was incorrect.".into(),
                    ));
                }
            }
        }
    }

    fn until(what: &str, mut f: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !f() {
            assert!(Instant::now() < end, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn detail(a: &Account) -> String {
        a.status().detail
    }

    fn failed(msg: &str) -> DrmAuthStep {
        DrmAuthStep::Failed(msg.into())
    }

    #[test]
    fn code_wrong_retry_resend_done() {
        let t = TempDir::new("acct-flow");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (a, calls) = account(&t, fast(), two_factor(false, seen.clone()));
        let base = t.0.join("files");
        assert_eq!(
            a.status(),
            LosslessStatus {
                available: true,
                active: false,
                restoring: false,
                detail: "Not signed in to FairPlay DRM".into(),
            }
        );
        assert!(matches!(a.account(), Err(lyra_core::Error::Unauthorized)));

        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            DrmAuthStep::NeedsCode
        );
        assert_eq!(detail(&a), "Waiting for two-factor verification code");
        assert_eq!(a.sign_in("me@example.com", PASSWORD), failed(RUNNING));

        assert_eq!(
            a.submit_code("000 000"),
            DrmAuthStep::CodeRetry { expired: false }
        );
        let st = a.status();
        assert_eq!(st.detail, CODE_WRONG);
        assert!(!st.active && !st.restoring);
        assert!(
            !base.join("signin-pause").exists(),
            "a code is not a password"
        );

        assert_eq!(a.resend_code(), DrmAuthStep::NeedsCode);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(a.submit_code(" 123-456\n"), DrmAuthStep::Done);
        assert_eq!(
            *seen.lock().unwrap(),
            vec!["000000".to_owned(), CODE.to_owned()]
        );

        let st = a.status();
        assert!(st.active && !st.restoring, "{st:?}");
        assert_eq!(st.detail, "FairPlay ready (ALAC / Hi-Res Lossless)");
        assert_eq!(fs::read_to_string(base.join("session-ready")).unwrap(), "1");
        let acct = a.account().unwrap();
        assert_eq!(acct.media_user_token, "mut-token");
        assert_eq!(acct.storefront_id, "143441");
        // The password is forgotten after a success.
        assert_eq!(a.resend_code(), failed(NO_STORED_SIGN_IN));
        assert_eq!(a.submit_code(CODE), failed(NO_CHALLENGE));
    }

    #[test]
    fn apple_asking_again_is_a_new_code_request() {
        let t = TempDir::new("acct-reprompt");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (a, _) = account(&t, fast(), two_factor(true, seen));
        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            DrmAuthStep::NeedsCode
        );
        assert_eq!(a.submit_code("111111"), DrmAuthStep::NeedsCode);
        assert_eq!(a.submit_code(CODE), DrmAuthStep::Done);
    }

    #[test]
    fn cancel_ends_the_code_wait_and_forgets_the_password() {
        let t = TempDir::new("acct-cancel");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (a, _) = account(&t, fast(), two_factor(false, seen.clone()));
        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            DrmAuthStep::NeedsCode
        );
        a.cancel_sign_in();
        until("the cancelled status", || detail(&a) == "sign-in cancelled");
        let st = a.status();
        assert!(!st.active && !st.restoring);
        assert_eq!(*seen.lock().unwrap(), vec![String::new()]);
        assert_eq!(a.submit_code(CODE), failed(NO_CHALLENGE));
        assert_eq!(a.resend_code(), failed(NO_STORED_SIGN_IN));
        // A cancel is not a failure of the account.
        assert!(!t.0.join("files/signin-pause").exists());
    }

    #[test]
    fn a_blocked_submit_returns_when_the_sign_in_is_cancelled() {
        let t = TempDir::new("acct-cancel-blocked");
        let (a, _) = account(&t, fast(), |login, _| {
            let (_, ask) = login.unwrap();
            if ask("2fa").is_empty() {
                return Err(Error::Native(SIGN_IN_CANCELLED.into()));
            }
            // Apple is slow to check the code; the user cancels meanwhile.
            thread::sleep(Duration::from_millis(300));
            Err(Error::Native(SIGN_IN_CANCELLED.into()))
        });
        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            DrmAuthStep::NeedsCode
        );
        let canceller = {
            let a = a.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(50));
                a.cancel_sign_in();
            })
        };
        assert_eq!(a.submit_code(CODE), failed(SIGN_IN_CANCELLED));
        canceller.join().unwrap();
    }

    #[test]
    fn code_wait_timeout_keeps_the_password_for_a_new_code() {
        let t = TempDir::new("acct-expired");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let timing = Timing {
            code_wait: Duration::from_millis(300),
            ..fast()
        };
        let (a, calls) = account(&t, timing, two_factor(false, seen));
        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            DrmAuthStep::NeedsCode
        );
        until("the expired code", || detail(&a) == CODE_EXPIRED);
        // A code typed for the wait that ended.
        assert_eq!(
            a.submit_code(CODE),
            DrmAuthStep::CodeRetry { expired: true }
        );
        assert_eq!(a.resend_code(), DrmAuthStep::NeedsCode);
        assert_eq!(a.submit_code(CODE), DrmAuthStep::Done);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn resend_during_the_code_wait_starts_over() {
        let t = TempDir::new("acct-resend-wait");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (a, calls) = account(&t, fast(), two_factor(false, seen.clone()));
        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            DrmAuthStep::NeedsCode
        );
        assert_eq!(a.resend_code(), DrmAuthStep::NeedsCode);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(a.submit_code(CODE), DrmAuthStep::Done);
        // The first attempt got no code: Apple counted nothing.
        assert_eq!(*seen.lock().unwrap(), vec![String::new(), CODE.to_owned()]);
    }

    #[test]
    fn resend_window_forgets_the_password() {
        let t = TempDir::new("acct-window");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let timing = Timing {
            resend_window: Duration::from_millis(100),
            ..fast()
        };
        let (a, _) = account(&t, timing, two_factor(false, seen));
        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            DrmAuthStep::NeedsCode
        );
        assert_eq!(
            a.submit_code("000000"),
            DrmAuthStep::CodeRetry { expired: false }
        );
        until("the password to be forgotten", || {
            a.inner.lock().held.is_none()
        });
        assert_eq!(a.resend_code(), failed(NO_STORED_SIGN_IN));
    }

    #[test]
    fn wrong_passwords_fail_with_apples_reason_and_pause() {
        let t = TempDir::new("acct-wrong");
        let (a, calls) = account(&t, fast(), |_, _| {
            Err(Error::Native(
                "Check the account information you entered and try again.".into(),
            ))
        });
        let wrong = "Apple did not accept that email and password. Check them and try again.";
        assert_eq!(a.sign_in("me@example.com", PASSWORD), failed(wrong));
        assert_eq!(detail(&a), wrong);
        assert_eq!(a.sign_in("me@example.com", PASSWORD), failed(wrong));
        match a.sign_in("me@example.com", PASSWORD) {
            DrmAuthStep::Failed(m) => {
                assert!(
                    m.starts_with("Sign-in is paused for 15 more minutes"),
                    "{m}"
                )
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(calls.load(Ordering::SeqCst), 2, "no attempt while paused");
        assert_eq!(a.resend_code(), failed(NO_STORED_SIGN_IN));
        assert_eq!(
            a.sign_in("", PASSWORD),
            failed("email and password required")
        );
    }

    #[test]
    fn apples_wording_passes_through_and_locked_stops_the_code_step() {
        let t = TempDir::new("acct-locked");
        let (a, _) = account(&t, fast(), |login, _| {
            let (_, ask) = login.unwrap();
            ask("2fa");
            Err(Error::Native("This Apple ID has been locked".into()))
        });
        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            DrmAuthStep::NeedsCode
        );
        match a.submit_code(CODE) {
            DrmAuthStep::Failed(m) => assert!(m.starts_with("Apple has blocked sign-ins"), "{m}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(a.resend_code(), failed(NO_STORED_SIGN_IN));

        let t = TempDir::new("acct-unknown");
        let (a, _) = account(&t, fast(), |_, _| {
            Err(Error::Native("Apple rejected the sign-in".into()))
        });
        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            failed("Apple rejected the sign-in")
        );
    }

    #[test]
    fn whole_sign_in_timeout_and_late_success() {
        let t = TempDir::new("acct-timeout");
        let (release, wait) = mpsc::channel::<()>();
        let wait = Mutex::new(wait);
        let timing = Timing {
            auth_timeout: Duration::from_millis(100),
            ..fast()
        };
        let (a, _) = account(&t, timing, move |_, base| {
            wait.lock().unwrap().recv().unwrap();
            write_tokens(base);
            Ok(None)
        });
        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            failed("Apple did not answer in time. Check your connection and try again.")
        );
        // The native call still runs: no second sign-in into it.
        assert_eq!(a.sign_in("me@example.com", PASSWORD), failed(RUNNING));
        release.send(()).unwrap();
        until("the late sign-in", || a.status().active);
        assert!(a.account().is_ok());
    }

    #[test]
    fn step_wait_timeout_leaves_the_sign_in_running() {
        let t = TempDir::new("acct-step");
        let (release, wait) = mpsc::channel::<()>();
        let wait = Mutex::new(wait);
        let timing = Timing {
            step_wait: Duration::from_millis(100),
            ..fast()
        };
        let (a, _) = account(&t, timing, move |_, base| {
            wait.lock().unwrap().recv().unwrap();
            write_tokens(base);
            Ok(None)
        });
        assert_eq!(a.sign_in("me@example.com", PASSWORD), failed(STEP_TIMEOUT));
        assert_eq!(detail(&a), "Signing in to Apple Account");
        release.send(()).unwrap();
        until("the sign-in", || a.status().active);
    }

    #[test]
    fn restore_reports_restoring_then_ready() {
        let t = TempDir::new("acct-restore");
        saved_session(&t.0.join("files"));
        let (release, wait) = mpsc::channel::<()>();
        let wait = Mutex::new(wait);
        let (a, calls) = account(&t, fast(), move |login, _| {
            assert!(login.is_none(), "a restore never signs in");
            wait.lock().unwrap().recv().unwrap();
            Ok(None)
        });
        // A saved session reads as restoring before and while it starts.
        let restoring = LosslessStatus {
            available: true,
            active: false,
            restoring: true,
            detail: "Restoring your Apple ID session".into(),
        };
        assert_eq!(a.status(), restoring);
        a.restore();
        a.restore();
        assert_eq!(a.status(), restoring);
        assert!(a.fairplay().is_none());
        // The account is readable from the files while FairPlay starts.
        assert_eq!(a.account().unwrap().storefront_id, "143441");
        release.send(()).unwrap();
        until("the restored session", || a.status().active);
        assert_eq!(detail(&a), "FairPlay ready (ALAC / Hi-Res Lossless)");
        a.restore();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn failed_restore_says_why_and_can_retry() {
        let t = TempDir::new("acct-restore-fail");
        saved_session(&t.0.join("files"));
        let fail = Arc::new(Mutex::new(true));
        let script_fail = fail.clone();
        let (a, calls) = account(&t, fast(), move |_, _| {
            if *script_fail.lock().unwrap() {
                Err(Error::Native(
                    "Your Apple session has expired. Sign in again.".into(),
                ))
            } else {
                Ok(None)
            }
        });
        a.restore();
        until("the failed restore", || !a.status().restoring);
        assert_eq!(
            a.status(),
            LosslessStatus {
                available: true,
                active: false,
                restoring: false,
                detail: "session restore failed: Your Apple session has expired. Sign in again."
                    .into(),
            }
        );
        *fail.lock().unwrap() = false;
        a.restore();
        until("the retried restore", || a.status().active);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn no_saved_session_means_no_restore() {
        let t = TempDir::new("acct-nosession");
        let (a, calls) = account(&t, fast(), |_, _| Ok(None));
        a.restore();
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(detail(&a), "Not signed in to FairPlay DRM");
        assert!(matches!(a.account(), Err(lyra_core::Error::Unauthorized)));
    }

    #[test]
    fn sign_out_removes_the_account_and_keeps_the_device() {
        let t = TempDir::new("acct-signout");
        let base = t.0.join("files");
        saved_session(&base);
        fs::write(base.join("33F633BF6AC7D676168B84C3594A7941AF2BEC09"), "k").unwrap();
        let (a, _) = account(&t, fast(), |_, _| Ok(None));
        a.restore();
        until("the restored session", || a.status().active);
        a.sign_out().unwrap();
        for gone in [
            "mpl_db",
            "MUSIC_TOKEN",
            "STOREFRONT_ID",
            "session-ready",
            "33F633BF6AC7D676168B84C3594A7941AF2BEC09",
            "logout-pending",
        ] {
            assert!(!base.join(gone).exists(), "{gone} survived the sign-out");
        }
        assert!(base.join("device-id").exists());
        assert_eq!(
            a.status(),
            LosslessStatus {
                available: true,
                active: false,
                restoring: false,
                detail: "Not signed in to FairPlay DRM".into(),
            }
        );
        assert!(a.fairplay().is_none());
        assert!(matches!(a.account(), Err(lyra_core::Error::Unauthorized)));
        // Signed out stays signed out.
        a.restore();
        assert!(!a.status().restoring);
    }

    #[test]
    fn sign_out_during_the_code_wait_is_immediate() {
        let t = TempDir::new("acct-signout-code");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (a, _) = account(&t, fast(), two_factor(false, seen.clone()));
        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            DrmAuthStep::NeedsCode
        );
        let begun = Instant::now();
        a.sign_out().unwrap();
        assert!(begun.elapsed() < Duration::from_secs(2));
        assert_eq!(*seen.lock().unwrap(), vec![String::new()]);
        assert!(!a.status().active);
        assert_eq!(a.resend_code(), failed(NO_STORED_SIGN_IN));
    }

    #[test]
    fn stuck_native_call_defers_the_sign_out() {
        let t = TempDir::new("acct-signout-stuck");
        let base = t.0.join("files");
        saved_session(&base);
        let (release, wait) = mpsc::channel::<()>();
        let wait = Mutex::new(wait);
        let timing = Timing {
            sign_out_wait: Duration::from_millis(100),
            ..fast()
        };
        let (a, _) = account(&t, timing, move |_, _| {
            wait.lock().unwrap().recv().unwrap();
            Ok(None)
        });
        a.restore();
        assert!(a.sign_out().is_err());
        assert!(
            base.join("logout-pending").exists(),
            "the request stays on disk"
        );
        assert!(
            base.join("MUSIC_TOKEN").exists(),
            "nothing deleted under native code"
        );
        assert_eq!(
            a.sign_in("me@example.com", PASSWORD),
            failed(FINISH_SIGN_OUT)
        );
        release.send(()).unwrap();
        until("the deferred sign-out", || {
            !base.join("logout-pending").exists()
        });
        assert!(!base.join("MUSIC_TOKEN").exists());
        assert!(
            !a.status().active,
            "a sign-out wins over a restore that finished late"
        );
        assert!(matches!(a.account(), Err(lyra_core::Error::Unauthorized)));
    }

    #[test]
    fn pending_sign_out_on_disk_is_completed_before_a_session() {
        let t = TempDir::new("acct-pending");
        let base = t.0.join("files");
        saved_session(&base);
        fs::write(base.join("logout-pending"), "account").unwrap();
        let (a, calls) = account(&t, fast(), |_, _| Ok(None));
        assert!(!a.status().restoring, "a pending sign-out is no session");
        assert!(matches!(a.account(), Err(lyra_core::Error::Unauthorized)));
        a.restore();
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert!(!base.join("session-ready").exists());
        assert!(!base.join("logout-pending").exists());
        assert!(base.join("device-id").exists());
    }

    #[test]
    fn snapshot_maps_to_the_lossless_status() {
        let mut s = Snapshot::signed_out();
        s.set_auth(Auth::LoggingIn, None, "signing in");
        assert_eq!(s.lossless_status().detail, "Signing in to Apple Account");
        s.set_auth(
            Auth::Failed,
            Some(Failure::new(FailureKind::CodeRejected, CODE_WRONG)),
            CODE_WRONG,
        );
        assert_eq!(s.lossless_status().detail, CODE_WRONG);
        // An update without a failure keeps it while still failed, and clears it after.
        s.set_auth(Auth::Failed, None, FINISH_SIGN_OUT);
        assert_eq!(s.lossless_status().detail, CODE_WRONG);
        s.set_auth(Auth::Challenging, None, "");
        assert_eq!(
            s.lossless_status().detail,
            "Waiting for two-factor verification code"
        );
        s.set_auth(
            Auth::Failed,
            Some(Failure::new(FailureKind::Unknown, " ")),
            "",
        );
        assert_eq!(s.lossless_status().detail, "FairPlay sign-in failed");
        // Signed in with FairPlay starting is restoring; a failure is not.
        let mut s = Snapshot {
            auth: Auth::LoggedIn,
            ..Snapshot::signed_out()
        };
        assert!(s.lossless_status().restoring);
        s.broken = true;
        assert!(!s.lossless_status().restoring);
        s.fairplay = Fp::Ready;
        let st = s.lossless_status();
        assert!(st.active && !st.restoring && st.available);
    }
}
