//! The keys, the hashes and the texts that are signed, as `docs/devices.md` of Open Home defines
//! them. A key that is secret has no `Debug` that shows it.

use p256::ecdsa::signature::{Signer, Verifier};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

use crate::ports::Random;

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Lower-case hex, as the protocol writes binary values.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    text
}

/// Bytes from lower-case hex of exactly `length` bytes. Upper case and anything else is `None`.
pub fn unhex(text: &str, length: usize) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if digits.len() != length * 2 {
        return None;
    }
    let value = |digit: u8| match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    };
    digits
        .chunks(2)
        .map(|pair| Some(value(pair[0])? << 4 | value(pair[1])?))
        .collect()
}

/// The SHA-256 of the bytes of a text, as hex.
pub fn sha256_hex(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// Text parts joined by one line feed, with none at the end.
fn joined(parts: &[&str]) -> String {
    parts.join("\n")
}

/// The private key of this device.
pub struct DeviceKey(SigningKey);

impl std::fmt::Debug for DeviceKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("DeviceKey(..)")
    }
}

impl DeviceKey {
    /// A key from its 32 bytes, or `None` for bytes that are no key.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        SigningKey::from_slice(bytes).ok().map(Self)
    }

    /// A new key from the random source.
    pub fn make(random: &dyn Random) -> Self {
        loop {
            let mut bytes = [0u8; 32];
            random.fill(&mut bytes);
            if let Some(key) = Self::from_bytes(&bytes) {
                return key;
            }
        }
    }

    /// The 32 bytes to keep.
    pub fn secret(&self) -> Vec<u8> {
        self.0.to_bytes().to_vec()
    }

    /// The public key as 66 digits of hex.
    pub fn public(&self) -> String {
        hex(self.0.verifying_key().to_encoded_point(true).as_bytes())
    }

    /// A deterministic signature (RFC 6979) of the text, as 128 digits of hex.
    pub fn sign(&self, text: &str) -> String {
        let signature: Signature = self.0.sign(text.as_bytes());
        hex(&signature.to_bytes())
    }
}

/// The public key of a home.
#[derive(Clone, PartialEq, Eq)]
pub struct HomeKey {
    text: String,
    key: VerifyingKey,
}

impl std::fmt::Debug for HomeKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "HomeKey({}..)", &self.text[..8])
    }
}

impl HomeKey {
    /// A key from 66 digits of hex. A point that is not on the curve is `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = unhex(text, 33)?;
        if !matches!(bytes[0], 2 | 3) {
            return None;
        }
        let key = VerifyingKey::from_sec1_bytes(&bytes).ok()?;
        Some(Self {
            text: text.to_owned(),
            key,
        })
    }

    /// The key as 66 digits of hex.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether the signature, 128 digits of hex, is by this key over the text.
    pub fn verifies(&self, text: &str, signature: &str) -> bool {
        let Some(bytes) = unhex(signature, 64) else {
            return false;
        };
        Signature::from_slice(&bytes)
            .is_ok_and(|signature| self.key.verify(text.as_bytes(), &signature).is_ok())
    }
}

/// `sha256("open-home commit 1" \n key \n nonceD)`
pub fn commitment(key: &str, nonce_device: &str) -> String {
    sha256_hex(&joined(&["open-home commit 1", key, nonce_device]))
}

/// What the home signs in step 1 of pairing.
pub fn pair_text(commitment: &str, nonce_home: &str, certificates: &str, ticket: &str) -> String {
    joined(&[
        "open-home pair 1",
        commitment,
        nonce_home,
        certificates,
        &sha256_hex(ticket),
    ])
}

/// What the device signs in step 2 of pairing.
pub fn join_text(home: &str, ticket: &str, name: &str) -> String {
    joined(&[
        "open-home join 1",
        home,
        &sha256_hex(ticket),
        &sha256_hex(name),
    ])
}

/// What the home signs in a hello.
pub fn hello_text(nonce: &str, certificates: &str, pass: &str) -> String {
    joined(&["open-home hello 1", nonce, certificates, &sha256_hex(pass)])
}

/// What the device signs for a session.
pub fn session_text(home: &str, pass: &str) -> String {
    joined(&["open-home session 1", home, &sha256_hex(pass)])
}

/// The six symbols that the device shows, `7K4 M2P` with a space in the middle.
pub fn code(key: &str, home: &str, nonce_device: &str, nonce_home: &str) -> String {
    let hash = Sha256::digest(
        joined(&["open-home code 1", key, home, nonce_device, nonce_home]).as_bytes(),
    );
    let bits = u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]) >> 2;
    let mut text = String::with_capacity(7);
    for at in 0..6 {
        if at == 3 {
            text.push(' ');
        }
        text.push(char::from(
            ALPHABET[((bits >> ((5 - at) * 5)) & 31) as usize],
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> SigningKey {
        SigningKey::from_slice(&[byte; 32]).expect("a key")
    }

    #[test]
    fn the_vectors_of_the_protocol_come_out_as_written() {
        let device = DeviceKey(key(0x11));
        let home = DeviceKey(key(0x22));
        let nonce_device = "33".repeat(32);
        let nonce_home = "44".repeat(32);
        let nonce_hello = "55".repeat(32);
        let ticket = "7469636b6574";
        let pass = "70617373";
        let certificates = "aa11,bb22";
        assert_eq!(
            device.public(),
            "020217e617f0b6443928278f96999e69a23a4f2c152bdf6d6cdf66e5b80282d4ed"
        );
        assert_eq!(
            home.public(),
            "03d65a93977caa3d1b081852ff57a79e465f1660577304baead505dd3a48589cf3"
        );
        let committed = commitment(&device.public(), &nonce_device);
        assert_eq!(
            committed,
            "d2e1763977ef1b5cc5a093a03510e31f30d77e32c397773c07800af91891052e"
        );
        assert_eq!(
            code(&device.public(), &home.public(), &nonce_device, &nonce_home),
            "TSN YRX"
        );
        assert_eq!(
            sha256_hex(ticket),
            "d6049fb22b8cd063eba3373923b3bf98afc29103cf593a866e44a4578d8f1eaf"
        );
        assert_eq!(
            sha256_hex("Pocket"),
            "c13c5a5f8381d294e340df65150efcb14655fd4038395488d184b96e9ce333da"
        );
        assert_eq!(
            home.sign(&pair_text(&committed, &nonce_home, certificates, ticket)),
            "cde513fd5093c4c994b3650422250e94db402e814b2a99ab9fc1426067dfd8697c46ce25b978a78148594e179bb36a01e6e65e6b669822bc551af7a8d0123c1e"
        );
        assert_eq!(
            device.sign(&join_text(&home.public(), ticket, "Pocket")),
            "4bcbc7fb1ceb233d3486c3e929254e784ff4f6228a323251d3cfb00589281c09d7b66cac42b08e7b35431c97adc4cee8cc2ab4d5f536f89e1c409574f8d67172"
        );
        assert_eq!(
            home.sign(&hello_text(&nonce_hello, certificates, pass)),
            "e97ae1b4083da0f2dbf036f1a9ca43f499ae1eeb375d1ba70252d4b3fc16f2dc61e599cde44e44e076fd9eaad8707eec9d7862acb53704204d246addc9075580"
        );
        assert_eq!(
            device.sign(&session_text(&home.public(), pass)),
            "a04597ebdd2a20714c8fd6d171c92f0442bdf4fdd7713a4b5b990b290e642155f1a8a0c7ed22dd8ca3d8ba3763e30fb513a60c0e07fe0c9f0b865b0fc0935ba2"
        );
    }

    #[test]
    fn the_device_checks_what_the_home_signed_and_nothing_else() {
        let home = DeviceKey(key(0x22));
        let parsed = HomeKey::parse(&home.public()).expect("a key");
        let signature = home.sign("text");
        assert!(parsed.verifies("text", &signature));
        assert!(!parsed.verifies("other", &signature));
        assert!(!parsed.verifies("text", &signature.to_uppercase()));
        assert!(!parsed.verifies("text", &signature[2..]));
        let other = DeviceKey(key(0x23));
        assert!(!parsed.verifies("text", &other.sign("text")));
        assert!(HomeKey::parse(&format!("01{}", "02".repeat(32))).is_none());
        assert!(HomeKey::parse(&home.public().to_uppercase()).is_none());
    }

    #[test]
    fn hex_is_strict() {
        assert_eq!(unhex("00ff", 2), Some(vec![0, 255]));
        assert_eq!(unhex("00FF", 2), None);
        assert_eq!(unhex("00f", 2), None);
        assert_eq!(unhex("00ffff", 2), None);
        assert_eq!(hex(&[1, 171]), "01ab");
    }

    #[test]
    fn a_secret_key_does_not_show_in_debug() {
        let device = DeviceKey(key(0x11));
        let shown = format!("{device:?}{:?}", HomeKey::parse(&device.public()));
        assert!(!shown.contains("1111"), "{shown}");
        assert!(!shown.contains(&hex(&device.secret())));
    }
}
