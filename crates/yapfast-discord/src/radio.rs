//! Radio: Spain's stations as Radio Browser (radio-browser.info), a free
//! and open directory its listeners keep, lists them, most listened first,
//! and one station's stream as it plays, with what it says it plays.
//!
//! A station's stream is an endless MP3 or AAC file, which the video player
//! plays as any sound file ([`crate::api::FilePart`]). Asked for it, a station
//! puts the song's title between the sound every so many bytes, in a block
//! of its own (Icecast's and SHOUTcast's "ICY" metadata); those blocks are
//! taken out here, and their title told.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use futures_util::{Stream, StreamExt};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::watch;

use crate::{api::FilePart, client};

/// Radio Browser's servers, tried in turn.
const DIRECTORIES: [&str; 3] = [
    "de1.api.radio-browser.info",
    "de2.api.radio-browser.info",
    "fi1.api.radio-browser.info",
];
/// The most stations listed.
const LISTED: usize = 300;
/// How long a station may stay silent before its stream counts as lost.
const SILENCE: Duration = Duration::from_secs(20);

/// One station.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Station {
    /// Radio Browser's id for it.
    pub id: String,
    pub name: String,
    /// Its stream.
    pub url: String,
    /// Its kind of music or talk, as its listeners tagged it.
    pub tags: String,
    /// MP3, AAC or AAC+, and how many kilobits a second, when known.
    pub codec: String,
    pub bitrate: u32,
}

/// A client of its own, so that Discord's cookies and login never reach a
/// station.
fn http(timeout: Option<Duration>) -> reqwest::Result<Client> {
    let builder = crate::net::with_proxy(Client::builder())
        .user_agent(client::user_agent())
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(SILENCE);
    match timeout {
        Some(timeout) => builder.timeout(timeout),
        None => builder,
    }
    .build()
}

/// Spain's stations, most listened first: those whose stream the player
/// plays, an MP3 or AAC file rather than an HLS playlist, once each.
pub async fn stations() -> Result<Vec<Station>> {
    let http = http(Some(Duration::from_secs(15)))?;
    let mut last = None;
    for directory in DIRECTORIES {
        let url = format!(
            "https://{directory}/json/stations/search?countrycode=ES&hidebroken=true&order=clickcount&reverse=true&limit=600"
        );
        let answer = async {
            let response = http.get(&url).send().await?.error_for_status()?;
            Ok::<Value, anyhow::Error>(serde_json::from_slice(&response.bytes().await?)?)
        };
        match answer.await {
            Ok(answer) => return Ok(listed(&answer)),
            Err(error) => last = Some(error),
        }
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("no directory")))
        .context("Radio Browser couldn't be reached")
}

/// The stations in Radio Browser's answer that the player plays, once each
/// by name and by stream.
fn listed(answer: &Value) -> Vec<Station> {
    let mut names = std::collections::HashSet::new();
    let mut urls = std::collections::HashSet::new();
    answer
        .as_array()
        .into_iter()
        .flatten()
        .filter(|station| station["hls"].as_u64() != Some(1))
        .filter(|station| {
            matches!(
                station["codec"].as_str().unwrap_or_default(),
                "MP3" | "AAC" | "AAC+"
            )
        })
        .filter_map(|station| {
            let url = station["url_resolved"]
                .as_str()
                .filter(|url| !url.is_empty())
                .or(station["url"].as_str())?
                .trim()
                .to_owned();
            let name = station["name"]
                .as_str()?
                .trim()
                .trim_start_matches('_')
                .trim();
            if name.is_empty() || !url.starts_with("http") {
                return None;
            }
            Some(Station {
                id: station["stationuuid"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                name: name.to_owned(),
                url,
                tags: station["tags"]
                    .as_str()
                    .unwrap_or_default()
                    .replace(',', ", "),
                codec: station["codec"].as_str().unwrap_or_default().to_owned(),
                bitrate: station["bitrate"].as_u64().unwrap_or(0) as u32,
            })
        })
        .filter(|station| {
            names.insert(station.name.to_lowercase()) && urls.insert(station.url.clone())
        })
        .take(LISTED)
        .collect()
}

/// A station's stream, from its start, its sound only: what it says it
/// plays goes to `titles` as it changes.
pub async fn listen(
    url: &str,
    titles: watch::Sender<String>,
) -> Result<FilePart<impl Stream<Item = Result<Vec<u8>>> + Send + Unpin + use<>>> {
    let response = http(None)?
        .get(url)
        .header("Icy-MetaData", "1")
        .send()
        .await
        .context("the station couldn't be reached")?;
    if !response.status().is_success() {
        bail!("the station answered {}", response.status());
    }
    let every = response
        .headers()
        .get("icy-metaint")
        .and_then(|value| value.to_str().ok()?.trim().parse::<usize>().ok())
        .filter(|&every| every > 0);
    if let Some(name) = response
        .headers()
        .get("icy-name")
        .and_then(|value| value.to_str().ok())
    {
        tracing::debug!(name, "listening to a station");
    }
    let mut icy = every.map(Icy::new);
    let chunks = response.bytes_stream().map(move |chunk| {
        let chunk = chunk.context("the station stopped sending")?;
        let Some(icy) = &mut icy else {
            return Ok(chunk.to_vec());
        };
        let mut sound = Vec::with_capacity(chunk.len());
        if let Some(title) = icy.strip(&chunk, &mut sound) {
            titles.send_replace(title);
        }
        Ok(sound)
    });
    Ok(FilePart {
        start: 0,
        size: None,
        chunks: Box::pin(chunks),
    })
}

/// Where a stream with ICY metadata stands: in its sound, or in a block of
/// metadata, which comes after every `every` bytes of sound with its length
/// first, in sixteens of bytes.
struct Icy {
    every: usize,
    /// Bytes of sound left before the next block.
    left: usize,
    /// The block being read: its length and what came of it.
    block: Option<(usize, Vec<u8>)>,
}

impl Icy {
    fn new(every: usize) -> Self {
        Self {
            every,
            left: every,
            block: None,
        }
    }

    /// Puts `input`'s sound in `sound`, and gives the title a block that
    /// ended in it says, if any.
    fn strip(&mut self, mut input: &[u8], sound: &mut Vec<u8>) -> Option<String> {
        let mut title = None;
        while !input.is_empty() {
            match &mut self.block {
                None if self.left > 0 => {
                    let taken = self.left.min(input.len());
                    sound.extend_from_slice(&input[..taken]);
                    input = &input[taken..];
                    self.left -= taken;
                }
                None => {
                    let length = usize::from(input[0]) * 16;
                    input = &input[1..];
                    if length == 0 {
                        self.left = self.every;
                    } else {
                        self.block = Some((length, Vec::with_capacity(length)));
                    }
                }
                Some((length, block)) => {
                    let taken = (*length - block.len()).min(input.len());
                    block.extend_from_slice(&input[..taken]);
                    input = &input[taken..];
                    if block.len() == *length {
                        title = stream_title(block).or(title);
                        self.block = None;
                        self.left = self.every;
                    }
                }
            }
        }
        title
    }
}

/// The `StreamTitle` a block of metadata gives, which stations write in
/// UTF-8 or, the older ones, Latin-1.
fn stream_title(block: &[u8]) -> Option<String> {
    let text = match std::str::from_utf8(block) {
        Ok(text) => text.to_owned(),
        Err(_) => block.iter().map(|&byte| char::from(byte)).collect(),
    };
    let start = text.find("StreamTitle='")? + "StreamTitle='".len();
    let end = text[start..].find("';")?;
    let title = text[start..start + end].trim();
    (!title.is_empty()).then(|| title.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stream whose metadata comes every 4 bytes of sound.
    fn icy_stream() -> Vec<u8> {
        let mut block = b"StreamTitle='Rosal\xeda - Despech\xe1';".to_vec();
        block.resize(block.len().next_multiple_of(16), 0);
        let mut stream = b"ABCD".to_vec();
        stream.push((block.len() / 16) as u8);
        stream.extend_from_slice(&block);
        stream.extend_from_slice(b"EFGH\0IJKL");
        stream
    }

    #[test]
    fn metadata_is_taken_out_of_the_sound_wherever_chunks_split_it() {
        let stream = icy_stream();
        for size in 1..stream.len() {
            let mut icy = Icy::new(4);
            let mut sound = Vec::new();
            let mut titles = Vec::new();
            for chunk in stream.chunks(size) {
                titles.extend(icy.strip(chunk, &mut sound));
            }
            assert_eq!(sound, b"ABCDEFGHIJKL", "in chunks of {size}");
            assert_eq!(titles, ["Rosalía - Despechá"], "in chunks of {size}");
        }
    }

    #[test]
    fn only_streams_the_player_plays_are_listed_once() {
        let answer = serde_json::json!([
            {"name": "Cadena 100", "url_resolved": "http://a/c100.mp3", "codec": "MP3", "hls": 0, "bitrate": 128, "tags": "pop,hits"},
            {"name": "RNE Radio 3", "url_resolved": "https://r3.m3u8", "codec": "UNKNOWN", "hls": 1},
            {"name": "cadena 100", "url_resolved": "http://b/c100.mp3", "codec": "MP3", "hls": 0},
            {"name": "Rock FM", "url_resolved": "http://a/c100.mp3", "codec": "AAC", "hls": 0},
            {"name": "__80 EXITOS", "url_resolved": "https://80.fm/x", "codec": "AAC+", "hls": 0},
        ]);
        let stations = listed(&answer);
        let names: Vec<&str> = stations
            .iter()
            .map(|station| station.name.as_str())
            .collect();
        assert_eq!(names, ["Cadena 100", "80 EXITOS"]);
        assert_eq!(stations[0].tags, "pop, hits");
    }

    /// Spain's stations, and a few seconds of the first one, from the
    /// internet: `cargo test -p yapfast-discord radio -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "reaches Radio Browser and a station"]
    async fn a_real_station_plays() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let stations = stations().await.unwrap();
        println!("{} stations", stations.len());
        for station in stations.iter().take(15) {
            println!(
                "{} | {} {} | {}",
                station.name, station.codec, station.bitrate, station.url
            );
        }
        let (titles, mut told) = watch::channel(String::new());
        let mut part = listen(&stations[0].url, titles).await.unwrap();
        let mut bytes = 0;
        while bytes < 64 * 1024 {
            bytes += part.chunks.next().await.unwrap().unwrap().len();
        }
        println!("{bytes} bytes, playing: {:?}", told.borrow_and_update());
    }
}
