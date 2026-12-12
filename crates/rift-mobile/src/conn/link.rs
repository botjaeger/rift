//! What the app hands the core: a connection's config (JSON), a pairing
//! link read into its parts, and a fresh device key.

use rift_remote::registry::{decode_key, encode_key};
use rift_remote::transport::{self, KEY_LEN};
use serde::{Deserialize, Serialize};

use super::client::{HelloInfo, Options};

/// A connection's config as the app sends it (`rift_conn_new`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    /// `host:port`, tried in order.
    pub addresses: Vec<String>,
    #[serde(default)]
    pub relay: Option<String>,
    #[serde(default)]
    pub prefer_relay: bool,
    /// This device's private key, base64url.
    pub identity: String,
    /// The gateway's public key pinned at pairing, base64url.
    pub gateway_key: String,
    pub hello: Hello,
    #[serde(default = "yes")]
    pub retry: bool,
}

#[derive(Debug, Deserialize)]
pub struct Hello {
    pub name: String,
    pub platform: String,
    #[serde(default)]
    pub pair: Option<String>,
}

fn yes() -> bool {
    true
}

impl Config {
    pub fn parse(json: &str) -> Result<Config, String> {
        serde_json::from_str(json).map_err(|e| e.to_string())
    }

    /// The client's options, jitter from the OS RNG.
    pub fn options(self) -> Result<Options, String> {
        let identity = decode_key(&self.identity).ok_or("identity is not a 32-byte key")?;
        let gateway_key = decode_key(&self.gateway_key).ok_or("gatewayKey is not a 32-byte key")?;
        if self.addresses.is_empty() {
            return Err("no gateway address".into());
        }
        Ok(Options {
            addresses: self.addresses,
            relay: self.relay.filter(|r| !r.is_empty()),
            prefer_relay: self.prefer_relay,
            identity,
            gateway_key,
            hello: HelloInfo {
                name: self.hello.name,
                platform: self.hello.platform,
                pair: self.hello.pair,
                started: None,
            },
            random: Box::new(random_unit),
            retry: self.retry,
        })
    }
}

/// A uniform value in 0..=1 from the OS RNG (backoff jitter).
pub fn random_unit() -> f64 {
    let b = transport::random_bytes::<8>().unwrap_or([0x80; 8]);
    (u64::from_le_bytes(b) >> 11) as f64 / (1u64 << 53) as f64
}

/// A new device key pair, base64url.
#[derive(Debug, Serialize)]
pub struct Identity {
    pub private: String,
    pub public: String,
}

pub fn new_identity() -> Option<Identity> {
    let private = transport::generate_private_key().ok()?;
    Some(Identity {
        public: encode_key(&transport::public_key(&private)),
        private: encode_key(&private),
    })
}

/// A `rift-remote://pair?…` link's parts.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PairLink {
    pub addresses: Vec<String>,
    /// The gateway's public key, base64url.
    pub key: String,
    /// The one-time pairing secret.
    pub secret: String,
    pub name: String,
    pub permission: String,
    pub relay: Option<String>,
}

/// Reads a pairing link (the desktop's `remote pair`); None when it is not
/// one or its key is not 32 bytes.
pub fn parse_pair_link(link: &str) -> Option<PairLink> {
    let query = link.trim().strip_prefix("rift-remote://pair?")?;
    let param = |k: &str| {
        query
            .split('&')
            .find_map(|kv| kv.strip_prefix(k)?.strip_prefix('='))
            .map(percent_decode)
    };
    let key = param("k")?;
    let _: [u8; KEY_LEN] = decode_key(&key)?;
    let addresses = param("a")
        .map(|a| {
            a.split(',')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Some(PairLink {
        addresses,
        key,
        secret: param("s")?,
        name: param("n").unwrap_or_default(),
        permission: param("p").unwrap_or_else(|| "operate".into()),
        relay: param("r").filter(|r| !r.is_empty()),
    })
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match b[i] {
            b'%' if i + 2 < b.len() => {
                if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_fixture_link() {
        let link = include_str!("../../../rift-remote/fixtures/pairing-link-relay.txt");
        let l = parse_pair_link(link).unwrap();
        assert_eq!(l.addresses, vec!["192.168.1.29:7878".to_string()]);
        assert_eq!(l.relay.as_deref(), Some("wss://relay.example.com"));
        assert_eq!(l.secret, "q83vEjRWeJCrze8SNFZ4kA");
        assert_eq!(l.name, "studio-mac");
        assert_eq!(l.permission, "operate");
        assert!(parse_pair_link("https://example.com").is_none());
    }
}
