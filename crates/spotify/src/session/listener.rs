//! The single-request HTTP listener on the loopback redirect address.
//!
//! Binding is separate from waiting so that sign-in can report `AddressInUse` before the
//! browser is opened. Dropping the listener, or the future of [`Listener::receive`],
//! closes the socket and frees the port.

use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;

use encore_core::shared::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

use super::callback::{Callback, parse_callback};

/// The address of the redirect URI registered with Spotify, `http://127.0.0.1:8898/callback`.
pub(crate) const REDIRECT_ADDRESS: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 8898));

/// Largest request head read from one connection; the request line comes first.
const MAX_HEAD: usize = 8 * 1024;

const RETURN_PAGE: &str = "<!DOCTYPE html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title>Encore</title></head>\n<body><p>You can close this tab and return to Encore.</p></body>\n</html>\n";

const NOT_FOUND_PAGE: &str = "Not found\n";

/// A bound loopback socket waiting for the browser's redirect.
pub(crate) struct Listener {
    socket: TcpListener,
}

impl Listener {
    /// Binds `address`; reports [`Error::AddressInUse`] when another program holds it.
    pub(crate) async fn bind(address: SocketAddr) -> Result<Self, Error> {
        match TcpListener::bind(address).await {
            Ok(socket) => Ok(Self { socket }),
            Err(error) if error.kind() == ErrorKind::AddrInUse => Err(Error::AddressInUse),
            Err(_) => Err(Error::Other),
        }
    }

    pub(crate) fn local_addr(&self) -> SocketAddr {
        self.socket
            .local_addr()
            .expect("a bound TCP listener has a local address")
    }

    /// Waits for the one request on the callback path, answers it with the
    /// "return to Encore" page and returns what it carried. Other requests get a 404 and
    /// the wait goes on. Connections are served concurrently, so a connection that never
    /// sends anything does not hold up the callback. The socket is closed on return.
    pub(crate) async fn receive(self, expected_state: &str) -> Result<Callback, Error> {
        let expected_state: Arc<str> = Arc::from(expected_state);
        let mut connections = JoinSet::new();
        loop {
            tokio::select! {
                accepted = self.socket.accept() => {
                    let (stream, _) = accepted.map_err(|_| Error::Other)?;
                    connections.spawn(serve(stream, Arc::clone(&expected_state)));
                }
                Some(served) = connections.join_next() => {
                    if let Ok(Some(callback)) = served {
                        return Ok(callback);
                    }
                }
            }
        }
    }
}

/// Reads one request, answers it, and returns the callback it carried, if any.
async fn serve(mut stream: TcpStream, expected_state: Arc<str>) -> Option<Callback> {
    let head = read_head(&mut stream).await?;
    let request_line = head.lines().next().unwrap_or_default();
    let callback = parse_callback(request_line, &expected_state);
    let response = match callback {
        Callback::Unrelated => response("404 Not Found", "text/plain", NOT_FOUND_PAGE),
        _ => response("200 OK", "text/html", RETURN_PAGE),
    };
    stream.write_all(response.as_bytes()).await.ok()?;
    stream.shutdown().await.ok()?;
    match callback {
        Callback::Unrelated => None,
        callback => Some(callback),
    }
}

/// Reads until the blank line that ends the request head, the size limit, or the end of
/// the stream. Reading the whole head before answering keeps the close graceful.
async fn read_head(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::with_capacity(1024);
    let mut chunk = [0; 1024];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") && head.len() < MAX_HEAD {
        let read = stream.read(&mut chunk).await.ok()?;
        if read == 0 {
            break;
        }
        head.extend_from_slice(&chunk[..read]);
    }
    Some(String::from_utf8_lossy(&head).into_owned())
}

fn response(status: &str, content_type: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::callback::Callback;
    use encore_core::shared::Error;
    use std::net::SocketAddr;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    const STATE: &str = "s7AtE";

    fn ephemeral() -> SocketAddr {
        "127.0.0.1:0".parse().unwrap()
    }

    /// Sends one raw request and returns the whole response, read until the server closes.
    async fn send(addr: SocketAddr, request_line: &str) -> String {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        let request = format!("{request_line}\r\nHost: {addr}\r\nAccept: text/html\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        response
    }

    #[test]
    fn the_production_address_is_the_registered_redirect_uri() {
        assert_eq!(REDIRECT_ADDRESS.to_string(), "127.0.0.1:8898");
    }

    #[tokio::test]
    async fn delivers_the_parsed_callback() {
        let listener = Listener::bind(ephemeral()).await.unwrap();
        let addr = listener.local_addr();
        let waiting = tokio::spawn(async move { listener.receive(STATE).await });

        send(addr, "GET /callback?code=abc&state=s7AtE HTTP/1.1").await;

        assert_eq!(waiting.await.unwrap(), Ok(Callback::Code("abc".to_owned())));
    }

    #[tokio::test]
    async fn delivers_an_error_parameter_and_a_state_mismatch() {
        let listener = Listener::bind(ephemeral()).await.unwrap();
        let addr = listener.local_addr();
        let waiting = tokio::spawn(async move { listener.receive(STATE).await });
        send(
            addr,
            "GET /callback?error=access_denied&state=s7AtE HTTP/1.1",
        )
        .await;
        assert_eq!(
            waiting.await.unwrap(),
            Ok(Callback::Error("access_denied".to_owned()))
        );

        let listener = Listener::bind(ephemeral()).await.unwrap();
        let addr = listener.local_addr();
        let waiting = tokio::spawn(async move { listener.receive(STATE).await });
        send(addr, "GET /callback?code=abc&state=forged HTTP/1.1").await;
        assert_eq!(waiting.await.unwrap(), Ok(Callback::StateMismatch));
    }

    #[tokio::test]
    async fn answers_with_the_return_to_encore_page() {
        let listener = Listener::bind(ephemeral()).await.unwrap();
        let addr = listener.local_addr();
        let waiting = tokio::spawn(async move { listener.receive(STATE).await });

        let response = send(addr, "GET /callback?code=abc&state=s7AtE HTTP/1.1").await;
        waiting.await.unwrap().unwrap();

        assert!(response.starts_with("HTTP/1.1 200 OK\r\n"), "{response}");
        let (head, body) = response.split_once("\r\n\r\n").unwrap();
        assert!(
            head.contains("Content-Type: text/html; charset=utf-8"),
            "{head}"
        );
        assert!(head.contains("Connection: close"), "{head}");
        assert!(
            head.contains(&format!("Content-Length: {}", body.len())),
            "{head}"
        );
        assert!(body.contains("return to Encore"), "{body}");
    }

    #[tokio::test]
    async fn ignores_unrelated_requests_and_keeps_waiting() {
        let listener = Listener::bind(ephemeral()).await.unwrap();
        let addr = listener.local_addr();
        let waiting = tokio::spawn(async move { listener.receive(STATE).await });

        let response = send(addr, "GET /favicon.ico HTTP/1.1").await;
        assert!(
            response.starts_with("HTTP/1.1 404 Not Found\r\n"),
            "{response}"
        );
        assert!(!waiting.is_finished());

        send(addr, "GET /callback?code=abc&state=s7AtE HTTP/1.1").await;
        assert_eq!(waiting.await.unwrap(), Ok(Callback::Code("abc".to_owned())));
    }

    #[tokio::test]
    async fn an_idle_connection_does_not_block_the_callback() {
        let listener = Listener::bind(ephemeral()).await.unwrap();
        let addr = listener.local_addr();
        let waiting = tokio::spawn(async move { listener.receive(STATE).await });

        // Browsers open speculative connections that may never send a request.
        let _idle = TcpStream::connect(addr).await.unwrap();
        send(addr, "GET /callback?code=abc&state=s7AtE HTTP/1.1").await;

        let received = tokio::time::timeout(std::time::Duration::from_secs(5), waiting).await;
        assert_eq!(
            received.expect("blocked by the idle connection").unwrap(),
            Ok(Callback::Code("abc".to_owned()))
        );
    }

    #[tokio::test]
    async fn reports_address_in_use_when_the_port_is_taken() {
        let taken = std::net::TcpListener::bind(ephemeral()).unwrap();
        let addr = taken.local_addr().unwrap();

        let result = Listener::bind(addr).await;

        assert_eq!(result.err(), Some(Error::AddressInUse));
    }

    #[tokio::test]
    async fn frees_the_port_when_cancelled() {
        let listener = Listener::bind(ephemeral()).await.unwrap();
        let addr = listener.local_addr();
        let waiting = tokio::spawn(async move { listener.receive(STATE).await });
        tokio::task::yield_now().await;

        waiting.abort();
        assert!(waiting.await.unwrap_err().is_cancelled());

        let again = Listener::bind(addr).await;
        assert!(again.is_ok(), "port still held: {:?}", again.err());
    }

    #[tokio::test]
    async fn frees_the_port_once_the_callback_is_received() {
        let listener = Listener::bind(ephemeral()).await.unwrap();
        let addr = listener.local_addr();
        let waiting = tokio::spawn(async move { listener.receive(STATE).await });
        send(addr, "GET /callback?code=abc&state=s7AtE HTTP/1.1").await;
        waiting.await.unwrap().unwrap();

        assert!(TcpStream::connect(addr).await.is_err());
    }
}
