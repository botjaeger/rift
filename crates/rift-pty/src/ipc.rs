//! Wire protocol between Rift windows and the session service
//! (`rift-terminal --session-daemon`), over a per-user Unix socket.
//!
//! Frames: `u32` big-endian length, then a kind byte, then the body.
//!
//! | kind | body |
//! |---|---|
//! | [`FRAME_JSON`] | one [`Request`] (client → service) or [`Event`] (service → client) as JSON |
//! | [`FRAME_OUTPUT`] | `u64` session, `u64` first byte's sequence number, `u64` wall-clock ms, output bytes |
//! | [`FRAME_INPUT`] | `u64` session, bytes for the PTY |
//!
//! Output sequence numbers count bytes since the session started, so a
//! client that reconnects asks for everything after the last byte it saw.
//! Frames larger than [`MAX_FRAME`] are rejected (the connection closes).

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_FRAME: usize = 4 << 20;
/// The service starts a shell with `Request::Spawn::args`.
pub const FEATURE_ARGS: &str = "args";
/// The service answers `Request::Privacy`.
pub const FEATURE_PRIVACY: &str = "privacy";
/// Every feature this build's service lists in its hello. A running service
/// missing one is from an earlier release.
pub const FEATURES: &[&str] = &[FEATURE_ARGS, FEATURE_PRIVACY];
pub const FRAME_JSON: u8 = 0;
pub const FRAME_OUTPUT: u8 = 1;
pub const FRAME_INPUT: u8 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    Hello {
        version: u32,
        /// The window's process id (listed as an attached client).
        pid: u32,
    },
    /// Start a shell; the reply is `Spawned`, then output as for `Attach`.
    Spawn {
        shell: Option<String>,
        /// Arguments after the shell-integration ones (a profile's).
        /// Optional on the wire: a service from before profiles ignores it,
        /// so a window only sends it to one that lists `args` in its hello.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        args: Vec<String>,
        cwd: Option<String>,
        env: Vec<(String, String)>,
        cols: u16,
        rows: u16,
        cell_w: u16,
        cell_h: u16,
    },
    /// Stream output after byte `from_seq` (replaying what is retained).
    Attach {
        session: u64,
        from_seq: u64,
    },
    Resize {
        session: u64,
        cols: u16,
        rows: u16,
        cell_w: u16,
        cell_h: u16,
    },
    /// Forget retained output (the window cleared its scrollback).
    ClearHistory {
        session: u64,
    },
    /// End the shell (the pane was closed on purpose).
    Kill {
        session: u64,
    },
    List,
    /// Ask what macOS lets the service (the app that runs the shells) do.
    /// Only sent to a service that lists `privacy` in its hello.
    Privacy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: u64,
    pub pid: u32,
    pub cwd: Option<String>,
    /// Foreground process other than the shell, if any.
    pub job: Option<String>,
    /// Unix seconds.
    pub started: u64,
    /// Windows (process ids) currently attached.
    pub clients: Vec<u32>,
    pub retained_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Hello {
        version: u32,
        pid: u32,
        /// What this service supports beyond protocol `version`'s base
        /// (`FEATURE_*`). Optional on the wire, so a running service from
        /// an earlier release still talks to newer windows.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        features: Vec<String>,
    },
    Spawned {
        session: u64,
    },
    /// Replay begins at `from_seq` (later than requested when older output
    /// was no longer retained: `truncated`).
    Attached {
        session: u64,
        from_seq: u64,
        truncated: bool,
    },
    /// The replay's output from here on was drawn at this size. Windows only:
    /// a ConPTY repaints its whole screen after each resize, which lands
    /// right only at the size it was made for. Older windows skip it.
    Size {
        session: u64,
        cols: u16,
        rows: u16,
    },
    /// Everything retained has been sent; later output is live.
    ReplayDone {
        session: u64,
    },
    Status {
        session: u64,
        job: Option<String>,
        /// The terminal reads a line without echo (a password prompt).
        /// Absent from services older than this field: false.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hidden: bool,
    },
    Exited {
        session: u64,
        /// The shell's exit code (128 + signal when killed). Absent from
        /// services older than this field, or when it could not be read.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<i32>,
    },
    Sessions {
        sessions: Vec<SessionInfo>,
    },
    Error {
        message: String,
    },
    /// The answer to `Request::Privacy`.
    Privacy {
        /// The service has Full Disk Access (`None`: it cannot tell).
        full_disk: Option<bool>,
    },
}

/// A decoded frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    Json(Vec<u8>),
    Output {
        session: u64,
        seq: u64,
        at_ms: u64,
        bytes: Vec<u8>,
    },
    Input {
        session: u64,
        bytes: Vec<u8>,
    },
}

fn write_frame(w: &mut impl Write, kind: u8, parts: &[&[u8]]) -> std::io::Result<()> {
    let len: usize = 1 + parts.iter().map(|p| p.len()).sum::<usize>();
    if len > MAX_FRAME {
        return Err(std::io::Error::other("frame too large"));
    }
    let mut buf = Vec::with_capacity(4 + len);
    buf.extend_from_slice(&(len as u32).to_be_bytes());
    buf.push(kind);
    for p in parts {
        buf.extend_from_slice(p);
    }
    w.write_all(&buf)
}

pub fn send_json(w: &mut impl Write, msg: &impl Serialize) -> std::io::Result<()> {
    let body = serde_json::to_vec(msg).map_err(std::io::Error::other)?;
    write_frame(w, FRAME_JSON, &[&body])
}

pub fn send_output(
    w: &mut impl Write,
    session: u64,
    seq: u64,
    at_ms: u64,
    bytes: &[u8],
) -> std::io::Result<()> {
    write_frame(
        w,
        FRAME_OUTPUT,
        &[
            &session.to_be_bytes(),
            &seq.to_be_bytes(),
            &at_ms.to_be_bytes(),
            bytes,
        ],
    )
}

/// Input bytes per frame: large pastes are split to stay under the frame
/// limit.
pub const MAX_INPUT_CHUNK: usize = MAX_FRAME / 2;

pub fn send_input(w: &mut impl Write, session: u64, bytes: &[u8]) -> std::io::Result<()> {
    for chunk in bytes.chunks(MAX_INPUT_CHUNK) {
        write_frame(w, FRAME_INPUT, &[&session.to_be_bytes(), chunk])?;
    }
    Ok(())
}

fn u64_at(b: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(i..i + 8)?.try_into().ok()?))
}

/// Read one frame. `Ok(None)` on a clean end of stream.
pub fn read_frame(r: &mut impl Read) -> std::io::Result<Option<Frame>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_be_bytes(len) as usize;
    if len == 0 || len > MAX_FRAME {
        return Err(std::io::Error::other("bad frame length"));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    let bad = || std::io::Error::other("truncated frame");
    Ok(Some(match body[0] {
        FRAME_JSON => Frame::Json(body[1..].to_vec()),
        FRAME_OUTPUT => Frame::Output {
            session: u64_at(&body, 1).ok_or_else(bad)?,
            seq: u64_at(&body, 9).ok_or_else(bad)?,
            at_ms: u64_at(&body, 17).ok_or_else(bad)?,
            bytes: body.get(25..).ok_or_else(bad)?.to_vec(),
        },
        FRAME_INPUT => Frame::Input {
            session: u64_at(&body, 1).ok_or_else(bad)?,
            bytes: body.get(9..).ok_or_else(bad)?.to_vec(),
        },
        _ => return Err(std::io::Error::other("unknown frame kind")),
    }))
}

/// The service's socket: `<data dir>/sessiond/sock`, in a 0700 directory.
pub fn socket_path() -> Option<std::path::PathBuf> {
    socket_dir("sessiond").map(|d| d.join("sock"))
}

/// `<data dir>/<name>` for Unix sockets, or a short, data-dir-specific path
/// under `/tmp` when the original would exceed the Unix socket path limit.
/// Created 0700 by the caller. `None` when the `/tmp` directory exists but
/// is not this user's private directory: another user who created it first
/// could swap the socket directory inside it for one of their own.
#[cfg(windows)]
pub fn socket_dir(name: &str) -> Option<std::path::PathBuf> {
    let data_dir = rift_core::shell_integration::data_dir()?;
    let dir = socket_dir_for_windows(&data_dir, name);
    // the user's profile folders are private to them; a fallback under
    // %TEMP% is too (a per-user folder)
    Some(dir)
}

/// `<data dir>/<name>`, or under the temp folder when the socket's path
/// would pass the 107 bytes AF_UNIX allows.
#[cfg(windows)]
fn socket_dir_for_windows(data_dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let dir = data_dir.join(name);
    if dir.as_os_str().len() + 20 < 100 {
        return dir;
    }
    let hash = data_dir
        .as_os_str()
        .to_string_lossy()
        .bytes()
        .fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    std::env::temp_dir()
        .join(format!("rift-{hash:016x}"))
        .join(name)
}

#[cfg(unix)]
pub fn socket_dir(name: &str) -> Option<std::path::PathBuf> {
    let data_dir = rift_core::shell_integration::data_dir()?;
    let uid = unsafe { libc::getuid() };
    let dir = socket_dir_for(&data_dir, name, uid);
    if !dir.starts_with(&data_dir) && !private_dir(dir.parent()?, uid) {
        log::warn!("refusing socket directory {}: not private", dir.display());
        return None;
    }
    Some(dir)
}

/// Make `dir` (0700) or accept it when it is a real directory owned by `uid`
/// that no one else can write to (earlier versions made it 0755).
#[cfg(unix)]
fn private_dir(dir: &std::path::Path, uid: u32) -> bool {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let _ = std::fs::DirBuilder::new().mode(0o700).create(dir);
    match std::fs::symlink_metadata(dir) {
        Ok(m) => m.is_dir() && m.uid() == uid && m.mode() & 0o022 == 0,
        Err(_) => false,
    }
}

#[cfg(unix)]
fn socket_dir_for(data_dir: &std::path::Path, name: &str, uid: u32) -> std::path::PathBuf {
    let dir = data_dir.join(name);
    // Leave room for "/<pid>.sock" and keep separate XDG data dirs isolated.
    if dir.as_os_str().len() + 20 < 100 {
        return dir;
    }
    use std::os::unix::ffi::OsStrExt;
    let hash = data_dir
        .as_os_str()
        .as_bytes()
        .iter()
        .fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
        });
    std::path::Path::new("/tmp")
        .join(format!("rift-{uid}-{hash:016x}"))
        .join(name)
}

/// The uid this process runs as (0 on Windows, where no socket ever
/// connects: see [`crate::uds`]).
pub fn my_uid() -> u32 {
    #[cfg(unix)]
    {
        // SAFETY: getuid cannot fail
        unsafe { libc::getuid() }
    }
    #[cfg(windows)]
    {
        0
    }
}

/// The Windows `uid`: 0 for the user running a process, as [`my_uid`] says.
/// A peer of another user has none, so it never matches.
#[cfg(windows)]
pub fn peer_uid(s: &crate::uds::UnixStream) -> Option<u32> {
    let pid = peer_pid(s)?;
    // a Rift run as administrator and an ordinary one are apart: neither
    // types into the other's shells
    let elevated = rift_core::sys::is_elevated_apart;
    (same_user(pid) && elevated(Some(pid)) == elevated(None)).then_some(0)
}

/// Process id at the other end of an AF_UNIX socket (`SIO_AF_UNIX_GETPEERPID`,
/// Windows 10 1809).
#[cfg(windows)]
pub fn peer_pid(s: &crate::uds::UnixStream) -> Option<u32> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{SOCKET, WSAIoctl};
    const SIO_AF_UNIX_GETPEERPID: u32 = 0x5800_0100;
    let mut pid = 0u32;
    let mut returned = 0u32;
    // SAFETY: a valid socket owned by `s`; the output buffer is a u32
    let r = unsafe {
        WSAIoctl(
            s.as_raw_socket() as SOCKET,
            SIO_AF_UNIX_GETPEERPID,
            std::ptr::null(),
            0,
            (&mut pid as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
            &mut returned,
            std::ptr::null_mut(),
            None,
        )
    };
    (r == 0 && pid > 0).then_some(pid)
}

/// Whether process `pid` runs as the user of this process (the token's user
/// SIDs are equal). False when that cannot be read, as for another user's
/// process.
#[cfg(windows)]
fn same_user(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        EqualSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// The user SID bytes of a process token (a `TOKEN_USER` and what it
    /// points into, kept in one buffer).
    fn user_of(process: HANDLE) -> Option<Vec<u8>> {
        // SAFETY: plain Win32 calls; the token is closed before returning and
        // the buffer outlives the pointers read from it
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
                return None;
            }
            let mut need = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut need);
            let mut buf = vec![0u8; need as usize];
            let ok = need > 0
                && GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), need, &mut need)
                    != 0;
            CloseHandle(token);
            ok.then_some(buf)
        }
    }

    // SAFETY: plain Win32 calls; handles are closed, SIDs read from buffers
    // that are still alive
    unsafe {
        let Some(mine) = user_of(GetCurrentProcess()) else {
            return false;
        };
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let theirs = user_of(h);
        CloseHandle(h);
        let Some(theirs) = theirs else {
            return false;
        };
        let (a, b) = (
            (*mine.as_ptr().cast::<TOKEN_USER>()).User.Sid,
            (*theirs.as_ptr().cast::<TOKEN_USER>()).User.Sid,
        );
        EqualSid(a, b) != 0
    }
}

/// Uid of the process at the other end of a Unix socket.
#[cfg(unix)]
pub fn peer_uid(s: &crate::uds::UnixStream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let fd = s.as_raw_fd();
    #[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd"))]
    {
        let (mut uid, mut gid) = (0, 0);
        (unsafe { libc::getpeereid(fd, &mut uid, &mut gid) } == 0).then_some(uid)
    }
    #[cfg(target_os = "linux")]
    {
        let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        let ok = unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&mut cred as *mut libc::ucred).cast(),
                &mut len,
            )
        } == 0;
        ok.then_some(cred.uid)
    }
    // unknown platform: refuse (the socket directory is 0700 regardless)
    #[cfg(not(any(
        target_os = "macos",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "linux"
    )))]
    {
        let _ = fd;
        None
    }
}

/// Process id at the other end of a Unix socket, as the kernel knows it.
#[cfg(unix)]
pub fn peer_pid(s: &crate::uds::UnixStream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let fd = s.as_raw_fd();
    #[cfg(target_os = "macos")]
    {
        let mut pid: libc::pid_t = 0;
        let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
        let ok = unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_LOCAL,
                libc::LOCAL_PEERPID,
                (&mut pid as *mut libc::pid_t).cast(),
                &mut len,
            )
        } == 0;
        (ok && pid > 0).then_some(pid as u32)
    }
    #[cfg(target_os = "linux")]
    {
        let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        let ok = unsafe {
            libc::getsockopt(
                fd,
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&mut cred as *mut libc::ucred).cast(),
                &mut len,
            )
        } == 0;
        (ok && cred.pid > 0).then_some(cred.pid as u32)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = fd;
        None
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn socket_fallback_parent_must_be_private() {
        use std::os::unix::fs::PermissionsExt;
        let uid = unsafe { libc::getuid() };
        let base = std::env::temp_dir().join(format!("rift-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        // missing: created 0700
        let fresh = base.join("fresh");
        assert!(private_dir(&fresh, uid));
        assert_eq!(
            std::fs::metadata(&fresh).unwrap().permissions().mode() & 0o777,
            0o700
        );
        // someone else could enter or write it
        let open = base.join("open");
        std::fs::create_dir(&open).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(!private_dir(&open, uid));
        // readable but not writable by others (made by earlier versions)
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(private_dir(&open, uid));
        // not owned by us
        assert!(!private_dir(&fresh, uid + 1));
        // a symlink to a private directory
        let link = base.join("link");
        std::os::unix::fs::symlink(&fresh, &link).unwrap();
        assert!(!private_dir(&link, uid));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn socket_fallback_is_scoped_to_data_dir() {
        let a = std::path::PathBuf::from(format!("/tmp/{}", "a".repeat(100)));
        let b = std::path::PathBuf::from(format!("/tmp/{}", "b".repeat(100)));
        let a_control = socket_dir_for(&a, "control", 501);
        let b_control = socket_dir_for(&b, "control", 501);
        assert_ne!(a_control, b_control);
        assert_eq!(
            a_control.parent(),
            socket_dir_for(&a, "sessiond", 501).parent()
        );
        assert!(a_control.as_os_str().len() + 20 < 100);
        assert_eq!(
            socket_dir_for(std::path::Path::new("/tmp/short"), "control", 501),
            std::path::Path::new("/tmp/short/control")
        );
    }

    /// The JSON every message serializes to. Changing a field, a name or
    /// the tag changes this string: a session service from the previous
    /// release could no longer talk to the new windows (and an update could
    /// not reattach running shells).
    const GOLDEN: &str = r#"{"type":"hello","version":1,"pid":7}
{"type":"spawn","shell":"/bin/zsh","args":["-c","a b"],"cwd":"/tmp","env":[["K","V"]],"cols":80,"rows":24,"cell_w":8,"cell_h":16}
{"type":"attach","session":3,"from_seq":99}
{"type":"resize","session":3,"cols":100,"rows":30,"cell_w":9,"cell_h":18}
{"type":"clear_history","session":3}
{"type":"kill","session":3}
{"type":"list"}
{"type":"privacy"}
{"type":"hello","version":1,"pid":8,"features":["args"]}
{"type":"spawned","session":3}
{"type":"attached","session":3,"from_seq":10,"truncated":true}
{"type":"size","session":3,"cols":100,"rows":30}
{"type":"replay_done","session":3}
{"type":"status","session":3,"job":"vim"}
{"type":"status","session":3,"job":"sudo","hidden":true}
{"type":"exited","session":3}
{"type":"sessions","sessions":[{"id":3,"pid":42,"cwd":"/tmp","job":null,"started":1700000000,"clients":[7],"retained_bytes":512}]}
{"type":"error","message":"no such session"}
{"type":"privacy","full_disk":true}
"#;

    #[test]
    fn protocol_matches_the_golden_wire_format() {
        let requests = [
            Request::Hello { version: 1, pid: 7 },
            Request::Spawn {
                shell: Some("/bin/zsh".into()),
                args: vec!["-c".into(), "a b".into()],
                cwd: Some("/tmp".into()),
                env: vec![("K".into(), "V".into())],
                cols: 80,
                rows: 24,
                cell_w: 8,
                cell_h: 16,
            },
            Request::Attach {
                session: 3,
                from_seq: 99,
            },
            Request::Resize {
                session: 3,
                cols: 100,
                rows: 30,
                cell_w: 9,
                cell_h: 18,
            },
            Request::ClearHistory { session: 3 },
            Request::Kill { session: 3 },
            Request::List,
            Request::Privacy,
        ];
        let events = [
            Event::Hello {
                version: 1,
                pid: 8,
                features: vec![FEATURE_ARGS.into()],
            },
            Event::Spawned { session: 3 },
            Event::Attached {
                session: 3,
                from_seq: 10,
                truncated: true,
            },
            Event::Size {
                session: 3,
                cols: 100,
                rows: 30,
            },
            Event::ReplayDone { session: 3 },
            Event::Status {
                session: 3,
                job: Some("vim".into()),
                hidden: false,
            },
            Event::Status {
                session: 3,
                job: Some("sudo".into()),
                hidden: true,
            },
            Event::Exited {
                session: 3,
                code: None,
            },
            Event::Sessions {
                sessions: vec![SessionInfo {
                    id: 3,
                    pid: 42,
                    cwd: Some("/tmp".into()),
                    job: None,
                    started: 1_700_000_000,
                    clients: vec![7],
                    retained_bytes: 512,
                }],
            },
            Event::Error {
                message: "no such session".into(),
            },
            Event::Privacy {
                full_disk: Some(true),
            },
        ];
        let mut wire = String::new();
        for r in &requests {
            wire += &serde_json::to_string(r).unwrap();
            wire.push('\n');
        }
        for e in &events {
            wire += &serde_json::to_string(e).unwrap();
            wire.push('\n');
        }
        assert_eq!(
            wire, GOLDEN,
            "the session-service wire format changed: an optional field an \
             older peer ignores (serde default) only needs GOLDEN updated; \
             anything else must bump PROTOCOL_VERSION (running shells of the \
             previous release then stay detached after an update, which the \
             update dialog warns about) and update GOLDEN"
        );
        assert_eq!(
            PROTOCOL_VERSION, 1,
            "PROTOCOL_VERSION changed: update the version in GOLDEN's hello lines"
        );
        // the framing around the JSON is part of the format too: length
        // prefix, kind bytes, binary layouts and the size limits
        let mut frames = Vec::new();
        send_json(&mut frames, &Request::List).unwrap();
        send_output(&mut frames, 3, 100, 42, b"hi").unwrap();
        send_input(&mut frames, 3, b"ls").unwrap();
        let hex: String = frames.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            concat!(
                "00000010007b2274797065223a226c697374227d",
                "0000001b0100000000000000030000000000000064000000000000002a6869",
                "0000000b0200000000000000036c73",
            ),
            "the session-service framing changed: bump PROTOCOL_VERSION"
        );
        assert_eq!(
            (
                FRAME_JSON,
                FRAME_OUTPUT,
                FRAME_INPUT,
                MAX_FRAME,
                MAX_INPUT_CHUNK
            ),
            (0, 1, 2, 4 << 20, 2 << 20),
            "a frame kind or size limit changed: bump PROTOCOL_VERSION"
        );
        // every golden line still parses back to the same message
        let mut lines = GOLDEN.lines();
        for r in &requests {
            assert_eq!(
                &serde_json::from_str::<Request>(lines.next().unwrap()).unwrap(),
                r
            );
        }
        for e in &events {
            assert_eq!(
                &serde_json::from_str::<Event>(lines.next().unwrap()).unwrap(),
                e
            );
        }
    }

    #[test]
    fn frames_roundtrip() {
        let mut buf = Vec::new();
        send_json(
            &mut buf,
            &Request::Attach {
                session: 3,
                from_seq: 99,
            },
        )
        .unwrap();
        send_output(&mut buf, 3, 100, 42, b"hello").unwrap();
        send_input(&mut buf, 3, b"ls\r").unwrap();
        let mut r = std::io::Cursor::new(buf);
        let Frame::Json(j) = read_frame(&mut r).unwrap().unwrap() else {
            panic!()
        };
        assert_eq!(
            serde_json::from_slice::<Request>(&j).unwrap(),
            Request::Attach {
                session: 3,
                from_seq: 99
            }
        );
        assert_eq!(
            read_frame(&mut r).unwrap(),
            Some(Frame::Output {
                session: 3,
                seq: 100,
                at_ms: 42,
                bytes: b"hello".to_vec()
            })
        );
        assert_eq!(
            read_frame(&mut r).unwrap(),
            Some(Frame::Input {
                session: 3,
                bytes: b"ls\r".to_vec()
            })
        );
        assert_eq!(read_frame(&mut r).unwrap(), None);
    }

    #[test]
    fn malformed_frames_are_errors_not_panics() {
        for bad in [
            &[0, 0, 0, 0][..],                     // zero length
            &[0xff, 0xff, 0xff, 0xff][..],         // over the limit
            &[0, 0, 0, 3, FRAME_OUTPUT, 1, 2][..], // truncated header
            &[0, 0, 0, 2, 9, 0][..],               // unknown kind
            &[0, 0, 0, 9][..],                     // body cut off
        ] {
            assert!(
                read_frame(&mut std::io::Cursor::new(bad)).is_err(),
                "{bad:?}"
            );
        }
        // unknown JSON is a parse error at the caller, not a framing error
        let mut buf = Vec::new();
        write_frame(&mut buf, FRAME_JSON, &[b"{\"type\":\"nope\"}"]).unwrap();
        let Frame::Json(j) = read_frame(&mut std::io::Cursor::new(buf)).unwrap().unwrap() else {
            panic!()
        };
        assert!(serde_json::from_slice::<Request>(&j).is_err());
    }
}
