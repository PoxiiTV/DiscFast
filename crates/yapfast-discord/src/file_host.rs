//! DiscFast+'s big files: a file larger than Discord takes from this account
//! goes to a free host and the message carries its link, which Discord shows
//! as the picture or video. Catbox keeps a file for good, up to 200 MB;
//! Litterbox, its sister, keeps one up to 1 GB for three days.

use std::{path::Path, time::Duration};

use anyhow::{Context, Result, bail};
use reqwest::{Client, header};
use tokio::io::AsyncReadExt;

use crate::client;

const MB: u64 = 1000 * 1000;
/// The largest file Catbox keeps, for good.
pub const CATBOX_MAX: u64 = 200 * MB;
/// The largest file Litterbox keeps, for [`LITTERBOX_HOURS`].
pub const LITTERBOX_MAX: u64 = 1000 * MB;
/// How long Litterbox keeps a file: its longest.
pub const LITTERBOX_HOURS: u32 = 72;

/// Where a file of `size` bytes goes: Catbox's API, and whether it is
/// Litterbox's, which lets it go after [`LITTERBOX_HOURS`].
pub fn host_for(size: u64) -> Option<(&'static str, bool)> {
    if size <= CATBOX_MAX {
        Some(("https://catbox.moe/user/api.php", false))
    } else if size <= LITTERBOX_MAX {
        Some((
            "https://litterbox.catbox.moe/resources/internals/api.php",
            true,
        ))
    } else {
        None
    }
}

/// A client of its own, so Discord's cookies and login never reach the host.
fn http() -> reqwest::Result<Client> {
    crate::net::with_proxy(Client::builder())
        .user_agent(client::user_agent())
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(120))
        .build()
}

/// The form around the file: what goes before its bytes, and after.
fn form(boundary: &str, filename: &str, temporary: bool) -> (Vec<u8>, Vec<u8>) {
    let mut head = String::new();
    let mut field = |name: &str, value: &str| {
        head.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        ));
    };
    field("reqtype", "fileupload");
    if temporary {
        field("time", &format!("{LITTERBOX_HOURS}h"));
    }
    let filename = filename.replace(['"', '\r', '\n'], "_");
    head.push_str(&format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"fileToUpload\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    ));
    (
        head.into_bytes(),
        format!("\r\n--{boundary}--\r\n").into_bytes(),
    )
}

/// Uploads the file at `path` and gives back its link, reporting each chunk
/// sent. One over [`LITTERBOX_MAX`] is refused before anything is sent.
pub async fn upload(
    filename: &str,
    path: &Path,
    progress: impl Fn(u64) + Send + 'static,
) -> Result<String> {
    let file = tokio::fs::File::open(path)
        .await
        .with_context(|| format!("DiscFast could not open {filename}."))?;
    let size = file.metadata().await?.len();
    let Some((url, temporary)) = host_for(size) else {
        bail!("{filename} is over 1 GB, more than the host takes.");
    };
    let boundary = format!("discfast{:016x}", rand::random::<u64>());
    let (head, tail) = form(&boundary, filename, temporary);
    let length = head.len() as u64 + size + tail.len() as u64;
    // The form's head, the file read as it goes, then its tail.
    let body = futures_util::stream::try_unfold(
        (Some(head), file, size, Some(tail), progress),
        |(mut head, mut file, remaining, mut tail, progress)| async move {
            if let Some(head) = head.take() {
                return Ok(Some((head, (None, file, remaining, tail, progress))));
            }
            if remaining > 0 {
                let mut chunk = vec![0; remaining.min(256 * 1024) as usize];
                let read = file.read(&mut chunk).await?;
                if read == 0 {
                    return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
                }
                chunk.truncate(read);
                progress(read as u64);
                return Ok(Some((
                    chunk,
                    (None, file, remaining - read as u64, tail, progress),
                )));
            }
            Ok(tail
                .take()
                .map(|tail| (tail, (None, file, 0, None, progress))))
        },
    );
    let answer = http()?
        .post(url)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header(header::CONTENT_LENGTH, length)
        .body(reqwest::Body::wrap_stream(body))
        .send()
        .await
        .context("Couldn't reach the file host.")?;
    let status = answer.status();
    let text = answer.text().await.unwrap_or_default();
    link(status.is_success(), &text, filename)
}

/// The link in the host's answer, or why it refused the file.
fn link(ok: bool, answer: &str, filename: &str) -> Result<String> {
    let answer = answer.trim();
    if ok && answer.starts_with("https://") && !answer.contains(char::is_whitespace) {
        return Ok(answer.to_owned());
    }
    // Catbox answers why in a line, as for a kind of file it doesn't take.
    let why: String = answer.chars().take(160).collect();
    if why.is_empty() {
        bail!("The file host refused {filename}.");
    }
    bail!("The file host refused {filename}: {why}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_files_go_for_good_and_large_ones_for_three_days() {
        assert_eq!(
            host_for(25 * MB).map(|(_, temporary)| temporary),
            Some(false)
        );
        assert_eq!(
            host_for(CATBOX_MAX).map(|(_, temporary)| temporary),
            Some(false)
        );
        assert_eq!(
            host_for(CATBOX_MAX + 1).map(|(_, temporary)| temporary),
            Some(true)
        );
        assert_eq!(host_for(LITTERBOX_MAX + 1), None);
    }

    #[test]
    fn the_form_names_the_file_and_asks_litterbox_for_its_longest() {
        let (head, tail) = form("b", "my \"clip\".mp4", true);
        let head = String::from_utf8(head).expect("text");
        assert!(head.contains("name=\"time\"\r\n\r\n72h"));
        assert!(head.contains("filename=\"my _clip_.mp4\""));
        assert_eq!(tail, b"\r\n--b--\r\n");
        let (head, _) = form("b", "a.png", false);
        assert!(!String::from_utf8(head).expect("text").contains("time"));
    }

    #[test]
    fn only_a_link_is_taken_from_the_answer() {
        assert_eq!(
            link(true, "https://files.catbox.moe/abc.mp4\n", "a").expect("link"),
            "https://files.catbox.moe/abc.mp4"
        );
        let refused = link(true, "Sorry, .exe files are not allowed", "a.exe")
            .expect_err("refused")
            .to_string();
        assert!(refused.contains(".exe files are not allowed"), "{refused}");
        assert!(link(false, "", "a").is_err());
    }

    /// Sends a small file to Catbox for real: `cargo test -p yapfast-discord
    /// --lib file_host -- --ignored`.
    #[tokio::test]
    #[ignore = "uploads to catbox.moe"]
    async fn a_real_upload_gives_a_link_that_serves_the_file() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("discfast.txt");
        let data: Vec<u8> = (0..300_000)
            .map(|_| rand::random::<u8>() % 26 + b'a')
            .collect();
        std::fs::write(&path, &data).expect("written");
        let sent = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let counted = sent.clone();
        let link = upload("discfast.txt", &path, move |bytes| {
            counted.fetch_add(bytes, std::sync::atomic::Ordering::Relaxed);
        })
        .await
        .expect("uploaded");
        assert_eq!(
            sent.load(std::sync::atomic::Ordering::Relaxed),
            data.len() as u64
        );
        let back = http()
            .expect("client")
            .get(&link)
            .send()
            .await
            .expect("fetched")
            .bytes()
            .await
            .expect("body");
        assert_eq!(back.as_ref(), data.as_slice(), "{link}");
    }
}
