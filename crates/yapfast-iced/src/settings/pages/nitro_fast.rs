//! NitroFAST, DiscFast's own page: what it does, and its switch.

use iced::Element;

use super::Pref;
use crate::{
    app::Message,
    form,
    settings::{Card, Key, Page},
};

impl<'a> Page<'a> {
    pub(in crate::settings) fn nitro_fast_page(self) -> Element<'a, Message> {
        let look = self.cx.look;
        let theme = look.theme;
        let on = self.cx.layout.prefs.nitro_fast.unwrap_or(true);
        let mut parts = vec![form::note(
            theme,
            "Emoji and stickers from any server, without Nitro. The emoji and sticker pickers have no locks: what Discord wouldn't let you send goes as a link to its picture, and links like that sent to you show as the emoji or sticker they are. Lottie stickers and reactions still need Nitro.",
        )];
        parts.extend(
            self.card(Card::NitroFast)
                .push(self.flip(Key::NitroFast, on, Pref::NitroFast))
                .view(look),
        );
        form::sections(parts)
    }
}
