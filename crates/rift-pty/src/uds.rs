//! The session service's socket types: Unix-domain sockets on macOS and Linux,
//! and on Windows 10 1803+ (AF_UNIX) the same API from `uds_windows`.

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener, UnixStream};

#[cfg(windows)]
pub use uds_windows::{UnixListener, UnixStream};

/// Clear `s`'s read timeout, so its reader waits. When the other end has
/// already closed (it sent its last message and went), macOS refuses the
/// option with EINVAL; what it sent is still buffered and the reader then
/// meets the end, so that is not an error.
pub fn wait_without_timeout(s: &UnixStream) -> std::io::Result<()> {
    match s.set_read_timeout(None) {
        Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => Ok(()),
        r => r,
    }
}

/// Block until `listener` has a connection waiting or `stop` is readable (or
/// closed): `poll(2)` on Unix, `WSAPoll` on Windows. `Interrupted` is
/// returned as it comes; the caller asks again.
pub fn wait_accept_or_stop(listener: &UnixListener, stop: &UnixStream) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let mut ready = [
            libc::pollfd {
                fd: listener.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: stop.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // SAFETY: two valid pollfds for sockets the caller holds
        if unsafe { libc::poll(ready.as_mut_ptr(), 2, -1) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawSocket;
        use windows_sys::Win32::Networking::WinSock::{
            POLLRDNORM, SOCKET, SOCKET_ERROR, WSAPOLLFD, WSAPoll,
        };
        let fd = |s: usize| WSAPOLLFD {
            fd: s as SOCKET,
            events: POLLRDNORM,
            revents: 0,
        };
        let mut ready = [
            fd(listener.as_raw_socket() as usize),
            fd(stop.as_raw_socket() as usize),
        ];
        // SAFETY: two valid pollfds for sockets the caller holds
        if unsafe { WSAPoll(ready.as_mut_ptr(), 2, -1) } == SOCKET_ERROR {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
}

/// Whether `s` is readable right now: data waiting, or the other end closed.
pub fn readable_now(s: &UnixStream) -> bool {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let mut pfd = libc::pollfd {
            fd: s.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd for a socket the caller holds
        unsafe { libc::poll(&mut pfd, 1, 0) != 0 }
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawSocket;
        use windows_sys::Win32::Networking::WinSock::{POLLRDNORM, SOCKET, WSAPOLLFD, WSAPoll};
        let mut pfd = WSAPOLLFD {
            fd: s.as_raw_socket() as SOCKET,
            events: POLLRDNORM,
            revents: 0,
        };
        // SAFETY: one valid pollfd for a socket the caller holds
        unsafe { WSAPoll(&mut pfd, 1, 0) != 0 }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::time::Duration;

    #[test]
    fn what_came_before_the_other_end_closed_is_still_read() {
        // it wrote its last message and closed before this end cleared its
        // timeout: a stream that ended as it started, a service's last event
        let (a, mut b) = UnixStream::pair().unwrap();
        a.set_read_timeout(Some(Duration::from_secs(6))).unwrap();
        b.write_all(b"last").unwrap();
        drop(b);
        std::thread::sleep(Duration::from_millis(20));
        wait_without_timeout(&a).unwrap();
        let mut got = Vec::new();
        (&a).read_to_end(&mut got).unwrap();
        assert_eq!(got, b"last");
    }

    #[test]
    fn only_the_helper_clears_a_read_timeout() {
        // every other `set_read_timeout(None)` would fail on macOS once the
        // other end closed, and lose what it sent
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("src/uds.rs") {
                    let src = std::fs::read_to_string(&p).unwrap();
                    if src.contains(concat!("set_read_timeout", "(None)")) {
                        out.push(p.display().to_string());
                    }
                }
            }
        }
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut found = Vec::new();
        walk(&crates, &mut found);
        assert!(found.is_empty(), "{found:?}");
    }
}
