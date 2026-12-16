//! DiscFast+, DiscFast's own page: NitroFAST, the extras and the PIN lock.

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
        let prefs = &self.cx.layout.prefs;
        let on = prefs.nitro_fast.unwrap_or(true);
        let mut parts = vec![form::note(
            theme,
            "What DiscFast adds to Discord, all on your computer.",
        )];
        parts.extend(
            self.card(Card::NitroFast)
                .push(self.flip(Key::NitroFast, on, Pref::NitroFast))
                .view(look),
        );
        let typing = prefs.share_typing.unwrap_or(true);
        parts.extend(
            self.card(Card::Extras)
                .push(
                    self.switch(
                        Key::GhostTyping,
                        !typing,
                        Some(super::pref(Pref::ShareTyping(!typing))),
                    )
                    .view(look),
                )
                .view(look),
        );
        parts.push(form::note(
            theme,
            "Also in DiscFast: the tile under the server list marks everything read, the call \
             card counts how long you've been in the call, and right-clicking someone in a call \
             turns them up to 400%.",
        ));
        let set = self.cx.lock.set();
        let pin = self
            .row(Key::AppLock)
            .badge(Some(if set { "On" } else { "Off" }))
            .below(crate::app_lock::settings(&self.cx, set));
        parts.extend(self.card(Card::AppLock).push(pin.view(look)).view(look));
        form::sections(parts)
    }
}
