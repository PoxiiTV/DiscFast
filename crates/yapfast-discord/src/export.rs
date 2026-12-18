//! DiscFast+'s chat export: a channel or DM saved whole, from its first
//! message, with its files. Discord's links to attachments stop working a
//! day after they're fetched, so every attachment, avatar and custom emoji
//! is downloaded beside the messages: the export reads the same years later,
//! offline. It writes `index.html`, which looks like the chat, and
//! `messages.json`, Discord's own messages, oldest first, their files'
//! addresses pointing at the copies.
//!
//! The history is fetched a page at a time and each page is kept on disk as
//! it comes, so a channel of any length takes only a page of memory.

use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::{api::Span, service::Discord};

/// The largest attachment kept: Discord's largest upload.
const MOST_FILE_BYTES: usize = 500 * 1024 * 1024;
/// Avatars and emoji, small pictures.
const MOST_PICTURE_BYTES: usize = 4 * 1024 * 1024;

/// An export under way stops once this is set.
static STOP: AtomicBool = AtomicBool::new(false);

/// Stops the export under way, which ends with an error saying so.
pub fn stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// How far an export has gone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub messages: usize,
    pub files: usize,
}

/// Where an export reads from: Discord, or a test's pages.
pub(crate) trait Source {
    /// A page of messages before `before`, or the newest, newest first.
    async fn page(&self, before: Option<&str>) -> Result<Vec<Value>>;
    /// A file's bytes, up to `limit`.
    async fn file(&self, url: &str, limit: usize) -> Result<Vec<u8>>;
}

struct Channel<'a> {
    discord: &'a Discord,
    channel: &'a str,
}

impl Source for Channel<'_> {
    async fn page(&self, before: Option<&str>) -> Result<Vec<Value>> {
        let span = before.map_or(Span::Latest, Span::Before);
        self.discord.raw_messages(self.channel, span).await
    }

    async fn file(&self, url: &str, limit: usize) -> Result<Vec<u8>> {
        self.discord.download_now(url, limit).await
    }
}

/// Saves the channel `channel` into `folder`, made for it, reporting as it
/// goes; gives back the page to open.
pub async fn export(
    discord: &Discord,
    channel: &str,
    title: &str,
    folder: &Path,
    progress: impl Fn(Progress),
) -> Result<PathBuf> {
    save_all(&Channel { discord, channel }, title, folder, progress).await
}

async fn save_all(
    source: &impl Source,
    title: &str,
    folder: &Path,
    progress: impl Fn(Progress),
) -> Result<PathBuf> {
    STOP.store(false, Ordering::SeqCst);
    let files = folder.join("files");
    let pages = folder.join("pages");
    for made in [&files, &pages] {
        std::fs::create_dir_all(made)
            .with_context(|| format!("DiscFast could not make {}.", made.display()))?;
    }
    let mut done = Progress::default();
    let mut kept: HashSet<String> = HashSet::new();
    let mut before: Option<String> = None;
    let mut page_count = 0_usize;
    // Newest first, as Discord gives them, a page to a file.
    loop {
        if STOP.load(Ordering::SeqCst) {
            bail!("The export was stopped.");
        }
        let mut page = source.page(before.as_deref()).await?;
        if page.is_empty() {
            break;
        }
        before = page
            .last()
            .and_then(|last| last["id"].as_str())
            .map(str::to_owned);
        for message in &mut page {
            done.files += keep_files(source, message, &files, &mut kept).await;
            done.messages += 1;
        }
        let path = pages.join(format!("{page_count:06}.json"));
        std::fs::write(&path, serde_json::to_vec(&page)?)
            .with_context(|| format!("DiscFast could not write {}.", path.display()))?;
        page_count += 1;
        progress(done);
        if before.is_none() {
            break;
        }
    }
    // Oldest first: the pages backwards, each one backwards.
    let mut json = String::from("[\n");
    let mut html = String::new();
    html.push_str(&head(title, done.messages));
    let mut last: Option<(String, i64)> = None;
    let mut first = true;
    for index in (0..page_count).rev() {
        let path = pages.join(format!("{index:06}.json"));
        let page: Vec<Value> = serde_json::from_slice(&std::fs::read(&path)?)?;
        for message in page.iter().rev() {
            if !first {
                json.push_str(",\n");
            }
            first = false;
            json.push_str(&serde_json::to_string(message)?);
            html.push_str(&render(message, &mut last));
        }
    }
    json.push_str("\n]\n");
    html.push_str(TAIL);
    std::fs::write(folder.join("messages.json"), json)?;
    let page = folder.join("index.html");
    std::fs::write(&page, html)?;
    let _ = std::fs::remove_dir_all(&pages);
    Ok(page)
}

/// Downloads a message's attachments, its author's avatar and its custom
/// emoji into `files`, once each, and points the message at the copies;
/// the count of files fetched.
async fn keep_files(
    source: &impl Source,
    message: &mut Value,
    files: &Path,
    kept: &mut HashSet<String>,
) -> usize {
    let mut fetched = 0;
    let id = message["id"].as_str().unwrap_or("0").to_owned();
    if let Some(attachments) = message["attachments"].as_array_mut() {
        for attachment in attachments {
            let Some(url) = attachment["url"].as_str().map(str::to_owned) else {
                continue;
            };
            let name = safe_name(attachment["filename"].as_str().unwrap_or("file"));
            let local = format!("files/{id}-{name}");
            if save(
                source,
                &url,
                &files.join(format!("{id}-{name}")),
                MOST_FILE_BYTES,
            )
            .await
            {
                fetched += 1;
                attachment["url"] = Value::String(local.clone());
                attachment["proxy_url"] = Value::String(local);
            }
        }
    }
    // The author's avatar, once a person.
    let author = &message["author"];
    if let Some(user) = author["id"].as_str() {
        let picture = format!("avatar-{user}.png");
        if kept.insert(picture.clone()) {
            let url = crate::ready::avatar(user, author["avatar"].as_str());
            if save(source, &url, &files.join(&picture), MOST_PICTURE_BYTES).await {
                fetched += 1;
            }
        }
    }
    // Custom emoji in the words and the reactions.
    let content = message["content"].as_str().unwrap_or_default().to_owned();
    let mut emoji: Vec<(String, bool)> = crate::message::custom_emoji(&content)
        .into_iter()
        .map(|found| (found.id, found.animated))
        .collect();
    if let Some(reactions) = message["reactions"].as_array() {
        for reaction in reactions {
            if let Some(emoji_id) = reaction["emoji"]["id"].as_str() {
                emoji.push((
                    emoji_id.to_owned(),
                    reaction["emoji"]["animated"].as_bool().unwrap_or(false),
                ));
            }
        }
    }
    for (emoji_id, animated) in emoji {
        let picture = emoji_file(&emoji_id, animated);
        if kept.insert(picture.clone()) {
            let url = crate::ready::custom_emoji(&emoji_id, animated, 48);
            if save(source, &url, &files.join(&picture), MOST_PICTURE_BYTES).await {
                fetched += 1;
            }
        }
    }
    fetched
}

async fn save(source: &impl Source, url: &str, path: &Path, limit: usize) -> bool {
    match source.file(url, limit).await {
        Ok(data) => std::fs::write(path, data).is_ok(),
        Err(error) => {
            tracing::debug!(%error, "could not keep a file for an export");
            false
        }
    }
}

fn emoji_file(id: &str, animated: bool) -> String {
    format!("emoji-{id}.{}", if animated { "gif" } else { "png" })
}

/// A file name that is safe on every system.
fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || matches!(character, '.' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_start_matches('.');
    if cleaned.is_empty() {
        "file".into()
    } else {
        cleaned.chars().take(120).collect()
    }
}

/// A folder name from a chat's title, safe on every system.
pub fn folder_name(title: &str, date: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || matches!(character, ' ' | '-' | '_' | '@') {
                character
            } else {
                '_'
            }
        })
        .collect();
    // A `#` would end a link to the page in the browser, so a channel's
    // goes: `Server - general`.
    let cleaned = cleaned.replace("_", " ");
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{} {date}", cleaned.chars().take(80).collect::<String>())
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

fn display_name(user: &Value) -> String {
    user["global_name"]
        .as_str()
        .or_else(|| user["username"].as_str())
        .unwrap_or("Desconocido")
        .to_owned()
}

/// When, as the page shows it: `24/12/2026 18:30`, in this computer's time.
fn when(timestamp: &str) -> (String, i64) {
    match chrono::DateTime::parse_from_rfc3339(timestamp) {
        Ok(at) => {
            let local = at.with_timezone(&chrono::Local);
            (local.format("%d/%m/%Y %H:%M").to_string(), at.timestamp())
        }
        Err(_) => (escape(timestamp), 0),
    }
}

/// A message's words as HTML: Discord's markdown where it's plain, its
/// mentions by name and its custom emoji as their copies.
fn words(content: &str, mentions: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut code_block = false;
    for (index, line) in content.split('\n').enumerate() {
        if line.trim_start().starts_with("```") {
            out.push_str(if code_block { "</pre>" } else { "<pre>" });
            code_block = !code_block;
            continue;
        }
        if index > 0 && !code_block {
            out.push_str("<br>");
        } else if index > 0 {
            out.push('\n');
        }
        if code_block {
            out.push_str(&escape(line));
            continue;
        }
        let (quote, line) = match line.strip_prefix("> ") {
            Some(rest) => (true, rest),
            None => (false, line),
        };
        if quote {
            out.push_str("<span class=\"quote\">");
        }
        out.push_str(&inline(line, mentions));
        if quote {
            out.push_str("</span>");
        }
    }
    if code_block {
        out.push_str("</pre>");
    }
    out
}

/// A line's inline marks: code, bold, italics, strikes, spoilers, links,
/// mentions and emoji.
fn inline(line: &str, mentions: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = line;
    let mut open: Vec<&'static str> = vec![];
    while !rest.is_empty() {
        // Inline code, as it is.
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            let _ = write!(out, "<code>{}</code>", escape(&after[..end]));
            rest = &after[end + 1..];
            continue;
        }
        // Mentions and custom emoji: `<@id>`, `<#id>`, `<@&id>`, `<:name:id>`.
        if let Some(after) = rest.strip_prefix('<')
            && let Some(end) = after.find('>')
        {
            let inner = &after[..end];
            let shown = if let Some(user) =
                inner.strip_prefix('@').map(|id| id.trim_start_matches('!'))
                && user.bytes().all(|byte| byte.is_ascii_digit())
            {
                Some(format!(
                    "<span class=\"mention\">@{}</span>",
                    escape(mentions.get(user).map_or(user, String::as_str))
                ))
            } else if let Some(channel) = inner.strip_prefix('#') {
                Some(format!(
                    "<span class=\"mention\">#{}</span>",
                    escape(channel)
                ))
            } else if inner.starts_with("@&") {
                Some("<span class=\"mention\">@role</span>".to_owned())
            } else {
                let animated = inner.starts_with("a:");
                let parts: Vec<&str> = inner.trim_start_matches("a:").split(':').collect();
                match parts.as_slice() {
                    ["", name, id] if id.bytes().all(|byte| byte.is_ascii_digit()) => {
                        Some(format!(
                            "<img class=\"emoji\" src=\"files/{}\" alt=\":{}:\" title=\":{}:\" onerror=\"this.replaceWith(this.alt)\">",
                            emoji_file(id, animated),
                            escape(name),
                            escape(name)
                        ))
                    }
                    _ => None,
                }
            };
            if let Some(shown) = shown {
                out.push_str(&shown);
                rest = &after[end + 1..];
                continue;
            }
        }
        // A web link.
        if rest.starts_with("https://") || rest.starts_with("http://") {
            let end = rest
                .find(|character: char| character.is_whitespace() || character == '<')
                .unwrap_or(rest.len());
            let link = &rest[..end];
            let _ = write!(
                out,
                "<a href=\"{0}\" target=\"_blank\" rel=\"noopener\">{0}</a>",
                escape(link)
            );
            rest = &rest[end..];
            continue;
        }
        // Marks that toggle.
        let mut toggled = false;
        for (mark, tag) in [
            ("**", "b"),
            ("__", "u"),
            ("~~", "s"),
            ("||", "spoiler"),
            ("*", "i"),
            ("_", "i"),
        ] {
            if let Some(after) = rest.strip_prefix(mark) {
                if open.last() == Some(&tag) {
                    open.pop();
                    out.push_str(if tag == "spoiler" {
                        "</span>"
                    } else {
                        closing(tag)
                    });
                    rest = after;
                    toggled = true;
                    break;
                }
                // Only a mark closed later on the line opens.
                if after.contains(mark) && !after.starts_with(' ') {
                    open.push(tag);
                    out.push_str(if tag == "spoiler" {
                        "<span class=\"spoiler\">"
                    } else {
                        opening(tag)
                    });
                    rest = after;
                    toggled = true;
                    break;
                }
            }
        }
        if toggled {
            continue;
        }
        let character = rest.chars().next().unwrap_or(' ');
        out.push_str(&escape(&character.to_string()));
        rest = &rest[character.len_utf8()..];
    }
    while let Some(tag) = open.pop() {
        out.push_str(if tag == "spoiler" {
            "</span>"
        } else {
            closing(tag)
        });
    }
    out
}

fn opening(tag: &str) -> &'static str {
    match tag {
        "b" => "<b>",
        "u" => "<u>",
        "s" => "<s>",
        _ => "<i>",
    }
}

fn closing(tag: &str) -> &'static str {
    match tag {
        "b" => "</b>",
        "u" => "</u>",
        "s" => "</s>",
        _ => "</i>",
    }
}

/// A message as the page shows it; one by the same author within seven
/// minutes of the last joins its group, as Discord's client groups them.
fn render(message: &Value, last: &mut Option<(String, i64)>) -> String {
    let author = &message["author"];
    let user = author["id"].as_str().unwrap_or_default().to_owned();
    let name = display_name(author);
    let (shown_at, at) = when(message["timestamp"].as_str().unwrap_or_default());
    let mentions: HashMap<String, String> = message["mentions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|mentioned| {
            Some((
                mentioned["id"].as_str()?.to_owned(),
                display_name(mentioned),
            ))
        })
        .collect();
    let reply = message["referenced_message"].is_object();
    let grouped = !reply
        && last
            .as_ref()
            .is_some_and(|(previous, then)| *previous == user && at - then < 7 * 60);
    *last = Some((user.clone(), at));
    let mut out = String::new();
    let _ = write!(
        out,
        "<div class=\"message{}\" id=\"m{}\">",
        if grouped { " grouped" } else { "" },
        escape(message["id"].as_str().unwrap_or_default())
    );
    if reply {
        let original = &message["referenced_message"];
        let snippet: String = original["content"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(120)
            .collect();
        let _ = write!(
            out,
            "<div class=\"reply\">↪ <b>{}</b> {}</div>",
            escape(&display_name(&original["author"])),
            escape(&snippet)
        );
    }
    if grouped {
        out.push_str("<div class=\"gutter\"></div><div class=\"body\">");
    } else {
        let _ = write!(
            out,
            "<img class=\"avatar\" src=\"files/avatar-{}.png\" alt=\"\" onerror=\"this.removeAttribute('src')\"><div class=\"body\"><div class=\"head\"><span class=\"name\">{}</span><span class=\"time\">{}</span></div>",
            escape(&user),
            escape(&name),
            shown_at
        );
    }
    // Discord's notices: someone joined, a pin, a call.
    let kind = message["type"].as_u64().unwrap_or(0);
    let content = message["content"].as_str().unwrap_or_default();
    if !matches!(kind, 0 | 19 | 20 | 23) {
        let notice = match kind {
            1 => "ha añadido a alguien al grupo.",
            2 => "ha quitado a alguien del grupo.",
            3 => "ha empezado una llamada.",
            4 => "ha cambiado el nombre del grupo.",
            5 => "ha cambiado el icono del grupo.",
            6 => "ha fijado un mensaje.",
            7 => "se ha unido al servidor.",
            8..=11 => "ha mejorado el servidor.",
            _ => "",
        };
        if !notice.is_empty() {
            let _ = write!(
                out,
                "<div class=\"notice\">{} {notice}</div>",
                escape(&name)
            );
        }
    }
    if !content.is_empty() {
        let _ = write!(out, "<div class=\"text\">{}", words(content, &mentions));
        if message["edited_timestamp"].is_string() {
            out.push_str(" <span class=\"edited\">(editado)</span>");
        }
        out.push_str("</div>");
    }
    for attachment in message["attachments"].as_array().into_iter().flatten() {
        let url = escape(attachment["url"].as_str().unwrap_or_default());
        let filename = escape(attachment["filename"].as_str().unwrap_or("file"));
        let kind = attachment["content_type"].as_str().unwrap_or_default();
        if kind.starts_with("image/") {
            let _ = write!(
                out,
                "<a href=\"{url}\" target=\"_blank\"><img class=\"picture\" src=\"{url}\" alt=\"{filename}\" loading=\"lazy\"></a>"
            );
        } else if kind.starts_with("video/") {
            let _ = write!(
                out,
                "<video class=\"picture\" src=\"{url}\" controls preload=\"metadata\"></video>"
            );
        } else if kind.starts_with("audio/") {
            let _ = write!(
                out,
                "<audio src=\"{url}\" controls preload=\"none\"></audio>"
            );
        } else {
            let size = attachment["size"].as_u64().unwrap_or(0);
            let _ = write!(
                out,
                "<a class=\"file\" href=\"{url}\" target=\"_blank\">📄 {filename} <span>{:.1} MB</span></a>",
                size as f64 / 1_048_576.0
            );
        }
    }
    for embed in message["embeds"].as_array().into_iter().flatten() {
        let title = embed["title"].as_str().unwrap_or_default();
        let description = embed["description"].as_str().unwrap_or_default();
        let link = embed["url"].as_str().unwrap_or_default();
        let picture = embed["image"]["url"]
            .as_str()
            .or_else(|| embed["thumbnail"]["url"].as_str());
        if title.is_empty() && description.is_empty() && picture.is_none() {
            continue;
        }
        let color = embed["color"]
            .as_u64()
            .map_or_else(|| "#4e5058".to_owned(), |color| format!("#{color:06x}"));
        let _ = write!(out, "<div class=\"embed\" style=\"border-color:{color}\">");
        if let Some(provider) = embed["provider"]["name"].as_str() {
            let _ = write!(out, "<div class=\"provider\">{}</div>", escape(provider));
        }
        if !title.is_empty() {
            if link.is_empty() {
                let _ = write!(out, "<div class=\"title\">{}</div>", escape(title));
            } else {
                let _ = write!(
                    out,
                    "<a class=\"title\" href=\"{}\" target=\"_blank\" rel=\"noopener\">{}</a>",
                    escape(link),
                    escape(title)
                );
            }
        }
        if !description.is_empty() {
            let _ = write!(out, "<div>{}</div>", words(description, &mentions));
        }
        if let Some(picture) = picture {
            let _ = write!(
                out,
                "<img class=\"picture\" src=\"{}\" loading=\"lazy\" alt=\"\">",
                escape(picture)
            );
        }
        out.push_str("</div>");
    }
    for sticker in message["sticker_items"].as_array().into_iter().flatten() {
        let _ = write!(
            out,
            "<div class=\"sticker\">[Sticker: {}]</div>",
            escape(sticker["name"].as_str().unwrap_or_default())
        );
    }
    let reactions: Vec<String> = message["reactions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|reaction| {
            let emoji = &reaction["emoji"];
            let shown = match emoji["id"].as_str() {
                Some(id) => format!(
                    "<img class=\"emoji\" src=\"files/{}\" alt=\"\">",
                    emoji_file(id, emoji["animated"].as_bool().unwrap_or(false))
                ),
                None => escape(emoji["name"].as_str().unwrap_or_default()),
            };
            format!(
                "<span class=\"reaction\">{shown} {}</span>",
                reaction["count"].as_u64().unwrap_or(1)
            )
        })
        .collect();
    if !reactions.is_empty() {
        let _ = write!(out, "<div class=\"reactions\">{}</div>", reactions.concat());
    }
    out.push_str("</div></div>\n");
    out
}

fn head(title: &str, count: usize) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"es\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{0}</title><style>{STYLE}</style></head><body><header><h1>{0}</h1><p>{count} mensajes · exportado con DiscFast</p></header><main>\n",
        escape(title)
    )
}

const TAIL: &str = "</main></body></html>\n";

const STYLE: &str = "\
body{margin:0;background:#313338;color:#dbdee1;font:16px/1.375 'gg sans','Segoe UI',system-ui,sans-serif}\
header{position:sticky;top:0;background:#2b2d31;padding:12px 20px;border-bottom:1px solid #1f2023;z-index:1}\
header h1{margin:0;font-size:18px;color:#f2f3f5}header p{margin:2px 0 0;font-size:13px;color:#949ba4}\
main{padding:16px 0 40px}\
.message{display:flex;flex-wrap:wrap;padding:2px 20px 2px 16px;margin-top:16px}\
.message.grouped{margin-top:0}.message:hover{background:#2e3035}\
.reply{width:100%;padding-left:56px;font-size:14px;color:#949ba4;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}\
.avatar{width:40px;height:40px;border-radius:50%;margin-right:16px;flex:none;background:#5865f2;color:transparent}\
.gutter{width:56px;flex:none}.body{flex:1;min-width:0}\
.head .name{font-weight:600;color:#f2f3f5;margin-right:8px}.head .time{font-size:12px;color:#949ba4}\
.text{white-space:pre-wrap;word-wrap:break-word}.edited{font-size:11px;color:#949ba4}\
.notice{color:#949ba4;font-style:italic}\
.mention{background:rgba(88,101,242,.3);color:#c9cdfb;border-radius:3px;padding:0 2px}\
.quote{display:inline-block;border-left:4px solid #4e5058;padding-left:8px}\
.spoiler{background:#1e1f22;color:transparent;border-radius:3px}.spoiler:hover{color:inherit}\
code{background:#2b2d31;border-radius:4px;padding:0 3px;font-size:14px}\
pre{background:#2b2d31;border:1px solid #1e1f22;border-radius:4px;padding:8px;white-space:pre-wrap;font-size:14px}\
a{color:#00a8fc;text-decoration:none}a:hover{text-decoration:underline}\
.emoji{width:22px;height:22px;vertical-align:bottom}\
.picture{display:block;max-width:min(520px,100%);max-height:400px;border-radius:8px;margin-top:6px}\
.file{display:inline-block;margin-top:6px;background:#2b2d31;border:1px solid #1e1f22;border-radius:8px;padding:10px 14px}\
.file span{color:#949ba4;font-size:12px;margin-left:6px}\
.embed{margin-top:6px;max-width:520px;background:#2b2d31;border-left:4px solid;border-radius:4px;padding:8px 12px}\
.embed .provider{font-size:12px;color:#949ba4}.embed .title{display:block;font-weight:600;color:#00a8fc}\
.sticker{color:#949ba4;font-style:italic}\
.reactions{margin-top:4px}.reaction{display:inline-block;background:#2b2d31;border-radius:8px;padding:2px 6px;margin-right:4px;font-size:14px}\
";

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A channel of `count` messages, ids 1 to `count`, each third with a
    /// picture, given in Discord's pages of a hundred.
    struct Fake {
        count: u64,
    }

    impl Source for Fake {
        async fn page(&self, before: Option<&str>) -> Result<Vec<Value>> {
            let below = before.map_or(self.count + 1, |id| id.parse().unwrap());
            Ok((1..below)
                .rev()
                .take(100)
                .map(|id| {
                    let attachments = if id % 3 == 0 {
                        json!([{"url": format!("https://cdn/{id}.png"), "filename": "foto.png", "content_type": "image/png"}])
                    } else {
                        json!([])
                    };
                    json!({
                        "id": id.to_string(),
                        "type": 0,
                        "content": format!("mensaje {id}"),
                        "timestamp": "2026-12-18T10:00:00+00:00",
                        "author": {"id": (id % 2).to_string(), "username": "u"},
                        "attachments": attachments,
                    })
                })
                .collect())
        }

        async fn file(&self, url: &str, _: usize) -> Result<Vec<u8>> {
            Ok(url.as_bytes().to_vec())
        }
    }

    #[tokio::test]
    async fn a_long_chat_is_saved_whole_oldest_first_with_its_files() {
        let folder = tempfile::tempdir().expect("folder");
        let reports = std::sync::Mutex::new(vec![]);
        let page = save_all(&Fake { count: 250 }, "#general", folder.path(), |done| {
            reports.lock().unwrap().push(done);
        })
        .await
        .expect("saved");
        let reports = reports.into_inner().unwrap();
        assert_eq!(reports.len(), 3, "a report a page");
        assert_eq!(reports.last().map(|done| done.messages), Some(250));
        let html = std::fs::read_to_string(&page).expect("page");
        let first = html.find("mensaje 1<").expect("the first");
        let last = html.find("mensaje 250<").expect("the last");
        assert!(first < last, "oldest first");
        assert!(html.contains("<p>250 mensajes"));
        let messages: Vec<Value> =
            serde_json::from_slice(&std::fs::read(folder.path().join("messages.json")).unwrap())
                .expect("json");
        assert_eq!(messages.len(), 250);
        assert_eq!(messages[0]["id"], "1");
        assert_eq!(messages[2]["attachments"][0]["url"], "files/3-foto.png");
        assert_eq!(
            std::fs::read(folder.path().join("files/3-foto.png")).unwrap(),
            b"https://cdn/3.png"
        );
        // Two authors' avatars, and the pictures of 83 messages.
        assert!(folder.path().join("files/avatar-0.png").exists());
        assert!(folder.path().join("files/avatar-1.png").exists());
        assert!(
            !folder.path().join("pages").exists(),
            "the pages go once done"
        );
    }

    #[test]
    fn words_keep_their_marks_and_nothing_runs_as_html() {
        let mentions: HashMap<String, String> = [("7".to_owned(), "Ana".to_owned())].into();
        let html = words(
            "**hola** <@7> y <script>x</script> `a<b` https://ejemplo.es/a?b=1&c=2 <:wave:42>",
            &mentions,
        );
        assert!(html.contains("<b>hola</b>"), "{html}");
        assert!(
            html.contains("<span class=\"mention\">@Ana</span>"),
            "{html}"
        );
        assert!(html.contains("&lt;script&gt;"), "{html}");
        assert!(html.contains("<code>a&lt;b</code>"), "{html}");
        assert!(
            html.contains("<a href=\"https://ejemplo.es/a?b=1&amp;c=2\""),
            "{html}"
        );
        assert!(html.contains("src=\"files/emoji-42.png\""), "{html}");
        // A lone star isn't a mark.
        assert_eq!(words("2 * 3", &HashMap::new()), "2 * 3");
        assert!(words("```\nfn a() {}\n```", &HashMap::new()).contains("<pre>\nfn a() {}</pre>"));
    }

    #[test]
    fn a_message_shows_its_author_files_and_reactions_and_groups_with_the_last() {
        let message = |id: &str, at: &str| {
            json!({
                "id": id,
                "type": 0,
                "content": "mira esto",
                "timestamp": at,
                "author": {"id": "7", "username": "ana", "global_name": "Ana"},
                "attachments": [{"url": "files/1-foto.png", "filename": "foto.png", "content_type": "image/png"}],
                "reactions": [{"emoji": {"name": "🔥"}, "count": 3}],
            })
        };
        let mut last = None;
        let first = render(&message("1", "2026-12-18T10:00:00+00:00"), &mut last);
        assert!(first.contains("class=\"name\">Ana<"), "{first}");
        assert!(first.contains("src=\"files/avatar-7.png\""), "{first}");
        assert!(first.contains("src=\"files/1-foto.png\""), "{first}");
        assert!(first.contains("🔥 3"), "{first}");
        let second = render(&message("2", "2026-12-18T10:03:00+00:00"), &mut last);
        assert!(second.contains("message grouped"), "{second}");
        let later = render(&message("3", "2026-12-18T11:00:00+00:00"), &mut last);
        assert!(!later.contains("grouped"), "{later}");
    }

    #[test]
    fn file_and_folder_names_are_safe() {
        assert_eq!(safe_name("../../evil.exe"), "_.._evil.exe");
        assert_eq!(safe_name("foto de ana.png"), "foto_de_ana.png");
        assert_eq!(
            folder_name("Amigos - #general: hoy/ayer", "2026-12-18"),
            "Amigos - general hoy ayer 2026-12-18"
        );
        assert_eq!(folder_name("@Ana", "2026-12-18"), "@Ana 2026-12-18");
    }

    /// Writes a sample page to look at: `cargo test -p yapfast-discord --lib
    /// export_sample -- --ignored`, then open `.local/export-sample`.
    #[test]
    #[ignore = "writes a sample for the eye"]
    fn export_sample() {
        let messages = [
            json!({"id":"1","type":0,"content":"¡Buenas! ¿Quién se apunta esta noche a una partida? **A las 22:00** en el canal de voz","timestamp":"2026-12-18T19:02:00+00:00","author":{"id":"7","global_name":"Ana"},"reactions":[{"emoji":{"name":"🔥"},"count":3},{"emoji":{"name":"👍"},"count":5}]}),
            json!({"id":"2","type":0,"content":"Yo me apunto, llevo `discfast` abierto todo el día","timestamp":"2026-12-18T19:03:00+00:00","author":{"id":"7","global_name":"Ana"},"edited_timestamp":"2026-12-18T19:04:00+00:00"}),
            json!({"id":"3","type":19,"content":"Contad conmigo <@7>, mirad la captura de ayer","timestamp":"2026-12-18T19:20:00+00:00","author":{"id":"8","global_name":"Poxi"},"mentions":[{"id":"7","global_name":"Ana"}],"referenced_message":{"content":"¡Buenas! ¿Quién se apunta esta noche a una partida?","author":{"global_name":"Ana"}},"attachments":[{"url":"https://placehold.co/480x270/png","filename":"captura.png","content_type":"image/png"},{"url":"files/x.zip","filename":"mapa-custom.zip","content_type":"application/zip","size":5242880}]}),
            json!({"id":"4","type":0,"content":"Mirad esto https://github.com/PoxiiTV/DiscFast","timestamp":"2026-12-18T19:25:00+00:00","author":{"id":"9","global_name":"Sam"},"embeds":[{"title":"PoxiiTV/DiscFast","description":"Cliente de Discord nativo, rápido y en español.","url":"https://github.com/PoxiiTV/DiscFast","color":15381127,"provider":{"name":"GitHub"}}]}),
        ];
        let mut html = head("Amigos - #general", messages.len());
        let mut last = None;
        for message in &messages {
            html.push_str(&render(message, &mut last));
        }
        html.push_str(TAIL);
        let out =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local/export-sample");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("index.html"), html).unwrap();
    }
}
