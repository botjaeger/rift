//! The phone's connection to one Rift gateway (docs/remote-protocol.md):
//! WebSocket, Noise XX with the pinned gateway key, chunked JSON, pings and
//! the idle timeout, the path order (LAN addresses, the relay beside them
//! after a moment), the reconnect backoff, and the byte stream (feature
//! `stream`) fed straight into the terminal a view draws.
//!
//! [`client::Client`] is the connection logic without any I/O (ported from
//! the app's `mobile-next/src/protocol/client.ts`): sockets and the clock come
//! from its caller, so its tests drive it with fake sockets and a fake
//! clock. [`runtime::Conn`] runs it on its own thread over real sockets.
//! Everything the core does not own (screens, chips, outputs, uploads…)
//! goes up to the app as the gateway's JSON, and comes down as the app's.

pub mod api;
pub mod client;
pub mod digest;
pub mod link;
pub mod runtime;

pub use client::{Client, ConnState, Endpoint, Event, Net, Options, SockEvent, SockId};
pub use runtime::Conn;
