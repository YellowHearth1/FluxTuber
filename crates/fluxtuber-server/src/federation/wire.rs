//! Both kinds of collab socket, the dialled one (axum) and the dialling one (tungstenite), as
//! one pair of channels, so a linked session is written once.

use futures_util::{SinkExt as _, StreamExt as _};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// Largest picture message: an avatar file and its 32-byte hash in front.
pub const MAX_BINARY: usize = crate::guest_avatars::MAX_GUEST_AVATAR_BYTES + 32;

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
    let (in_tx, in_rx) = mpsc::channel(64);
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
