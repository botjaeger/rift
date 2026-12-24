//! Shells inside a WSL distribution (Windows): how one starts with Rift's
//! integration, and its paths as Windows opens them. A distribution's files
//! are `//wsl.localhost/<name>/…` on Windows; its `/mnt/c` is `C:/`.

use std::path::{Path, PathBuf};

/// The user variable `shell/rift-wsl-start` sets: the distribution's root as
/// Windows names it, `;`, the home directory inside it.
pub const USER_VAR: &str = "RiftWsl";

/// The shares Windows serves the distributions' files under.
const HOSTS: [&str; 2] = ["wsl.localhost", "wsl$"];

/// Read by the `sh` that `wsl.exe --exec` runs. No quotes, which `wsl.exe`
/// would have to pass on: without word splitting (`IFS=`) and globbing the
/// path is one word. Where the Windows drives are not mounted the file is
/// not there, and the login shell runs without the integration.
const START: &str = "set -f;IFS=;test -f ${RIFT_WSL_START:-/none} && . $RIFT_WSL_START;\
                     exec ${SHELL:-/bin/sh} -l";

/// `program` is Windows' launcher for WSL shells.
pub fn is_launcher(program: &str) -> bool {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    cfg!(windows) && (name.eq_ignore_ascii_case("wsl.exe") || name.eq_ignore_ascii_case("wsl"))
}

/// `wsl.exe`'s arguments that start the user's shell with the integration;
/// `None` when `args` (the profile's) ask for a command of their own. A shell
/// that would start in the Windows home starts in the Linux one.
pub fn shell_args(args: &[String], dir: Option<&Path>) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut placed = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "~" => out.extend(["--cd".to_string(), "~".into()]),
            "-d" | "--distribution" | "-u" | "--user" | "--cd" => {
                out.extend([a.clone(), it.next()?.clone()]);
            }
            _ => return None,
        }
        placed |= a == "~" || a == "--cd";
    }
    let plain = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
    let home = crate::sys::home_os().map(PathBuf::from);
    if !placed && dir.is_none_or(|d| home.is_some_and(|h| plain(&h) == plain(d))) {
        out.extend(["--cd".to_string(), "~".into()]);
    }
    out.extend(["--exec".to_string(), "sh".into(), "-c".into(), START.into()]);
    Some(out)
}

/// The environment `wsl.exe` hands on (`WSLENV`; `/p`: a path, translated).
pub fn env() -> Vec<(String, String)> {
    let Some(base) = crate::shell_integration::data_dir() else {
        return Vec::new();
    };
    let mut names = std::env::var("WSLENV").unwrap_or_default();
    if !names.is_empty() {
        names.push(':');
    }
    names.push_str(
        "RIFT_WSL_START/p:COLORTERM:TERM_PROGRAM:TERM_PROGRAM_VERSION:LC_TERMINAL:LC_TERMINAL_VERSION",
    );
    let start = base.join("wsl-start").to_string_lossy().into_owned();
    vec![("RIFT_WSL_START".into(), start), ("WSLENV".into(), names)]
}

/// `path` on a distribution's share as (distribution, path inside it).
pub fn split(path: &str) -> Option<(String, String)> {
    let path = path.replace('\\', "/");
    let (host, rest) = path.strip_prefix("//")?.split_once('/')?;
    if !HOSTS.iter().any(|h| h.eq_ignore_ascii_case(host)) {
        return None;
    }
    let (distro, inside) = rest.split_once('/').unwrap_or((rest, ""));
    (!distro.is_empty() && !distro.starts_with('.'))
        .then(|| (distro.to_string(), format!("/{inside}")))
}

/// `path` is a distribution's, on this machine. Only where Windows has the
/// redirector that serves them: elsewhere the name would be looked up on the
/// network.
pub fn is_local_share(path: &str) -> bool {
    static SERVED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        std::env::var_os("SystemRoot")
            .is_some_and(|r| Path::new(&r).join(r"System32\drivers\p9rdr.sys").is_file())
    });
    cfg!(windows) && split(path).is_some() && *SERVED
}

/// `path` as a shell inside WSL names it; one with no name there as it is.
pub fn to_posix(path: &str) -> String {
    if let Some((_, inside)) = split(path) {
        return inside;
    }
    let plain = path.replace('\\', "/");
    match plain.as_bytes() {
        [d, b':', b'/', ..] if d.is_ascii_alphabetic() => {
            format!("/mnt/{}{}", d.to_ascii_lowercase() as char, &plain[2..])
        }
        _ => path.to_string(),
    }
}

/// A working directory for display: inside the distribution, its home `~`.
pub fn shown(path: &str) -> Option<String> {
    let (_, inside) = split(path)?;
    let mut parts = inside.splitn(4, '/').skip(1);
    let rest = match (parts.next(), parts.next(), parts.next()) {
        (Some("home"), Some(user), rest) if !user.is_empty() => rest.unwrap_or(""),
        (Some("root"), a, b) => {
            let rest = [a, b].into_iter().flatten().collect::<Vec<_>>().join("/");
            return Some(home_relative(&rest));
        }
        _ => return Some(inside),
    };
    Some(home_relative(rest))
}

fn home_relative(rest: &str) -> String {
    if rest.is_empty() {
        "~".into()
    } else {
        format!("~/{rest}")
    }
}

/// One shell's distribution, from [`USER_VAR`]: what its paths are on Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    root: String,
    home: String,
}

impl View {
    pub fn parse(var: &str) -> Option<View> {
        let (root, home) = var.split_once(';')?;
        (is_local_share(root) && home.starts_with('/')).then(|| View {
            root: root.trim_end_matches('/').to_string(),
            home: home.to_string(),
        })
    }

    /// An absolute path inside the distribution, or `~/…`, as Windows opens
    /// it; `None` for any other.
    pub fn to_windows(&self, path: &str) -> Option<String> {
        let inside = match path.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => {
                format!("{}{rest}", self.home)
            }
            _ if path.starts_with('/') && !path.starts_with("//") => path.to_string(),
            _ => return None,
        };
        if let Some(drive) = inside
            .strip_prefix("/mnt")
            .and_then(crate::sys::msys_drive_path)
        {
            return Some(drive);
        }
        Some(format!("{}{inside}", self.root))
    }

    /// A `$PATH` of the shell's as a Windows one, without the Windows drives
    /// (their programs are Windows', and slow to list).
    pub fn path_list(&self, path: &str) -> String {
        let dirs: Vec<String> = path
            .split(':')
            .filter(|d| d.starts_with('/') && !d.starts_with("/mnt/"))
            .filter_map(|d| self.to_windows(d))
            .collect();
        dirs.join(";")
    }
}

thread_local! {
    static VIEW: std::cell::RefCell<Option<View>> = const { std::cell::RefCell::new(None) };
}

/// While it lives, this thread's completion reads absolute and `~` paths as
/// the given shell does.
#[must_use]
pub struct Scope(Option<View>);

pub fn scope(view: Option<View>) -> Scope {
    Scope(VIEW.replace(view))
}

impl Drop for Scope {
    fn drop(&mut self) {
        VIEW.set(self.0.take());
    }
}

/// [`View::to_windows`] of the shell in [`scope`].
pub(crate) fn in_scope(path: &str) -> Option<String> {
    VIEW.with_borrow(|v| v.as_ref()?.to_windows(path))
}

/// `path` as a file in `dir` names it (absolute inside the distribution, or
/// relative to `dir`), as Windows opens it; `None` when `dir` is not in one.
pub(crate) fn resolve(dir: &Path, path: &str) -> Option<PathBuf> {
    let dir = dir.to_string_lossy().replace('\\', "/");
    let (_, inside) = split(&dir)?;
    let view = View {
        root: dir.strip_suffix(&inside).unwrap_or(&dir).to_string(),
        home: String::new(),
    };
    let full = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("{inside}/{path}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in full.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            _ => parts.push(part),
        }
    }
    view.to_windows(&format!("/{}", parts.join("/")))
        .map(PathBuf::from)
}

/// A command run inside the distribution that holds `dir`, in it, without a
/// shell of its own; `None` when `dir` is not in one.
pub(crate) fn command_in(dir: &Path) -> Option<std::process::Command> {
    #[cfg(windows)]
    {
        let (distro, inside) = split(&dir.to_string_lossy())?;
        let mut cmd = std::process::Command::new(crate::sys::system_program("wsl.exe"));
        cmd.args(["-d", &distro, "--cd", &inside, "--exec"]);
        crate::sys::no_window(&mut cmd);
        Some(cmd)
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        None
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn args(a: &[&str], dir: Option<&str>) -> Option<Vec<String>> {
        let a: Vec<String> = a.iter().map(|s| s.to_string()).collect();
        shell_args(&a, dir.map(Path::new))
    }

    #[test]
    fn a_distribution_starts_with_the_integration_a_command_as_it_is() {
        let a = args(&["-d", "Ubuntu"], Some(r"C:\src")).unwrap();
        assert_eq!(a[..5], ["-d", "Ubuntu", "--exec", "sh", "-c"]);
        assert!(!a[5].contains(['"', '\'']), "{}", a[5]);
        // no folder, or the Windows home: the Linux home
        let home = crate::sys::home_var().unwrap();
        for dir in [None, Some(home.as_str())] {
            assert_eq!(args(&[], dir).unwrap()[..3], ["--cd", "~", "--exec"]);
        }
        assert_eq!(
            args(&["--cd", "/srv"], None).unwrap()[..3],
            ["--cd", "/srv", "--exec"]
        );
        for own in [
            &["-d", "Ubuntu", "--", "htop"][..],
            &["-e", "top"],
            &["-d"],
            &["--status"],
        ] {
            assert_eq!(args(own, None), None, "{own:?}");
        }
        assert!(is_launcher(r"C:\Windows\System32\WSL.exe"));
        assert!(!is_launcher(r"C:\tools\wslview.exe"));
    }

    #[test]
    fn paths_go_both_ways() {
        let v = View {
            root: "//wsl.localhost/Ubuntu".into(),
            home: "/home/ann".into(),
        };
        let win = |p| v.to_windows(p);
        assert_eq!(
            win("/etc/hosts").as_deref(),
            Some("//wsl.localhost/Ubuntu/etc/hosts")
        );
        assert_eq!(
            win("~/a b").as_deref(),
            Some("//wsl.localhost/Ubuntu/home/ann/a b")
        );
        assert_eq!(win("/mnt/c/Users").as_deref(), Some("C:/Users"));
        assert_eq!(win("/mnt/c").as_deref(), Some("C:/"));
        assert_eq!(
            win("/mnt/data/x").as_deref(),
            Some("//wsl.localhost/Ubuntu/mnt/data/x")
        );
        assert_eq!(win("src/a"), None);
        assert_eq!(win("//server/share"), None);
        assert_eq!(
            v.path_list("/usr/bin:/mnt/c/Windows:bin:/home/ann/.local/bin"),
            "//wsl.localhost/Ubuntu/usr/bin;//wsl.localhost/Ubuntu/home/ann/.local/bin"
        );
        assert_eq!(to_posix(r"\\wsl.localhost\Ubuntu\home\ann"), "/home/ann");
        assert_eq!(to_posix("//wsl$/Ubuntu"), "/");
        assert_eq!(to_posix(r"C:\my dir\a.txt"), "/mnt/c/my dir/a.txt");
        assert_eq!(to_posix("rel/a"), "rel/a");
    }

    #[test]
    fn a_files_own_paths_stay_in_the_distribution() {
        let at = |dir: &str, p: &str| resolve(Path::new(dir), p).map(|p| p.display().to_string());
        let dir = "//wsl.localhost/Ubuntu/src/repo.worktrees/a";
        for (path, want) in [
            ("/src/repo/.git", "//wsl.localhost/Ubuntu/src/repo/.git"),
            ("../../repo/.git", "//wsl.localhost/Ubuntu/src/repo/.git"),
            ("../../../../../x", "//wsl.localhost/Ubuntu/x"),
            ("//evil/share", "//wsl.localhost/Ubuntu/evil/share"),
            ("/../../evil", "//wsl.localhost/Ubuntu/evil"),
            ("/mnt/c/src", "C:/src"),
        ] {
            assert_eq!(at(dir, path).as_deref(), Some(want), "{path}");
        }
        assert_eq!(at(r"C:\\src", "/x"), None);
    }

    #[test]
    fn only_the_distributions_shares_are_local() {
        for no in [
            "//server/share/x",
            "//wsl.localhost",
            "//wsl.localhost/",
            "//wsl.localhost/../evil/x",
            "//wsl.localhost.evil.com/U/x",
            "/wsl.localhost/U",
        ] {
            assert_eq!(split(no), None, "{no}");
        }
        assert_eq!(View::parse("//evil/share/;/home/ann"), None);
        assert_eq!(View::parse("//wsl.localhost/Ubuntu/"), None);
    }

    #[test]
    fn folders_read_as_inside_the_distribution() {
        let s = |p| shown(p).unwrap();
        assert_eq!(s("//wsl.localhost/Ubuntu/home/ann"), "~");
        assert_eq!(s("//wsl.localhost/Ubuntu/home/ann/src/x"), "~/src/x");
        assert_eq!(s("//wsl.localhost/Ubuntu/root/src/x"), "~/src/x");
        assert_eq!(s("//wsl.localhost/Ubuntu/etc/apt"), "/etc/apt");
        assert_eq!(s("//wsl.localhost/Ubuntu"), "/");
        assert_eq!(shown("C:/Users/ann"), None);
    }
}
