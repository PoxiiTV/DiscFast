//! DiscFast: the interface in Spanish.
//!
//! The code writes its labels in English. `install` hands iced a translator
//! (vendor/iced_core's `set_translator`), so every `Text` and `Span` shows the
//! Spanish of `assets/i18n/es.json`; the kit's own widgets that shape text
//! themselves call [`tr`]. A key is the English exactly as shown; `{}` in a
//! key stands for any text (what `format!` filled in), and the value names
//! them in order with `{}` or by place with `{0}`, `{1}`. Text with no entry
//! shows as it is: `scripts/discfast-i18n.py missing` lists what upstream
//! added since.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

const SPANISH: &str = include_str!("../../../assets/i18n/es.json");

/// Longer text is a message or a description, never a label: not looked up.
const LONGEST: usize = 400;

struct Table {
    exact: HashMap<&'static str, &'static str>,
    templates: Vec<Template>,
    /// Templates by the first byte of their leading words; the ones that
    /// start with a hole under `None`.
    by_first: HashMap<Option<u8>, Vec<usize>>,
}

struct Template {
    /// The words around the holes: one more than there are holes.
    parts: Vec<&'static str>,
    spanish: &'static str,
    /// See [`loose`]: its holes may only be single words.
    loose: bool,
}

/// Whether [`install`] ran: before it, nothing is translated, so the kit's
/// own text and iced's agree (and tests see the English the code writes).
static INSTALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Points iced's text at the Spanish table. Once, before the first window.
pub fn install() {
    INSTALLED.store(true, std::sync::atomic::Ordering::Relaxed);
    iced::advanced::text::set_translator(translate);
}

/// `english` in Spanish, if the table has it.
pub fn translate(english: &str) -> Option<Cow<'static, str>> {
    if !INSTALLED.load(std::sync::atomic::Ordering::Relaxed)
        || english.len() > LONGEST
        || !english.bytes().any(|b| b.is_ascii_alphabetic())
    {
        return None;
    }
    let table = table();
    if let Some(spanish) = table.exact.get(english) {
        return Some(Cow::Borrowed(spanish));
    }
    let first = english.bytes().next();
    let found = [first, None]
        .into_iter()
        .filter_map(|key| table.by_first.get(&key))
        .flatten()
        .find_map(|&index| table.templates[index].fill(english, &table.exact));
    match found {
        Some(spanish) => Some(Cow::Owned(spanish)),
        None if !english.bytes().any(|b| b.is_ascii_lowercase()) => shouted(english, table),
        None => None,
    }
}

/// Headings the code writes in capitals ("MEMBERS — 2"): each run of
/// words looked up as "Members", and given back in capitals.
fn shouted(english: &str, table: &Table) -> Option<Cow<'static, str>> {
    let mut out = String::with_capacity(english.len() + 8);
    let mut changed = false;
    let mut rest = english;
    while let Some(start) = rest.find(|c: char| c.is_ascii_uppercase()) {
        out.push_str(&rest[..start]);
        let run = &rest[start..];
        let end = run
            .find(|c: char| !(c.is_ascii_uppercase() || c == ' ' || c == '\''))
            .unwrap_or(run.len());
        let words = run[..end].trim_end();
        let mut lower = words.to_lowercase();
        lower[..1].make_ascii_uppercase();
        match table.exact.get(lower.as_str()) {
            Some(spanish) => {
                out.push_str(&spanish.to_uppercase());
                changed = true;
            }
            None => out.push_str(words),
        }
        rest = &run[words.len()..];
    }
    out.push_str(rest);
    changed.then_some(Cow::Owned(out))
}

/// [`translate`], or the text itself.
pub fn tr(english: &str) -> Cow<'_, str> {
    translate(english).unwrap_or(Cow::Borrowed(english))
}

/// [`tr`] for text that may already be owned.
pub fn tr_cow(english: Cow<'_, str>) -> Cow<'_, str> {
    match translate(&english) {
        Some(spanish) => spanish,
        None => english,
    }
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        // Parsed once and kept for the program's life, so the table borrows
        // from it instead of copying every string again.
        let pairs: &'static HashMap<String, String> =
            Box::leak(Box::new(serde_json::from_str(SPANISH).unwrap_or_else(|error| {
                tracing::error!(%error, "assets/i18n/es.json doesn't parse; the interface stays in English");
                HashMap::new()
            })));
        let mut exact = HashMap::with_capacity(pairs.len());
        let mut templates = Vec::new();
        for (english, spanish) in pairs {
            if english.contains("{}") && short(english) {
                // "no {}" would turn someone's "no se" into "sin se".
                continue;
            }
            if english.contains("{}") {
                templates.push(Template {
                    parts: english.split("{}").collect(),
                    spanish,
                    loose: loose(english),
                });
            } else {
                exact.insert(english.as_str(), spanish.as_str());
            }
        }
        // The most words first, so "{} new messages" beats "{} messages".
        templates.sort_by_key(|template| {
            std::cmp::Reverse(template.parts.iter().map(|part| part.len()).sum::<usize>())
        });
        let mut by_first: HashMap<Option<u8>, Vec<usize>> = HashMap::new();
        for (index, template) in templates.iter().enumerate() {
            by_first
                .entry(template.parts[0].bytes().next())
                .or_default()
                .push(index);
        }
        Table {
            exact,
            templates,
            by_first,
        }
    })
}

/// A template with so few words of its own (fewer than five letters) that
/// ordinary text matches it: left out of the table.
fn short(english: &str) -> bool {
    english
        .replace("{}", "")
        .bytes()
        .filter(u8::is_ascii_alphabetic)
        .count()
        < 5
}

/// A template that starts and ends with a hole and has few letters between,
/// such as "{} and {}": with holes of any length it would translate a word in
/// the middle of unrelated text, so its holes are single words.
fn loose(english: &str) -> bool {
    english.starts_with("{}")
        && english.ends_with("{}")
        && english.bytes().filter(u8::is_ascii_alphabetic).count() < 8
}

impl Template {
    /// The Spanish with `text`'s holes filled in, when `text` has this shape.
    /// A hole that is itself in the table (a month, "Today") is translated too.
    fn fill(&self, text: &str, exact: &HashMap<&'static str, &'static str>) -> Option<String> {
        let (first, rest) = self.parts.split_first()?;
        let mut left = text.strip_prefix(first)?;
        let mut holes = Vec::with_capacity(rest.len());
        for (index, part) in rest.iter().enumerate() {
            let last = index + 1 == rest.len();
            let end = if last {
                left
                    .len()
                    .checked_sub(part.len())
                    .filter(|&end| left.is_char_boundary(end) && left[end..] == **part)?
            } else if part.is_empty() {
                return None;
            } else {
                left.find(part)?
            };
            if end == 0 || !left.is_char_boundary(end) {
                return None;
            }
            let hole = &left[..end];
            if self.loose && hole.contains(' ') {
                return None;
            }
            holes.push(exact.get(hole).copied().unwrap_or(hole));
            left = &left[end + part.len()..];
        }
        let mut out = String::with_capacity(self.spanish.len() + text.len());
        let mut next = 0;
        let mut spanish = self.spanish;
        while let Some(open) = spanish.find('{') {
            out.push_str(&spanish[..open]);
            let after = &spanish[open + 1..];
            let close = after.find('}')?;
            let index = match &after[..close] {
                "" => {
                    next += 1;
                    next - 1
                }
                number => number.parse().ok()?,
            };
            out.push_str(holes.get(index)?);
            spanish = &after[close + 1..];
        }
        out.push_str(spanish);
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template(english: &'static str, spanish: &'static str) -> Template {
        Template {
            parts: english.split("{}").collect(),
            spanish,
            loose: loose(english),
        }
    }

    #[test]
    fn fills_holes_in_order_and_by_place() {
        let exact = HashMap::from([("Today", "Hoy")]);
        assert_eq!(
            template("{} new messages", "{} mensajes nuevos").fill("5 new messages", &exact),
            Some("5 mensajes nuevos".into())
        );
        assert_eq!(
            template("{} at {}", "{0} a las {1}").fill("Today at 3:45", &exact),
            Some("Hoy a las 3:45".into())
        );
        assert_eq!(
            template("{} replied to {}", "{1} recibió respuesta de {0}").fill("Ann replied to Bob", &exact),
            Some("Bob recibió respuesta de Ann".into())
        );
        assert_eq!(template("{} members", "{} miembros").fill("members", &exact), None);
        assert_eq!(template("Hi {}", "Hola {}").fill("Bye Ann", &exact), None);
    }

    #[test]
    fn short_templates_are_left_out() {
        assert!(short("no {}"));
        assert!(short("{} and {}"));
        assert!(short("the {}"));
        assert!(!short("{} members"));
        assert!(!short("Today at {}"));
    }

    #[test]
    fn loose_templates_take_single_words() {
        let exact = HashMap::new();
        let and = template("{} and {}", "{} y {}");
        assert_eq!(and.fill("Ann and Bob", &exact), Some("Ann y Bob".into()));
        assert_eq!(and.fill("many of them adapted, and from Lucide", &exact), None);
        assert!(!loose("{} replied to {}"));
        assert!(!loose("{} members"));
    }

    #[test]
    fn capitals_are_looked_up_as_words() {
        let table = Table {
            exact: HashMap::from([("Members", "Miembros"), ("Text channels", "Canales de texto")]),
            templates: Vec::new(),
            by_first: HashMap::new(),
        };
        assert_eq!(shouted("MEMBERS — 2", &table).as_deref(), Some("MIEMBROS — 2"));
        assert_eq!(shouted("TEXT CHANNELS", &table).as_deref(), Some("CANALES DE TEXTO"));
        assert_eq!(shouted("ADMINS — 1", &table), None);
    }
}
