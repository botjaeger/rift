//! The phone's terminal core (the mobile rewrite, docs/workstreams/
//! mobile-rewrite-plan.md): one alacritty `Term` per followed pane, fed the
//! desktop's byte stream, drawn by rift-renderer on wgpu into a native
//! view whose scrolling the platform drives. Scrolling never waits on the
//! network: the history lives here.

#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "android")]
pub mod android_conn;
pub mod blocks;
pub mod chrome;
pub mod conn;
pub mod demo;
pub mod emoji;
pub mod ffi;
pub mod ffi_conn;
pub mod find;
pub mod render;
pub mod select;
pub mod snapshot;
pub mod table;
pub mod term;
pub mod typing;
pub mod view;
pub mod wrap;

pub use conn::Conn;
pub use term::Pane;
pub use view::{SharedPane, View};
