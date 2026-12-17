//! Talking to `radar-cli serve`: one request at a time over a fresh connection. The server may be on this machine
//! or on another one of the same network (`serve --lan`, 主辅机分离); the HTTP is the same either way.
use serde::de::DeserializeOwned;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

/// Where the server is: a host name or address and its port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    pub port: u16,
}

/// What one request came back with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// A 200 and its body.
    Body(String),
    /// The server answered, but has nothing (204 or another status): no battle yet, or no such log.
    Empty,
    /// No server there: nothing listening, or no answer in time.
    Down,
}

impl Server {
    pub const DEFAULT_PORT: u16 = 5174;

    /// `192.168.1.20:5174`, `[::1]:5174`, `my-pc:5174`, or a bare port (`5174`) for this machine.
    pub fn parse(text: &str) -> Option<Server> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        match text.rsplit_once(':') {
            Some((host, port)) => Some(Server { host: host.trim_matches(['[', ']']).to_string(), port: port.trim().parse().ok()? }),
            None => Some(Server { host: "127.0.0.1".into(), port: text.parse().ok()? }),
        }
    }

    pub fn label(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    fn addr(&self) -> Option<SocketAddr> {
        (self.host.as_str(), self.port).to_socket_addrs().ok()?.next()
    }

    /// One GET, waited for at most `wait` for the answer.
    pub fn get_reply(&self, path: &str, wait: Duration) -> Reply {
        let Some(addr) = self.addr() else { return Reply::Down };
        let Ok(mut conn) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else { return Reply::Down };
        if conn.set_read_timeout(Some(wait)).is_err() {
            return Reply::Down;
        }
        let text = format!("GET {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", self.label());
        if conn.write_all(text.as_bytes()).is_err() {
            return Reply::Down;
        }
        let mut reply = String::new();
        if conn.read_to_string(&mut reply).is_err() {
            return Reply::Down;
        }
        let Some((head, body)) = reply.split_once("\r\n\r\n") else { return Reply::Down };
        if head.starts_with("HTTP/1.1 200") {
            Reply::Body(body.to_string())
        } else {
            Reply::Empty
        }
    }

    pub fn get(&self, path: &str) -> Reply {
        self.get_reply(path, Duration::from_secs(30))
    }

    pub fn json<T: DeserializeOwned>(&self, path: &str) -> Option<T> {
        match self.get(path) {
            Reply::Body(body) => serde_json::from_str(&body).ok(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn addresses_parse() {
        assert_eq!(Server::parse("192.168.1.20:5174"), Some(Server { host: "192.168.1.20".into(), port: 5174 }));
        assert_eq!(Server::parse(" 5175 "), Some(Server { host: "127.0.0.1".into(), port: 5175 }));
        assert_eq!(Server::parse("[::1]:5174"), Some(Server { host: "::1".into(), port: 5174 }));
        assert_eq!(Server::parse("desktop.local:5174").map(|s| s.label()), Some("desktop.local:5174".into()));
        assert_eq!(Server::parse(""), None);
        assert_eq!(Server::parse("nonsense"), None);
    }

    #[test]
    fn a_reply_is_a_body_nothing_or_no_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for conn in listener.incoming().take(2) {
                let mut conn = conn.unwrap();
                conn.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut buf = [0u8; 512];
                let n = conn.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                let answer = if request.starts_with("GET /battle") { "HTTP/1.1 200 OK\r\n\r\n{\"x\":1}" } else { "HTTP/1.1 204 No Content\r\n\r\n" };
                conn.write_all(answer.as_bytes()).unwrap();
            }
        });
        let server = Server { host: "127.0.0.1".into(), port };
        assert_eq!(server.get_reply("/battle", Duration::from_secs(2)), Reply::Body("{\"x\":1}".into()));
        assert_eq!(server.get_reply("/live", Duration::from_secs(2)), Reply::Empty);

        // nothing listening on that port: a server that went away, not a slow one
        let closed = TcpListener::bind("127.0.0.1:0").unwrap();
        let gone = closed.local_addr().unwrap().port();
        drop(closed);
        assert_eq!(Server { host: "127.0.0.1".into(), port: gone }.get_reply("/battle", Duration::from_secs(1)), Reply::Down);
    }
}
