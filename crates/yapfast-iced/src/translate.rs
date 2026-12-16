//! DiscFast+'s translator. A message's menu and its hover bar translate it
//! into the reader's language, shown under it until Show original; the
//! composer's button translates the draft into the language chosen in
//! Settings → DiscFast+, to read over before sending. Google's free
//! translator is used (MyMemory when Google won't answer), or DeepL with
//! the person's own key, kept beside the logins. The text goes to that
//! service and nowhere else.

use std::time::Duration;

use iced::{
    Element, Task,
    widget::{column, mouse_area, row, text},
};
use yapfast_core::translation::{LANGUAGES, Translation, language_name};

use crate::{
    app::{App, Message},
    ctx::Ctx,
};

/// The DeepL key's name beside the logins.
#[cfg_attr(test, allow(dead_code, reason = "the tests keep the key in memory"))]
const DEEPL_KEY: &str = "discfast-deepl-key";
/// The reader's language: the interface's.
const READER: &str = "es";
/// The longest text sent to be translated, in bytes.
const LONGEST: usize = 6_000;

#[derive(Clone, Debug)]
pub enum Event {
    /// Translate a message; one translated shows its original again.
    Toggle(String),
    Translated(String, Result<(String, String), String>),
    /// The composer's draft, into the chosen language.
    Draft,
    DraftTranslated(String, Result<(String, String), String>),
    /// Settings' DeepL key field, its Save and its Remove.
    KeyField(String),
    SaveKey,
    RemoveKey,
}

/// The translator's own state: Settings' key field, whether a key is kept,
/// what Save or Remove said, and the room whose draft is being translated.
#[derive(Debug, Default)]
pub struct Translator {
    key_field: String,
    pub has_key: bool,
    note: Option<(&'static str, bool)>,
    drafting: Option<String>,
}

#[cfg(not(test))]
fn load_key() -> Option<String> {
    yapfast_core::yapfast_discord::token::discfast_secret(DEEPL_KEY)
        .ok()
        .flatten()
}

#[cfg(not(test))]
fn keep_key(key: Option<&str>) -> bool {
    yapfast_core::yapfast_discord::token::set_discfast_secret(DEEPL_KEY, key).is_ok()
}

// The tests keep the key in memory, never in the computer's store.
#[cfg(test)]
thread_local! {
    static KEY: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn load_key() -> Option<String> {
    KEY.with(|key| key.borrow().clone())
}

#[cfg(test)]
fn keep_key(key: Option<&str>) -> bool {
    KEY.with(|slot| *slot.borrow_mut() = key.map(str::to_owned));
    true
}

/// At start: whether a DeepL key is kept.
pub fn start(app: &mut App) {
    app.translator.has_key = load_key().is_some();
}

/// Whether the translator is on (Settings → DiscFast+; on unless turned off).
pub fn on(app: &App) -> bool {
    app.layout.prefs.translator.unwrap_or(true)
}

/// The language the draft is translated into.
pub fn draft_language(app: &App) -> &'static str {
    let chosen = app.layout.prefs.translate_to.as_deref().unwrap_or("es");
    LANGUAGES
        .iter()
        .find(|(code, _)| *code == chosen)
        .map_or("es", |(code, _)| code)
}

pub fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::Toggle(item) => {
            let translations = &mut app.client.app.state.translations;
            if translations.remove(&item).is_some() {
                return relaid(app);
            }
            if !on(app) {
                return Task::none();
            }
            let Some(body) = app
                .client
                .state()
                .message(&item)
                .map(|message| message.body.clone())
                .filter(|body| !body.trim().is_empty())
            else {
                return Task::none();
            };
            app.client
                .app
                .state
                .translations
                .insert(item.clone(), Translation::Working);
            let key = load_key();
            Task::batch([
                relaid(app),
                Task::perform(translate(body, READER, key), move |result| {
                    Message::Translate(Event::Translated(item.clone(), result))
                }),
            ])
        }
        Event::Translated(item, result) => {
            let translations = &mut app.client.app.state.translations;
            // Show original came first: nothing to show.
            if !translations.contains_key(&item) {
                return Task::none();
            }
            translations.insert(
                item,
                match result {
                    Ok((text, from)) => Translation::Done { text, from },
                    Err(why) => Translation::Failed(why),
                },
            );
            relaid(app)
        }
        Event::Draft => {
            let state = app.client.state();
            let (Some(room), draft) = (state.selected.clone(), app.composer.draft.text()) else {
                return Task::none();
            };
            if draft.trim().is_empty() || app.translator.drafting.is_some() {
                return Task::none();
            }
            app.translator.drafting = Some(room.clone());
            let key = load_key();
            Task::perform(translate(draft, draft_language(app), key), move |result| {
                Message::Translate(Event::DraftTranslated(room.clone(), result))
            })
        }
        Event::DraftTranslated(room, result) => {
            app.translator.drafting = None;
            // Another room is open now: its draft stays as it is.
            if app.client.state().selected.as_deref() != Some(room.as_str()) {
                return Task::none();
            }
            match result {
                Ok((text, _)) => crate::composer::replace_draft(app, text),
                Err(why) => {
                    app.client.app.state.notice = Some(why);
                    Task::none()
                }
            }
        }
        Event::KeyField(key) => {
            app.translator.key_field = key.trim().to_owned();
            app.translator.note = None;
            Task::none()
        }
        Event::SaveKey => {
            let translator = &mut app.translator;
            let key = std::mem::take(&mut translator.key_field);
            translator.note = Some(if key.is_empty() {
                ("Paste your DeepL key first.", true)
            } else if keep_key(Some(&key)) {
                translator.has_key = true;
                ("Saved. Translations now use DeepL.", false)
            } else {
                ("The key couldn't be saved.", true)
            });
            Task::none()
        }
        Event::RemoveKey => {
            let translator = &mut app.translator;
            translator.note = Some(if keep_key(None) {
                translator.has_key = false;
                ("Removed. Translations use Google again.", false)
            } else {
                ("The key couldn't be removed.", true)
            });
            Task::none()
        }
    }
}

/// The rows whose translation changed laid out again.
fn relaid(app: &mut App) -> Task<Message> {
    app.remeasure();
    Task::none()
}

/// What shows under a message with a translation: the translated text and
/// where it came from, with Show original; a note while it's asked for or
/// when it failed.
pub fn under<'a>(ctx: Ctx<'a>, item: &str) -> Option<Element<'a, Message>> {
    let translation = ctx.state.translations.get(item)?;
    let theme = ctx.look.theme;
    let size = crate::message::text_size(ctx);
    let small = theme.type_size("small", 12.0);
    let original = mouse_area(text("Show original").size(small).color(theme.accent_text()))
        .on_press(Message::Translate(Event::Toggle(item.to_owned())))
        .interaction(iced::mouse::Interaction::Pointer);
    let head = |words: String| {
        row![
            ctx.look
                .glyph(crate::pictures::Icon::Translate, 12, theme.muted),
            text(words).size(small).color(theme.muted),
            text("·").size(small).color(theme.muted),
            original,
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center)
    };
    Some(match translation {
        Translation::Working => text("Translating…").size(small).color(theme.muted).into(),
        Translation::Failed(why) => head(why.clone()).into(),
        Translation::Done { text: words, from } => column![
            head({
                // "Translated from English", the name in the interface's
                // language and lower case, as a sentence has it.
                if from.is_empty() {
                    yapfast_iced_kit::i18n::tr("Translated").into_owned()
                } else {
                    let name = language_name(from);
                    let name = yapfast_iced_kit::i18n::tr(&name).to_lowercase();
                    yapfast_iced_kit::i18n::tr(&format!("Translated from {name}")).into_owned()
                }
            }),
            // Shown as written, never through the interface's translation.
            iced::widget::Text::raw(words.clone())
                .size(size)
                .color(theme.text),
        ]
        .spacing(2)
        .padding(iced::Padding::ZERO.top(4))
        .into(),
    })
}

impl Translator {
    /// Whether the draft is being translated now.
    pub fn busy(&self) -> bool {
        self.drafting.is_some()
    }
}

/// Settings → DiscFast+'s DeepL key row: its field and buttons, and what
/// the last Save or Remove said.
pub fn key_settings<'a>(cx: &Ctx<'a>) -> Element<'a, Message> {
    use crate::controls::{Kind, action, field};
    let theme = cx.look.theme;
    let translator = cx.translator;
    let mut line = row![].spacing(8).align_y(iced::Alignment::Center);
    if translator.has_key {
        line = line.push(text("DeepL key saved").size(14).color(theme.text));
        line = line.push(action(
            theme,
            "Remove key",
            Kind::Ghost,
            Some(Message::Translate(Event::RemoveKey)),
        ));
    } else {
        line = line
            .push(
                field(
                    theme,
                    "translate-deepl-key",
                    "DeepL key (optional)",
                    &translator.key_field,
                    true,
                    true,
                )
                .on_input(|key| Message::Translate(Event::KeyField(key)))
                .on_submit(Message::Translate(Event::SaveKey))
                .width(iced::Length::Fill),
            )
            .push(action(
                theme,
                "Save key",
                Kind::Primary,
                Some(Message::Translate(Event::SaveKey)),
            ));
    }
    let mut body = column![line].spacing(8);
    if let Some((said, wrong)) = translator.note {
        body = body.push(if wrong {
            crate::form::error(theme, said)
        } else {
            text(said).size(14).color(theme.accent)
        });
    }
    body.into()
}

/// `body` in `to`, and the language it came from: by DeepL with a key;
/// otherwise by Google's translator, and by MyMemory when Google won't
/// answer (it turns some networks away).
async fn translate(
    body: String,
    to: &'static str,
    key: Option<String>,
) -> Result<(String, String), String> {
    const FAILED: &str = "Couldn't translate it. Check your connection and try again.";
    if body.len() > LONGEST {
        return Err("Too long to translate.".to_owned());
    }
    let client = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| FAILED.to_owned())?;
    if let Some(key) = key {
        return deepl(&client, &body, to, &key).await;
    }
    let google = format!(
        "https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl=auto&tl={to}&q={}",
        encoded(&body)
    );
    if let Some(answer) = fetch(&client, &google).await
        && let Some(translated) = read_google(&answer)
    {
        return Ok(translated);
    }
    let mymemory = format!(
        "https://api.mymemory.translated.net/get?langpair=Autodetect%7C{to}&q={}",
        encoded(&body)
    );
    fetch(&client, &mymemory)
        .await
        .and_then(|answer| read_mymemory(&answer))
        .ok_or_else(|| FAILED.to_owned())
}

/// A GET's text, when it answers with success.
async fn fetch(client: &reqwest::Client, address: &str) -> Option<String> {
    let response = client
        .get(address)
        .send()
        .await
        .inspect_err(|error| tracing::warn!(%error, "a translator didn't answer"))
        .ok()?;
    if !response.status().is_success() {
        tracing::warn!(status = %response.status(), "a translator said no");
        return None;
    }
    response.text().await.ok()
}

/// By DeepL, with the person's key: free keys end in `:fx` and have an
/// address of their own.
async fn deepl(
    client: &reqwest::Client,
    body: &str,
    to: &str,
    key: &str,
) -> Result<(String, String), String> {
    const FAILED: &str = "Couldn't translate it. Check your connection and try again.";
    let host = if key.ends_with(":fx") {
        "api-free.deepl.com"
    } else {
        "api.deepl.com"
    };
    let payload = serde_json::json!({
        "text": [body],
        "target_lang": to.to_ascii_uppercase(),
    });
    let response = client
        .post(format!("https://{host}/v2/translate"))
        .header("Authorization", format!("DeepL-Auth-Key {key}"))
        .header("Content-Type", "application/json")
        .body(payload.to_string())
        .send()
        .await
        .map_err(|_| FAILED.to_owned())?;
    match response.status().as_u16() {
        403 => return Err("DeepL refused the key. Check it in Settings → DiscFast+.".to_owned()),
        456 => return Err("Your DeepL key used up this month's characters.".to_owned()),
        _ if !response.status().is_success() => return Err(FAILED.to_owned()),
        _ => {}
    }
    let answer = response.text().await.map_err(|_| FAILED.to_owned())?;
    read_deepl(&answer).ok_or_else(|| FAILED.to_owned())
}

/// Google's answer: `[["text", "en"]]`, or `["text"]` when it names no
/// source.
fn read_google(answer: &str) -> Option<(String, String)> {
    let value: serde_json::Value = serde_json::from_str(answer).ok()?;
    let first = value.get(0)?;
    let (text, from) = match first.as_str() {
        Some(text) => (text, ""),
        None => (
            first.get(0)?.as_str()?,
            first.get(1)?.as_str().unwrap_or(""),
        ),
    };
    (!text.is_empty()).then(|| (text.to_owned(), from.to_owned()))
}

/// MyMemory's answer: `{"responseData": {"translatedText": "...",
/// "detectedLanguage": "en"}, "responseStatus": 200}`.
fn read_mymemory(answer: &str) -> Option<(String, String)> {
    let value: serde_json::Value = serde_json::from_str(answer).ok()?;
    if value.get("responseStatus")?.as_u64()? != 200 {
        return None;
    }
    let data = value.get("responseData")?;
    let text = data.get("translatedText")?.as_str()?.to_owned();
    let from = data
        .get("detectedLanguage")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    (!text.is_empty()).then_some((text, from))
}

/// DeepL's answer: `{"translations": [{"detected_source_language": "EN",
/// "text": "..."}]}`.
fn read_deepl(answer: &str) -> Option<(String, String)> {
    let value: serde_json::Value = serde_json::from_str(answer).ok()?;
    let first = value.get("translations")?.get(0)?;
    let text = first.get("text")?.as_str()?.to_owned();
    let from = first
        .get("detected_source_language")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned();
    Some((text, from))
}

/// `text` for a URL's query: every byte but the unreserved ones as `%XX`.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_answers_name_their_source_or_not() {
        assert_eq!(
            read_google(r#"[["Hola a todos. ¿Cómo estás?","en"]]"#),
            Some(("Hola a todos. ¿Cómo estás?".to_owned(), "en".to_owned()))
        );
        assert_eq!(
            read_google(r#"["Hola"]"#),
            Some(("Hola".to_owned(), String::new()))
        );
        assert_eq!(read_google("<html>"), None);
    }

    #[test]
    fn mymemory_answers_unless_its_quota_is_gone() {
        let answer = r#"{"responseData":{"translatedText":"Hola","detectedLanguage":"en"},"responseStatus":200}"#;
        assert_eq!(
            read_mymemory(answer),
            Some(("Hola".to_owned(), "en".to_owned()))
        );
        let gone = r#"{"responseData":{"translatedText":"MYMEMORY WARNING"},"responseStatus":429}"#;
        assert_eq!(read_mymemory(gone), None);
    }

    #[test]
    fn deepl_answers_name_their_source() {
        let answer = r#"{"translations":[{"detected_source_language":"EN","text":"Hola"}]}"#;
        assert_eq!(
            read_deepl(answer),
            Some(("Hola".to_owned(), "EN".to_owned()))
        );
    }

    /// The services for real, as the window asks them:
    /// `cargo test -p yapfast-iced translate::tests::for_real -- --ignored`.
    #[test]
    #[ignore = "reaches the translators over the network"]
    fn for_real() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let (text, from) = runtime
            .block_on(translate("Hello everyone".into(), "es", None))
            .expect("translated");
        println!("{from}: {text}");
        assert!(text.to_lowercase().contains("hola"), "{text}");
    }

    #[test]
    fn queries_escape_everything_but_the_unreserved() {
        assert_eq!(encoded("a b&c=ñ?"), "a%20b%26c%3D%C3%B1%3F");
    }
}
