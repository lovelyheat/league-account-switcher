//! HTTPS to Riot Client's and League Client's local APIs. Both serve 127.0.0.1 with a certificate
//! from Riot's own "LoL Game Engineering Certificate Authority", which Windows doesn't trust. This
//! trusts that root alone, still checks the certificate names 127.0.0.1, and refuses every other
//! host, so it can't be pointed at the internet.

use std::io::{self, Read, Write};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rune_http::{Client, ClientConfig, IoStream, ProxyConfig, TlsConnector};
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConnection, RootCertStore, StreamOwned};

/// `riotgames.pem` from https://static.developer.riotgames.com/docs/lol/riotgames.pem, as DER.
/// The PEM's SHA-256 was da884275737f024b33c93ae5d28bdb002768a3cb73752ab40254a32218193521.
const RIOT_ROOT: &[u8] = include_bytes!("../../assets/certs/riotgames.der");
pub const HOST: &str = "127.0.0.1";
const TIMEOUT: Duration = Duration::from_secs(4);

fn config() -> Result<Arc<rustls::ClientConfig>, String> {
    static CONFIG: OnceLock<Result<Arc<rustls::ClientConfig>, String>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let mut roots = RootCertStore::empty();
            roots.add(CertificateDer::from(RIOT_ROOT)).map_err(|e| format!("Riot's root certificate: {e}"))?;
            // Deprecated only for lacking post-quantum key exchange, which a loopback connection
            // doesn't need; ring also builds without aws-lc-rs's CMake and NASM.
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map_err(|e| e.to_string())?
                .with_root_certificates(roots)
                .with_no_client_auth();
            Ok(Arc::new(config))
        })
        .clone()
}

/// A client for the local APIs: no proxy, short timeouts, Riot's root only.
pub fn local_client() -> Client {
    let config = ClientConfig::new()
        .proxy(ProxyConfig::None)
        .connect_timeout(Some(TIMEOUT))
        .header_timeout(Some(TIMEOUT))
        .timeout(Some(TIMEOUT));
    Client::with_config(config).with_tls(Arc::new(RiotLocal))
}

struct RiotLocal;

impl TlsConnector for RiotLocal {
    fn connect(&self, host: &str, stream: Box<dyn IoStream>) -> rune_http::Result<Box<dyn IoStream>> {
        let tls = |e: String| rune_http::Error::Tls(e);
        if host != HOST {
            return Err(tls(format!("{host} isn't a local Riot client")));
        }
        let name = ServerName::try_from(host.to_owned()).map_err(|e| tls(e.to_string()))?;
        let conn = ClientConnection::new(config().map_err(tls)?, name).map_err(|e| tls(e.to_string()))?;
        let mut stream = StreamOwned::new(conn, stream);
        while stream.conn.is_handshaking() {
            stream.conn.complete_io(&mut stream.sock).map_err(|e| match e.kind() {
                io::ErrorKind::InvalidData => tls(e.to_string()),
                _ => rune_http::Error::from(e),
            })?;
        }
        Ok(Box::new(Tls(stream)))
    }
}

struct Tls(StreamOwned<ClientConnection, Box<dyn IoStream>>);

impl Read for Tls {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

impl Write for Tls {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl IoStream for Tls {
    fn set_read_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        self.0.sock.set_read_timeout(timeout)
    }

    fn set_write_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        self.0.sock.set_write_timeout(timeout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riots_root_loads() {
        config().expect("the bundled root is a usable trust anchor");
    }

    #[test]
    fn other_hosts_are_refused_before_any_traffic() {
        struct Never;
        impl Read for Never {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                panic!("no bytes may be read for a refused host")
            }
        }
        impl Write for Never {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                panic!("no bytes may be sent to a refused host")
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        impl IoStream for Never {
            fn set_read_timeout(&mut self, _: Option<Duration>) -> io::Result<()> {
                Ok(())
            }
            fn set_write_timeout(&mut self, _: Option<Duration>) -> io::Result<()> {
                Ok(())
            }
        }
        for host in ["localhost", "example.com", "127.0.0.2"] {
            let err = RiotLocal.connect(host, Box::new(Never)).err().expect("refused");
            assert!(err.is_tls(), "{host}: {err}");
        }
    }
}
