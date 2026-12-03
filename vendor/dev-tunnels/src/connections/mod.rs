// Copyright (c) Microsoft Corporation.
// Licensed under the MIT license.

mod errors;
mod io;
mod ws;

pub use errors::TunnelError;
pub use ws::{
    build_websocket_request, connect_directly, websocket_error_kind, websocket_io_error,
    AsyncRWWebSocket, AsyncRWWebSocketOptions, WebSocketErrorKind,
};

// These error types already appear in TunnelError's public adapter boundary.
pub use tokio_tungstenite::tungstenite::{
    error::ProtocolError as WebSocketProtocolError, Error as WebSocketError,
};
