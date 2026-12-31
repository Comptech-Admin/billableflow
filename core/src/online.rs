//! New versions published online. The page that lists them is public, so nothing on it is
//! trusted until its signature matches the key built into this program.
use crate::update::parse;
use crate::{fail, Result};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The other half of this key signs each new version. It is never in the repository.
pub const KEY: &str = "19fba9865075343b614141e1a5acdd27c38dff67da748c1d2915cbd6ed6b956f";
pub const MAX_SIZE: u64 = 60 * 1024 * 1024;

/// The published `latest.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    /// What is new, in a sentence or two.
    pub notes: String,
    pub signature: String,
}

fn bytes<const N: usize>(hex: &str) -> Option<[u8; N]> {
    if hex.len() != N * 2 || !hex.is_ascii() {
        return None;
    }
    let mut out = [0; N];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

impl Offer {
    /// What is signed. `sign-update.sh` writes the same lines.
    fn signed_text(&self) -> String {
        format!("BillableFlow update\n{}\n{}\n{}\n{}\n{}", self.version, self.url, self.size, self.sha256, self.notes)
    }

    /// Reads the published file. Returns nothing when it is not newer than this program.
    pub fn read(json: &[u8], key: &str, current: &str) -> Result<Option<Offer>> {
        let Ok(o) = serde_json::from_slice::<Offer>(json) else {
            return fail("The update page sent something unexpected.");
        };
        let signed = bytes::<32>(key).and_then(|k| VerifyingKey::from_bytes(&k).ok()).zip(bytes::<64>(&o.signature));
        let genuine = signed.is_some_and(|(k, s)| k.verify_strict(o.signed_text().as_bytes(), &Signature::from_bytes(&s)).is_ok());
        if !genuine {
            return fail("The update page could not be confirmed as genuine, so it was ignored.");
        }
        let (Some(new), Some(now)) = (parse(&o.version), parse(current)) else {
            return fail("The update page sent something unexpected.");
        };
        Ok((new > now && o.size <= MAX_SIZE).then_some(o))
    }

    /// Confirms a download is exactly the file that was signed.
    pub fn matches(&self, file: &[u8]) -> Result<()> {
        let sum: String = Sha256::digest(file).iter().map(|b| format!("{b:02x}")).collect();
        if file.len() as u64 != self.size || sum != self.sha256 {
            return fail("The download is incomplete or is not the genuine file, so it was not installed. Try again later.");
        }
        Ok(())
    }
}
