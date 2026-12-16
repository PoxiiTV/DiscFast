//! DiscFast+'s platform marks, off unless turned on: beside a member's
//! name, a mark for each device they're signed in on (desktop, phone, web,
//! console, VR), in that device's status colour, as Vencord's
//! PlatformIndicators draws them. Discord says which in each presence's
//! `client_status`, which the backend already keeps.

use iced::Element;

use crate::{app::Message, controls, ctx::Ctx, pictures::Icon, widgets::Pic};

/// Discord's status colours: online, idle, do not disturb.
const ONLINE: u32 = 0x23a55a;
const IDLE: u32 = 0xf0b232;
const BUSY: u32 = 0xf23f43;

pub fn marks<'a>(cx: Ctx<'a>, user: &str) -> Vec<Element<'a, Message>> {
    let Some(platforms) = cx.app.platforms(user) else {
        return Vec::new();
    };
    platforms
        .each()
        .map(|(device, status)| {
            let (icon, name) = match device {
                "desktop" => (Icon::PlatformDesktop, "Desktop"),
                "mobile" => (Icon::PlatformMobile, "Mobile"),
                "web" => (Icon::PlatformWeb, "Web"),
                "embedded" => (Icon::PlatformConsole, "Console"),
                _ => (Icon::PlatformVr, "VR"),
            };
            let ink = match status {
                "online" => ONLINE,
                "idle" => IDLE,
                _ => BUSY,
            };
            let side = icon.platform_side(true).unwrap_or(14);
            iced::widget::tooltip(
                Pic::square(cx.look.icon(icon, side, ink), side as f32),
                controls::tip(cx.look.theme, name),
                iced::widget::tooltip::Position::Top,
            )
            .into()
        })
        .collect()
}
