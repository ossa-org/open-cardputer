//! TLS 1.3 with rustls. The chain is not what decides: the leaf is hashed, and the client compares
//! the hash with the list that the home signed. The signature of the handshake is still checked, so
//! the peer holds the key of the leaf it showed. Whether the platform roots trust the chain for the
//! name is recorded for the client.

use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use open_cardputer_home::ports::{Connection, Dial, Within};
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, ring, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme,
    StreamOwned,
};
use sha2::{Digest, Sha256};

#[derive(Debug)]
struct Recorder {
    roots: Arc<WebPkiServerVerifier>,
    provider: Arc<CryptoProvider>,
    trusted: Arc<AtomicBool>,
}

impl ServerCertVerifier for Recorder {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        rest: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let trusted = self
            .roots
            .verify_server_cert(leaf, rest, name, ocsp, now)
            .is_ok();
        self.trusted.store(trusted, Ordering::SeqCst);
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        leaf: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            leaf,
            signed,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        leaf: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            leaf,
            signed,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Dials with rustls, TLS 1.3 only.
#[derive(Debug)]
pub struct Rustls {
    provider: Arc<CryptoProvider>,
    roots: Arc<WebPkiServerVerifier>,
}

impl Rustls {
    #[allow(deprecated)]
    pub fn new() -> Self {
        let provider = Arc::new(ring::default_provider());
        let store = RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let roots =
            WebPkiServerVerifier::builder_with_provider(Arc::new(store), Arc::clone(&provider))
                .build()
                .expect("the built-in roots are fine");
        Self { provider, roots }
    }
}

impl Default for Rustls {
    fn default() -> Self {
        Self::new()
    }
}

struct Tls {
    stream: StreamOwned<ClientConnection, TcpStream>,
    leaf: [u8; 32],
    trusted: bool,
}

impl Read for Tls {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        match self.stream.read(bytes) {
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Ok(0),
            other => other,
        }
    }
}

impl Write for Tls {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

impl Connection for Tls {
    fn leaf(&self) -> [u8; 32] {
        self.leaf
    }

    fn trusted(&self) -> bool {
        self.trusted
    }

    fn limit(&mut self, wait: Duration) -> io::Result<()> {
        self.stream.sock.set_read_timeout(Some(wait))?;
        self.stream.sock.set_write_timeout(Some(wait))
    }
}

impl Dial for Rustls {
    fn connect(&self, host: &str, port: u16, within: Within) -> io::Result<Box<dyn Connection>> {
        let address = (host, port)
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no address"))?;
        let socket = TcpStream::connect_timeout(&address, within.reach)?;
        socket.set_nodelay(true)?;
        socket.set_read_timeout(Some(within.all))?;
        socket.set_write_timeout(Some(within.all))?;
        let trusted = Arc::new(AtomicBool::new(false));
        let config = ClientConfig::builder_with_provider(Arc::clone(&self.provider))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(io::Error::other)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Recorder {
                roots: Arc::clone(&self.roots),
                provider: Arc::clone(&self.provider),
                trusted: Arc::clone(&trusted),
            }))
            .with_no_client_auth();
        let name = ServerName::try_from(host.to_owned())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "name"))?;
        let mut connection =
            ClientConnection::new(Arc::new(config), name).map_err(io::Error::other)?;
        let mut socket = socket;
        while connection.is_handshaking() {
            connection.complete_io(&mut socket)?;
        }
        let leaf = connection
            .peer_certificates()
            .and_then(<[_]>::first)
            .map(|der| Sha256::digest(der.as_ref()).into())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no certificate"))?;
        Ok(Box::new(Tls {
            stream: StreamOwned::new(connection, socket),
            leaf,
            trusted: trusted.load(Ordering::SeqCst),
        }))
    }
}
