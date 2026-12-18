//! DiscFast+'s scam guard: links to known phishing sites, and to sites
//! dressed up as Discord or Steam, show in red and ask before opening. The
//! list of known sites comes from Sinking Yachts' public database, fetched
//! at most once a day and kept on disk; it is held in memory only while the
//! guard is on.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, SystemTime},
};

use anyhow::{Context, Result};

/// Sinking Yachts' every known phishing domain, as a JSON list.
const LIST_URL: &str = "https://phish.sinking.yachts/v2/all";
/// How old the kept list may be before it is fetched again.
const FRESH: Duration = Duration::from_secs(24 * 3600);
/// The kept list's file, in the data folder.
const FILE: &str = "scam-domains.json";

/// The list while the guard is on.
static LIST: RwLock<Option<Arc<HashSet<String>>>> = RwLock::new(None);
/// The guard is on: the thread keeping the list fresh stops once it isn't.
static ON: AtomicBool = AtomicBool::new(false);
/// Each start of the guard, so an older thread knows to stop.
static STARTS: AtomicU64 = AtomicU64::new(0);

/// Why a link is suspect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// On the list of known phishing sites.
    Known,
    /// Its name copies Discord's or Steam's, on a site that isn't theirs.
    Lookalike,
}

/// Turns the guard on or off. On, the kept list loads at once and is
/// fetched again whenever it's a day old; off, it's let go.
pub fn set(on: bool, root: &Path) {
    if ON.swap(on, Ordering::SeqCst) == on && on {
        return;
    }
    let start = STARTS.fetch_add(1, Ordering::SeqCst) + 1;
    if !on {
        *LIST
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        return;
    }
    let path = root.join(FILE);
    let _ = std::thread::Builder::new()
        .name("scam-list".into())
        .spawn(move || keep_fresh(path, start));
}

/// The guard on or off without its list, as tests turn it: the lookalike
/// rules alone, and nothing fetched.
pub fn set_offline(on: bool) {
    STARTS.fetch_add(1, Ordering::SeqCst);
    ON.store(on, Ordering::SeqCst);
}

/// Loads the kept list, then fetches a new one when it's stale, checking
/// every hour, until the guard is turned off or started again.
fn keep_fresh(path: PathBuf, start: u64) {
    let current = || ON.load(Ordering::SeqCst) && STARTS.load(Ordering::SeqCst) == start;
    if let Some(domains) = read(&path) {
        install(domains, &current);
    }
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    while current() {
        if stale(&path) {
            match runtime.block_on(fetch()) {
                Ok(body) => {
                    if let Some(domains) = parse(&body) {
                        let _ = std::fs::write(&path, &body);
                        install(domains, &current);
                    }
                }
                Err(error) => tracing::debug!(%error, "could not fetch the scam list"),
            }
        }
        // Checked often, so turning the guard off ends the thread soon.
        for _ in 0..360 {
            if !current() {
                return;
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    }
}

fn install(domains: HashSet<String>, current: &impl Fn() -> bool) {
    if current() {
        *LIST
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(domains));
    }
}

fn stale(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_none_or(|age| age >= FRESH)
}

fn read(path: &Path) -> Option<HashSet<String>> {
    parse(&std::fs::read(path).ok()?)
}

fn parse(body: &[u8]) -> Option<HashSet<String>> {
    let domains: Vec<String> = serde_json::from_slice(body).ok()?;
    (!domains.is_empty()).then(|| {
        domains
            .into_iter()
            .map(|domain| domain.trim().trim_end_matches('.').to_lowercase())
            .filter(|domain| !domain.is_empty())
            .collect()
    })
}

async fn fetch() -> Result<Vec<u8>> {
    let http = crate::net::with_proxy(reqwest::Client::builder())
        .user_agent(crate::client::user_agent())
        .timeout(Duration::from_secs(60))
        .build()?;
    let answer = http
        .get(LIST_URL)
        // The database asks its users to name themselves.
        .header("X-Identity", "DiscFast")
        .send()
        .await
        .context("could not reach the scam list")?
        .error_for_status()?;
    Ok(answer.bytes().await?.to_vec())
}

/// Why `link` is suspect, while the guard is on; none for a link that
/// isn't, or with the guard off.
pub fn check(link: &str) -> Option<Why> {
    if !ON.load(Ordering::Relaxed) {
        return None;
    }
    let host = host(link)?;
    let list = LIST
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    verdict(&host, list.as_deref())
}

/// The host of a web link, lowercase, without `www.`.
fn host(link: &str) -> Option<String> {
    let rest = link
        .strip_prefix("https://")
        .or_else(|| link.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let host = host.split(':').next()?.trim_end_matches('.').to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_owned();
    host.contains('.').then_some(host)
}

/// The sites the lookalikes copy, and the names they live under.
const BRANDS: [(&str, &[&str]); 4] = [
    (
        "discord",
        &[
            "discord.com",
            "discord.gg",
            "discordapp.com",
            "discordapp.net",
            "discord.media",
            "discord.new",
            "discord.gift",
            "discordstatus.com",
            "discord.dev",
            "discord.co",
        ],
    ),
    ("discordapp", &["discordapp.com", "discordapp.net"]),
    (
        "steamcommunity",
        &["steamcommunity.com", "steampowered.com"],
    ),
    ("steampowered", &["steampowered.com", "steamcommunity.com"]),
];

/// Words a lookalike's name adds to the brand's to look like an offer.
const BAIT: [&str; 14] = [
    "nitro",
    "gift",
    "free",
    "give",
    "claim",
    "promo",
    "login",
    "verify",
    "airdrop",
    "drop",
    "trade",
    "reward",
    "bonus",
    "hypesquad",
];

/// Sites with a brand's name that are the community's, not a copy.
const KNOWN_GOOD: [&str; 4] = [
    "discord.me",
    "discord.js.org",
    "discordjs.guide",
    "discord.fm",
];

fn verdict(host: &str, list: Option<&HashSet<String>>) -> Option<Why> {
    // The host, then each domain it's under: a site's subdomains too.
    if let Some(list) = list {
        let mut domain = host;
        loop {
            if list.contains(domain) {
                return Some(Why::Known);
            }
            match domain.split_once('.') {
                Some((_, parent)) if parent.contains('.') => domain = parent,
                _ => break,
            }
        }
    }
    lookalike(host).then_some(Why::Lookalike)
}

/// A host that copies a brand's name, a letter or two off or with bait
/// around it, on a site that isn't the brand's: `dlscord.com`,
/// `discord-nitro.gift`, `steamcommunnity.ru`.
fn lookalike(host: &str) -> bool {
    let under = |domains: &[&str]| {
        domains
            .iter()
            .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
    };
    if under(&KNOWN_GOOD) || BRANDS.iter().any(|(_, domains)| under(domains)) {
        return false;
    }
    // A real address with more after it: `discord.com.ru`.
    if BRANDS
        .iter()
        .flat_map(|(_, domains)| domains.iter())
        .any(|domain| host.starts_with(&format!("{domain}.")))
    {
        return true;
    }
    // The registered name, as `discord-nitro` of `discord-nitro.gift`, and
    // every label for bait, as in `discord.nitro-gift.ru`.
    let labels: Vec<&str> = host.split('.').collect();
    let Some((_, names)) = labels.split_last() else {
        return false;
    };
    let Some(registered) = names.last() else {
        return false;
    };
    let squeeze =
        |label: &str| -> String { label.chars().filter(char::is_ascii_alphanumeric).collect() };
    let registered = squeeze(registered);
    let baited = names
        .iter()
        .any(|label| BAIT.iter().any(|bait| squeeze(label).contains(bait)));
    BRANDS.iter().any(|(brand, _)| {
        let near = registered.len() + 1 >= brand.len()
            && distance(&registered, brand) <= if brand.len() > 8 { 2 } else { 1 };
        near || (baited && names.iter().any(|label| squeeze(label).contains(brand)))
    })
}

/// The edit distance between two words, two letters swapped counting as
/// one edit, as in `discrod`.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_sites_and_their_subdomains_are_caught() {
        let list: HashSet<String> = ["steamcommnuitry.com".into()].into();
        assert_eq!(
            verdict("steamcommnuitry.com", Some(&list)),
            Some(Why::Known)
        );
        assert_eq!(
            verdict("login.steamcommnuitry.com", Some(&list)),
            Some(Why::Known)
        );
        assert_eq!(verdict("example.com", Some(&list)), None);
    }

    #[test]
    fn lookalikes_are_caught_and_the_real_sites_are_not() {
        for fake in [
            "dlscord.com",
            "discrod.gift",
            "disc0rd.com",
            "discord-nitro.gift",
            "free-discord.com",
            "discordnitro.ru",
            "discord.nitro-gift.ru",
            "steamcommunnity.ru",
            "steamcomunity.com",
            "steam-community.org",
            "discordapp.co",
            "discord.com.ru",
        ] {
            assert_eq!(verdict(fake, None), Some(Why::Lookalike), "{fake}");
        }
        for real in [
            "discord.com",
            "cdn.discordapp.com",
            "media.discordapp.net",
            "discord.gg",
            "support.discord.com",
            "steamcommunity.com",
            "store.steampowered.com",
            "youtube.com",
            "github.com",
            "discord.me",
            "discordjs.guide",
            "discord.js.org",
            "discordservers.com",
            "top.gg",
            "record.com",
            "disco.org",
            "accord.es",
        ] {
            assert_eq!(verdict(real, None), None, "{real}");
        }
    }

    #[test]
    fn a_links_host_is_read_without_its_parts() {
        assert_eq!(
            host("https://www.Discrod.gift/claim?x=1").as_deref(),
            Some("discrod.gift")
        );
        assert_eq!(
            host("http://user@evil.com:8080/a").as_deref(),
            Some("evil.com")
        );
        assert_eq!(host("discord:nothing"), None);
        assert_eq!(host("https://localhost/"), None);
    }

    #[test]
    fn the_list_reads_as_sinking_yachts_sends_it() {
        let list = parse(br#"["Evil.com.", "steam-gift.ru"]"#).expect("parsed");
        assert!(list.contains("evil.com") && list.contains("steam-gift.ru"));
        assert!(parse(b"[]").is_none());
        assert!(parse(b"not json").is_none());
    }

    /// Fetches the real list: `cargo test -p yapfast-discord --lib scam --
    /// --ignored`.
    #[tokio::test]
    #[ignore = "fetches phish.sinking.yachts"]
    async fn the_real_list_has_thousands_of_sites() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let list = parse(&fetch().await.expect("fetched")).expect("parsed");
        assert!(list.len() > 10_000, "{}", list.len());
    }
}
