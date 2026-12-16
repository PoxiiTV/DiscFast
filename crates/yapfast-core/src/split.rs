//! DiscFast+: a message longer than Discord takes goes as several, cut
//! where a reader would: between paragraphs, then lines, then sentences,
//! then words. The composer sends the first part and the rest one at a
//! time, each once Discord took the one before (`application::compose`).

/// The most parts one message is split into.
pub const MOST: usize = 5;

/// How long a part may be, in UTF-16 units as Discord counts: its 2,000
/// (4,000 with Nitro), with room for what sending adds, such as NitroFAST's
/// emoji links.
pub fn limit(nitro: bool) -> usize {
    if nitro { 3_900 } else { 1_900 }
}

/// `text` in parts of at most `limit` UTF-16 units, each trimmed; one part
/// when it fits.
pub fn split(text: &str, limit: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = text.trim();
    while units(rest) > limit {
        let window = &rest[..fits(rest, limit)];
        let cut = best_cut(window, limit);
        let part = rest[..cut].trim_end();
        if !part.is_empty() {
            parts.push(part.to_owned());
        }
        rest = rest[cut..].trim_start();
    }
    if !rest.is_empty() {
        parts.push(rest.to_owned());
    }
    parts
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The longest start of `text` within `limit` UTF-16 units, as a byte index.
fn fits(text: &str, limit: usize) -> usize {
    let mut used = 0;
    for (at, char) in text.char_indices() {
        used += char.len_utf16();
        if used > limit {
            return at;
        }
    }
    text.len()
}

/// Where to end a part within `window`: after the last paragraph break,
/// line break, sentence or word that leaves it at least a third full;
/// failing all, at the window's end.
fn best_cut(window: &str, limit: usize) -> usize {
    let enough = |at: usize| units(&window[..at]) >= limit / 3;
    for mark in ["\n\n", "\n"] {
        if let Some(at) = window.rfind(mark).map(|at| at + mark.len())
            && enough(at)
        {
            return at;
        }
    }
    for mark in [". ", "! ", "? ", "… "] {
        if let Some(at) = window.rfind(mark).map(|at| at + mark.len())
            && enough(at)
        {
            return at;
        }
    }
    match window.rfind(char::is_whitespace) {
        Some(at) if at > 0 => at,
        _ => window.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_message_stays_whole() {
        assert_eq!(split("  hola  ", 10), vec!["hola"]);
    }

    #[test]
    fn parts_end_at_paragraphs_then_sentences_then_words() {
        let text = "uno dos tres.\n\ncuatro cinco seis. siete ocho nueve";
        assert_eq!(
            split(text, 20),
            vec!["uno dos tres.", "cuatro cinco seis.", "siete ocho nueve"]
        );
        assert_eq!(
            split("aaaa bbbb cccc dddd", 10),
            vec!["aaaa bbbb", "cccc dddd"]
        );
    }

    #[test]
    fn a_word_longer_than_a_part_is_cut_and_nothing_is_lost() {
        let parts = split(&"x".repeat(25), 10);
        assert_eq!(parts, vec!["x".repeat(10), "x".repeat(10), "x".repeat(5)]);
    }

    #[test]
    fn parts_are_counted_as_discord_counts_them() {
        // Each of these emoji is two UTF-16 units: five fit in ten.
        let parts = split(&"😀".repeat(7), 10);
        assert_eq!(parts, vec!["😀".repeat(5), "😀".repeat(2)]);
        for part in split(&"palabra ñandú ".repeat(400), 1_900) {
            assert!(units(&part) <= 1_900);
        }
    }
}
