//! A value whose last reference is dropped on a thread of its own.

/// Lets go of what it holds on a thread of its own when dropped: a closed
/// pane's terminal grid (its whole scrollback) is freed there, never on the
/// event loop — on a machine short of memory, freeing swapped-out rows took
/// the window's main thread 42 s.
pub(crate) struct FreeLater<T: Send + 'static>(pub(crate) Option<T>);

impl<T: Send + 'static> Drop for FreeLater<T> {
    fn drop(&mut self) {
        if let Some(held) = self.0.take() {
            let _ = std::thread::Builder::new()
                .name("free-grid".into())
                .spawn(move || drop(held));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::FreeLater;

    /// Says on which thread it was dropped.
    struct Probe(std::sync::mpsc::Sender<Option<String>>);

    impl Drop for Probe {
        fn drop(&mut self) {
            let _ = self
                .0
                .send(std::thread::current().name().map(str::to_string));
        }
    }

    #[test]
    fn the_last_reference_goes_on_a_thread_of_its_own() {
        let (tx, rx) = std::sync::mpsc::channel();
        let grid = std::sync::Arc::new(Probe(tx));
        {
            // as `close_pane`: the guard first, the pane's own reference
            // let go of on this thread before it
            let _later = FreeLater(Some(grid.clone()));
            drop(grid);
        }
        let on = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(on.as_deref(), Some("free-grid"));
    }
}
