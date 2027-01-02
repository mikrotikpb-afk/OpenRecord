//! Files and servers as the checks before a stream look at them (ADR-0475).

use std::net::{TcpStream, ToSocketAddrs as _};
use std::path::Path;
use std::time::{Duration, Instant};

use openrecord_application::ports::live_probe::LiveProbe;

/// Asks the system. The name of a server is looked up by the system, which
/// has its own limit of time; `wait` is for the connections.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemLiveProbe;

impl LiveProbe for SystemLiveProbe {
    fn is_file(&self, file: &Path) -> bool {
        file.is_file()
    }

    fn answers(&self, host: &str, port: u16, wait: Duration) -> bool {
        let Ok(addresses) = (host, port).to_socket_addrs() else {
            return false;
        };
        let until = Instant::now() + wait;
        for address in addresses {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            if TcpStream::connect_timeout(&address, left).is_ok() {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn a_server_answers_until_it_is_closed() {
        let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = server.local_addr().unwrap().port();
        let wait = Duration::from_secs(3);
        assert!(SystemLiveProbe.answers("127.0.0.1", port, wait));
        drop(server);
        assert!(!SystemLiveProbe.answers("127.0.0.1", port, wait));
    }
}
