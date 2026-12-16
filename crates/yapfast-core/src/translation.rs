//! DiscFast+'s translator: what a message's translation is while the window
//! asks for it, kept in the core's state so the timeline lays the row out
//! again when it comes (`yapfast-iced/src/translate.rs` asks and draws).

/// A message's translation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Translation {
    /// Asked for, not back yet.
    Working,
    /// The text in the reader's language, and the language it came from as
    /// the service named it (`en`, `fr`...).
    Done { text: String, from: String },
    /// Why it couldn't be translated.
    Failed(String),
}

/// The languages a message can be written in before it's sent: their codes
/// and names, Spanish the default (the interface's).
pub const LANGUAGES: [(&str, &str); 14] = [
    ("en", "English"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("it", "Italian"),
    ("pt", "Portuguese"),
    ("ca", "Catalan"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("ru", "Russian"),
    ("tr", "Turkish"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh", "Chinese"),
];

/// A language's name by its code, as the services name the source: `EN` or
/// `en-US` read as `en`; one not listed, as its code.
pub fn language_name(code: &str) -> String {
    let short = code
        .split(['-', '_'])
        .next()
        .unwrap_or(code)
        .to_ascii_lowercase();
    LANGUAGES
        .iter()
        .find(|(listed, _)| *listed == short)
        .map_or(short, |(_, name)| (*name).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_named_whatever_their_case_or_region() {
        assert_eq!(language_name("EN"), "English");
        assert_eq!(language_name("pt-BR"), "Portuguese");
        assert_eq!(language_name("sv"), "sv");
    }
}
