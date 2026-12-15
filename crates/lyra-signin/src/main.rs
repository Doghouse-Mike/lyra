//! lyra-signin [--data-dir DIR] [--check] writes one JSON line containing
//! developerToken, mediaUserToken and storefront on success (0). Closing the
//! window or a 15-second hidden check timeout returns 1. Errors go to stderr (2).
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Session {
    developer_token: String,
    media_user_token: String,
    storefront: String,
}

fn emit(session: &Session) -> io::Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, session)?;
    writeln!(out)?;
    out.flush()
}

const NONCE_PLACEHOLDER: &str = "__LYRA_NONCE__";

fn parse_https_hostport(url: &str) -> Option<(&str, Option<&str>)> {
    let rest = url.strip_prefix("https://")?;
    let hostport = rest.split(['/', '?', '#']).next().unwrap_or("");
    if hostport.is_empty() || hostport.contains('@') {
        return None;
    }
    match hostport.rsplit_once(':') {
        Some((host, port))
            if !host.is_empty()
                && !host.contains(':')
                && port.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            Some((host, Some(port)))
        }
        None => Some((hostport, None)),
        Some(_) => None,
    }
}

/// Page origin that may hand us tokens. wry reports the top-frame URL, so this
/// check alone does not stop an iframe from posting; [`accept_ipc`] also requires
/// the nonce that only the main-frame script knows.
fn ipc_origin_allowed(uri: &str) -> bool {
    let Some((host, port)) = parse_https_hostport(uri) else {
        return false;
    };
    host.eq_ignore_ascii_case("music.apple.com") && matches!(port, None | Some("443"))
}

/// Document navigations. Resource loads are not filtered here; sign-in bounces
/// through Apple identity hosts, so the allowlist is those hosts, not the open web.
fn navigation_allowed(url: &str) -> bool {
    let Some((host, _)) = parse_https_hostport(url) else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    ["apple.com", "icloud.com", "cdn-apple.com", "mzstatic.com"]
        .iter()
        .any(|root| {
            host == *root
                || host
                    .strip_suffix(root)
                    .is_some_and(|prefix| prefix.ends_with('.'))
        })
}

fn random_nonce() -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0u8; 16];
    if let Ok(mut file) = fs::File::open("/dev/urandom") {
        use std::io::Read;
        if file.read_exact(&mut bytes).is_ok() {
            let mut out = String::with_capacity(32);
            for byte in bytes {
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0x0f) as usize] as char);
            }
            return out;
        }
    }
    let ticks = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{ticks:032x}")
}

fn nonce_eq(left: &str, right: &str) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.bytes()
        .zip(right.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

fn header_safe(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| (32..127).contains(&byte))
}

fn developer_token_ok(token: &str) -> bool {
    header_safe(token) && token.starts_with("eyJ") && token.matches('.').count() == 2
}

fn storefront_ok(value: &str) -> bool {
    (2..=16).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IpcPayload {
    developer_token: String,
    media_user_token: String,
    storefront: String,
    nonce: String,
}

/// Accept a webview IPC body only from music.apple.com and only with the nonce
/// embedded in the main-frame script. The nonce is not written to stdout.
fn accept_ipc(uri: &str, body: &str, expected_nonce: &str) -> Option<Session> {
    if body.len() > 16 * 1024 || !ipc_origin_allowed(uri) {
        return None;
    }
    let payload: IpcPayload = serde_json::from_str(body).ok()?;
    if !nonce_eq(&payload.nonce, expected_nonce)
        || !developer_token_ok(&payload.developer_token)
        || !header_safe(&payload.media_user_token)
        || !storefront_ok(&payload.storefront)
    {
        return None;
    }
    Some(Session {
        developer_token: payload.developer_token,
        media_user_token: payload.media_user_token,
        storefront: payload.storefront.to_ascii_lowercase(),
    })
}

fn signin_script(nonce: &str) -> String {
    include_str!("signin.js").replace(NONCE_PLACEHOLDER, nonce)
}

/// A session that arrives in the same turn as a hidden-check timeout must win. Closing the
/// window, or a timeout with nothing to emit, is exit 1.
#[derive(Debug, PartialEq, Eq)]
enum Incoming {
    Session,
    Close,
    Other,
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Wait,
    Success,
    Cancel,
}

fn step(timed_out: bool, incoming: Incoming) -> Step {
    match incoming {
        Incoming::Session => Step::Success,
        Incoming::Close => Step::Cancel,
        Incoming::Other if timed_out => Step::Cancel,
        Incoming::Other => Step::Wait,
    }
}

/// Same directory the app passes as `--data-dir` (`dirs::data_dir()/lyra/signin` on Linux), so a
/// standalone check sees the cookies from the last sign-in. Relative XDG values are ignored.
fn default_data_dir() -> Option<PathBuf> {
    default_data_dir_from(
        env::var_os("XDG_DATA_HOME").as_deref().map(Path::new),
        env::home_dir().as_deref(),
    )
}

fn default_data_dir_from(xdg: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    let dir = match xdg.filter(|path| path.is_absolute()) {
        Some(xdg) => Some(xdg.join("lyra").join("signin")),
        None => home.map(|path| path.join(".local/share/lyra/signin")),
    };
    #[cfg(not(target_os = "linux"))]
    let dir = {
        let _ = xdg;
        home.map(|path| path.join(".local/share/lyra/webview"))
    };
    dir
}

/// WebKit stores the web session as cookies in this directory. On Linux those files are not
/// encrypted when the keyring is down, so the directory is owner-only and absolute.
fn prepare_data_dir(dir: PathBuf) -> io::Result<PathBuf> {
    let dir = if dir.is_absolute() {
        dir
    } else {
        env::current_dir()?.join(dir)
    };
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    Ok(dir)
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let mut check = false;
    let mut dir = None;
    while let Some(arg) = args.next() {
        if arg == "--check" {
            check = true;
        } else if arg == "--data-dir" {
            let path = args
                .next()
                .filter(|p| !p.is_empty() && !p.as_encoded_bytes().starts_with(b"--"));
            dir = Some(PathBuf::from(path.ok_or("missing --data-dir path")?));
        } else {
            return Err("usage: lyra-signin [--data-dir DIR] [--check]".into());
        }
    }
    let dir = dir
        .or_else(default_data_dir)
        .ok_or("cannot determine home directory")?;
    let dir = prepare_data_dir(dir)?;

    let deadline = check.then(|| Instant::now() + Duration::from_secs(15));
    let nonce = random_nonce();
    let script = signin_script(&nonce);
    let events = EventLoopBuilder::<Session>::with_user_event().build();
    let proxy = events.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Sign in to Apple Music")
        .with_inner_size(LogicalSize::new(480., 720.))
        .with_visible(!check)
        .build(&events)?;
    let mut context = WebContext::new(Some(dir));
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_url("https://music.apple.com/login")
        .with_user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Safari/605.1.15")
        .with_navigation_handler(|url| navigation_allowed(&url))
        .with_new_window_req_handler(move |url, _| {
            if check || !navigation_allowed(&url) {
                NewWindowResponse::Deny
            } else {
                NewWindowResponse::Allow
            }
        })
        .with_initialization_script_for_main_only(script, true)
        .with_ipc_handler(move |request| {
            if let Some(session) = accept_ipc(&request.uri().to_string(), request.body(), &nonce) {
                let _ = proxy.send_event(session);
            }
        });

    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().ok_or("missing GTK container")?)?
    };
    #[cfg(not(target_os = "linux"))]
    let view = builder.build(&window)?;

    events.run(move |event, _, flow| {
        let _keep_alive = (&window, &view, &context);
        if matches!(flow, ControlFlow::ExitWithCode(_)) {
            return;
        }
        let timed_out = deadline.is_some_and(|end| Instant::now() >= end);
        let incoming = match &event {
            Event::UserEvent(_) => Incoming::Session,
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => Incoming::Close,
            _ => Incoming::Other,
        };
        match step(timed_out, incoming) {
            Step::Wait => {
                *flow = match deadline {
                    Some(end) => ControlFlow::WaitUntil(end),
                    None => ControlFlow::Wait,
                };
            }
            Step::Cancel => *flow = ControlFlow::ExitWithCode(1),
            Step::Success => {
                let Event::UserEvent(session) = event else {
                    eprintln!("lyra-signin: internal sign-in event");
                    *flow = ControlFlow::ExitWithCode(2);
                    return;
                };
                *flow = match emit(&session) {
                    Ok(()) => ControlFlow::Exit,
                    Err(_) => {
                        eprintln!("lyra-signin: failed to write session");
                        ControlFlow::ExitWithCode(2)
                    }
                };
            }
        }
    })
}

fn main() {
    if let Err(error) = run() {
        eprintln!("lyra-signin: {error}");
        process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(nonce: &str) -> String {
        format!(
            r#"{{"developerToken":"eyJhbGciOiJub25lIn0.eyJleHAiOjF9.e30","mediaUserToken":"mut-token","storefront":"US","nonce":"{nonce}"}}"#
        )
    }

    #[test]
    fn ipc_accepts_only_music_apple_https_with_nonce() {
        let nonce = "abc123";
        let session = accept_ipc("https://music.apple.com/us/browse", &body(nonce), nonce)
            .expect("top-frame music.apple.com");
        assert_eq!(session.storefront, "us");
        assert_eq!(session.media_user_token, "mut-token");

        assert!(accept_ipc("https://music.apple.com:443/login", &body(nonce), nonce).is_some());
        assert!(accept_ipc("https://MUSIC.APPLE.COM/login", &body(nonce), nonce).is_some());

        for uri in [
            "http://music.apple.com/login",
            "https://music.apple.com.evil.com/login",
            "https://evil.com/login",
            "https://music.apple.com:8443/login",
            "https://evil.music.apple.com/login",
            "https://music.apple.com@evil.com/login",
            "https://notmusic.apple.com/login",
            "ipc://localhost/",
            "",
        ] {
            assert!(accept_ipc(uri, &body(nonce), nonce).is_none(), "{uri}");
        }
        assert!(accept_ipc("https://music.apple.com/login", &body("other"), nonce).is_none());
        assert!(accept_ipc("https://music.apple.com/login", &body(nonce), "nope").is_none());
        // wry reports the top-frame URL for iframe posts. Without the nonce, that is rejected.
        let bare = r#"{"developerToken":"eyJhbGciOiJub25lIn0.eyJleHAiOjF9.e30","mediaUserToken":"mut-token","storefront":"us"}"#;
        assert!(accept_ipc("https://music.apple.com/login", bare, nonce).is_none());
    }

    #[test]
    fn navigation_stays_on_apple_hosts() {
        assert!(navigation_allowed("https://music.apple.com/login"));
        assert!(navigation_allowed("https://idmsa.apple.com/appleauth/auth"));
        assert!(navigation_allowed("https://appleid.apple.com/"));
        assert!(!navigation_allowed("https://evil.com/"));
        assert!(!navigation_allowed("https://music.apple.com.evil.com/"));
        assert!(!navigation_allowed("https://notapple.com/"));
        assert!(!navigation_allowed("http://music.apple.com/login"));
        assert!(!navigation_allowed("javascript:alert(1)"));
    }

    #[test]
    fn script_embeds_nonce_and_does_not_publish_it_on_window() {
        let script = signin_script("deadbeef");
        assert!(script.contains("const nonce = \"deadbeef\""));
        assert!(!script.contains(NONCE_PLACEHOLDER));
        assert!(!script.contains("window.__lyraNonce"));
    }

    #[test]
    fn check_timeout_does_not_drop_a_session_or_a_close() {
        assert_eq!(step(true, Incoming::Session), Step::Success);
        assert_eq!(step(false, Incoming::Session), Step::Success);
        assert_eq!(step(true, Incoming::Close), Step::Cancel);
        assert_eq!(step(false, Incoming::Close), Step::Cancel);
        assert_eq!(step(true, Incoming::Other), Step::Cancel);
        assert_eq!(step(false, Incoming::Other), Step::Wait);
    }

    #[test]
    fn linux_data_dir_matches_the_app_and_is_private() {
        let home = Path::new("/home/person");
        let xdg = Path::new("/tmp/xdg-data");
        assert_eq!(
            default_data_dir_from(Some(xdg), Some(home)).unwrap(),
            if cfg!(target_os = "linux") {
                xdg.join("lyra/signin")
            } else {
                home.join(".local/share/lyra/webview")
            }
        );
        assert_eq!(
            default_data_dir_from(Some(Path::new("relative")), Some(home)).unwrap(),
            if cfg!(target_os = "linux") {
                home.join(".local/share/lyra/signin")
            } else {
                home.join(".local/share/lyra/webview")
            }
        );
        assert!(default_data_dir_from(None, None).is_none());

        let base = PathBuf::from("/tmp/opencode");
        let base = if base.is_dir() {
            base
        } else {
            std::env::temp_dir()
        };
        let root = base.join(format!("lyra-signin-dir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let prepared = prepare_data_dir(root.join("signin")).unwrap();
        assert!(prepared.is_absolute());
        assert!(prepared.ends_with("signin"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&prepared).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ipc_rejects_tokens_that_cannot_be_a_session() {
        let nonce = "abc123";
        let bad_token = format!(
            r#"{{"developerToken":"not-a-jwt","mediaUserToken":"mut-token","storefront":"us","nonce":"{nonce}"}}"#
        );
        assert!(accept_ipc("https://music.apple.com/login", &bad_token, nonce).is_none());
        let newline = format!(
            r#"{{"developerToken":"eyJhbGciOiJub25lIn0.eyJleHAiOjF9.e30","mediaUserToken":"mut\ntoken","storefront":"us","nonce":"{nonce}"}}"#
        );
        assert!(accept_ipc("https://music.apple.com/login", &newline, nonce).is_none());
        let storefront = format!(
            r#"{{"developerToken":"eyJhbGciOiJub25lIn0.eyJleHAiOjF9.e30","mediaUserToken":"mut-token","storefront":"u","nonce":"{nonce}"}}"#
        );
        assert!(accept_ipc("https://music.apple.com/login", &storefront, nonce).is_none());
    }
}
