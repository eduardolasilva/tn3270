//! TLS de ponta a ponta com certificado autoassinado.

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tn3270_core::session::{Session, SessionOptions, SessionState};

fn server_config() -> Arc<ServerConfig> {
    let cert = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let der = CertificateDer::from(cert.cert.der().to_vec());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()));
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Arc::new(
        ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![der], key)
            .unwrap(),
    )
}

fn run(allow_untrusted: bool) -> (Session, std::thread::JoinHandle<Option<Vec<u8>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let config = server_config();
    let server = std::thread::spawn(move || {
        let (sock, _) = listener.accept().unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut tls = StreamOwned::new(ServerConnection::new(config).unwrap(), sock);
        tls.write_all(&[255, 253, 40]).ok()?; // IAC DO TN3270E
        let mut buf = [0u8; 3];
        tls.read_exact(&mut buf).ok()?;
        Some(buf.to_vec())
    });
    let session = Session::start(
        SessionOptions { host: "localhost".into(), port, use_tls: true, allow_untrusted, keepalive: Duration::ZERO, ..Default::default() },
        Arc::new(|_| {}),
    );
    (session, server)
}

#[test]
fn self_signed_accepted_when_allowed() {
    let (session, server) = run(true);
    // O cliente completou o handshake e respondeu cifrado: IAC WILL TN3270E
    assert_eq!(server.join().unwrap(), Some(vec![255, 251, 40]));
    session.disconnect();
}

#[test]
fn self_signed_rejected_by_default() {
    let (session, server) = run(false);
    let deadline = Instant::now() + Duration::from_secs(10);
    while session.state() != SessionState::Disconnected {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
    }
    let reason = session.disconnect_reason().unwrap_or_default();
    assert!(reason.contains("TLS"), "{reason}");
    assert_eq!(server.join().unwrap(), None);
}
