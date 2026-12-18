//! DiscFast+'s chat export, as the window follows it: which chat is being
//! saved, how far it has gone, and where it went. The backend does the
//! work (`yapfast_discord::export`).

use super::*;

/// An export under way, or finished until its dialog closes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportJob {
    pub room: String,
    /// The chat's name, as the folder and the page call it.
    pub title: String,
    pub messages: usize,
    pub files: usize,
    /// The page to open, or why it couldn't be made; none while it runs.
    pub result: Option<Result<String, String>>,
}

impl AppState {
    /// A Discord conversation this account can read, which can be saved.
    pub fn can_export(&self, room: &str) -> bool {
        self.export_chats
            && !self.preview
            && self.discord_online
            && Network::of(room) == Network::Discord
            && self.rooms.iter().any(|known| known.id == room)
    }

    /// A chat's name for its export: `Server - #general`, or `@Ana`.
    fn export_title(&self, room: &str) -> String {
        let Some(chosen) = self.rooms.iter().find(|known| known.id == room) else {
            return room.to_owned();
        };
        let place = self.destination(chosen);
        let server = discord::parse_room(room)
            .filter(|(guild, _)| *guild != discord::DM_GUILD)
            .and_then(|(guild, _)| {
                let id = discord::server_id(guild);
                self.servers.iter().find(|server| server.id == id)
            })
            .map(|server| server.name.clone());
        match server {
            Some(server) => format!("{server} - {place}"),
            None => place,
        }
    }
}

impl Application {
    /// Starts saving `room` whole, unless an export is under way.
    pub(super) fn export_chat(&mut self, room: String) -> Vec<Effect> {
        if !self.state.can_export(&room)
            || self
                .state
                .export
                .as_ref()
                .is_some_and(|job| job.result.is_none())
        {
            return vec![];
        }
        let title = self.state.export_title(&room);
        let date = chrono::Local::now().format("%Y-%m-%d %H.%M").to_string();
        let folder =
            crate::documents_folder().join(yapfast_discord::export::folder_name(&title, &date));
        self.state.export = Some(ExportJob {
            room: room.clone(),
            title: title.clone(),
            ..ExportJob::default()
        });
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::ExportChat {
                room,
                title,
                folder,
            },
        ))]
    }

    pub(super) fn export_progress(&mut self, messages: usize, files: usize) {
        if let Some(job) = &mut self.state.export {
            job.messages = messages;
            job.files = files;
        }
    }

    pub(super) fn exported(&mut self, result: Result<String, String>) {
        if let Some(job) = &mut self.state.export {
            job.result = Some(result);
        }
    }
}
