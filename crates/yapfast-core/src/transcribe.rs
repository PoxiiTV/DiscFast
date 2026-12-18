//! DiscFast+'s voice message transcripts, made on this computer with
//! Whisper (whisper.cpp): nothing is sent anywhere. The model, Whisper small
//! in 5-bit (190 MB), downloads the first time it's needed, checked against
//! its known SHA-256, into the data folder. Once loaded it stays in memory
//! until DiscFast closes; nothing of it is loaded until a transcript is
//! asked for.

use std::{
    io::Cursor,
    path::{Path, PathBuf},
    sync::Mutex,
};

use anyhow::{Context, Result};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::{video::Video, video_player::Resampler};

const MODEL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin";
const MODEL_SHA256: &str = "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb";
const MODEL_BYTES: u64 = 190_085_487;
const MODEL_FILE: &str = "whisper-small-q5_1.bin";
/// The longest message transcribed: Discord's voice messages are far
/// shorter, and this keeps a long file from taking minutes.
const LONGEST_SECONDS: usize = 10 * 60;

/// The model, once loaded.
static MODEL: Mutex<Option<WhisperContext>> = Mutex::new(None);
/// The data folder the model is kept in, as the start set it.
static ROOT: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Keeps the model in `root` from now on.
pub fn keep_in(root: &Path) {
    *ROOT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(root.to_owned());
}

/// The data folder the model is kept in.
pub fn root() -> PathBuf {
    ROOT.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .or_else(|| crate::default_directory().ok())
        .unwrap_or_default()
}

/// Where the model is kept.
pub fn model_path(root: &Path) -> PathBuf {
    root.join(MODEL_FILE)
}

/// Whether the model is on disk already.
pub fn has_model(root: &Path) -> bool {
    std::fs::metadata(model_path(root)).is_ok_and(|metadata| metadata.len() == MODEL_BYTES)
}

/// Downloads the model when it isn't there, reporting the percent done;
/// one that doesn't match its checksum is thrown away.
pub async fn fetch_model(root: &Path, progress: impl Fn(u8)) -> Result<()> {
    if has_model(root) {
        return Ok(());
    }
    yapfast_discord::download::checked(
        MODEL_URL,
        &model_path(root),
        MODEL_BYTES,
        MODEL_SHA256,
        progress,
    )
    .await
    .context("Couldn't download the transcription model.")
}

/// The sound of `data` (any file FFmpeg reads, such as a voice message's
/// Ogg Opus) as Whisper takes it: 16 kHz mono.
fn samples(data: &[u8]) -> Result<Vec<f32>> {
    let mut file = Video::open_sound(Cursor::new(data)).context("not a sound DiscFast can read")?;
    let (rate, channels) = file.sound.context("the file has no sound")?;
    let mut resampler = Resampler::new(rate, channels);
    let mut out = Vec::new();
    // 48 kHz stereo frames, three to a 16 kHz sample, the two sides mixed.
    let mut pending: Vec<f32> = Vec::new();
    while file.decode_sound()?.is_some() {
        let sound = file.sound();
        resampler.follow(sound.rate, sound.channels);
        pending.extend(resampler.run(sound.samples));
        let whole = pending.len() / 6 * 6;
        for six in pending[..whole].chunks_exact(6) {
            out.push(six.iter().sum::<f32>() / 6.0);
        }
        pending.drain(..whole);
        if out.len() > LONGEST_SECONDS * 16_000 {
            break;
        }
    }
    Ok(out)
}

/// What the recording in `data` says, in whatever language it's spoken.
/// Runs for a while: call it off the async threads.
pub fn transcribe(root: &Path, data: &[u8]) -> Result<String> {
    let audio = samples(data)?;
    if audio.len() < 1_600 {
        return Ok(String::new());
    }
    let mut model = MODEL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if model.is_none() {
        let path = model_path(root);
        let path = path
            .to_str()
            .context("the data folder's path isn't Unicode")?;
        *model = Some(
            WhisperContext::new_with_params(path, WhisperContextParameters::default())
                .context("Couldn't load the transcription model.")?,
        );
    }
    let context = model.as_ref().context("no model")?;
    let mut state = context
        .create_state()
        .context("Couldn't start transcribing.")?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("auto"));
    params.set_n_threads(
        std::thread::available_parallelism().map_or(4, |threads| threads.get().min(8)) as i32,
    );
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_special(false);
    params.set_print_timestamps(false);
    params.set_suppress_blank(true);
    state
        .full(params, &audio)
        .context("Couldn't transcribe the message.")?;
    let mut text = String::new();
    for segment in state.as_iter() {
        let words = segment.to_str_lossy().unwrap_or_default();
        text.push_str(words.trim());
        text.push(' ');
    }
    Ok(text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Downloads the model, if it isn't kept, and transcribes a spoken
    /// sample: `cargo test -p yapfast-core --lib transcribe -- --ignored`
    /// with `DISCFAST_SPEECH` naming a recording.
    #[tokio::test]
    #[ignore = "downloads 190 MB and needs a recording"]
    async fn a_recording_turns_into_its_words() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local");
        fetch_model(&root, |_| {}).await.expect("model");
        let speech = std::fs::read(std::env::var("DISCFAST_SPEECH").expect("DISCFAST_SPEECH"))
            .expect("recording");
        eprintln!("{}", whisper_rs::print_system_info());
        let decoded = samples(&speech).expect("decoded");
        eprintln!(
            "{} samples, {:.1}s of sound",
            decoded.len(),
            decoded.len() as f32 / 16_000.0
        );
        let started = std::time::Instant::now();
        let text = transcribe(&root, &speech).expect("transcribed");
        eprintln!("{:.1}s: {text}", started.elapsed().as_secs_f32());
        // Again, with the model loaded.
        let started = std::time::Instant::now();
        let _ = transcribe(&root, &speech).expect("transcribed");
        eprintln!(
            "{:.1}s with the model loaded",
            started.elapsed().as_secs_f32()
        );
        assert!(!text.is_empty());
    }
}
