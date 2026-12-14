//! Certificate pinning: a self-signed certificate is accepted only if the SHA-256 of the
//! leaf certificate matches the configured fingerprint (trust on first use is done by the UI).

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Uppercase hex only: "aa:bb-cc" -> "AABBCC".
pub fn normalize_fingerprint(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_hexdigit()).map(|c| c.to_ascii_uppercase()).collect()
}

pub fn fingerprints_match(a: &str, b: &str) -> bool {
    let (a, b) = (normalize_fingerprint(a), normalize_fingerprint(b));
    !a.is_empty() && a == b
}

/// "AA:BB:..." SHA-256 of a DER certificate.
pub fn format_fingerprint(der: &[u8]) -> String {
    Sha256::digest(der).iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

#[derive(Debug)]
pub struct PinVerifier {
    /// `None` = capture mode: accept anything and just remember the fingerprint.
    expected: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
    mismatch: Arc<AtomicBool>,
    algs: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let fp = format_fingerprint(end_entity.as_ref());
        *self.seen.lock().unwrap() = Some(fp.clone());
        match &self.expected {
            None => Ok(ServerCertVerified::assertion()),
            Some(exp) if fingerprints_match(exp, &fp) => Ok(ServerCertVerified::assertion()),
            Some(_) => {
                self.mismatch.store(true, Ordering::SeqCst);
                Err(rustls::Error::General("certificate fingerprint mismatch".into()))
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

/// HTTP client plus the handles to read what the handshake saw.
pub struct PinnedClient {
    pub http: reqwest::Client,
    pub seen: Arc<Mutex<Option<String>>>,
    pub mismatch: Arc<AtomicBool>,
}

impl PinnedClient {
    pub fn seen(&self) -> Option<String> {
        self.seen.lock().unwrap().clone()
    }
    pub fn mismatch(&self) -> bool {
        self.mismatch.load(Ordering::SeqCst)
    }
}

#[allow(deprecated)] // ring provider: no post-quantum key exchange needed to talk to Proxmox
pub fn pinned_client(expected: Option<String>, timeout: Duration) -> Result<PinnedClient, String> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let seen = Arc::new(Mutex::new(None));
    let mismatch = Arc::new(AtomicBool::new(false));
    let verifier = PinVerifier {
        expected,
        seen: seen.clone(),
        mismatch: mismatch.clone(),
        algs: provider.signature_verification_algorithms,
    };
    let cfg = ClientConfig::builder_with_provider(provider as Arc<CryptoProvider>)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    let http = reqwest::Client::builder()
        .use_preconfigured_tls(cfg)
        .redirect(reqwest::redirect::Policy::none()) // a redirect would send the API token to another host
        .timeout(timeout)
        .connect_timeout(timeout)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(PinnedClient { http, seen, mismatch })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalisation_ignores_case_and_separators() {
        assert_eq!(normalize_fingerprint("aa:BB:0c"), "AABB0C");
        assert_eq!(normalize_fingerprint(" AA-bb 0C\n"), "AABB0C");
        assert!(fingerprints_match("aa:bb:cc", "AA:BB:CC"));
        assert!(fingerprints_match("AABBCC", "aa:bb:cc"));
        assert!(!fingerprints_match("aa:bb:cc", "aa:bb:cd"));
        assert!(!fingerprints_match("", ""), "an empty fingerprint never matches");
    }

    #[test]
    fn sha256_format() {
        // SHA-256("abc")
        assert_eq!(
            format_fingerprint(b"abc"),
            "BA:78:16:BF:8F:01:CF:EA:41:41:40:DE:5D:AE:22:23:B0:03:61:A3:96:17:7A:9C:B4:10:FF:61:F2:00:15:AD"
        );
    }

    fn verify(expected: Option<&str>, der: &[u8]) -> (bool, Option<String>, bool) {
        let c = pinned_client(expected.map(String::from), Duration::from_secs(1)).unwrap();
        // Rebuild a verifier sharing the same handles.
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let v = PinVerifier {
            expected: expected.map(String::from),
            seen: c.seen.clone(),
            mismatch: c.mismatch.clone(),
            algs: provider.signature_verification_algorithms,
        };
        let name = ServerName::try_from("192.168.1.10").unwrap();
        let ok = v
            .verify_server_cert(&CertificateDer::from(der.to_vec()), &[], &name, &[], UnixTime::now())
            .is_ok();
        (ok, c.seen(), c.mismatch())
    }

    #[test]
    fn verifier_pins_and_captures() {
        let fp = format_fingerprint(b"fake-der");
        let (ok, seen, mm) = verify(Some(&fp.to_lowercase().replace(':', "")), b"fake-der");
        assert!(ok && !mm && seen.as_deref() == Some(fp.as_str()));
        let (ok, _, mm) = verify(Some("AA:BB"), b"fake-der");
        assert!(!ok && mm);
        let (ok, seen, mm) = verify(None, b"other");
        assert!(ok && !mm && seen.is_some());
    }

    /// Manual test against a local TLS server:
    ///   openssl req -x509 -newkey rsa:2048 -nodes -keyout k.pem -out c.pem -days 2 -subj /CN=test
    ///   openssl s_server -www -accept 18443 -cert c.pem -key k.pem &
    ///   PIN_TEST_ADDR=127.0.0.1:18443 cargo test live_pin -- --ignored
    #[tokio::test]
    #[ignore]
    async fn live_pin() {
        let addr = std::env::var("PIN_TEST_ADDR").expect("PIN_TEST_ADDR");
        let url = format!("https://{addr}/");
        let capture = pinned_client(None, Duration::from_secs(3)).unwrap();
        let _ = capture.http.get(&url).send().await;
        let fp = capture.seen().expect("fingerprint captured");
        println!("captured {fp}");
        let good = pinned_client(Some(fp.to_lowercase()), Duration::from_secs(3)).unwrap();
        assert!(good.http.get(&url).send().await.is_ok(), "matching fingerprint must connect");
        let bad = pinned_client(Some("00:11:22".into()), Duration::from_secs(3)).unwrap();
        assert!(bad.http.get(&url).send().await.is_err(), "wrong fingerprint must fail");
        assert!(bad.mismatch());
    }
}
