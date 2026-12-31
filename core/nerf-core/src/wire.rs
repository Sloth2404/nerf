//! Typed frame I/O and transport-neutral connection wrapper.
//!
//! QUIC bidirectional streams and TLS-over-TCP streams both expose the same
//! split reader/writer `Wire`, so the authentication and transfer logic is
//! written once and reused by both transports.

use std::time::Duration;

use quinn::{Connection, RecvStream, SendStream};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::timeout;

use crate::models::TransportMethod;
use crate::protocol::{
    ControlMessage, FRAME_CHUNK, FRAME_CONTROL, MAX_CONTROL_FRAME, MAX_REQUEST_FRAME,
    encode_chunk_payload,
};

#[derive(Debug, Clone, Error)]
pub enum WireError {
    #[error("The connection was closed before the transfer finished.")]
    Closed,
    #[error("The other device didn't respond in time.")]
    Timeout,
    #[error("The other device sent something Nerf didn't expect.")]
    Protocol,
    #[error("The other device sent data larger than Nerf accepts.")]
    TooLarge,
    #[error("Connection error: {0}")]
    Io(String),
    #[error("{0}")]
    Message(String),
}

impl From<std::io::Error> for WireError {
    fn from(err: std::io::Error) -> Self {
        match err.kind() {
            std::io::ErrorKind::UnexpectedEof
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::BrokenPipe => Self::Closed,
            _ => Self::Io(err.to_string()),
        }
    }
}

/// Transport-neutral byte stream split into independent read/write halves.
pub struct Wire {
    reader: Box<dyn AsyncRead + Unpin + Send>,
    writer: Box<dyn AsyncWrite + Unpin + Send>,
    pub method: TransportMethod,
    /// Keeps the QUIC connection handle alive for the lifetime of its streams.
    _connection: Option<Connection>,
}

pub(crate) type WireReader = dyn AsyncRead + Unpin + Send;
pub(crate) type WireWriter = dyn AsyncWrite + Unpin + Send;

impl Wire {
    /// Splits into disjoint reader/writer borrows so a sender can stream file
    /// data while listening for a remote cancel frame on the same connection.
    pub(crate) fn split(&mut self) -> (&mut WireReader, &mut WireWriter) {
        (self.reader.as_mut(), self.writer.as_mut())
    }

    pub fn from_quic(connection: Connection, send: SendStream, recv: RecvStream) -> Self {
        Self {
            reader: Box::new(recv),
            writer: Box::new(send),
            method: TransportMethod::Quic,
            _connection: Some(connection),
        }
    }

    pub fn from_tcp<S>(stream: S) -> Self
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let (reader, writer) = tokio::io::split(stream);
        Self {
            reader: Box::new(reader),
            writer: Box::new(writer),
            method: TransportMethod::Tcp,
            _connection: None,
        }
    }

    /// Flushes and half-closes the write side (QUIC FIN or TLS close_notify).
    pub async fn finish(&mut self) -> Result<(), WireError> {
        let _ = self.writer.flush().await;
        self.writer.shutdown().await.map_err(WireError::from)
    }
}

pub struct Frame {
    pub kind: u8,
    pub payload: Vec<u8>,
}

async fn read_frame_raw_impl<R: AsyncRead + Unpin + ?Sized>(
    reader: &mut R,
    max_payload: usize,
) -> Result<Frame, WireError> {
    let mut header = [0u8; 5];
    reader
        .read_exact(&mut header)
        .await
        .map_err(WireError::from)?;
    let kind = header[0];
    if kind != FRAME_CONTROL && kind != FRAME_CHUNK {
        return Err(WireError::Protocol);
    }
    let length = u32::from_be_bytes([header[1], header[2], header[3], header[4]]) as usize;
    if length > max_payload {
        return Err(WireError::TooLarge);
    }
    let mut payload = vec![0u8; length];
    reader
        .read_exact(&mut payload)
        .await
        .map_err(WireError::from)?;
    Ok(Frame { kind, payload })
}

async fn write_frame_raw_impl<W: AsyncWrite + Unpin + ?Sized>(
    writer: &mut W,
    kind: u8,
    payload: &[u8],
) -> Result<(), WireError> {
    if payload.len() > u32::MAX as usize {
        return Err(WireError::TooLarge);
    }
    let mut header = [0u8; 5];
    header[0] = kind;
    header[1..5].copy_from_slice(&(payload.len() as u32).to_be_bytes());
    writer.write_all(&header).await.map_err(WireError::from)?;
    writer.write_all(payload).await.map_err(WireError::from)?;
    Ok(())
}

pub(crate) async fn send_control_to<W: AsyncWrite + Unpin + ?Sized>(
    writer: &mut W,
    message: &ControlMessage,
) -> Result<(), WireError> {
    let payload = serde_json::to_vec(message)
        .map_err(|err| WireError::Message(format!("Could not encode a protocol message: {err}")))?;
    if payload.len() > MAX_CONTROL_FRAME {
        return Err(WireError::TooLarge);
    }
    write_frame_raw_impl(writer, FRAME_CONTROL, &payload).await?;
    writer.flush().await.map_err(WireError::from)
}

pub async fn send_control(wire: &mut Wire, message: &ControlMessage) -> Result<(), WireError> {
    send_control_to(wire.writer.as_mut(), message).await
}

pub async fn send_request(wire: &mut Wire, message: &ControlMessage) -> Result<(), WireError> {
    let payload = serde_json::to_vec(message).map_err(|err| {
        WireError::Message(format!("Could not encode the transfer request: {err}"))
    })?;
    if payload.len() > MAX_REQUEST_FRAME {
        return Err(WireError::Message(
            "This selection is too large to describe in one request. Choose fewer items.".into(),
        ));
    }
    write_frame_raw_impl(wire.writer.as_mut(), FRAME_CONTROL, &payload).await?;
    wire.writer.flush().await.map_err(WireError::from)
}

/// Sends one file chunk with its entry index, file offset, and SHA-256 so the
/// receiver can verify and journal every chunk independently.
pub(crate) async fn send_verified_chunk<W: AsyncWrite + Unpin + ?Sized>(
    writer: &mut W,
    entry_index: u32,
    offset: u64,
    bytes: &[u8],
) -> Result<(), WireError> {
    let digest = Sha256::digest(bytes);
    let hash: [u8; 32] = digest.into();
    let payload = encode_chunk_payload(entry_index, offset, &hash, bytes);
    write_frame_raw_impl(writer, FRAME_CHUNK, &payload).await
}

#[cfg(test)]
pub async fn send_chunk(wire: &mut Wire, bytes: &[u8]) -> Result<(), WireError> {
    send_verified_chunk(wire.writer.as_mut(), 0, 0, bytes).await
}

pub(crate) async fn read_control_from<R: AsyncRead + Unpin + ?Sized>(
    reader: &mut R,
    max_payload: usize,
) -> Result<ControlMessage, WireError> {
    let frame = read_frame_raw_impl(reader, max_payload).await?;
    if frame.kind != FRAME_CONTROL {
        return Err(WireError::Protocol);
    }
    serde_json::from_slice(&frame.payload).map_err(|_| WireError::Protocol)
}

pub async fn read_control(
    wire: &mut Wire,
    max_payload: usize,
) -> Result<ControlMessage, WireError> {
    read_control_from(wire.reader.as_mut(), max_payload).await
}

pub(crate) async fn read_frame_from<R: AsyncRead + Unpin + ?Sized>(
    reader: &mut R,
    max_payload: usize,
) -> Result<Frame, WireError> {
    read_frame_raw_impl(reader, max_payload).await
}

pub async fn read_frame(wire: &mut Wire, max_payload: usize) -> Result<Frame, WireError> {
    read_frame_from(wire.reader.as_mut(), max_payload).await
}

/// Runs a future with a timeout, mapping elapsed time to [`WireError::Timeout`].
pub async fn with_timeout<T>(
    duration: Duration,
    future: impl std::future::Future<Output = Result<T, WireError>>,
) -> Result<T, WireError> {
    match timeout(duration, future).await {
        Ok(result) => result,
        Err(_) => Err(WireError::Timeout),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::MAX_HANDSHAKE_FRAME;

    #[tokio::test]
    async fn frames_round_trip_and_reject_oversized_or_unknown_kinds() {
        let (client, server) = tokio::io::duplex(64 * 1024);
        let mut client_wire = Wire::from_tcp(client);
        let mut server_wire = Wire::from_tcp(server);

        let message = ControlMessage::Ack;
        let write = tokio::spawn(async move {
            send_control(&mut client_wire, &message).await.unwrap();
            send_chunk(&mut client_wire, b"hello").await.unwrap();
        });

        let control = read_control(&mut server_wire, MAX_HANDSHAKE_FRAME)
            .await
            .unwrap();
        assert!(matches!(control, ControlMessage::Ack));
        let frame = read_frame(&mut server_wire, 128).await.unwrap();
        assert_eq!(frame.kind, FRAME_CHUNK);
        let chunk = crate::protocol::decode_chunk_payload(&frame.payload).unwrap();
        assert_eq!(chunk.entry_index, 0);
        assert_eq!(chunk.offset, 0);
        assert_eq!(chunk.data, b"hello");
        assert_eq!(chunk.sha256, <[u8; 32]>::from(Sha256::digest(b"hello")));
        write.await.unwrap();

        // Oversized length must be rejected before allocation.
        let mut bad = Wire::from_tcp({
            let (a, mut b) = tokio::io::duplex(64);
            tokio::spawn(async move {
                let _ = b.write_all(&[FRAME_CHUNK, 0, 0, 0x10, 0]).await;
            });
            a
        });
        assert!(matches!(
            read_frame(&mut bad, 16).await,
            Err(WireError::TooLarge)
        ));
    }
}
