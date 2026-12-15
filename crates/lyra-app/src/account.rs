//! The library session: from the native Apple ID sign-in ([`link_drm_account`]: the player's
//! DRM account token, checked against Apple Music API), or from the web sign-in fallback
//! (the `lyra-signin` helper), saved in the OS credential store.
//! Every function here blocks; callers run them on workers. Tokens are never logged.
//!
//! The OS store is preferred. If it cannot be written (no Secret Service on Linux, for
//! example), the session is saved as owner-only JSON under the config directory. Each save
//! carries a generation so a newer fallback is not hidden by an older keyring entry once the
//! keyring can be read again. Sign-out writes a newer tombstone when that entry cannot be
//! deleted, so a later read cannot sign the user back in.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use lyra_core::{Credentials, DrmAccount, Error};
use serde::Deserialize;

const SERVICE: &str = "dev.lyra.apple-music";
const ACCOUNT: &str = "web-session";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SigninOutput {
    developer_token: String,
    media_user_token: String,
    storefront: String,
}

/// Why the signed-in DRM account could not become the library session.
#[derive(Debug, PartialEq, Eq)]
pub enum LinkError {
    /// Apple Music API answered 401/403 to the account's token: only the web sign-in helps.
    Rejected,
    /// Anything else (player, network). Retrying may work.
    Failed(String),
}

/// What [`link_drm_account`] needs: `Backend` in the app, fakes in tests.
pub trait AccountServices {
    fn drm_account(&self) -> lyra_core::Result<DrmAccount>;
    /// The web developer JWT (`Authorization: Bearer …`).
    fn developer_token(&self) -> lyra_core::Result<String>;
    /// Hands credentials to the catalog and the player.
    fn apply_credentials(&self, creds: &Credentials) -> lyra_core::Result<()>;
    /// `GET /v1/me/storefront` with the applied credentials.
    fn account_storefront(&self) -> lyra_core::Result<String>;
}

/// Uses the DRM sign-in's Media-User-Token as the library credential, with the developer
/// token Lyra already scrapes, exactly like a web session (`Authorization: Bearer <dev>` +
/// `Media-User-Token`). `GET /v1/me/storefront` both proves Apple Music API accepts the token
/// and turns the DRM layer's numeric storefront ID into the two-letter code amp-api paths
/// take. If Apple refuses the token, the signed-out credentials are put back.
pub fn link_drm_account(svc: &impl AccountServices) -> Result<Credentials, LinkError> {
    let account = svc.drm_account().map_err(|e| match e {
        Error::Unauthorized => {
            LinkError::Failed("the Apple ID sign-in has not finished. Try again.".into())
        }
        e => LinkError::Failed(e.to_string()),
    })?;
    let developer_token = svc
        .developer_token()
        .map_err(|e| LinkError::Failed(format!("couldn't reach Apple Music ({e})")))?;
    let mut creds = Credentials {
        developer_token,
        media_user_token: account.media_user_token,
        storefront: String::new(),
    };
    if !creds.signed_in() {
        return Err(LinkError::Failed(
            "Apple Music returned an empty session.".into(),
        ));
    }
    svc.apply_credentials(&creds)
        .map_err(|e| LinkError::Failed(e.to_string()))?;
    let checked = match svc.account_storefront() {
        Ok(code) if !code.trim().is_empty() => Ok(code.trim().to_ascii_lowercase()),
        Ok(_) => Err(LinkError::Failed(
            "Apple Music didn't report your storefront.".into(),
        )),
        Err(Error::Unauthorized) => Err(LinkError::Rejected),
        Err(e) => Err(LinkError::Failed(e.to_string())),
    };
    match checked {
        Ok(code) => {
            creds.storefront = code;
            svc.apply_credentials(&creds)
                .map_err(|e| LinkError::Failed(e.to_string()))?;
            Ok(creds)
        }
        Err(e) => {
            let _ = svc.apply_credentials(&Credentials {
                developer_token: creds.developer_token,
                ..Default::default()
            });
            Err(e)
        }
    }
}

/// Runs `lyra-signin [--data-dir <dir>]` from next to this executable and parses the one JSON
/// line it prints. Exit 1 (or a signal, with no helper error) means the user closed the window;
/// other failures carry a message on stderr.
pub fn run_signin(mock: bool) -> Result<Credentials, String> {
    if mock {
        return Ok(Credentials {
            developer_token: "mock".into(),
            media_user_token: "mock".into(),
            storefront: "us".into(),
        });
    }
    if rune::is_headless() {
        return Err("Sign-in requires a desktop window.".into());
    }
    let exe = std::env::current_exe().map_err(|e| format!("can't find lyra: {e}"))?;
    let helper = exe.with_file_name(if cfg!(windows) {
        "lyra-signin.exe"
    } else {
        "lyra-signin"
    });
    let data_dir = dirs::data_dir().map(|d| d.join("lyra").join("signin"));
    run_helper(&helper, data_dir.as_deref())
}

fn run_helper(helper: &Path, data_dir: Option<&Path>) -> Result<Credentials, String> {
    if !helper.exists() {
        return Err("lyra-signin wasn't found next to lyra.".into());
    }
    let mut cmd = Command::new(helper);
    if let Some(dir) = data_dir {
        cmd.arg("--data-dir").arg(dir);
    }
    let out = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("couldn't start lyra-signin: {e}"))?;
    interpret(out.status.code(), &out.stdout, &out.stderr)
}

/// Exit 0 is a session. Exit 1 is a closed window. A signal with no `lyra-signin:` line is the
/// same cancellation (the window manager or a dying keyring session can kill the helper). Any
/// other status is a helper error; a `lyra-signin:` line wins over later GTK noise.
fn interpret(code: Option<i32>, stdout: &[u8], stderr: &[u8]) -> Result<Credentials, String> {
    let stderr = String::from_utf8_lossy(stderr);
    match code {
        Some(0) => parse_session(stdout),
        Some(1) => Err("Sign-in was cancelled.".into()),
        None => {
            Err(lyra_signin_message(&stderr).unwrap_or_else(|| "Sign-in was cancelled.".into()))
        }
        _ => Err(stderr_error(&stderr)),
    }
}

fn parse_session(stdout: &[u8]) -> Result<Credentials, String> {
    let stdout = String::from_utf8_lossy(stdout);
    let line = stdout
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .unwrap_or("");
    let parsed: SigninOutput = serde_json::from_str(line)
        .map_err(|_| "lyra-signin returned an unreadable answer.".to_string())?;
    let creds = Credentials {
        developer_token: parsed.developer_token,
        media_user_token: parsed.media_user_token,
        storefront: parsed.storefront,
    };
    if !creds.signed_in() || creds.storefront.is_empty() {
        return Err("lyra-signin returned an unreadable answer.".into());
    }
    Ok(creds)
}

fn lyra_signin_message(stderr: &str) -> Option<String> {
    stderr.lines().rev().find_map(|line| {
        let msg = line.trim().strip_prefix("lyra-signin:")?.trim();
        if msg.is_empty() {
            None
        } else {
            Some(msg.to_string())
        }
    })
}

fn stderr_error(stderr: &str) -> String {
    lyra_signin_message(stderr).unwrap_or_else(|| {
        stderr
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .map(|l| l.trim().to_string())
            .unwrap_or_else(|| "Sign-in failed.".into())
    })
}

trait Vault {
    fn write(&self, bytes: &[u8]) -> Result<(), String>;
    fn read(&self) -> Result<Option<Vec<u8>>, String>;
    fn delete(&self) -> Result<(), String>;
}

struct SystemVault;

impl Vault for SystemVault {
    fn write(&self, bytes: &[u8]) -> Result<(), String> {
        rune::credentials::Credentials::system()
            .write(SERVICE, ACCOUNT, bytes)
            .map_err(|e| e.to_string())
    }

    fn read(&self) -> Result<Option<Vec<u8>>, String> {
        match rune::credentials::Credentials::system().read(SERVICE) {
            Ok(Some(stored)) => Ok(Some(stored.secret().to_vec())),
            Ok(None) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn delete(&self) -> Result<(), String> {
        rune::credentials::Credentials::system()
            .delete(SERVICE)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

struct StoredSession {
    creds: Credentials,
    generation: u64,
    forgotten: bool,
}

fn encode(creds: &Credentials, generation: u64, forgotten: bool) -> Option<Vec<u8>> {
    let mut value = serde_json::to_value(creds).ok()?;
    let obj = value.as_object_mut()?;
    obj.insert("generation".into(), serde_json::json!(generation));
    obj.insert("forgotten".into(), serde_json::json!(forgotten));
    serde_json::to_vec(&value).ok()
}

fn decode(bytes: &[u8]) -> Option<StoredSession> {
    let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let generation = value
        .get("generation")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let forgotten = value
        .get("forgotten")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let creds = serde_json::from_value::<Credentials>(value).ok()?;
    Some(StoredSession {
        creds,
        generation,
        forgotten,
    })
}

fn unix_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn next_generation(existing: u64) -> u64 {
    let now = unix_millis();
    if now > existing {
        now
    } else {
        existing.saturating_add(1)
    }
}

fn read_stored(vault: &impl Vault) -> Option<StoredSession> {
    vault.read().ok().flatten().and_then(|bytes| decode(&bytes))
}

fn current_generation(vault: &impl Vault, config: Option<&Path>) -> u64 {
    let from_vault = read_stored(vault).map(|s| s.generation).unwrap_or(0);
    let from_file = config
        .and_then(read_fallback)
        .map(|s| s.generation)
        .unwrap_or(0);
    from_vault.max(from_file)
}

pub fn store(creds: &Credentials) {
    store_in(
        &SystemVault,
        fallback_dir().as_deref(),
        rune::is_headless(),
        creds,
    );
}

fn store_in(vault: &impl Vault, config: Option<&Path>, headless: bool, creds: &Credentials) {
    let generation = next_generation(if headless {
        0
    } else {
        current_generation(vault, config)
    });
    let Some(json) = encode(creds, generation, false) else {
        return;
    };
    match vault.write(&json) {
        Ok(()) => {
            if !headless {
                remove_fallback(config);
            }
        }
        Err(e) => {
            log::warn!("OS credential store unavailable ({e}); falling back to config file");
            if !headless {
                write_fallback(config, &json);
            }
        }
    }
}

pub fn load() -> Option<Credentials> {
    load_in(&SystemVault, fallback_dir().as_deref(), rune::is_headless())
}

fn load_in(vault: &impl Vault, config: Option<&Path>, headless: bool) -> Option<Credentials> {
    if headless {
        return None;
    }
    let from_vault = read_stored(vault);
    let from_file = config.and_then(read_fallback);
    let winner = match (from_vault, from_file) {
        (Some(vault_session), Some(file_session)) => {
            if file_session.generation > vault_session.generation {
                file_session
            } else {
                vault_session
            }
        }
        (Some(session), None) | (None, Some(session)) => session,
        (None, None) => return None,
    };
    if winner.forgotten || !winner.creds.signed_in() {
        None
    } else {
        Some(winner.creds)
    }
}

pub fn forget() {
    forget_in(&SystemVault, fallback_dir().as_deref(), rune::is_headless());
}

fn forget_in(vault: &impl Vault, config: Option<&Path>, headless: bool) {
    if headless {
        return;
    }
    let generation = next_generation(current_generation(vault, config));
    match vault.delete() {
        Ok(()) => remove_fallback(config),
        Err(e) => {
            log::warn!("OS credential store unavailable ({e}); recording sign-out locally");
            let Some(json) = encode(&Credentials::default(), generation, true) else {
                return;
            };
            write_fallback(config, &json);
        }
    }
}

fn fallback_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("lyra"))
}

fn fallback_path(dir: &Path) -> PathBuf {
    dir.join("credentials.json")
}

fn read_fallback(dir: &Path) -> Option<StoredSession> {
    let bytes = std::fs::read(fallback_path(dir)).ok()?;
    decode(&bytes)
}

fn write_fallback(dir: Option<&Path>, json: &[u8]) {
    let Some(dir) = dir else { return };
    if let Err(e) = std::fs::create_dir_all(dir) {
        log::warn!("couldn't create config directory: {e}");
        return;
    }
    let path = fallback_path(dir);
    let tmp = dir.join(".credentials.json.tmp");
    let write_res = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
        }
        file.write_all(json)?;
        file.sync_all()?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        log::warn!("couldn't save the Apple Music session: {e}");
    }
}

fn remove_fallback(dir: Option<&Path>) {
    if let Some(dir) = dir {
        let _ = std::fs::remove_file(fallback_path(dir));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session_json() -> &'static [u8] {
        br#"{"developerToken":"eyJhbGciOiJub25lIn0.eyJleHAiOjF9.e30","mediaUserToken":"mut-token","storefront":"us"}"#
    }

    fn creds(token: &str) -> Credentials {
        Credentials {
            developer_token: "eyJhbGciOiJub25lIn0.eyJleHAiOjF9.e30".into(),
            media_user_token: token.into(),
            storefront: "us".into(),
        }
    }

    struct MemVault {
        inner: std::sync::Mutex<MemState>,
    }

    struct MemState {
        secret: Option<Vec<u8>>,
        fail_write: bool,
        fail_read: bool,
        fail_delete: bool,
    }

    impl MemVault {
        fn ok(secret: Option<Vec<u8>>) -> Self {
            Self {
                inner: std::sync::Mutex::new(MemState {
                    secret,
                    fail_write: false,
                    fail_read: false,
                    fail_delete: false,
                }),
            }
        }

        fn unavailable() -> Self {
            Self {
                inner: std::sync::Mutex::new(MemState {
                    secret: None,
                    fail_write: true,
                    fail_read: true,
                    fail_delete: true,
                }),
            }
        }
    }

    impl Vault for MemVault {
        fn write(&self, bytes: &[u8]) -> Result<(), String> {
            let mut state = self.inner.lock().expect("vault");
            if state.fail_write {
                return Err("secret service unavailable".into());
            }
            state.secret = Some(bytes.to_vec());
            Ok(())
        }

        fn read(&self) -> Result<Option<Vec<u8>>, String> {
            let state = self.inner.lock().expect("vault");
            if state.fail_read {
                return Err("secret service unavailable".into());
            }
            Ok(state.secret.clone())
        }

        fn delete(&self) -> Result<(), String> {
            let mut state = self.inner.lock().expect("vault");
            if state.fail_delete {
                return Err("secret service unavailable".into());
            }
            state.secret = None;
            Ok(())
        }
    }

    fn temp_config(name: &str) -> PathBuf {
        let base = PathBuf::from("/tmp/opencode");
        let base = if base.is_dir() {
            base
        } else {
            std::env::temp_dir()
        };
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = base.join(format!(
            "lyra-account-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A backend whose DRM account and `/v1/me/storefront` answers are scripted.
    struct FakeServices {
        account: std::result::Result<DrmAccount, fn() -> Error>,
        storefront: std::result::Result<&'static str, fn() -> Error>,
        applied: std::sync::Mutex<Vec<Credentials>>,
    }

    impl FakeServices {
        fn new(storefront: std::result::Result<&'static str, fn() -> Error>) -> Self {
            Self {
                account: Ok(DrmAccount {
                    media_user_token: "android-mut".into(),
                    storefront_id: "143441".into(),
                }),
                storefront,
                applied: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn last_applied(&self) -> Credentials {
            self.applied.lock().unwrap().last().cloned().unwrap()
        }
    }

    impl AccountServices for FakeServices {
        fn drm_account(&self) -> lyra_core::Result<DrmAccount> {
            self.account.clone().map_err(|e| e())
        }
        fn developer_token(&self) -> lyra_core::Result<String> {
            Ok("dev-jwt".into())
        }
        fn apply_credentials(&self, creds: &Credentials) -> lyra_core::Result<()> {
            self.applied.lock().unwrap().push(creds.clone());
            Ok(())
        }
        fn account_storefront(&self) -> lyra_core::Result<String> {
            let applied = self.last_applied();
            assert_eq!(applied.developer_token, "dev-jwt");
            assert_eq!(applied.media_user_token, "android-mut");
            self.storefront.map(String::from).map_err(|e| e())
        }
    }

    #[test]
    fn drm_account_becomes_the_library_session() {
        let svc = FakeServices::new(Ok("GB"));
        let creds = link_drm_account(&svc).unwrap();
        assert_eq!(creds.developer_token, "dev-jwt");
        assert_eq!(creds.media_user_token, "android-mut");
        assert_eq!(
            creds.storefront, "gb",
            "the numeric DRM storefront is resolved to a code"
        );
        assert_eq!(svc.last_applied(), creds);
    }

    #[test]
    fn a_refused_drm_token_is_rejected_and_the_session_rolled_back() {
        let svc = FakeServices::new(Err(|| Error::Unauthorized));
        assert_eq!(link_drm_account(&svc), Err(LinkError::Rejected));
        let back = svc.last_applied();
        assert!(!back.signed_in(), "the refused token must not stay applied");
        assert_eq!(back.developer_token, "dev-jwt");

        let svc = FakeServices::new(Err(|| Error::Network("offline".into())));
        assert!(
            matches!(link_drm_account(&svc), Err(LinkError::Failed(m)) if m.contains("offline"))
        );
        assert!(!svc.last_applied().signed_in());

        let mut svc = FakeServices::new(Ok("us"));
        svc.account = Err(|| Error::Unauthorized);
        assert!(matches!(link_drm_account(&svc), Err(LinkError::Failed(_))));
        assert!(svc.applied.lock().unwrap().is_empty());
    }

    #[test]
    fn cancelled_signin_ignores_a_session_on_stdout() {
        let err = interpret(Some(1), session_json(), b"lyra-signin: closed\n").unwrap_err();
        assert_eq!(err, "Sign-in was cancelled.");
        let err = interpret(None, session_json(), b"").unwrap_err();
        assert_eq!(err, "Sign-in was cancelled.");
    }

    #[test]
    fn helper_error_prefers_its_own_line_over_later_gtk_noise() {
        let stderr = b"lyra-signin: webview failed to start\n(process:1): Gtk-WARNING **: keyring unavailable\n";
        assert_eq!(
            interpret(Some(2), session_json(), stderr).unwrap_err(),
            "webview failed to start"
        );
        assert_eq!(
            interpret(Some(2), b"", b"\n").unwrap_err(),
            "Sign-in failed."
        );
        assert_eq!(
            interpret(None, b"", b"lyra-signin: missing GTK container\n").unwrap_err(),
            "missing GTK container"
        );
    }

    #[test]
    fn success_parses_the_last_json_line_and_rejects_an_empty_session() {
        let stdout = b"webkit: ready\n{\"developerToken\":\"eyJhbGciOiJub25lIn0.eyJleHAiOjF9.e30\",\"mediaUserToken\":\"mut-token\",\"storefront\":\"us\"}\n";
        let creds = interpret(Some(0), stdout, b"Gtk-WARNING **: ignored\n").unwrap();
        assert_eq!(creds.media_user_token, "mut-token");
        assert_eq!(creds.storefront, "us");
        let empty = br#"{"developerToken":"","mediaUserToken":"mut","storefront":"us"}"#;
        assert!(interpret(Some(0), empty, b"").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn fake_helper_reports_cancel_and_errors_without_a_desktop() {
        let dir = temp_config("helper");
        let data = dir.join("webview");
        let ok = write_helper(
            &dir,
            "ok",
            "#!/bin/sh\nif [ \"$1\" != \"--data-dir\" ] || [ -z \"$2\" ]; then echo 'lyra-signin: missing data dir' >&2; exit 2; fi\nprintf '%s\\n' '{\"developerToken\":\"eyJhbGciOiJub25lIn0.eyJleHAiOjF9.e30\",\"mediaUserToken\":\"mut-token\",\"storefront\":\"us\"}'\n",
        );
        let creds = run_helper(&ok, Some(&data)).unwrap();
        assert_eq!(creds.media_user_token, "mut-token");

        let cancel = write_helper(
            &dir,
            "cancel",
            "#!/bin/sh\nprintf '%s\\n' '{\"developerToken\":\"eyJhbGciOiJub25lIn0.eyJleHAiOjF9.e30\",\"mediaUserToken\":\"mut-token\",\"storefront\":\"us\"}'\nexit 1\n",
        );
        assert_eq!(
            run_helper(&cancel, Some(&data)).unwrap_err(),
            "Sign-in was cancelled."
        );

        let err = write_helper(
            &dir,
            "err",
            "#!/bin/sh\necho 'lyra-signin: webview failed to start' >&2\necho '(process:1): Gtk-WARNING **: keyring unavailable' >&2\nexit 2\n",
        );
        assert_eq!(
            run_helper(&err, Some(&data)).unwrap_err(),
            "webview failed to start"
        );
        assert_eq!(
            run_helper(&dir.join("missing"), Some(&data)).unwrap_err(),
            "lyra-signin wasn't found next to lyra."
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    fn write_helper(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn keyring_outage_persists_the_session_in_a_private_file() {
        let dir = temp_config("fallback");
        let vault = MemVault::unavailable();
        store_in(&vault, Some(&dir), false, &creds("fresh-token"));
        let loaded = load_in(&vault, Some(&dir), false).expect("fallback session");
        assert_eq!(loaded.media_user_token, "fresh-token");
        assert!(!dir.join(".credentials.json.tmp").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("credentials.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        assert!(load_in(&vault, Some(&dir), true).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn newer_fallback_beats_a_stale_keyring_entry() {
        let dir = temp_config("stale");
        let old = encode(&creds("old-token"), 1, false).unwrap();
        let vault = MemVault {
            inner: std::sync::Mutex::new(MemState {
                secret: Some(old),
                fail_write: true,
                fail_read: false,
                fail_delete: true,
            }),
        };
        store_in(&vault, Some(&dir), false, &creds("new-token"));
        let loaded = load_in(&vault, Some(&dir), false).expect("newer fallback");
        assert_eq!(loaded.media_user_token, "new-token");

        forget_in(&vault, Some(&dir), false);
        assert!(
            load_in(&vault, Some(&dir), false).is_none(),
            "a failed keyring delete must not resurrect the session"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keyring_save_drops_the_fallback_and_old_files_still_load() {
        let dir = temp_config("migrate");
        std::fs::write(
            dir.join("credentials.json"),
            serde_json::to_vec(&creds("file-token")).unwrap(),
        )
        .unwrap();
        let vault = MemVault::ok(None);
        let loaded = load_in(&vault, Some(&dir), false).unwrap();
        assert_eq!(loaded.media_user_token, "file-token");

        store_in(&vault, Some(&dir), false, &creds("keyring-token"));
        assert!(!dir.join("credentials.json").exists());
        let loaded = load_in(&vault, Some(&dir), false).unwrap();
        assert_eq!(loaded.media_user_token, "keyring-token");

        forget_in(&vault, Some(&dir), false);
        assert!(load_in(&vault, Some(&dir), false).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
