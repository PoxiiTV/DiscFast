//! A large file fetched from the web into place, checked against its
//! known SHA-256 first, as DiscFast+'s transcription model is.

use std::{io::Write, path::Path, time::Duration};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

/// Downloads `url` to `path`, reporting the percent done; a file of
/// another size or checksum is thrown away and nothing is left at `path`.
pub async fn checked(
    url: &str,
    path: &Path,
    bytes: u64,
    sha256: &str,
    progress: impl Fn(u8),
) -> Result<()> {
    let http = crate::net::with_proxy(reqwest::Client::builder())
        .user_agent(crate::client::user_agent())
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
        .build()?;
    let mut answer = http
        .get(url)
        .send()
        .await
        .context("Couldn't reach the download.")?
        .error_for_status()
        .context("Couldn't reach the download.")?;
    let partial = path.with_extension("part");
    let mut file = std::fs::File::create(&partial)?;
    let mut hash = Sha256::new();
    let (mut got, mut shown) = (0_u64, 0_u8);
    while let Some(chunk) = answer.chunk().await? {
        file.write_all(&chunk)?;
        hash.update(&chunk);
        got += chunk.len() as u64;
        let percent = (got * 100 / bytes.max(1)).min(100) as u8;
        if percent != shown {
            shown = percent;
            progress(percent);
        }
    }
    drop(file);
    let digest: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if got != bytes || digest != sha256 {
        let _ = std::fs::remove_file(&partial);
        bail!("The download came damaged. Try again.");
    }
    std::fs::rename(&partial, path)?;
    Ok(())
}
