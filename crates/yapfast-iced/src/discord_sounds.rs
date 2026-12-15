//! Discord's own sounds, for Settings → Sounds: downloaded from Discord's web
//! client's assets on this device (none ships with DiscFast) and kept as the
//! custom sound set's files.
//!
//! The addresses are Discord's web client's (`/assets/<hash>.mp3`); when
//! Discord changes them, `scripts/discfast-discord-sounds.py` finds the new
//! ones.

use std::sync::Arc;

use yapfast_core::themes::media::{self, SoundSlot};

const ASSETS: &str = "https://discord.com/assets/";

/// Each slot and Discord's file for it.
const FILES: [(SoundSlot, &str); 16] = [
    (SoundSlot::Join, "b135ff6c8e091b43.mp3"),
    (SoundSlot::Leave, "7b9a183742515fc2.mp3"),
    (SoundSlot::Mute, "2d3b4ba32c34c862.mp3"),
    (SoundSlot::Unmute, "e74c4a06134a20e4.mp3"),
    (SoundSlot::Deafen, "529ff198eac567af.mp3"),
    (SoundSlot::Undeafen, "b150f03c89944403.mp3"),
    (SoundSlot::Message, "3ed22d14f3c30bc4.mp3"),
    (SoundSlot::Mention, "3baf62fc7aebb0a3.mp3"),
    (SoundSlot::ViewerJoin, "3d2af2764581bb2e.mp3"),
    (SoundSlot::ViewerLeave, "24ae9dc0184bd570.mp3"),
    (SoundSlot::StreamStart, "abe52a3c92953edb.mp3"),
    (SoundSlot::StreamStop, "cbff07b5a83e0321.mp3"),
    (SoundSlot::PttActivate, "f5c8ec31889c5317.mp3"),
    (SoundSlot::PttDeactivate, "34b5969be3a063ba.mp3"),
    (SoundSlot::Ring, "c2a7111bb44b8da0.mp3"),
    (SoundSlot::Ringback, "5146737af413d88e.mp3"),
];

/// Downloads and decodes every sound; the first that fails stops it, so the
/// set is never half Discord's.
pub(crate) async fn fetch() -> Result<Vec<(SoundSlot, Arc<[i16]>)>, String> {
    const FAILED: &str = "Couldn't download Discord's sounds. Check your connection and try again.";
    let client = reqwest::Client::builder()
        .user_agent(yapfast_core::yapfast_discord::client::user_agent())
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(20))
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|_| FAILED)?;
    let mut sounds = Vec::with_capacity(FILES.len());
    for (slot, file) in FILES {
        let response = client
            .get(format!("{ASSETS}{file}"))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| {
                tracing::warn!(%error, file, "could not download a Discord sound");
                FAILED
            })?;
        let bytes = response.bytes().await.map_err(|_| FAILED)?;
        let samples = tokio::task::spawn_blocking(move || {
            media::decode_sound(std::path::Path::new(file), &bytes)
        })
        .await
        .map_err(|_| FAILED)?
        .map_err(|error| {
            tracing::warn!(%error, file, "a Discord sound didn't decode");
            "Discord's sounds changed and DiscFast can't play them yet.".to_owned()
        })?;
        // A call tone longer than a slot takes (Discord's ring loops) is cut
        // to it, as the custom set's files are kept: 48 kHz stereo.
        let mut samples = samples;
        samples.truncate((slot.longest() * yapfast_core::sounds::RATE as f32) as usize * 2);
        sounds.push((slot, Arc::from(samples)));
    }
    Ok(sounds)
}
