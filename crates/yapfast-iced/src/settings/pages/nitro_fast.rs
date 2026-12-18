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
        let translator = prefs.translator.unwrap_or(true);
        let languages: Vec<&str> = yapfast_core::translation::LANGUAGES
            .iter()
            .map(|(_, name)| *name)
            .collect();
        let to = prefs.translate_to.as_deref().unwrap_or("es");
        let to = yapfast_core::translation::LANGUAGES
            .iter()
            .position(|(code, _)| *code == to)
            .unwrap_or(0);
        let mut card = self.card(Card::Translator).push(self.flip(
            Key::Translator,
            translator,
            Pref::Translator,
        ));
        if translator {
            card = card
                .push(
                    self.row(Key::TranslateTo)
                        .end(self.end_dropdown(
                            crate::settings::Drop::TranslateTo,
                            &languages,
                            to,
                            |place| super::pref(Pref::TranslateTo(place)),
                        ))
                        .view(look),
                )
                .push(
                    self.row(Key::DeepLKey)
                        .below(crate::translate::key_settings(&self.cx))
                        .view(look),
                );
        }
        parts.extend(card.view(look));
        let split = prefs.split_long.unwrap_or(true);
        let typing = prefs.share_typing.unwrap_or(true);
        parts.extend(
            self.card(Card::Extras)
                .push(self.flip(
                    Key::KeepDeleted,
                    prefs.keep_deleted.unwrap_or(true),
                    Pref::KeepDeleted,
                ))
                .push(self.flip(Key::SplitLong, split, Pref::SplitLong))
                .push(self.flip(
                    Key::Transcribe,
                    prefs.transcribe.unwrap_or(false),
                    Pref::Transcribe,
                ))
                .push(self.flip(
                    Key::OwnSounds,
                    prefs.own_sounds.unwrap_or(false),
                    Pref::OwnSounds,
                ))
                .push(self.flip(
                    Key::ExportChats,
                    prefs.export_chats.unwrap_or(false),
                    Pref::ExportChats,
                ))
                .push(self.flip(
                    Key::ScheduleMessages,
                    prefs.schedule_messages.unwrap_or(false),
                    Pref::ScheduleMessages,
                ))
                .push(self.flip(
                    Key::ScamGuard,
                    prefs.scam_guard.unwrap_or(false),
                    Pref::ScamGuard,
                ))
                .push(self.flip(
                    Key::BigFiles,
                    prefs.big_files.unwrap_or(false),
                    Pref::BigFiles,
                ))
                .push(
                    self.switch(
                        Key::GhostTyping,
                        !typing,
                        Some(super::pref(Pref::ShareTyping(!typing))),
                    )
                    .view(look),
                )
                .push(self.flip(
                    Key::FriendAlerts,
                    prefs.friend_alerts.unwrap_or(false),
                    Pref::FriendAlerts,
                ))
                .push(self.flip(
                    Key::ActivityButton,
                    prefs.activity_button.unwrap_or(false),
                    Pref::ActivityButton,
                ))
                .push(self.flip(
                    Key::MiniPlayer,
                    prefs.mini_player.unwrap_or(false),
                    Pref::MiniPlayer,
                ))
                .push(self.flip(
                    Key::Platforms,
                    prefs.platforms.unwrap_or(false),
                    Pref::Platforms,
                ))
                .view(look),
        );
        parts.push(form::note(
            theme,
            "Also in DiscFast: the tile under the server list marks everything read, the call \
             card counts how long you've been in the call, and right-clicking someone in a call \
             turns them up to 400%.",
        ));
        let remote = self
            .row(Key::RemoteControl)
            .below(crate::remote_panel::settings(&self.cx));
        parts.extend(self.card(Card::Remote).push(remote.view(look)).view(look));
        let set = self.cx.lock.set();
        let pin = self
            .row(Key::AppLock)
            .badge(Some(if set { "On" } else { "Off" }))
            .below(crate::app_lock::settings(&self.cx, set));
        parts.extend(self.card(Card::AppLock).push(pin.view(look)).view(look));
        form::sections(parts)
    }
}
