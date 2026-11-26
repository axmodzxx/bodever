//! Offline account support.

use crate::hash::md5;

/// Same algorithm as Java's `UUID.nameUUIDFromBytes("OfflinePlayer:<name>")`,
/// which is what vanilla servers in offline mode use for a player UUID.
pub fn offline_uuid(name: &str) -> String {
    let mut b = md5(format!("OfflinePlayer:{}", name).as_bytes());
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{:02x}", x)).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

#[derive(Debug, Clone)]
pub struct OfflineAccount {
    pub username: String,
    pub uuid: String,
}

impl OfflineAccount {
    pub fn new(username: &str) -> Result<Self, String> {
        let ok = (3..=16).contains(&username.len())
            && username.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok {
            return Err("username must be 3-16 chars of A-Z a-z 0-9 _".into());
        }
        Ok(Self { username: username.to_string(), uuid: offline_uuid(username) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_shape_and_determinism() {
        let u = offline_uuid("Steve");
        assert_eq!(u, offline_uuid("Steve"));
        assert_ne!(u, offline_uuid("Alex"));
        assert_eq!(u.len(), 36);
        assert_eq!(u.as_bytes()[14], b'3'); // version 3
        assert!(matches!(u.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
    }

    #[test]
    fn rejects_bad_names() {
        assert!(OfflineAccount::new("ab").is_err());
        assert!(OfflineAccount::new("has space").is_err());
        assert!(OfflineAccount::new("Good_Name1").is_ok());
    }
}
