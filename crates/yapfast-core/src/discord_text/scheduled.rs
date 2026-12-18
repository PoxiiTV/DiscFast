//! DiscFast+'s scheduled messages, sent when their time comes: straight to
//! their room, open or not, as a sticker is.

use super::*;

/// Sends a scheduled message, or gives back any other command.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let Command::Discord(DiscordCommand::SendScheduled { id, room, body }) = command else {
        return Some(command);
    };
    let discord = match discord {
        Ok(discord) => discord.clone(),
        Err(why) => {
            let _ = events.send(Event::ScheduledSent {
                id,
                result: Err(why.into()),
            });
            return None;
        }
    };
    let events = events.clone();
    tokio::spawn(async move {
        let result = match discord::parse_room(&room) {
            Some((guild, channel)) => {
                let nonce = yapfast_discord::message::nonce();
                let sending = yapfast_discord::api::Sending {
                    nonce: &nonce,
                    reply: None,
                    ping_reply: false,
                    silent: false,
                };
                discord
                    .send(guild, channel, &body, sending, vec![])
                    .await
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            }
            None => Err("Scheduled messages go to Discord only.".into()),
        };
        let _ = events.send(Event::ScheduledSent { id, result });
    });
    None
}
