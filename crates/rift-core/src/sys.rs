//! Platform differences in one place: process groups, liveness, file modes
//! and executable bits. Unix is the reference behaviour; Windows gets the
//! nearest equivalent.

use std::fs::{Metadata, OpenOptions};
use std::path::Path;
use std::process::{Child, Command};

/// Windows `CREATE_NEW_PROCESS_GROUP`.
#[cfg(windows)]
pub const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
/// Windows `CREATE_NO_WINDOW`: a console tool started from the GUI app
/// must not flash a console window.
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Start `cmd` in its own process group, so [`kill_group`] stops whatever it
/// started too. On Windows also without a console window.
pub fn own_group(cmd: &mut Command) -> &mut Command {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
    }
}

/// A console tool started without a console window (Windows); unchanged
/// elsewhere.
pub fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Forcibly stop the group [`own_group`] created for `child`: the child and
/// every process it started. The child itself stays unreaped.
pub fn kill_group(child: &Child) {
    #[cfg(unix)]
    if let Ok(pid) = libc::pid_t::try_from(child.id()) {
        // SAFETY: plain syscall on a process group this process created
        // (process_group(0)); never the caller's own group (pid > 0).
        unsafe { libc::killpg(pid, libc::SIGKILL) };
    }
    // the pid stays pinned while `child` holds its handle
    #[cfg(windows)]
    kill_tree(child.id());
}

/// Whether child `pid` of this process ended. Only peeks: it stays for its
/// owner to reap, so its number is not another process's meanwhile.
pub fn child_ended(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: plain syscall that fills `info`
        unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            let flags = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
            libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, flags) == 0
                && info.si_pid() == pid as libc::pid_t
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

/// Ask the process group `group` to end (hang-up and terminate), or with
/// `kill` stop it. Only for the group of a child of this process that was not
/// reaped yet: its number is no other's then. Unix only.
pub fn signal_group(group: u32, kill: bool) {
    #[cfg(unix)]
    if let Some(group) = libc::pid_t::try_from(group).ok().filter(|g| *g > 1) {
        let signals: &[libc::c_int] = match kill {
            true => &[libc::SIGKILL],
            false => &[libc::SIGHUP, libc::SIGTERM],
        };
        for s in signals {
            // SAFETY: plain syscall on a child's own group
            unsafe { libc::killpg(group, *s) };
        }
    }
    #[cfg(not(unix))]
    let _ = (group, kill);
}

/// Windows' own program `name` (`taskkill.exe`) by its full path, never one
/// earlier on `PATH`.
#[cfg(windows)]
pub fn system_program(name: &str) -> std::path::PathBuf {
    let Some(root) = std::env::var_os("SystemRoot") else {
        return name.into();
    };
    let root = Path::new(&root);
    match name {
        "explorer.exe" => root.join(name),
        "powershell.exe" => root.join(r"System32\WindowsPowerShell\v1.0").join(name),
        _ => root.join("System32").join(name),
    }
}

/// Windows: `path` names a network share or a device. Only looking at it
/// signs in to that server with the user's account, so a path read from
/// output is dropped before anything opens it. A WSL distribution's files
/// are on this machine.
pub fn is_network_path(path: &str) -> bool {
    let b = path.as_bytes();
    let sep = |i: usize| matches!(b.get(i), Some(b'/' | b'\\'));
    cfg!(windows)
        && sep(0)
        && (sep(1) || b.get(1) == Some(&b'?'))
        && !crate::wsl::is_local_share(path)
}

/// Windows: forcibly stop process `pid` and every process under it.
#[cfg(windows)]
pub fn kill_tree(pid: u32) {
    let mut cmd = Command::new(system_program("taskkill.exe"));
    cmd.args(["/T", "/F", "/PID", &pid.to_string()])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let _ = no_window(&mut cmd).status();
}

/// Whether a process with `pid` exists (it may belong to another user).
pub fn process_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Ok(pid) = libc::pid_t::try_from(pid) else {
            return false;
        };
        // SAFETY: signal 0 only checks that the process exists
        let r = unsafe { libc::kill(pid, 0) };
        r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError};
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        const STILL_ACTIVE: u32 = 259;
        // SAFETY: plain Win32 calls; the handle is closed before returning
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return GetLastError() == ERROR_ACCESS_DENIED;
            }
            let mut code = 0u32;
            let ok = GetExitCodeProcess(h, &mut code) != 0;
            CloseHandle(h);
            ok && code == STILL_ACTIVE
        }
    }
}

/// Windows: this process holds administrator rights (started as
/// administrator, or any administrator's process while UAC is off), so every
/// shell it opens can change the whole computer. Elsewhere false.
///
/// The Administrators group enabled in the process's own token is what
/// gives those rights: `TokenElevation` alone also says yes for a token a
/// basic-user `runas /trustlevel` made while UAC is off, which has the group
/// only to deny with.
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::BOOL;
        use windows_sys::Win32::Security::{
            CheckTokenMembership, CreateWellKnownSid, SECURITY_MAX_SID_SIZE,
            WinBuiltinAdministratorsSid,
        };
        let mut sid = [0u8; SECURITY_MAX_SID_SIZE as usize];
        let mut size = SECURITY_MAX_SID_SIZE;
        let mut member: BOOL = 0;
        // SAFETY: a buffer of the documented maximum SID size; a null token
        // means this thread's (impersonation) or process's own token
        unsafe {
            CreateWellKnownSid(
                WinBuiltinAdministratorsSid,
                std::ptr::null_mut(),
                sid.as_mut_ptr().cast(),
                &mut size,
            ) != 0
                && CheckTokenMembership(std::ptr::null_mut(), sid.as_mut_ptr().cast(), &mut member)
                    != 0
                && member != 0
        }
    }
    #[cfg(not(windows))]
    false
}

/// Windows: process `pid` holds the administrator half of a UAC-split sign-in
/// (`None` for this process). False with UAC off, where there is one half,
/// and when it cannot be read, as from the other half.
#[cfg(windows)]
pub fn is_elevated_apart(pid: Option<u32>) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TOKEN_QUERY, TokenElevationType, TokenElevationTypeFull,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: plain Win32 calls; both handles are closed, the buffer is the
    // documented i32
    unsafe {
        let pid = pid.unwrap_or_else(|| GetCurrentProcessId());
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut token: HANDLE = std::ptr::null_mut();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token) != 0;
        CloseHandle(process);
        if !opened {
            return false;
        }
        let (mut kind, mut size) = (0i32, 0u32);
        let read = GetTokenInformation(
            token,
            TokenElevationType,
            (&raw mut kind).cast(),
            4,
            &mut size,
        );
        CloseHandle(token);
        read != 0 && kind == TokenElevationTypeFull
    }
}

/// The home directory as `$HOME` gives it. Windows sets no `HOME` (Git Bash
/// and MSYS do, to the same place): the user's profile folder there.
pub fn home_os() -> Option<std::ffi::OsString> {
    #[cfg(unix)]
    {
        std::env::var_os("HOME")
    }
    #[cfg(windows)]
    {
        std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .or_else(|| std::env::var_os("USERPROFILE"))
    }
}

/// [`home_os`] in the shape of `std::env::var("HOME")`.
pub fn home_var() -> Result<String, std::env::VarError> {
    match home_os() {
        Some(h) => h.into_string().map_err(std::env::VarError::NotUnicode),
        None => Err(std::env::VarError::NotPresent),
    }
}

/// What follows the home directory in `path` (empty for home itself), `None`
/// outside it: `/Users/ann2` is not under `/Users/ann`. Windows compares in
/// any case and with either separator.
pub fn under_home(path: &str) -> Option<&str> {
    let home = home_var().ok()?;
    let head = path.get(..home.len())?;
    let same = if cfg!(windows) {
        let plain = |s: &str| s.replace('\\', "/").to_lowercase();
        plain(head) == plain(&home)
    } else {
        head == home
    };
    let rest = &path[home.len()..];
    (same && (rest.is_empty() || rest.starts_with(std::path::is_separator))).then_some(rest)
}

/// `std::fs::rename` that replaces `to`. On Windows a file another process
/// has open without delete sharing (an editor, an antivirus scan, a
/// volume without POSIX rename semantics) refuses the replace for a
/// moment: try again for up to half a second.
pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> std::io::Result<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    #[cfg(windows)]
    {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
        loop {
            match std::fs::rename(from, to) {
                Err(e)
                    if e.kind() == std::io::ErrorKind::PermissionDenied
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                other => return other,
            }
        }
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(from, to)
    }
}

/// `std::fs::canonicalize`, but on Windows without the `\\?\` prefix when
/// the path does not need it (`\\?\C:\x` is `C:\x`, `\\?\UNC\srv\share` is
/// `\\srv\share`): shells, links and comparisons expect the plain form.
pub fn canonicalize(path: impl AsRef<Path>) -> std::io::Result<std::path::PathBuf> {
    let real = std::fs::canonicalize(path)?;
    #[cfg(windows)]
    {
        Ok(simplify_verbatim(real))
    }
    #[cfg(not(windows))]
    {
        Ok(real)
    }
}

/// The plain form of a verbatim (`\\?\`) path when one exists: a drive path
/// or a UNC share, short enough for the classic limit (260) and free of
/// the characters only verbatim paths allow.
#[cfg_attr(not(windows), allow(dead_code))]
fn simplify_verbatim(path: std::path::PathBuf) -> std::path::PathBuf {
    let Some(s) = path.to_str() else {
        return path;
    };
    let plain = if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        let b = rest.as_bytes();
        if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
            return path;
        }
        rest.to_string()
    } else {
        return path;
    };
    let reserved = plain
        .split('\\')
        .skip(1)
        .any(|c| c.ends_with(['.', ' ']) || c.contains(['<', '>', '"', '|', '?', '*']));
    if plain.len() >= 260 || reserved {
        return path;
    }
    std::path::PathBuf::from(plain)
}

/// This machine's host name; empty when the system does not say.
pub fn hostname() -> String {
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: gethostname writes at most buf.len() bytes into buf
        if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } != 0 {
            return String::new();
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..end]).into_owned()
    }
    #[cfg(windows)]
    {
        std::env::var("COMPUTERNAME").unwrap_or_default()
    }
}

/// The extensions a Windows shell runs a command by, without their dot.
#[cfg(windows)]
fn pathext() -> &'static [String] {
    static EXTS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    EXTS.get_or_init(|| {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .filter_map(|e| e.strip_prefix('.'))
            .map(str::to_string)
            .chain(["ps1".to_string()])
            .collect()
    })
}

/// An executable file's name as a command line gives it: Windows leaves out
/// the extension (`git.exe` runs as `git`).
pub fn command_name(file: &str) -> &str {
    #[cfg(windows)]
    if let Some((stem, ext)) = file.rsplit_once('.')
        && !stem.is_empty()
        && pathext().iter().any(|e| e.eq_ignore_ascii_case(ext))
    {
        return stem;
    }
    file
}

/// Git Bash's name for a drive (`/c/Users`) as Windows opens it
/// (`C:/Users`); `None` for any other path, and on other systems.
pub fn msys_drive_path(path: &str) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let mut c = path.strip_prefix('/')?.chars();
    let drive = c.next().filter(char::is_ascii_alphabetic)?;
    let rest = c.as_str();
    (rest.is_empty() || rest.starts_with('/')).then(|| {
        format!(
            "{}:{}",
            drive.to_ascii_uppercase(),
            if rest.is_empty() { "/" } else { rest }
        )
    })
}

/// Whether `path` (with metadata `meta`, symlinks followed) is a command a
/// shell would run: an execute bit on Unix, a `PATHEXT` extension on Windows.
pub fn is_executable(path: &Path, meta: &Metadata) -> bool {
    if meta.is_dir() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = path;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(windows)]
    {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return false;
        };
        pathext().iter().any(|e| e.eq_ignore_ascii_case(ext))
    }
}

/// A number that changes when a file is replaced: the inode on Unix. Windows
/// has no stable equivalent in std, so 0 there and callers rely on size and
/// modification time.
pub fn file_id(meta: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.ino()
    }
    #[cfg(windows)]
    {
        let _ = meta;
        0
    }
}

/// Whether the file belongs to the user this runs as. Windows has no cheap
/// equivalent: `true` there (a profile folder is private to its user).
pub fn owned_by_user(meta: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: a syscall without arguments that cannot fail.
        meta.uid() == unsafe { libc::geteuid() }
    }
    #[cfg(windows)]
    {
        let _ = meta;
        true
    }
}

/// Unix permission bits for files this opens. Windows files inherit the
/// folder's ACL (the user's profile folders are private to them already).
pub trait UnixMode {
    fn unix_mode(&mut self, mode: u32) -> &mut Self;
    /// `O_NONBLOCK` on the open itself, so a FIFO swapped in for a file
    /// cannot hang the caller (Windows has no such FIFOs: unchanged).
    fn nonblocking_open(&mut self) -> &mut Self;
}

impl UnixMode for OpenOptions {
    fn nonblocking_open(&mut self) -> &mut Self {
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            self.custom_flags(libc::O_NONBLOCK)
        }
        #[cfg(windows)]
        {
            self
        }
    }

    fn unix_mode(&mut self, mode: u32) -> &mut Self {
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            self.mode(mode)
        }
        #[cfg(windows)]
        {
            let _ = mode;
            self
        }
    }
}

/// `chmod`; a no-op on Windows (see [`UnixMode`]).
pub fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }
    #[cfg(windows)]
    {
        let _ = (path, mode);
        Ok(())
    }
}

/// The permission bits of `meta` (Windows: 0o600 for a writable file, 0o400
/// for a read-only one).
pub fn mode(meta: &Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode()
    }
    #[cfg(windows)]
    {
        if meta.permissions().readonly() {
            0o400
        } else {
            0o600
        }
    }
}

/// A running process of this user, as the system tells it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcessInfo {
    pub exe: std::path::PathBuf,
    pub args: Vec<String>,
    /// Its environment at its start (empty when the system hides it).
    pub env: Vec<(String, String)>,
}

/// The process group in the foreground of the terminal that `pid` runs on
/// (its leader's pid). `None` when the system does not say.
pub fn foreground_group(pid: u32) -> Option<u32> {
    #[cfg(target_os = "macos")]
    {
        let pid = libc::pid_t::try_from(pid).ok()?;
        // SAFETY: proc_pidinfo fills at most the size it is given
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        let n = unsafe {
            libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size)
        };
        (n == size && info.e_tpgid > 0).then_some(info.e_tpgid)
    }
    #[cfg(target_os = "linux")]
    {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // after the name in parentheses: state ppid pgrp session tty tpgid
        let rest = &stat[stat.rfind(')')? + 1..];
        rest.split_whitespace().nth(5)?.parse().ok()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = pid;
        None
    }
}

/// What process `pid` runs. `None` for a process of another user, and where
/// the system does not say.
pub fn process_info(pid: u32) -> Option<ProcessInfo> {
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let pair = |b: &[u8]| {
        let s = text(b);
        s.split_once('=')
            .map(|(k, v)| (k.to_string(), v.to_string()))
    };
    #[cfg(target_os = "macos")]
    {
        let pid = libc::pid_t::try_from(pid).ok()?;
        let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
        let mut size: libc::size_t = 0;
        let none = std::ptr::null_mut();
        // SAFETY: sysctl with the size it asked for
        if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, none, &mut size, none, 0) } != 0 {
            return None;
        }
        let mut buf = vec![0u8; size];
        let out = buf.as_mut_ptr().cast();
        if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, out, &mut size, none, 0) } != 0 {
            return None;
        }
        buf.truncate(size);
        // argc (an int), the executable's path, NUL padding, the arguments,
        // then the environment
        let (argc, rest) = buf.split_at_checked(std::mem::size_of::<libc::c_int>())?;
        let argc = usize::try_from(libc::c_int::from_ne_bytes(argc.try_into().ok()?)).ok()?;
        let end = rest.iter().position(|&b| b == 0)?;
        let exe = text(&rest[..end]).into();
        let rest = &rest[end..];
        let rest = &rest[rest.iter().position(|&b| b != 0)?..];
        let mut words = rest.split(|&b| b == 0);
        let args = words.by_ref().take(argc).map(text).collect();
        let env = words
            .take_while(|w| !w.is_empty())
            .filter_map(pair)
            .collect();
        Some(ProcessInfo { exe, args, env })
    }
    #[cfg(target_os = "linux")]
    {
        let words = |name: &str| -> Option<Vec<Vec<u8>>> {
            let all = std::fs::read(format!("/proc/{pid}/{name}")).ok()?;
            let all = all.strip_suffix(b"\0").unwrap_or(&all);
            Some(all.split(|&b| b == 0).map(<[u8]>::to_vec).collect())
        };
        Some(ProcessInfo {
            exe: std::fs::read_link(format!("/proc/{pid}/exe")).ok()?,
            args: words("cmdline")?.iter().map(|w| text(w)).collect(),
            env: words("environ")
                .unwrap_or_default()
                .iter()
                .filter_map(|w| pair(w))
                .collect(),
        })
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (pid, text, pair);
        None
    }
}

/// The folder process `pid` works in now. `None` for a process of another
/// user, and where the system does not say.
pub fn process_dir(pid: u32) -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let pid = libc::pid_t::try_from(pid).ok()?;
        // SAFETY: proc_pidinfo fills at most the size it is given
        let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
        let out = (&raw mut info).cast();
        let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, out, size) };
        if n != size {
            return None;
        }
        let path = info.pvi_cdir.vip_path.as_flattened();
        let path: Vec<u8> = (path.iter().take_while(|&&c| c != 0))
            .map(|&c| c as u8)
            .collect();
        (!path.is_empty()).then(|| std::ffi::OsStr::from_bytes(&path).into())
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = pid;
        None
    }
}

/// `program` with `args`, wrapped so that it never outlives this process:
/// a watcher in its process group ends the group when this process is gone,
/// also after a crash. Unix only (`None` elsewhere).
pub fn bound_to_this_process(program: &str, args: &[&str]) -> Option<(String, Vec<String>)> {
    if !cfg!(unix) {
        return None;
    }
    // the watcher keeps neither the terminal nor its hang-up; it ends with
    // the program, which has the shell's pid ($$)
    const SCRIPT: &str = "owner=$1; shift
(
  trap '' HUP TERM INT QUIT
  while kill -0 \"$owner\" && kill -0 $$; do sleep 1; done
  if kill -0 $$; then kill -TERM -$$; sleep 1; kill -KILL -$$; fi
) </dev/null >/dev/null 2>&1 &
exec \"$@\"";
    let mut argv = vec![
        "-c".to_string(),
        SCRIPT.to_string(),
        "rift-view".to_string(),
        std::process::id().to_string(),
        program.to_string(),
    ];
    argv.extend(args.iter().map(|a| a.to_string()));
    Some(("/bin/sh".into(), argv))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_process_tells_what_it_runs() {
        let me = process_info(std::process::id()).unwrap();
        assert!(me.exe.is_absolute(), "{me:?}");
        assert_eq!(me.args, std::env::args().collect::<Vec<_>>());
        let mut child = helper("sleeper");
        let mut child = child.env("RIFT_SYS_TEST_MARK", "a=b").spawn().unwrap();
        let mark = ("RIFT_SYS_TEST_MARK".to_string(), "a=b".to_string());
        // (between fork and exec it is still this process)
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !process_info(child.id()).is_some_and(|p| p.env.contains(&mark)) {
            assert!(std::time::Instant::now() < end, "no environment");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!child_ended(child.id()));
        child.kill().unwrap();
        while !child_ended(child.id()) {
            assert!(std::time::Instant::now() < end, "never ended");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // it was only looked at
        assert!(!child.wait().unwrap().success());
        assert!(!child_ended(child.id()));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_process_tells_its_folder() {
        let here = std::env::current_dir().unwrap().canonicalize().unwrap();
        assert_eq!(process_dir(std::process::id()), Some(here));
        let there = std::env::temp_dir().canonicalize().unwrap();
        let mut child = helper("sleeper").current_dir(&there).spawn().unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while process_dir(child.id()).as_ref() != Some(&there) {
            assert!(std::time::Instant::now() < end, "another folder");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(process_dir(child.id()), None);
    }

    #[test]
    fn verbatim_paths_lose_the_prefix_only_when_safe() {
        use std::path::PathBuf;
        let s = |p: &str| simplify_verbatim(PathBuf::from(p));
        assert_eq!(s(r"\\?\C:\Users\me"), PathBuf::from(r"C:\Users\me"));
        assert_eq!(s(r"\\?\UNC\srv\share\x"), PathBuf::from(r"\\srv\share\x"));
        // not a drive path, a trailing dot, too long: kept verbatim
        assert_eq!(s(r"\\?\Volume{1}\x"), PathBuf::from(r"\\?\Volume{1}\x"));
        assert_eq!(s(r"\\?\C:\a.\b"), PathBuf::from(r"\\?\C:\a.\b"));
        let long = format!(r"\\?\C:\{}", "a".repeat(300));
        assert_eq!(s(&long), PathBuf::from(&long));
        // anything else as it is
        assert_eq!(s("/usr/bin"), PathBuf::from("/usr/bin"));
    }

    #[test]
    fn own_process_is_alive_and_a_reaped_child_is_not() {
        assert!(process_alive(std::process::id()));
        #[cfg(unix)]
        let mut child = Command::new("/bin/sh")
            .args(["-c", "exit 0"])
            .spawn()
            .unwrap();
        #[cfg(windows)]
        let mut child = Command::new("cmd").args(["/C", "exit 0"]).spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert!(!process_alive(pid));
    }

    const ROLE: &str = "RIFT_SYS_TEST_ROLE";

    /// This test binary again, running only [`process_tree_helper`] as
    /// `role`: the same on every system (no shell needed).
    fn helper(role: &str) -> Command {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args([
            "--exact",
            "sys::tests::process_tree_helper",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ROLE, role);
        c
    }

    /// Not a test by itself: `parent` starts a `sleeper`, prints its pid and
    /// waits for it; `sleeper` sleeps.
    #[test]
    #[ignore]
    fn process_tree_helper() {
        match std::env::var(ROLE).as_deref() {
            Ok("parent") => {
                let mut sleeper = helper("sleeper")
                    .stdout(std::process::Stdio::null())
                    .spawn()
                    .unwrap();
                // the harness prints around tests: a marked line
                println!("\nPID={}", sleeper.id());
                let _ = sleeper.wait();
            }
            Ok("sleeper") => std::thread::sleep(std::time::Duration::from_secs(30)),
            _ => {}
        }
    }

    #[test]
    fn kill_group_stops_a_grandchild() {
        let mut cmd = helper("parent");
        let mut child = own_group(&mut cmd)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let grandchild: u32 = std::io::BufRead::lines(out)
            .map_while(Result::ok)
            .find_map(|l| l.trim().strip_prefix("PID=").map(str::to_string))
            .expect("the helper prints its child's pid")
            .parse()
            .unwrap();
        assert!(process_alive(grandchild));
        kill_group(&child);
        child.wait().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while process_alive(grandchild) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(!process_alive(grandchild));
    }
}
