//! Who somebody is. Everybody makes a key once and keeps it. A connection proves that he has it, so nobody needs an
//! account, and a password is only for coming in.

use rcgen::{CertificateParams, KeyPair, PKCS_ED25519};
use ring::{
    digest::{SHA256, digest},
    rand::{SecureRandom as _, SystemRandom},
};
use rustls::{
    DigitallySignedStruct, DistinguishedName, Error, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{
        CryptoProvider, GetRandomFailed, KeyProvider, SecureRandom, WebPkiSupportedAlgorithms,
        ring::{cipher_suite, kx_group, sign::any_supported_type},
        verify_tls13_signature,
    },
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime},
    server::danger::{ClientCertVerified, ClientCertVerifier},
    sign::SigningKey,
};
use std::{fmt, str::FromStr, sync::Arc};

/// The name of a key: a sum of the certificate that belongs to it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Identity([u8; 32]);

impl Identity {
    fn of(certificate: &[u8]) -> Self {
        let mut own = [0; 32];
        own.copy_from_slice(digest(&SHA256, certificate).as_ref());
        Self(own)
    }

    /// Of whoever has shown these certificates.
    pub(crate) fn shown(certificates: &[CertificateDer]) -> Option<Self> {
        certificates.first().map(|own| Self::of(own))
    }
}

impl fmt::Display for Identity {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for Identity {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Identity({self})")
    }
}

impl FromStr for Identity {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        if text.len() != 64 || !text.is_ascii() {
            return Err(());
        }
        let mut own = [0; 32];
        for (at, byte) in own.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[at * 2..at * 2 + 2], 16).map_err(|_| ())?;
        }
        Ok(Self(own))
    }
}

/// A key and its certificate. Whoever has the bytes can say that he is this one.
#[derive(Clone)]
pub struct Key {
    secret: Vec<u8>,
    certificate: Vec<u8>,
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Key({})", self.identity())
    }
}

/// How the bytes begin.
const MARK: &[u8] = b"openwarband key 1\n";

impl Key {
    /// A new one.
    pub fn new() -> Result<Self, rcgen::Error> {
        let pair = KeyPair::generate_for(&PKCS_ED25519)?;
        let own = CertificateParams::new(vec!["openwarband".to_owned()])?.self_signed(&pair)?;
        Ok(Self { secret: pair.serialize_der(), certificate: own.der().to_vec() })
    }

    pub fn identity(&self) -> Identity {
        Identity::of(&self.certificate)
    }

    /// What to keep in a file that only its owner can read.
    pub fn bytes(&self) -> Vec<u8> {
        let length = (self.secret.len() as u32).to_le_bytes();
        [MARK, &length, &self.secret, &self.certificate].concat()
    }

    pub fn read(bytes: &[u8]) -> Option<Self> {
        let (length, rest) = bytes.strip_prefix(MARK)?.split_first_chunk::<4>()?;
        let (secret, certificate) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
        let own = Self { secret: secret.to_vec(), certificate: certificate.to_vec() };
        // Something that is no key at all would only fail at the first connection.
        KeyPair::try_from(secret).ok().map(|_| own)
    }

    pub(crate) fn chain(&self) -> (Vec<CertificateDer<'static>>, PrivateKeyDer<'static>) {
        let secret = PrivatePkcs8KeyDer::from(self.secret.clone());
        (vec![CertificateDer::from(self.certificate.clone())], secret.into())
    }
}

#[cfg(test)]
impl Key {
    pub(crate) fn signs(&self) -> Arc<dyn SigningKey> {
        any_supported_type(&self.chain().1).unwrap()
    }
}

/// Both sides have to speak the same version. It gets the next number whenever a message is written in another way;
/// a test notices that.
const PROTOCOL: &[u8] = b"openwarband/9";

/// What connections are encrypted with. Both sides are this program, so one choice of each kind will do, and
/// QUIC asks for the first of the two ciphers.
fn provider() -> CryptoProvider {
    CryptoProvider {
        cipher_suites: vec![
            cipher_suite::TLS13_AES_128_GCM_SHA256,
            cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
        ],
        kx_groups: vec![kx_group::X25519],
        signature_verification_algorithms: SIGNATURES,
        secure_random: &Ring,
        key_provider: &Ring,
    }
}

/// Every [`Key`] is of this kind.
const SIGNATURES: WebPkiSupportedAlgorithms = WebPkiSupportedAlgorithms {
    all: &[webpki::ring::ED25519],
    mapping: &[(SignatureScheme::ED25519, &[webpki::ring::ED25519])],
};

#[derive(Debug)]
struct Ring;

impl SecureRandom for Ring {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), GetRandomFailed> {
        SystemRandom::new().fill(bytes).map_err(|_| GetRandomFailed)
    }
}

impl KeyProvider for Ring {
    fn load_private_key(&self, key: PrivateKeyDer<'static>) -> Result<Arc<dyn SigningKey>, Error> {
        any_supported_type(&key)
    }
}

pub(crate) fn server(key: &Key) -> Result<rustls::ServerConfig, Error> {
    let provider = Arc::new(provider());
    let (chain, secret) = key.chain();
    let mut config = rustls::ServerConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_client_cert_verifier(Arc::new(Anybody(provider)))
        .with_single_cert(chain, secret)?;
    config.alpn_protocols = vec![PROTOCOL.to_vec()];
    Ok(config)
}

pub(crate) fn client(key: &Key) -> Result<rustls::ClientConfig, Error> {
    let provider = Arc::new(provider());
    let (chain, secret) = key.chain();
    let mut config = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Anybody(provider)))
        .with_client_auth_cert(chain, secret)?;
    config.alpn_protocols = vec![PROTOCOL.to_vec()];
    Ok(config)
}

/// Lets everybody in who has the key to his certificate. Who that is, and whether he is welcome, is asked behind
/// that by [`Identity`].
#[derive(Debug)]
struct Anybody(Arc<CryptoProvider>);

impl Anybody {
    fn signed(
        &self,
        message: &[u8],
        certificate: &CertificateDer,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        let known = &self.0.signature_verification_algorithms;
        verify_tls13_signature(message, certificate, signature, known)
    }

    fn schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// Nobody speaks an older version.
fn too_old<T>() -> Result<T, Error> {
    Err(Error::General("only TLS 1.3 is spoken".into()))
}

impl ServerCertVerifier for Anybody {
    fn verify_server_cert(
        &self,
        _: &CertificateDer,
        _: &[CertificateDer],
        _: &ServerName,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        too_old()
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.signed(message, certificate, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.schemes()
    }
}

impl ClientCertVerifier for Anybody {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _: &CertificateDer,
        _: &[CertificateDer],
        _: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        too_old()
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.signed(message, certificate, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_can_be_kept_and_read_again() {
        let key = Key::new().unwrap();
        let read = Key::read(&key.bytes()).unwrap();
        assert_eq!(read.identity(), key.identity());
        assert_eq!(key.identity().to_string().parse(), Ok(key.identity()));
        assert_ne!(key.identity(), Key::new().unwrap().identity());
        for broken in [&b""[..], MARK, &key.bytes()[..60], &key.bytes()[1..]] {
            assert!(Key::read(broken).is_none());
        }
        // The secret is not shown by accident.
        assert!(!format!("{key:?}").contains("secret"));
    }
}
