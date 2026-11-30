//! The byte stream under a connection, behind [`Transport`] so named pipes on Windows are a
//! new implementation rather than a redesign.

use std::io;

use futures::future::BoxFuture;
use icedwright_protocol::WireFrame;
#[cfg(unix)]
pub use unix::UnixTransport;

/// Sends and receives whole frames. The futures are `'static`, so implementations own their
/// stream halves behind shared locks.
#[cfg_attr(test, mockall::automock)]
pub trait Transport: Send + Sync {
    /// Writes one frame.
    fn send(&self, frame: WireFrame) -> BoxFuture<'static, io::Result<()>>;
    /// Reads the next frame.
    fn recv(&self) -> BoxFuture<'static, io::Result<WireFrame>>;
}

#[cfg(unix)]
mod unix {
    use std::io;
    use std::path::Path;
    use std::sync::Arc;

    use futures::future::BoxFuture;
    use icedwright_protocol::{HEADER_LEN, WireFrame};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::UnixStream;
    use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
    use tokio::sync::Mutex;

    use super::Transport;

    /// A Unix socket.
    #[derive(Debug, Clone)]
    pub struct UnixTransport {
        read: Arc<Mutex<OwnedReadHalf>>,
        write: Arc<Mutex<OwnedWriteHalf>>,
    }

    impl UnixTransport {
        /// Connects to the socket at `path`.
        pub async fn connect(path: &Path) -> io::Result<Self> {
            Ok(Self::new(UnixStream::connect(path).await?))
        }

        /// Wraps a connected stream.
        #[must_use]
        pub fn new(stream: UnixStream) -> Self {
            let (read, write) = stream.into_split();
            Self {
                read: Arc::new(Mutex::new(read)),
                write: Arc::new(Mutex::new(write)),
            }
        }
    }

    fn invalid(error: icedwright_protocol::ProtocolError) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, error)
    }

    impl Transport for UnixTransport {
        fn send(&self, frame: WireFrame) -> BoxFuture<'static, io::Result<()>> {
            let write = Arc::clone(&self.write);
            Box::pin(async move {
                let bytes = frame.encode().map_err(invalid)?;
                let mut write = write.lock().await;
                write.write_all(&bytes).await?;
                write.flush().await
            })
        }

        fn recv(&self) -> BoxFuture<'static, io::Result<WireFrame>> {
            let read = Arc::clone(&self.read);
            Box::pin(async move {
                let mut read = read.lock().await;
                let mut header = [0; HEADER_LEN];
                read.read_exact(&mut header).await?;
                let (kind, length) = WireFrame::decode_header(header).map_err(invalid)?;
                let mut payload = vec![0; length];
                read.read_exact(&mut payload).await?;
                Ok(WireFrame { kind, payload })
            })
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use tokio::net::UnixStream;

    use super::*;

    #[tokio::test]
    #[ignore = "display: uses a real socket pair; run through scripts/with-display.sh"]
    async fn frames_cross_a_socket_pair() -> io::Result<()> {
        let (a, b) = UnixStream::pair()?;
        let (a, b) = (UnixTransport::new(a), UnixTransport::new(b));
        a.send(WireFrame::json(b"{\"id\":1}".to_vec())).await?;
        a.send(WireFrame::binary(vec![1, 2, 3])).await?;
        assert_eq!(b.recv().await?, WireFrame::json(b"{\"id\":1}".to_vec()));
        assert_eq!(b.recv().await?, WireFrame::binary(vec![1, 2, 3]));
        drop(a);
        assert_eq!(
            b.recv().await.map_err(|e| e.kind()),
            Err(io::ErrorKind::UnexpectedEof)
        );
        Ok(())
    }
}
