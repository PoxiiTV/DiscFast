//! DiscFast+'s chat export, run in the background: the conversation's
//! messages and files saved into its folder.

use super::*;

/// Runs an export, or stops one, or gives back any other command.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let (room, title, folder) = match command {
        Command::Discord(DiscordCommand::StopExport) => {
            yapfast_discord::export::stop();
            return None;
        }
        Command::Discord(DiscordCommand::ExportChat {
            room,
            title,
            folder,
        }) => (room, title, folder),
        command => return Some(command),
    };
    let discord = match discord {
        Ok(discord) => discord.clone(),
        Err(why) => {
            let _ = events.send(Event::Exported(Err(why.into())));
            return None;
        }
    };
    let events = events.clone();
    tokio::spawn(async move {
        let result = match discord::parse_room(&room) {
            Some((_, channel)) => {
                let progress = {
                    let events = events.clone();
                    move |done: yapfast_discord::export::Progress| {
                        let _ = events.send(Event::ExportProgress {
                            messages: done.messages,
                            files: done.files,
                        });
                    }
                };
                yapfast_discord::export::export(&discord, channel, &title, &folder, progress)
                    .await
                    .map(|page| page.to_string_lossy().into_owned())
                    .map_err(|error| error.to_string())
            }
            None => Err("Only Discord conversations can be exported.".into()),
        };
        let _ = events.send(Event::Exported(result));
    });
    None
}
