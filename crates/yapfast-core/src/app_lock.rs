//! DiscFast's PIN lock. The PIN is never kept: only a random salt and the
//! salt and PIN hashed with SHA-256, stretched over many rounds so a copied
//! `layout.json` doesn't give it away at a glance.

use sha2::{Digest, Sha256};

/// How many times the hash goes round.
const ROUNDS: u32 = 100_000;

/// Whether `pin` can be a PIN: 4 to 8 digits.
pub fn valid(pin: &str) -> bool {
    (4..=8).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

/// What's kept of `pin`: `salt$hash`, both in hex.
pub fn seal(pin: &str) -> String {
    let salt = uuid::Uuid::new_v4().simple().to_string();
    let hash = stretch(&salt, pin);
    format!("{salt}${hash}")
}

/// Whether `pin` is the PIN `sealed` was made from.
pub fn opens(sealed: &str, pin: &str) -> bool {
    let Some((salt, hash)) = sealed.split_once('$') else {
        return false;
    };
    let got = stretch(salt, pin);
    // Compared in full, whatever differs first.
    got.len() == hash.len()
        && got
            .bytes()
            .zip(hash.bytes())
            .fold(0, |all, (a, b)| all | (a ^ b))
            == 0
}

fn stretch(salt: &str, pin: &str) -> String {
    let mut digest = Sha256::digest(format!("{salt}:{pin}"));
    for _ in 0..ROUNDS {
        digest = Sha256::digest(digest);
    }
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_pin_opens_only_with_itself() {
        let sealed = seal("1234");
        assert!(!sealed.contains("1234$"));
        assert!(opens(&sealed, "1234"));
        assert!(!opens(&sealed, "1235"));
        assert!(!opens(&sealed, ""));
        assert!(!opens("garbage", "1234"));
        // Each seal has its own salt.
        assert_ne!(seal("1234"), sealed);
    }

    #[test]
    fn pins_are_four_to_eight_digits() {
        assert!(valid("0000"));
        assert!(valid("12345678"));
        assert!(!valid("123"));
        assert!(!valid("123456789"));
        assert!(!valid("12a4"));
        assert!(!valid("١٢٣٤"));
    }
}
