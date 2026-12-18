//! Talking to `radar-cli serve`: one request at a time over a fresh connection. The server may be on this machine
//! or on another one of the same network (`serve --lan`, 主辅机分离); the HTTP is the same either way.
use serde::de::DeserializeOwned;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

/// The datagram `serve` answers (UDP, its HTTP port): `{"app": "potato-radar", "port": …, "name": …}` comes back.
pub const DISCOVER: &[u8] = b"POTATO-RADAR?";

/// A `serve` found on the local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundHost {
    pub server: Server,
    /// This machine's name, as the server told it; empty when it has none.
    pub name: String,
}

/// Asks the local network (broadcast) and this machine for `serve` hosts, waiting up to `wait` for answers.
pub fn discover() -> Vec<FoundHost> {
    discover_on(Server::DEFAULT_PORT, Duration::from_millis(1200))
}

fn discover_on(port: u16, wait: Duration) -> Vec<FoundHost> {
    let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else { return Vec::new() };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(150)));
    for target in [SocketAddr::from(([255, 255, 255, 255], port)), SocketAddr::from(([127, 0, 0, 1], port))] {
        let _ = socket.send_to(DISCOVER, target);
    }
    let mut found: Vec<FoundHost> = Vec::new();
    let mut buf = [0u8; 512];
    let started = Instant::now();
    while started.elapsed() < wait {
        let Ok((n, from)) = socket.recv_from(&mut buf) else { continue };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&buf[..n]) else { continue };
        if v["app"].as_str() != Some("potato-radar") {
            continue;
        }
        let server = Server { host: from.ip().to_string(), port: v["port"].as_u64().unwrap_or(port as u64) as u16 };
        if found.iter().any(|f| f.server == server) {
            continue;
        }
        found.push(FoundHost { server, name: v["name"].as_str().unwrap_or_default().to_string() });
    }
    found
}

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
        // any HTTP version answers alike: the server speaks 1.1, other local servers may speak 1.0
        let status = head.split_whitespace().nth(1).and_then(|s| s.parse::<u16>().ok());
        if status == Some(200) {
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
    fn discovery_finds_a_server_that_answers() {
        let responder = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = responder.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let mut buf = [0u8; 64];
            while let Ok((n, from)) = responder.recv_from(&mut buf) {
                if &buf[..n] == DISCOVER {
                    let reply = format!(r#"{{"app":"potato-radar","port":{port},"name":"Test PC"}}"#);
                    let _ = responder.send_to(reply.as_bytes(), from);
                }
            }
        });
        let found = discover_on(port, Duration::from_millis(600));
        assert_eq!(found, vec![FoundHost { server: Server { host: "127.0.0.1".into(), port }, name: "Test PC".into() }]);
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
