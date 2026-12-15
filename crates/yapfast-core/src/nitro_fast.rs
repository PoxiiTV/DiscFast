//! NitroFAST, DiscFast's built-in FakeNitro: custom emoji and stickers the
//! account can't use go out as links to their pictures, and such links
//! others send show as the emoji and stickers they are.
//!
//! The links and the receiving rules are those of Vencord's FakeNitro
//! (GPL-3.0-or-later; Arjix, D3SOX, Ven, fawn, captain, Nuckyz, AutumnVN,
//! sadan) as Yapfast's plugin port (github.com/yapfast/plugins,
//! packages/fake-nitro, GPL-3.0-or-later) re-implements them, so the people
//! with FakeNitro on either client see the emoji too.

/// The sizes the original sends at.
pub const EMOJI_SIZE: u32 = 48;
pub const STICKER_SIZE: u32 = 160;

/// One link of a message, as Discord's markdown finds it: a bare address, or
/// a masked `[text](address)`, with the text it takes in the message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// The link as written: the address, or the whole `[text](address)`.
    pub written: String,
    pub target: String,
}

/// What a received message shows instead: words shown as others (the link as
/// `<:name:id>`), links whose pictures hide, links whose pictures are stickers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Received {
    pub replace: Vec<(String, String)>,
    pub hide_links: Vec<String>,
    pub sticker_links: Vec<String>,
}

impl Received {
    pub fn is_empty(&self) -> bool {
        self.replace.is_empty() && self.hide_links.is_empty() && self.sticker_links.is_empty()
    }
}

/// `/emojis/<id>.(png|webp|gif)`: the emoji's id and whether its address
/// says it moves.
pub fn emoji_in(target: &str) -> Option<(String, bool)> {
    let at = target.find("/emojis/")?;
    let rest = &target[at + "/emojis/".len()..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let after = &rest[digits..];
    let ext = ["png", "webp", "gif"]
        .into_iter()
        .find(|ext| after.strip_prefix('.').is_some_and(|tail| tail.starts_with(ext)))?;
    Some((rest[..digits].to_owned(), ext == "gif"))
}

/// `/stickers/<id>.`: the sticker's id.
pub fn sticker_in(target: &str) -> Option<String> {
    let at = target.find("/stickers/")?;
    let rest = &target[at + "/stickers/".len()..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0 && rest[digits..].starts_with('.')).then(|| rest[..digits].to_owned())
}

/// A query parameter of an address, decoded (`%20` and `+` as spaces).
fn param(target: &str, key: &str) -> Option<String> {
    let query = target.split_once('?')?.1.split('#').next()?;
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        (name == key).then(|| decode(value))
    })
}

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' => out.push(b' '),
            b'%' if at + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        at += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            byte => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            _ => {
                use std::fmt::Write as _;
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

/// Every link in Discord's text, in order: `[text](https://…)` and bare
/// `http(s)://` addresses (ending at whitespace), outside inline code.
pub fn links(content: &str) -> Vec<Link> {
    let mut found = Vec::new();
    let mut at = 0;
    let bytes = content.as_bytes();
    while at < content.len() {
        let rest = &content[at..];
        if bytes[at] == b'`' {
            match rest[1..].find('`') {
                Some(end) => at += end + 2,
                None => at += 1,
            }
            continue;
        }
        if bytes[at] == b'['
            && let Some(close) = rest.find("](")
            && close > 1
            && !rest[1..close].contains('\n')
        {
            let tail = &rest[close + 2..];
            if (tail.starts_with("https://") || tail.starts_with("http://"))
                && let Some(end) = tail.find(')')
                && !tail[..end].contains(char::is_whitespace)
            {
                let written = &rest[..close + 2 + end + 1];
                found.push(Link {
                    written: written.to_owned(),
                    target: tail[..end].to_owned(),
                });
                at += written.len();
                continue;
            }
        }
        if (rest.starts_with("https://") || rest.starts_with("http://"))
            && (at == 0 || !content[..at].ends_with(|c: char| c.is_alphanumeric()))
        {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let address = rest[..end].trim_end_matches(['.', ',', '!', '?', ')', '>']);
            found.push(Link {
                written: address.to_owned(),
                target: address.to_owned(),
            });
            at += address.len().max(1);
            continue;
        }
        at += rest.chars().next().map_or(1, char::len_utf8);
    }
    found
}

/// A custom emoji's name as Discord's markup takes it: letters, digits and
/// `_`, at least two; `FakeNitroEmoji` otherwise, as the original falls back.
fn emoji_name(name: Option<String>) -> String {
    name.map(|name| {
        name.chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .take(32)
            .collect::<String>()
    })
    .filter(|name| name.len() >= 2)
    .unwrap_or_else(|| "FakeNitroEmoji".to_owned())
}

/// What a received message's text (`content`, as Discord holds it) shows:
/// only a message that is just the link, or one `[text](link)`, as the
/// original's compound-sentence rule has it by default.
pub fn received(content: &str) -> Received {
    let mut out = Received::default();
    let content = content.trim();
    if !content.contains("/emojis/") && !content.contains("/stickers/") {
        return out;
    }
    let found = links(content);
    let alone = matches!(&found[..], [one] if one.written == content);
    if !alone {
        return out;
    }
    for link in found {
        if sticker_in(&link.target).is_some() {
            out.replace.push((link.written.clone(), String::new()));
            out.sticker_links.push(link.target);
        } else if let Some((id, gif)) = emoji_in(&link.target) {
            let animated = gif || param(&link.target, "animated").as_deref() == Some("true");
            let name = emoji_name(param(&link.target, "name"));
            let markup = format!("<{}:{name}:{id}>", if animated { "a" } else { "" });
            out.replace.push((link.written.clone(), markup));
            out.hide_links.push(link.target);
        }
    }
    out
}

/// The address the original sends for a custom emoji.
pub fn emoji_link(id: &str, name: &str, animated: bool) -> String {
    let ext = if animated { "gif" } else { "webp" };
    format!(
        "https://cdn.discordapp.com/emojis/{id}.{ext}?size={EMOJI_SIZE}&name={}&lossless=true",
        encode(name)
    )
}

/// The address the original sends for a sticker; `gif` for a GIF sticker.
pub fn sticker_link(id: &str, name: &str, gif: bool) -> String {
    let ext = if gif { "gif" } else { "png" };
    format!(
        "https://media.discordapp.net/stickers/{id}.{ext}?size={STICKER_SIZE}&name={}&lossless=true",
        encode(name)
    )
}

/// One item as sent: a `[name](address)` hyperlink, Equicord's default.
pub fn written(address: &str, name: &str) -> String {
    format!("[{name}]({address})")
}

/// `text` with each `:name:` of `locked` (its name and its link) written as
/// its link: outside Discord's `<:name:id>` markup, which `wire_emoji` already
/// wrote for the emoji the account may use.
pub fn wire_locked(text: &str, locked: &[(String, String)]) -> String {
    let mut out = text.to_owned();
    for (name, link) in locked {
        let needle = format!(":{name}:");
        let mut from = 0;
        while let Some(found) = out[from..].find(&needle) {
            let at = from + found;
            let before = &out[..at];
            if before.ends_with('<') || before.ends_with("<a") {
                from = at + needle.len();
                continue;
            }
            out.replace_range(at..at + needle.len(), link);
            from = at + link.len();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fake_emoji_alone_shows_as_the_emoji_and_its_picture_hides() {
        let link = "https://cdn.discordapp.com/emojis/1234.webp?size=48&name=pog&lossless=true";
        let got = received(link);
        assert_eq!(got.replace, vec![(link.to_owned(), "<:pog:1234>".to_owned())]);
        assert_eq!(got.hide_links, vec![link.to_owned()]);
        let gif = "[dance](https://cdn.discordapp.com/emojis/9.gif?size=48&name=dance)";
        assert_eq!(received(gif).replace[0].1, "<a:dance:9>");
    }

    #[test]
    fn a_sticker_link_alone_shows_as_a_sticker() {
        let link = "https://media.discordapp.net/stickers/749054660769218631.png?size=160&name=Wave";
        let got = received(link);
        assert_eq!(got.replace, vec![(link.to_owned(), String::new())]);
        assert_eq!(got.sticker_links, vec![link.to_owned()]);
    }

    #[test]
    fn sentences_other_links_and_code_are_left_alone() {
        assert!(received("look https://cdn.discordapp.com/emojis/1.png?name=pog wow").is_empty());
        assert!(received("https://example.com/emoji.png").is_empty());
        assert!(received("`https://cdn.discordapp.com/emojis/1.png`").is_empty());
    }

    #[test]
    fn sending_writes_the_originals_links() {
        assert_eq!(
            emoji_link("12", "pog", false),
            "https://cdn.discordapp.com/emojis/12.webp?size=48&name=pog&lossless=true"
        );
        assert_eq!(
            sticker_link("7", "Wave Hi", false),
            "https://media.discordapp.net/stickers/7.png?size=160&name=Wave+Hi&lossless=true"
        );
    }

    #[test]
    fn locked_emoji_become_links_and_wired_ones_stay() {
        let locked = vec![("pog".to_owned(), "[pog](https://x/1)".to_owned())];
        assert_eq!(wire_locked("hi :pog: <:pog:2> <a:pog:3>", &locked), "hi [pog](https://x/1) <:pog:2> <a:pog:3>");
        assert_eq!(wire_locked(":pog::pog:", &locked), "[pog](https://x/1)[pog](https://x/1)");
    }
}
