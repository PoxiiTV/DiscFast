//! The mini player above the account's card: Spain's radio stations, which
//! play as a sound file does ([`crate::playback`]), endlessly, and the
//! linked Spotify, through the controls Discord's Spotify link lends
//! ([`yapfast_discord::spotify`]).
//!
//! Nothing here runs until the player is used: the stations are asked for
//! when its radio tab first opens, a station's worker runs only while it
//! plays, and Spotify is asked what plays only while its tab shows.

use serde_json::Value;
use tokio::sync::{mpsc::UnboundedSender, watch};
use yapfast_discord::{
    radio::{self, Station},
    service::Discord,
    spotify::{Command as SpotifyCommand, Refusal},
};

use crate::chat::{Event, Video};

/// What the player asks of the backend.
#[derive(Clone, Debug, PartialEq)]
pub enum MusicCommand {
    /// Spain's stations, from Radio Browser.
    Stations,
    /// Plays a station on these speakers, at this volume.
    Play {
        station: Station,
        speakers: Option<String>,
        volume: f32,
    },
    Stop,
    /// From 0 to 1, as the slider stands.
    Volume(f32),
    Spotify(SpotifyCommand),
}

/// What the backend tells the player.
#[derive(Clone, Debug, PartialEq)]
pub enum MusicEvent {
    Stations(Result<Vec<Station>, String>),
    Radio(RadioNow),
    /// What Spotify plays now, as [`yapfast_discord::spotify`] gives it, or
    /// why it couldn't be controlled.
    Spotify(Result<Value, String>),
}

/// The station playing, and how it goes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RadioNow {
    pub station: Option<Station>,
    /// Until its sound starts.
    pub loading: bool,
    /// What it says it plays, when it says.
    pub title: String,
    /// Why it stopped, in words for the person.
    pub error: Option<String>,
}

/// What the player shows, kept in the app's state.
#[derive(Clone, Debug)]
pub struct MusicView {
    /// How loud the radio plays, from 0 to 1.
    pub volume: f32,
    pub stations: Vec<Station>,
    /// The stations were asked for and haven't come.
    pub listing: bool,
    pub stations_error: Option<String>,
    pub radio: RadioNow,
    pub spotify: Option<Value>,
    pub spotify_error: Option<String>,
}

impl Default for MusicView {
    fn default() -> Self {
        Self {
            volume: 0.7,
            stations: Vec::new(),
            listing: false,
            stations_error: None,
            radio: RadioNow::default(),
            spotify: None,
            spotify_error: None,
        }
    }
}

impl MusicView {
    pub fn apply(&mut self, event: MusicEvent) {
        match event {
            MusicEvent::Stations(Ok(stations)) => {
                self.listing = false;
                self.stations_error = None;
                self.stations = stations;
            }
            MusicEvent::Stations(Err(error)) => {
                self.listing = false;
                self.stations_error = Some(error);
            }
            MusicEvent::Radio(now) => self.radio = now,
            MusicEvent::Spotify(Ok(now)) => {
                self.spotify_error = None;
                self.spotify = (!now.is_null()).then_some(now);
            }
            MusicEvent::Spotify(Err(error)) => self.spotify_error = Some(error),
        }
    }
}

/// A station playing: its sound in a worker, as a sound file plays, and
/// what it says it plays.
// ponytail: the stream goes to a temporary file as a downloading sound file
// does, about a megabyte a minute, gone when it stops; restart the station
// past some size if hours-long listening ever matters.
pub(crate) struct Radio {
    playback: crate::playback::Playback,
    station: Station,
    titles: watch::Receiver<String>,
}

/// What woke the station playing.
pub(crate) enum RadioWake {
    Playback(crate::playback::Wake),
    Title,
}

impl Radio {
    /// Starts playing `station` on `speakers`, at `volume`.
    pub(crate) fn start(
        station: Station,
        speakers: Option<String>,
        volume: f32,
    ) -> anyhow::Result<Self> {
        let (told, titles) = watch::channel(String::new());
        let url = station.url.clone();
        let fetch = move |from: u64, _to: Option<u64>| {
            let (url, told) = (url.clone(), told.clone());
            async move {
                // A stream plays from its start only.
                if from > 0 {
                    anyhow::bail!("a station can't be played from partway");
                }
                radio::listen(&url, told).await
            }
        };
        let directory = yapfast_discord::cache::videos()
            .unwrap_or_else(|| std::env::temp_dir().join("yapfast-videos"));
        let video = Video {
            room: String::new(),
            item: station.id.clone(),
            index: 0,
            audio: true,
            frames: None,
            played_ms: None,
            duration_ms: None,
            size: None,
            loading: true,
            playing: true,
            ended: false,
            sound: true,
            muted: false,
            volume,
            error: None,
        };
        let playback =
            crate::playback::Playback::start(video, &directory, None, None, speakers, fetch)?;
        Ok(Self {
            playback,
            station,
            titles,
        })
    }

    /// Waits for the worker, the download or a new title. Cancel safe.
    pub(crate) async fn wait(&mut self) -> RadioWake {
        tokio::select! {
            wake = self.playback.wait() => RadioWake::Playback(wake),
            Ok(()) = self.titles.changed() => RadioWake::Title,
        }
    }

    /// Takes what woke it; false once it stopped.
    pub(crate) fn handle(&mut self, wake: RadioWake) -> bool {
        match wake {
            RadioWake::Playback(wake) => {
                let going = self.playback.handle(wake);
                going && !self.playback.video.ended
            }
            RadioWake::Title => true,
        }
    }

    pub(crate) fn volume(&mut self, volume: f32) {
        self.playback
            .command(crate::chat::VideoCommand::Volume(volume));
    }

    /// How it goes, for the player; `going` false once it stopped.
    pub(crate) fn now(&self, going: bool) -> RadioNow {
        let video = &self.playback.video;
        RadioNow {
            station: Some(self.station.clone()),
            loading: going && video.loading,
            title: self.titles.borrow().clone(),
            error: (!going).then(|| "The station stopped broadcasting.".to_owned()),
        }
    }
}

/// Asks Radio Browser for the stations, telling what came.
pub(crate) fn stations(events: &UnboundedSender<Event>) {
    let events = events.clone();
    tokio::spawn(async move {
        let stations = radio::stations().await.map_err(|error| {
            tracing::warn!(
                error = format!("{error:#}"),
                "could not list radio stations"
            );
            "The stations couldn't be loaded.".to_owned()
        });
        let _ = events.send(Event::Music(MusicEvent::Stations(stations)));
    });
}

/// Carries out a Spotify command, then tells what plays after it: Spotify
/// takes a moment to show a command's effect.
pub(crate) fn spotify(discord: &Discord, command: SpotifyCommand, events: &UnboundedSender<Event>) {
    let (discord, events) = (discord.clone(), events.clone());
    tokio::spawn(async move {
        let asked_now = command == SpotifyCommand::Now;
        let mut answer = discord.spotify(command).await;
        if !asked_now && answer.is_ok() {
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
            answer = discord.spotify(SpotifyCommand::Now).await;
        }
        let answer = answer.map_err(|refusal| words(&refusal).to_owned());
        let _ = events.send(Event::Music(MusicEvent::Spotify(answer)));
    });
}

/// Why Spotify couldn't be controlled, for the person.
fn words(refusal: &Refusal) -> &'static str {
    match refusal {
        Refusal::NotLinked => "Link Spotify in Discord's settings, under Connections.",
        Refusal::Premium => "Spotify only lets Premium accounts control it.",
        Refusal::NoDevice => "Open Spotify on any device and play something.",
        Refusal::RateLimited(_) => "Spotify asked to wait a moment.",
        Refusal::Spotify(_) => "Spotify didn't answer.",
    }
}

/// The station playing's next wake, or never without one.
pub(crate) async fn next(radio: &mut Option<Radio>) -> RadioWake {
    match radio {
        Some(radio) => radio.wait().await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A few seconds of an MP3 and an AAC station decode as a sound file's:
    /// `cargo test -p yapfast-core --lib music -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "reaches two stations"]
    async fn real_stations_decode() {
        use futures_util::StreamExt;
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        for url in [
            "http://cadena100-streamers-mp3.flumotion.com/cope/cadena100.mp3",
            "https://stream.flaixfm.cat/icecast",
        ] {
            let (told, _titles) = watch::channel(String::new());
            let mut part = radio::listen(url, told).await.unwrap();
            let mut bytes = Vec::new();
            while bytes.len() < 256 * 1024 {
                bytes.extend(part.chunks.next().await.unwrap().unwrap());
            }
            let mut video = crate::video::Video::open_sound(std::io::Cursor::new(bytes)).unwrap();
            let mut decoded = 0;
            while decoded < 48_000 {
                video.decode_sound().unwrap().unwrap();
                let sound = video.sound();
                assert!(sound.rate > 0 && sound.channels > 0);
                decoded += sound.samples.len() / sound.channels;
            }
            println!("{url}: {:?} decoded", video.sound);
        }
    }

    #[test]
    fn the_view_follows_what_the_backend_tells() {
        let mut view = MusicView {
            listing: true,
            ..MusicView::default()
        };
        let station = Station {
            name: "Cadena 100".into(),
            ..Station::default()
        };
        view.apply(MusicEvent::Stations(Ok(vec![station.clone()])));
        assert!(!view.listing);
        assert_eq!(view.stations, [station]);
        view.apply(MusicEvent::Spotify(Ok(
            serde_json::json!({"track": "Despechá"}),
        )));
        assert_eq!(view.spotify.as_ref().unwrap()["track"], "Despechá");
        view.apply(MusicEvent::Spotify(Ok(Value::Null)));
        assert!(view.spotify.is_none());
        view.apply(MusicEvent::Spotify(Err("Premium".into())));
        assert_eq!(view.spotify_error.as_deref(), Some("Premium"));
    }
}
