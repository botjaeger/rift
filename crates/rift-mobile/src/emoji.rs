//! Colour emoji drawn by the platform. Android's system emoji font is
//! COLRv1, which swash cannot draw, and it is the only system font with
//! some symbols (⏺): such clusters are asked of the platform instead. A
//! frame that meets one it has not seen queues a request and draws nothing
//! there; the platform rasterizes it (Canvas + Paint) and answers with
//! [`EmojiCache::put`], and the next frame draws the picture as a sprite.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Rasterized clusters kept at once; past it the cache starts again (a
/// screen holds far fewer).
const MAX_KEPT: usize = 1024;
/// Requests waiting for the platform at once.
const MAX_PENDING: usize = 256;

/// One cluster to rasterize: its key, the size in device pixels and the
/// text.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub key: u64,
    pub px: u32,
    pub text: String,
}

#[derive(Default)]
pub struct EmojiCache {
    /// Off (iOS, the desktop): emoji go through the font like other text.
    pub enabled: bool,
    done: HashMap<u64, (Arc<Vec<u8>>, [u32; 2])>,
    pending: HashSet<u64>,
    requests: Vec<Request>,
}

impl EmojiCache {
    pub fn key(text: &str, px: u32) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        px.hash(&mut h);
        h.finish()
    }

    /// The picture for `text` at `px`, or None after queuing a request.
    pub fn get(&mut self, text: &str, px: u32) -> Option<(u64, Arc<Vec<u8>>, [u32; 2])> {
        let key = Self::key(text, px);
        if let Some((rgba, size)) = self.done.get(&key) {
            return Some((key, Arc::clone(rgba), *size));
        }
        if self.pending.len() < MAX_PENDING && self.pending.insert(key) {
            self.requests.push(Request {
                key,
                px,
                text: text.to_string(),
            });
        }
        None
    }

    /// The requests queued since the last call.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// The platform's picture for a request: straight (not premultiplied)
    /// RGBA, `w`×`h`. A wrong length or an unknown key is ignored. Returns
    /// whether it was kept (the view then needs a frame).
    pub fn put(&mut self, key: u64, w: u32, h: u32, rgba: Vec<u8>) -> bool {
        if rgba.len() != w as usize * h as usize * 4 || w == 0 || !self.pending.remove(&key) {
            return false;
        }
        if self.done.len() >= MAX_KEPT {
            self.done.clear();
        }
        self.done.insert(key, (Arc::new(rgba), [w, h]));
        true
    }

    /// The platform could not draw it: ask again on a later frame.
    pub fn forget(&mut self, key: u64) {
        self.pending.remove(&key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_miss_asks_once_and_an_answer_is_drawn() {
        let mut c = EmojiCache {
            enabled: true,
            ..Default::default()
        };
        assert!(c.get("🦀", 39).is_none());
        assert!(c.get("🦀", 39).is_none(), "the second miss asks nothing");
        let req = c.take_requests();
        assert_eq!(req.len(), 1);
        assert_eq!(req[0].text, "🦀");
        assert!(c.take_requests().is_empty());
        // a wrong length is refused and the request stays open
        assert!(!c.put(req[0].key, 2, 2, vec![0; 15]));
        assert!(c.put(req[0].key, 2, 2, vec![7; 16]));
        let (_, rgba, size) = c.get("🦀", 39).expect("kept");
        assert_eq!((rgba.len(), size), (16, [2, 2]));
        // another size is another picture
        assert!(c.get("🦀", 40).is_none());
        // an answer nobody asked for is ignored
        assert!(!c.put(12345, 1, 1, vec![0; 4]));
    }

    #[test]
    fn a_failed_raster_is_asked_again() {
        let mut c = EmojiCache::default();
        assert!(c.get("⏺", 39).is_none());
        let key = c.take_requests()[0].key;
        c.forget(key);
        assert!(c.get("⏺", 39).is_none());
        assert_eq!(c.take_requests().len(), 1);
    }
}
