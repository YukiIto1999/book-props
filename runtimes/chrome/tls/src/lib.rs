use rustls::client::Resumption;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore};
use std::fmt::Display;
use std::io::{Cursor, Read, Write};
use std::sync::Arc;
use wasm_bindgen::prelude::*;

const BUFFER_LIMIT: usize = 64 * 1024;

/// The message JavaScript receives as the thrown string.
fn tls_error(error: impl Display) -> String {
    error.to_string()
}

#[wasm_bindgen]
pub struct VaultTrust {
    config: Arc<ClientConfig>,
    name: ServerName<'static>,
}

#[wasm_bindgen]
impl VaultTrust {
    #[wasm_bindgen(constructor)]
    pub fn new(anchor: Vec<u8>, name: String) -> Result<VaultTrust, String> {
        let mut roots = RootCertStore::empty();
        roots.add(CertificateDer::from(anchor)).map_err(tls_error)?;
        let mut config =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .map_err(tls_error)?
                .with_root_certificates(roots)
                .with_no_client_auth();
        config.resumption = Resumption::disabled();
        Ok(Self {
            config: Arc::new(config),
            name: ServerName::try_from(name).map_err(tls_error)?,
        })
    }

    pub fn connect(&self) -> Result<Channel, String> {
        let mut tls =
            ClientConnection::new(self.config.clone(), self.name.clone()).map_err(tls_error)?;
        tls.set_buffer_limit(Some(BUFFER_LIMIT));
        Ok(Channel(tls))
    }
}

#[wasm_bindgen]
pub struct Channel(ClientConnection);

#[wasm_bindgen]
impl Channel {
    pub fn drain(&mut self) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        while self.0.wants_write() {
            self.0.write_tls(&mut bytes).map_err(tls_error)?;
        }
        Ok(bytes)
    }

    pub fn receive(&mut self, records: &[u8]) -> Result<Vec<u8>, String> {
        let mut input = Cursor::new(records);
        let mut plaintext = Vec::new();
        while input.position() < records.len() as u64 {
            if self.0.read_tls(&mut input).map_err(tls_error)? == 0 {
                return Err(tls_error("Unexpected TLS EOF"));
            }
            let state = self.0.process_new_packets().map_err(tls_error)?;
            let start = plaintext.len();
            let end = start + state.plaintext_bytes_to_read();
            if end > BUFFER_LIMIT {
                return Err(tls_error("TLS plaintext limit exceeded"));
            }
            plaintext.resize(end, 0);
            self.0
                .reader()
                .read_exact(&mut plaintext[start..])
                .map_err(tls_error)?;
        }
        Ok(plaintext)
    }

    pub fn ready(&self) -> bool {
        !self.0.is_handshaking()
    }

    pub fn send(&mut self, plaintext: &[u8]) -> Result<(), String> {
        if !self.ready() {
            return Err(tls_error("TLS peer is not authenticated"));
        }
        self.0.writer().write_all(plaintext).map_err(tls_error)
    }
}

/// The channel against an in-memory vault. The anchor is a P-256 authority and the vault holds a
/// P-256 certificate for `vault.test` it issued, both made once with OpenSSL and valid for a
/// century.
#[cfg(test)]
mod tests {
    use super::{Channel, VaultTrust};
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    use rustls::{ServerConfig, ServerConnection};
    use std::io::{Read, Write};
    use std::sync::Arc;

    const ANCHOR: &[u8] = include_bytes!("../testdata/anchor.der");
    const VAULT: &[u8] = include_bytes!("../testdata/vault.der");
    const VAULT_KEY: &[u8] = include_bytes!("../testdata/vault-key.der");

    fn vault() -> ServerConnection {
        let config =
            ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .expect("TLS 1.3")
                .with_no_client_auth()
                .with_single_cert(
                    vec![CertificateDer::from(VAULT)],
                    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(VAULT_KEY)),
                )
                .expect("vault certificate");
        let mut vault = ServerConnection::new(Arc::new(config)).expect("vault");
        vault.set_buffer_limit(None);
        vault
    }

    fn records(vault: &mut ServerConnection) -> Vec<u8> {
        let mut bytes = Vec::new();
        while vault.wants_write() {
            vault.write_tls(&mut bytes).expect("vault records");
        }
        bytes
    }

    fn deliver(vault: &mut ServerConnection, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            vault.read_tls(&mut bytes).expect("vault reads");
            vault.process_new_packets().expect("vault accepts");
        }
    }

    fn channel(name: &str) -> Channel {
        VaultTrust::new(ANCHOR.to_vec(), name.to_owned())
            .expect("trust")
            .connect()
            .expect("channel")
    }

    /// A channel whose handshake with the vault finished.
    fn connected() -> (Channel, ServerConnection) {
        let mut channel = channel("vault.test");
        let mut vault = vault();
        deliver(&mut vault, &channel.drain().expect("hello"));
        assert_eq!(channel.receive(&records(&mut vault)), Ok(Vec::new()));
        deliver(&mut vault, &channel.drain().expect("finished"));
        (channel, vault)
    }

    fn reply(vault: &mut ServerConnection, plaintext: &[u8]) -> Vec<u8> {
        vault.writer().write_all(plaintext).expect("vault writes");
        records(vault)
    }

    #[test]
    fn a_channel_sends_only_after_the_vault_proves_its_name() {
        let mut channel = channel("vault.test");
        assert!(!channel.ready());
        assert_eq!(
            channel.send(b"early"),
            Err("TLS peer is not authenticated".to_owned())
        );
        let (mut channel, mut vault) = connected();
        assert!(channel.ready());
        assert_eq!(channel.send(b"request"), Ok(()));
        deliver(&mut vault, &channel.drain().expect("request records"));
        let mut request = Vec::new();
        vault.reader().read_to_end(&mut request).ok();
        assert_eq!(request, b"request");
        assert_eq!(
            channel.receive(&reply(&mut vault, b"reply")),
            Ok(b"reply".to_vec())
        );
        assert_eq!(channel.receive(&[]), Ok(Vec::new()));
    }

    #[test]
    fn a_vault_without_the_trusted_name_is_refused() {
        let mut channel = channel("other.test");
        let mut vault = vault();
        deliver(&mut vault, &channel.drain().expect("hello"));
        let refusal = channel.receive(&records(&mut vault)).expect_err("refused");
        assert!(refusal.starts_with("invalid peer certificate"), "{refusal}");
        assert!(!channel.ready());
        assert!(VaultTrust::new(b"not a certificate".to_vec(), "vault.test".to_owned()).is_err());
    }

    /// One receive holds at most 64 KiB of plaintext, the limit the runtime's reads are sized for.
    const LIMIT: usize = 65_536;

    #[test]
    fn one_receive_reads_up_to_the_limit_and_refuses_more() {
        let (mut channel, mut vault) = connected();
        let full = vec![7; LIMIT];
        assert_eq!(channel.receive(&reply(&mut vault, &full)), Ok(full));
        let (mut channel, mut vault) = connected();
        assert_eq!(
            channel.receive(&reply(&mut vault, &[7; LIMIT + 1])),
            Err("TLS plaintext limit exceeded".to_owned())
        );
    }
}
