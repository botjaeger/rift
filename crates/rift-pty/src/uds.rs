//! The session service's socket types. Unix-domain sockets on macOS and
//! Linux; on Windows the service is not available yet (panes run local
//! PTYs), so the types exist but can never be connected: every constructor
//! fails with `Unsupported` and the remaining methods are unreachable.

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener, UnixStream};

#[cfg(windows)]
pub use windows::{UnixListener, UnixStream};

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

#[cfg(windows)]
mod windows {
    use std::io;
    use std::path::Path;
    use std::time::Duration;

    fn unsupported() -> io::Error {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "the session service is not available on Windows yet",
        )
    }

    /// Never constructed (see the module doc).
    #[derive(Debug)]
    pub enum UnixStream {}

    impl UnixStream {
        pub fn connect<P: AsRef<Path>>(_: P) -> io::Result<UnixStream> {
            Err(unsupported())
        }
        pub fn pair() -> io::Result<(UnixStream, UnixStream)> {
            Err(unsupported())
        }
        pub fn try_clone(&self) -> io::Result<UnixStream> {
            match *self {}
        }
        pub fn set_read_timeout(&self, _: Option<Duration>) -> io::Result<()> {
            match *self {}
        }
        pub fn set_write_timeout(&self, _: Option<Duration>) -> io::Result<()> {
            match *self {}
        }
        pub fn set_nonblocking(&self, _: bool) -> io::Result<()> {
            match *self {}
        }
        pub fn shutdown(&self, _: std::net::Shutdown) -> io::Result<()> {
            match *self {}
        }
    }

    impl io::Read for UnixStream {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            match *self {}
        }
    }

    impl io::Write for UnixStream {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            match *self {}
        }
        fn flush(&mut self) -> io::Result<()> {
            match *self {}
        }
    }

    impl io::Read for &UnixStream {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            match **self {}
        }
    }

    impl io::Write for &UnixStream {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            match **self {}
        }
        fn flush(&mut self) -> io::Result<()> {
            match **self {}
        }
    }

    /// Never constructed (see the module doc).
    #[derive(Debug)]
    pub enum UnixListener {}

    impl UnixListener {
        pub fn bind<P: AsRef<Path>>(_: P) -> io::Result<UnixListener> {
            Err(unsupported())
        }
        pub fn incoming(&self) -> std::iter::Empty<io::Result<UnixStream>> {
            match *self {}
        }
        pub fn accept(&self) -> io::Result<(UnixStream, ())> {
            match *self {}
        }
    }
}

#[cfg(all(test, unix))]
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
