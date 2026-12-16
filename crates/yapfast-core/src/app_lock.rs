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

/// What's kept of `pin`: `salt$hash$digits`, the first two in hex. How
/// many digits it has is kept so the lock screen can open as the last one
/// is typed, and count a wrong one, as a phone's does.
pub fn seal(pin: &str) -> String {
    let salt = uuid::Uuid::new_v4().simple().to_string();
    let hash = stretch(&salt, pin);
    format!("{salt}${hash}${}", pin.len())
}

/// How many digits the sealed PIN has; nothing for one sealed before
/// that was kept.
pub fn digits(sealed: &str) -> Option<usize> {
    sealed.splitn(3, '$').nth(2)?.parse().ok()
}

/// Whether `pin` is the PIN `sealed` was made from.
pub fn opens(sealed: &str, pin: &str) -> bool {
    let mut parts = sealed.splitn(3, '$');
    let (Some(salt), Some(hash)) = (parts.next(), parts.next()) else {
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

/// What's kept of the lock beside the Discord logins (in Windows'
/// Credential Manager, or the keyring on Linux): the sealed PIN, the wrong
/// PINs in a row, and until when, in Unix seconds, the screen makes you
/// wait. Kept there, deleting a line of a settings file doesn't lift it,
/// and restarting doesn't forget the wrong ones.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Kept {
    pub sealed: String,
    #[serde(default)]
    pub fails: u32,
    #[serde(default)]
    pub until: u64,
}

/// How many seconds the screen waits after `fails` wrong PINs in a row:
/// none until the fifth, then 30 seconds; at the tenth five minutes; from
/// the fifteenth on, half an hour each fifth.
pub fn wait_after(fails: u32) -> u64 {
    if fails == 0 || fails % 5 != 0 {
        return 0;
    }
    match fails / 5 {
        1 => 30,
        2 => 300,
        _ => 1800,
    }
}

/// Its name beside the logins.
#[cfg(feature = "discord")]
const STORED: &str = "discfast-app-lock";

/// The lock as kept, if a PIN is set. A store that can't be read counts as
/// none.
#[cfg(feature = "discord")]
pub fn load() -> Option<Kept> {
    let kept = yapfast_discord::token::discfast_secret(STORED).ok().flatten()?;
    serde_json::from_str(&kept).ok()
}

/// Keeps the lock, or with none removes it: whether the store took it.
#[cfg(feature = "discord")]
pub fn save(kept: Option<&Kept>) -> bool {
    let text = kept.and_then(|kept| serde_json::to_string(kept).ok());
    yapfast_discord::token::set_discfast_secret(STORED, text.as_deref()).is_ok()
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
        assert_eq!(digits(&seal("123456")), Some(6));
        // One sealed before the digits were kept still opens.
        let old = sealed.rsplit_once('$').expect("digits").0;
        assert!(opens(old, "1234"));
        assert_eq!(digits(old), None);
    }

    #[test]
    fn the_wait_grows_each_fifth_wrong_pin() {
        assert_eq!(wait_after(4), 0);
        assert_eq!(wait_after(5), 30);
        assert_eq!(wait_after(7), 0);
        assert_eq!(wait_after(10), 300);
        assert_eq!(wait_after(15), 1800);
        assert_eq!(wait_after(40), 1800);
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
