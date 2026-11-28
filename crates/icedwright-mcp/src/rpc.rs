//! MCP's stdio transport: one JSON-RPC message per line, behind [`LineIo`] so the loop is
//! tested without a process.

use std::io;
use std::sync::Arc;

use futures::future::BoxFuture;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, Stdin, Stdout};
use tokio::sync::Mutex;

use crate::server::Server;

/// Reads and writes whole lines.
#[cfg_attr(test, mockall::automock)]
pub trait LineIo: Send + Sync {
    /// The next line, or `None` at the end of input.
    fn read_line(&self) -> BoxFuture<'static, io::Result<Option<String>>>;
    /// Writes one line and flushes.
    fn write_line(&self, line: String) -> BoxFuture<'static, io::Result<()>>;
}

/// The process's stdin and stdout.
pub struct Stdio {
    lines: Arc<Mutex<Lines<BufReader<Stdin>>>>,
    out: Arc<Mutex<Stdout>>,
}

impl Stdio {
    pub fn new() -> Self {
        Self {
            lines: Arc::new(Mutex::new(BufReader::new(tokio::io::stdin()).lines())),
            out: Arc::new(Mutex::new(tokio::io::stdout())),
        }
    }
}

impl LineIo for Stdio {
    fn read_line(&self) -> BoxFuture<'static, io::Result<Option<String>>> {
        let lines = Arc::clone(&self.lines);
        Box::pin(async move { lines.lock().await.next_line().await })
    }

    fn write_line(&self, line: String) -> BoxFuture<'static, io::Result<()>> {
        let out = Arc::clone(&self.out);
        Box::pin(async move {
            let mut out = out.lock().await;
            out.write_all(line.as_bytes()).await?;
            out.write_all(b"\n").await?;
            out.flush().await
        })
    }
}

/// Answers every line until the input ends.
pub async fn serve(io: &dyn LineIo, server: &Server) -> io::Result<()> {
    while let Some(line) = io.read_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = server.handle_line(&line).await {
            io.write_line(reply).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex as StdMutex;

    use futures::FutureExt;
    use icedwright_remote::MockRemoteClient;
    use serde_json::Value;

    use super::*;

    #[tokio::test]
    async fn every_request_is_answered_and_notifications_are_not() -> io::Result<()> {
        let input = VecDeque::from([
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#.to_owned(),
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_owned(),
            String::new(),
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_owned(),
            "not json".to_owned(),
            r#"{"jsonrpc":"2.0","id":3,"method":"nope"}"#.to_owned(),
        ]);
        let input = Arc::new(StdMutex::new(input));
        let written = Arc::new(StdMutex::new(Vec::<String>::new()));
        let mut io = MockLineIo::new();
        io.expect_read_line().returning(move || {
            let next = input
                .lock()
                .map(|mut lines| lines.pop_front())
                .unwrap_or(None);
            async move { Ok(next) }.boxed()
        });
        let sink = Arc::clone(&written);
        io.expect_write_line().returning(move |line| {
            if let Ok(mut written) = sink.lock() {
                written.push(line);
            }
            async { Ok(()) }.boxed()
        });
        let server = Server::new(Arc::new(MockRemoteClient::new()), Vec::new());
        serve(&io, &server).await?;
        let written = written.lock().map(|w| w.clone()).unwrap_or_default();
        let replies: Vec<Value> = written
            .iter()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect();
        assert_eq!(replies.len(), 4);
        assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(replies[1]["result"]["tools"][0]["name"], "app_launch");
        assert_eq!(replies[2]["error"]["code"], -32700);
        assert_eq!(replies[3]["error"]["code"], -32601);
        Ok(())
    }

    #[tokio::test]
    async fn a_failing_write_ends_the_loop_with_the_error() {
        let mut io = MockLineIo::new();
        io.expect_read_line().returning(|| {
            async {
                Ok(Some(
                    r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.to_owned(),
                ))
            }
            .boxed()
        });
        io.expect_write_line()
            .times(1)
            .returning(|_| async { Err(io::ErrorKind::BrokenPipe.into()) }.boxed());
        let server = Server::new(Arc::new(MockRemoteClient::new()), Vec::new());
        let ended = serve(&io, &server).await;
        assert_eq!(ended.map_err(|e| e.kind()), Err(io::ErrorKind::BrokenPipe));
    }
}
