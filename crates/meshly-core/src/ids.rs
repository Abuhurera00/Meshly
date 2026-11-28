//! Identifier, token and pairing-code generation.

use rand::{distributions::Alphanumeric, Rng};
use sha2::{Digest, Sha256};

const ID_ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// Short, URL-safe, prefixed identifier such as `pg_8k2m4q9xa1`.
pub fn new_id(prefix: &str) -> String {
    let mut rng = rand::thread_rng();
    let body: String = (0..10)
        .map(|_| ID_ALPHABET[rng.gen_range(0..ID_ALPHABET.len())] as char)
        .collect();
    format!("{prefix}_{body}")
}

/// High-entropy bearer token (256 bits).
pub fn new_token(prefix: &str) -> String {
    let body: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(43)
        .map(char::from)
        .collect();
    format!("{prefix}_{body}")
}

/// Six-digit pairing code.
pub fn new_pair_code() -> String {
    format!("{:06}", rand::thread_rng().gen_range(0..1_000_000))
}

/// Tokens are never stored in plain text; only their SHA-256 digest.
pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// Constant-time string comparison.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_prefixed_and_unique() {
        let a = new_id("pg");
        let b = new_id("pg");
        assert!(a.starts_with("pg_"));
        assert_eq!(a.len(), 13);
        assert_ne!(a, b);
    }

    #[test]
    fn pair_code_is_six_digits() {
        let c = new_pair_code();
        assert_eq!(c.len(), 6);
        assert!(c.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn constant_time_eq_works() {
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "ab"));
    }
}
