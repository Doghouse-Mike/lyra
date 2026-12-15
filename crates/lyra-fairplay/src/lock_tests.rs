//! [`FfiLock`] on its own, and [`FairPlay`] over a mock native API: a re-authentication
//! never overlaps another native call, and its 2FA wait blocks no other caller.

use crate::signin::{Login, Secret};
use crate::tests::{TempDir, serial};
use crate::{Ask, FairPlay, FfiLock, Paths, SIGNING_IN, ffi};
use lyra_stream::SampleDecryptor;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_ulong, c_void};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// Long enough that a call that waited for the sign-in would show; the sign-in itself waits
/// for this long at most, so a regression fails instead of hanging.
const PATIENCE: Duration = Duration::from_secs(10);
/// A call that does not wait for the sign-in returns well within this.
const PROMPT: Duration = Duration::from_secs(2);

/// Every test here gets this long; a deadlock fails the test instead of hanging the run.
const DEADLINE: Duration = Duration::from_secs(60);

/// Runs `body` on its own thread and fails if it takes longer than [`DEADLINE`]. Holds the
/// `serial` lock outside the body, so a body stuck in a deadlock does not keep it.
fn with_deadline(body: impl FnOnce() + Send + 'static) {
    let _serial = serial();
    let (done, finished) = mpsc::channel();
    let worker = thread::spawn(move || {
        body();
        let _ = done.send(());
    });
    match finished.recv_timeout(DEADLINE) {
        Ok(()) => worker.join().unwrap(),
        // The body panicked: report its panic.
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            std::panic::resume_unwind(worker.join().unwrap_err())
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            release_hold();
            panic!("deadlocked: still running after {DEADLINE:?}")
        }
    }
}

fn wait_until(what: &str, cond: impl Fn() -> bool) {
    let begun = Instant::now();
    while !cond() {
        assert!(begun.elapsed() < PATIENCE, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn ordinary_calls_take_turns_and_a_sign_in_refuses_them() {
    with_deadline(ordinary_calls_take_turns);
}

fn ordinary_calls_take_turns() {
    let lock = FfiLock::new();
    let first = lock.enter().expect("free");
    thread::scope(|s| {
        // A second ordinary call waits for the first.
        let second = s.spawn(|| lock.enter().is_some());
        thread::sleep(Duration::from_millis(50));
        assert!(!second.is_finished());
        drop(first);
        assert!(second.join().unwrap());

        // A sign-in waits for the call in flight, and refuses new ones meanwhile.
        let in_flight = lock.enter().expect("free");
        let sign_in = s.spawn(|| drop(lock.enter_sign_in()));
        wait_until("the sign-in to wait", || lock.lock().signing_in);
        assert!(lock.enter().is_none(), "refused while the sign-in waits");
        assert!(!sign_in.is_finished());
        drop(in_flight);
        sign_in.join().unwrap();
    });
    // Released: ordinary calls work again.
    assert!(lock.enter().is_some());

    let owner = lock.enter_sign_in();
    let begun = Instant::now();
    assert!(lock.enter().is_none(), "refused while the sign-in runs");
    assert!(begun.elapsed() < PROMPT);
    thread::scope(|s| {
        // A second sign-in waits for the first.
        let next = s.spawn(|| drop(lock.enter_sign_in()));
        thread::sleep(Duration::from_millis(50));
        assert!(!next.is_finished());
        drop(owner);
        next.join().unwrap();
    });
    let st = lock.lock();
    assert!(!st.busy && !st.signing_in);
}

// ── A mock native API ─────────────────────────────────────────────────

/// Ordinary calls (key open, decrypt, playlist) that reached the library.
static CALLS: AtomicUsize = AtomicUsize::new(0);
/// Ordinary calls inside the library right now.
static INSIDE: AtomicUsize = AtomicUsize::new(0);
/// hybris_fairplay_init is running.
static IN_SIGN_IN: AtomicBool = AtomicBool::new(false);
/// Two calls were inside the library at once.
static OVERLAP: AtomicBool = AtomicBool::new(false);
/// While true, a mock decrypt waits inside the library.
static HOLD: Mutex<bool> = Mutex::new(false);
static HOLD_CHANGED: Condvar = Condvar::new();
/// While true, the mock gives no key context, like FPS answering `Invalid CKC`.
static FAIL_KEYS: AtomicBool = AtomicBool::new(false);
/// The code the auth callback gave the sign-in.
static CODE: Mutex<String> = Mutex::new(String::new());
static KEY: u8 = 0;

fn release_hold() {
    *HOLD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = false;
    HOLD_CHANGED.notify_all();
}

/// Lets a held mock decrypt return when a test unwinds, so a failure cannot hang the run.
struct ReleaseHold;

impl Drop for ReleaseHold {
    fn drop(&mut self) {
        release_hold();
    }
}

fn reset() {
    CALLS.store(0, SeqCst);
    INSIDE.store(0, SeqCst);
    IN_SIGN_IN.store(false, SeqCst);
    OVERLAP.store(false, SeqCst);
    FAIL_KEYS.store(false, SeqCst);
    release_hold();
    CODE.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

fn ordinary<T>(f: impl FnOnce() -> T) -> T {
    let others = INSIDE.fetch_add(1, SeqCst);
    if others > 0 || IN_SIGN_IN.load(SeqCst) {
        OVERLAP.store(true, SeqCst);
    }
    CALLS.fetch_add(1, SeqCst);
    let r = f();
    INSIDE.fetch_sub(1, SeqCst);
    r
}

extern "C" fn drm_init(_: *const ffi::DrmConfig) -> c_int {
    unreachable!("FairPlay is already running")
}

extern "C" fn drm_shutdown() {
    unreachable!("FairPlay is already running")
}

extern "C" fn backend_init(_: *const c_char, _: *const c_char, _: *const c_char) -> c_int {
    unreachable!("FairPlay is already running")
}

/// A re-authentication that asks for a 2FA code, as `credentialHandler` does.
extern "C" fn fairplay_init(
    _base: *const c_char,
    _device: *const c_char,
    _lib64: *const c_char,
    user: *const c_char,
    pass: *const c_char,
    auth: Option<ffi::AuthCallback>,
    auth_ud: *mut c_void,
) -> c_int {
    assert!(
        !user.is_null() && !pass.is_null(),
        "a sign-in has credentials"
    );
    if INSIDE.load(SeqCst) > 0 || IN_SIGN_IN.swap(true, SeqCst) {
        OVERLAP.store(true, SeqCst);
    }
    let mut code = [0 as c_char; 16];
    let auth = auth.expect("an auth callback");
    // SAFETY: a NUL-terminated kind and a writable 16-byte buffer, as the native library passes.
    unsafe { auth(c"2fa".as_ptr(), code.as_mut_ptr(), 16, auth_ud) };
    // SAFETY: the callback always leaves the buffer NUL-terminated.
    *CODE.lock().unwrap() = unsafe { CStr::from_ptr(code.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    if INSIDE.load(SeqCst) > 0 {
        OVERLAP.store(true, SeqCst);
    }
    IN_SIGN_IN.store(false, SeqCst);
    0
}

extern "C" fn last_error() -> *const c_char {
    c"".as_ptr()
}

extern "C" fn open_kd_ctx(_: *const c_char, _: *const c_char, epoch: *mut c_uint) -> *mut c_void {
    ordinary(|| {
        if FAIL_KEYS.load(SeqCst) {
            return std::ptr::null_mut();
        }
        // SAFETY: open_key passes a valid out pointer.
        unsafe { *epoch = 1 };
        (&raw const KEY).cast_mut().cast()
    })
}

extern "C" fn decrypt(_: *mut c_void, _: c_uint, _: *mut u8, _: u32) -> c_int {
    ordinary(|| {
        let held = HOLD.lock().unwrap();
        drop(HOLD_CHANGED.wait_while(held, |h| *h).unwrap());
        0
    })
}

extern "C" fn get_m3u8(id: c_ulong) -> *mut c_char {
    ordinary(|| {
        CString::new(format!("https://example.invalid/{id}.m3u8"))
            .unwrap()
            .into_raw()
    })
}

extern "C" fn free_string(s: *mut c_char) {
    // SAFETY: `s` came from CString::into_raw in get_m3u8.
    drop(unsafe { CString::from_raw(s) });
}

fn mock_fairplay(t: &TempDir) -> Arc<FairPlay> {
    let api: &'static ffi::Api = Box::leak(Box::new(ffi::Api {
        drm_init,
        drm_shutdown,
        hybris_backend_init: backend_init,
        hybris_fairplay_init: fairplay_init,
        hybris_last_error: last_error,
        hybris_open_kd_ctx_from_uri: open_kd_ctx,
        hybris_backend_decrypt: decrypt,
        hybris_get_m3u8: Some(get_m3u8 as unsafe extern "C" fn(c_ulong) -> *mut c_char),
        hybris_free_string: Some(free_string as unsafe extern "C" fn(*mut c_char)),
    }));
    Arc::new(FairPlay {
        api,
        ffi: FfiLock::new(),
        keys: Mutex::new(HashMap::new()),
        base_dir: t.0.clone(),
        _lock: std::fs::File::create(t.0.join("session.lock")).unwrap(),
    })
}

fn paths(t: &TempDir) -> Paths {
    Paths {
        library: t.0.join("libhybris-core.so"),
        linker_dir: t.0.join("hybris-linker"),
        lib64_dir: t.0.join("lib64"),
        base_dir: t.0.clone(),
    }
}

fn login() -> Login {
    Login {
        email: Secret::new("me@example.com"),
        password: Secret::new("s3cret-pw"),
    }
}

/// An answerer that reports the code request, then waits (like the user) for `code`.
fn user(asked: mpsc::Sender<()>, code: mpsc::Receiver<String>) -> Ask {
    let code = Mutex::new(code);
    Arc::new(move |kind: &str| {
        assert_eq!(kind, "2fa");
        asked.send(()).unwrap();
        code.lock()
            .unwrap()
            .recv_timeout(PATIENCE)
            .unwrap_or_default()
    })
}

fn signing_in_error() -> String {
    lyra_stream::Error::Decrypt(SIGNING_IN.into()).to_string()
}

#[test]
fn the_code_wait_blocks_no_other_call_and_nothing_overlaps_the_sign_in() {
    with_deadline(code_wait_blocks_no_other_call);
}

fn code_wait_blocks_no_other_call() {
    reset();
    let t = TempDir::new("lock-code-wait");
    let fp = mock_fairplay(&t);
    let mut playing = fp.decryptor();
    playing
        .open_key("0", "skd://itunes.apple.com/P000000000/s1/e1")
        .unwrap();
    playing.decrypt(&mut [0; 32]).unwrap();
    assert_eq!(
        fp.hls_url("42").as_deref(),
        Some("https://example.invalid/42.m3u8")
    );
    let before = CALLS.load(SeqCst);

    let (asked, asked_rx) = mpsc::channel();
    let (code_tx, code) = mpsc::channel();
    let sign_in = {
        let fp = fp.clone();
        let paths = paths(&t);
        let ask = user(asked, code);
        thread::spawn(move || fp.sign_in(&paths, "device", &login(), ask))
    };
    asked_rx
        .recv_timeout(PATIENCE)
        .expect("Apple asks for a code");

    // The sign-in waits for the user. Every other call returns at once without entering
    // the library.
    let begun = Instant::now();
    let err = playing.decrypt(&mut [0; 32]).unwrap_err();
    assert_eq!(err.to_string(), signing_in_error());
    assert_eq!(fp.hls_url("42"), None);
    let mut next = fp.decryptor();
    let err = next.open_key("7", "skd://itunes.apple.com/7").unwrap_err();
    assert_eq!(err.to_string(), signing_in_error());
    // Cached keys open without the library; decrypting with them is still refused.
    next.open_key("0", "skd://itunes.apple.com/P000000000/s1/e1")
        .unwrap();
    assert!(next.decrypt(&mut [0; 32]).is_err());
    assert!(begun.elapsed() < PROMPT, "took {:?}", begun.elapsed());
    assert_eq!(CALLS.load(SeqCst), before, "nothing entered the library");

    code_tx.send("123456".into()).unwrap();
    sign_in.join().unwrap().unwrap();
    assert_eq!(*CODE.lock().unwrap(), "123456");
    assert!(crate::ASK.lock().unwrap().is_none(), "the answerer is gone");

    // The sign-in returned: playback goes on.
    playing.decrypt(&mut [0; 32]).unwrap();
    next.open_key("7", "skd://itunes.apple.com/7").unwrap();
    assert!(fp.hls_url("42").is_some());
    assert!(!OVERLAP.load(SeqCst), "a call overlapped another");
}

#[test]
fn a_sign_in_waits_for_the_call_in_flight() {
    with_deadline(sign_in_waits_for_the_call_in_flight);
}

fn sign_in_waits_for_the_call_in_flight() {
    reset();
    let t = TempDir::new("lock-in-flight");
    let fp = mock_fairplay(&t);
    let mut playing = fp.decryptor();
    playing.open_key("1", "skd://itunes.apple.com/1").unwrap();

    *HOLD.lock().unwrap() = true;
    thread::scope(|s| {
        // Dropped first when the body panics, before the scope joins the held decrypt.
        let _release = ReleaseHold;
        let in_flight = s.spawn(|| {
            let mut d = fp.decryptor();
            d.open_key("1", "skd://itunes.apple.com/1").unwrap();
            d.decrypt(&mut [0; 32])
        });
        wait_until("the decrypt to enter the library", || {
            INSIDE.load(SeqCst) == 1
        });

        let (asked, asked_rx) = mpsc::channel();
        let (code_tx, code) = mpsc::channel();
        let sign_in = {
            let fp = fp.clone();
            let paths = paths(&t);
            let ask = user(asked, code);
            s.spawn(move || fp.sign_in(&paths, "device", &login(), ask))
        };
        wait_until("the sign-in to wait", || fp.ffi.lock().signing_in);
        // Still inside: the sign-in has not entered the library, and new calls are refused.
        thread::sleep(Duration::from_millis(50));
        assert!(!IN_SIGN_IN.load(SeqCst));
        assert!(playing.decrypt(&mut [0; 32]).is_err());

        release_hold();
        in_flight.join().unwrap().unwrap();
        asked_rx.recv_timeout(PATIENCE).expect("the sign-in runs");
        code_tx.send(String::new()).unwrap();
        sign_in.join().unwrap().unwrap();
    });
    assert_eq!(
        *CODE.lock().unwrap(),
        "",
        "no code: the sign-in is cancelled"
    );
    playing.decrypt(&mut [0; 32]).unwrap();
    assert!(!OVERLAP.load(SeqCst), "a call overlapped another");
}

#[test]
fn a_cancel_ends_key_retries_at_once() {
    with_deadline(cancel_ends_key_retries);
}

fn cancel_ends_key_retries() {
    reset();
    let t = TempDir::new("lock-cancel");
    let fp = mock_fairplay(&t);
    FAIL_KEYS.store(true, SeqCst);
    let mut stopped = fp.decryptor();
    let cancel = stopped.canceller();
    let begun = Instant::now();
    let opening = thread::spawn(move || stopped.open_key("9", "skd://itunes.apple.com/9"));
    wait_until("the first attempt", || CALLS.load(SeqCst) == 1);
    cancel.cancel();
    let err = opening.join().unwrap().unwrap_err();
    assert_eq!(
        err.to_string(),
        lyra_stream::Error::Decrypt("the track was stopped".into()).to_string()
    );
    // Without the cancel, the retry delays alone take 3.85 s.
    assert!(begun.elapsed() < PROMPT, "took {:?}", begun.elapsed());
    assert_eq!(CALLS.load(SeqCst), 1, "no attempt after the cancel");

    // Other decryptors are unaffected.
    FAIL_KEYS.store(false, SeqCst);
    fp.decryptor()
        .open_key("9", "skd://itunes.apple.com/9")
        .unwrap();
}

#[test]
fn queued_key_opens_skip_stopped_tracks_and_reuse_the_winner() {
    with_deadline(|| {
        reset();
        let t = TempDir::new("queued-keys");
        let fp = mock_fairplay(&t);
        let busy = fp.ffi.enter().unwrap();
        thread::scope(|scope| {
            let mut skipped = fp.decryptor();
            let cancel = skipped.canceller();
            let old = scope.spawn(move || skipped.open_key("1", "skd://itunes.apple.com/1"));
            let current = || fp.decryptor().open_key("2", "skd://itunes.apple.com/2");
            let warm = scope.spawn(current);
            let play = scope.spawn(current);
            wait_until("all three requests to queue", || fp.ffi.lock().waiters == 3);
            cancel.cancel();
            drop(busy);
            warm.join().unwrap().unwrap();
            play.join().unwrap().unwrap();
            assert!(old.join().unwrap().is_err());
            assert_eq!(CALLS.load(SeqCst), 1);
        });
    });
}
