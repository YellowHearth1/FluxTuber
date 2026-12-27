//! Both kinds of collab socket, the dialled one (axum) and the dialling one (tungstenite), as
//! one pair of channels, so a linked session is written once.

use futures_util::{SinkExt as _, StreamExt as _};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// Bytes of an avatar file in one binary message; files go in pieces, so no message is large and
/// a stranger can not make the server hold much before the handshake is checked.
pub const CHUNK: usize = 60 * 1024;
/// In front of each piece: the file's SHA-256, its whole length and where the piece starts, both
/// as 4 bytes, big end first.
pub const HEAD: usize = 32 + 4 + 4;
/// Largest message of the collab socket, text or binary.
pub const MAX_BINARY: usize = HEAD + CHUNK;
/// Messages read ahead of the session. Reading starts before the hello is checked, so this
/// is what a stranger can make the server hold per socket: about 1 MB.
const IN_AHEAD: usize = 16;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_goes_in_pieces_and_comes_back_whole() {
        let file: Vec<u8> = (0..150_000u32).map(|i| (i % 251) as u8).collect();
        let parts = pieces(&file);
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.len() <= MAX_BINARY));
        let mut back = Vec::new();
        for p in &parts {
            let (sha, total, at, bytes) = piece(p).expect("piece");
            assert_eq!(sha, fluxtuber_room::sha256::sha256_hex(&file));
            assert_eq!((total, at), (file.len(), back.len()));
            back.extend_from_slice(bytes);
        }
        assert_eq!(back, file);
        assert!(piece(&[0; 10]).is_none());
    }
}

#[derive(Debug)]
pub enum Wire {
    Text(String),
    Binary(Vec<u8>),
}

/// The socket as channels. Dropping it stops reading at once and closes the socket once what
/// was sent has gone out, a last bye included.
pub struct Pipe {
    pub tx: mpsc::Sender<Wire>,
    pub rx: mpsc::Receiver<Wire>,
    reader: JoinHandle<()>,
}

impl Drop for Pipe {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

fn pipe<S, M, E>(
    socket: S,
    text: fn(String) -> M,
    binary: fn(Vec<u8>) -> M,
    read: fn(M) -> Option<Option<Wire>>,
) -> Pipe
where
    S: futures_util::Stream<Item = Result<M, E>> + futures_util::Sink<M> + Send + 'static,
    M: Send + 'static,
    E: Send + 'static,
{
    let (mut sink, mut stream) = socket.split();
    let (in_tx, in_rx) = mpsc::channel(IN_AHEAD);
    let (out_tx, mut out_rx) = mpsc::channel::<Wire>(64);
    let reader = tokio::spawn(async move {
        while let Some(Ok(message)) = stream.next().await {
            match read(message) {
                Some(Some(wire)) => {
                    if in_tx.send(wire).await.is_err() {
                        break;
                    }
                }
                Some(None) => {}
                None => break,
            }
        }
    });
    tokio::spawn(async move {
        while let Some(wire) = out_rx.recv().await {
            let message = match wire {
                Wire::Text(t) => text(t),
                Wire::Binary(b) => binary(b),
            };
            if sink.send(message).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });
    Pipe {
        tx: out_tx,
        rx: in_rx,
        reader,
    }
}

/// The dialled side's socket.
pub fn from_axum(socket: axum::extract::ws::WebSocket) -> Pipe {
    use axum::extract::ws::Message;
    pipe(
        socket,
        |t| Message::Text(t.into()),
        |b| Message::Binary(b.into()),
        |m| match m {
            Message::Text(t) => Some(Some(Wire::Text(t.to_string()))),
            Message::Binary(b) => Some(Some(Wire::Binary(b.to_vec()))),
            Message::Close(_) => None,
            _ => Some(None),
        },
    )
}

/// How large messages the dialling side takes.
pub fn client_config() -> tokio_tungstenite::tungstenite::protocol::WebSocketConfig {
    tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(MAX_BINARY))
        .max_frame_size(Some(MAX_BINARY))
}

/// The pieces of `file`, each with its head, to send one after another.
pub fn pieces(file: &[u8]) -> Vec<Vec<u8>> {
    let sha = fluxtuber_room::sha256::sha256(file);
    let total = u32::try_from(file.len()).unwrap_or(u32::MAX).to_be_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < file.len() || out.is_empty() {
        let end = (at + CHUNK).min(file.len());
        let mut message = Vec::with_capacity(HEAD + end - at);
        message.extend_from_slice(&sha);
        message.extend_from_slice(&total);
        message.extend_from_slice(&u32::try_from(at).unwrap_or(u32::MAX).to_be_bytes());
        message.extend_from_slice(&file[at..end]);
        out.push(message);
        at = end;
    }
    out
}

/// One piece read back: the hash as hex, the whole length, where it starts and its bytes.
pub fn piece(message: &[u8]) -> Option<(String, usize, usize, &[u8])> {
    if message.len() < HEAD {
        return None;
    }
    let (head, bytes) = message.split_at(HEAD);
    let sha = head[..32].iter().map(|b| format!("{b:02x}")).collect();
    let number = |b: &[u8]| usize::try_from(u32::from_be_bytes(b.try_into().ok()?)).ok();
    Some((sha, number(&head[32..36])?, number(&head[36..40])?, bytes))
}

/// The dialling side's socket.
pub fn from_tungstenite<S>(socket: tokio_tungstenite::WebSocketStream<S>) -> Pipe
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    use tokio_tungstenite::tungstenite::Message;
    pipe(
        socket,
        |t| Message::Text(t.into()),
        |b| Message::Binary(b.into()),
        |m| match m {
            Message::Text(t) => Some(Some(Wire::Text(t.to_string()))),
            Message::Binary(b) => Some(Some(Wire::Binary(b.to_vec()))),
            Message::Close(_) => None,
            _ => Some(None),
        },
    )
}

/// A collab by key: one QUIC stream each way, each message a kind byte (0 text, 1 binary), its
/// length as 4 bytes, big end first, and its bytes. The connection lives as long as the pipe.
pub fn from_quic(
    connection: iroh::endpoint::Connection,
    mut send: iroh::endpoint::SendStream,
    mut recv: iroh::endpoint::RecvStream,
) -> Pipe {
    let (in_tx, in_rx) = mpsc::channel(IN_AHEAD);
    let (out_tx, mut out_rx) = mpsc::channel::<Wire>(64);
    let reader = tokio::spawn(async move {
        while let Some(wire) = read_quic(&mut recv).await {
            if in_tx.send(wire).await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        while let Some(wire) = out_rx.recv().await {
            let (kind, bytes) = match wire {
                Wire::Text(t) => (0u8, t.into_bytes()),
                Wire::Binary(b) => (1u8, b),
            };
            let Ok(len) = u32::try_from(bytes.len()) else {
                break;
            };
            let mut message = Vec::with_capacity(5 + bytes.len());
            message.push(kind);
            message.extend_from_slice(&len.to_be_bytes());
            message.extend_from_slice(&bytes);
            if send.write_all(&message).await.is_err() {
                break;
            }
        }
        // What was sent reaches the other side before the connection closes.
        if send.finish().is_ok() {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), send.stopped()).await;
        }
        connection.close(0u32.into(), b"bye");
    });
    Pipe {
        tx: out_tx,
        rx: in_rx,
        reader,
    }
}

async fn read_quic(recv: &mut iroh::endpoint::RecvStream) -> Option<Wire> {
    let mut head = [0u8; 5];
    recv.read_exact(&mut head).await.ok()?;
    let len = usize::try_from(u32::from_be_bytes(head[1..].try_into().ok()?)).ok()?;
    if len > MAX_BINARY {
        return None;
    }
    let mut bytes = vec![0; len];
    recv.read_exact(&mut bytes).await.ok()?;
    match head[0] {
        0 => String::from_utf8(bytes).ok().map(Wire::Text),
        1 => Some(Wire::Binary(bytes)),
        _ => None,
    }
}
