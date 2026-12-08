//! Import from YouTube, port of `Download.swift`: the song links people paste, the job and the
//! events of `separatron_download.py` (yt-dlp), and when the downloader is updated.

use serde::{Deserialize, Serialize};

/// A song link pasted in File > Import from YouTube.
pub struct MediaLink;

const HOSTS: [&str; 6] =
    ["youtube.com", "www.youtube.com", "m.youtube.com", "music.youtube.com", "youtu.be", "www.youtu.be"];

/// The parts of a link: host (lowercased), path, and query.
struct Parts {
    host: String,
    path: String,
    query: Vec<(String, String)>,
}

fn parts(text: &str) -> Option<Parts> {
    let text = text.trim();
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = text.to_lowercase();
    let rest = if lower.starts_with("https://") {
        &text[8..]
    } else if lower.starts_with("http://") {
        &text[7..]
    } else if lower.contains("://") {
        return None;
    } else {
        text
    };
    let rest = rest.split('#').next().unwrap_or("");
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.contains('@') {
        return None;
    }
    let host = authority.split(':').next().unwrap_or("").to_lowercase();
    let after = &rest[end..];
    let (path, query) = match after.split_once('?') {
        Some((path, query)) => (path, query),
        None => (after, ""),
    };
    let query = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) => (name.to_owned(), value.to_owned()),
            None => (pair.to_owned(), String::new()),
        })
        .collect();
    Some(Parts { host, path: path.to_owned(), query })
}

fn is_video_id(id: &str) -> bool {
    id.chars().count() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl MediaLink {
    /// The link of one YouTube or YouTube Music song, without its playlist, or `None` when the
    /// text isn't one. Works without "https://" too.
    pub fn youtube(text: &str) -> Option<String> {
        let parts = parts(text)?;
        if !HOSTS.contains(&parts.host.as_str()) {
            return None;
        }
        let path: Vec<&str> = parts.path.split('/').filter(|part| !part.is_empty()).collect();
        let id = if parts.host.ends_with("youtu.be") {
            path.first().map(|id| (*id).to_owned())
        } else if path.first() == Some(&"watch") {
            parts.query.iter().find(|(name, _)| name == "v").map(|(_, value)| value.clone())
        } else if path.len() >= 2 && ["shorts", "embed", "live", "v"].contains(&path[0]) {
            Some(path[1].to_owned())
        } else {
            None
        }?;
        if !is_video_id(&id) {
            return None;
        }
        let site = if parts.host == "music.youtube.com" { "music.youtube.com" } else { "www.youtube.com" };
        Some(format!("https://{site}/watch?v={id}"))
    }

    /// True when the text is a YouTube link to a whole playlist or album, with no song in it.
    pub fn is_playlist_only(text: &str) -> bool {
        if Self::youtube(text).is_some() {
            return false;
        }
        let Some(parts) = parts(text) else { return false };
        HOSTS.contains(&parts.host.as_str())
            && (parts.query.iter().any(|(name, _)| name == "list") || parts.path.starts_with("/browse"))
    }
}

/// The browser whose YouTube session the download uses (yt-dlp's `--cookies-from-browser`), for
/// Premium quality and songs that need an account. Saved in the settings by its yt-dlp name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CookieBrowser {
    #[default]
    None,
    Safari,
    Chrome,
    Firefox,
    Edge,
    Brave,
    Chromium,
}

impl CookieBrowser {
    pub const ALL: [CookieBrowser; 7] = [
        CookieBrowser::None,
        CookieBrowser::Safari,
        CookieBrowser::Chrome,
        CookieBrowser::Firefox,
        CookieBrowser::Edge,
        CookieBrowser::Brave,
        CookieBrowser::Chromium,
    ];

    /// The browsers of this system (Safari only on a Mac).
    pub fn available() -> Vec<CookieBrowser> {
        Self::ALL.into_iter().filter(|browser| *browser != CookieBrowser::Safari || cfg!(target_os = "macos")).collect()
    }

    /// The name shown; "No Account" is translated by the app.
    pub fn display_name(self) -> &'static str {
        match self {
            CookieBrowser::None => "No Account",
            CookieBrowser::Safari => "Safari",
            CookieBrowser::Chrome => "Chrome",
            CookieBrowser::Firefox => "Firefox",
            CookieBrowser::Edge => "Edge",
            CookieBrowser::Brave => "Brave",
            CookieBrowser::Chromium => "Chromium",
        }
    }

    /// The name yt-dlp knows, or `None` for no account.
    pub fn yt_dlp_name(self) -> Option<&'static str> {
        match self {
            CookieBrowser::None => None,
            CookieBrowser::Safari => Some("safari"),
            CookieBrowser::Chrome => Some("chrome"),
            CookieBrowser::Firefox => Some("firefox"),
            CookieBrowser::Edge => Some("edge"),
            CookieBrowser::Brave => Some("brave"),
            CookieBrowser::Chromium => Some("chromium"),
        }
    }
}

/// What the app sends to `separatron_download.py` (as JSON on stdin). camelCase keys, as the Swift app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadJob {
    pub url: String,
    pub output_dir: String,
    pub cookies_from_browser: Option<String>,
}

impl DownloadJob {
    pub fn new(url: &str, output_dir: &std::path::Path, browser: CookieBrowser) -> Self {
        Self {
            url: url.to_owned(),
            output_dir: output_dir.to_string_lossy().into_owned(),
            cookies_from_browser: browser.yt_dlp_name().map(str::to_owned),
        }
    }
}

/// Why a download failed, as the worker classes yt-dlp's message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadFailure {
    Invalid,
    Unavailable,
    Login,
    Cookies,
    Network,
    Outdated,
    Other,
}

impl DownloadFailure {
    pub fn from_code(code: &str) -> Self {
        match code {
            "invalid" => DownloadFailure::Invalid,
            "unavailable" => DownloadFailure::Unavailable,
            "login" => DownloadFailure::Login,
            "cookies" => DownloadFailure::Cookies,
            "network" => DownloadFailure::Network,
            "outdated" => DownloadFailure::Outdated,
            _ => DownloadFailure::Other,
        }
    }

    /// What to tell people, before yt-dlp's own words (in English; the app translates it).
    pub fn explanation(self) -> &'static str {
        match self {
            DownloadFailure::Invalid => "This link isn’t a YouTube song.",
            DownloadFailure::Unavailable => {
                "This song isn’t available: it may be private, removed, or blocked in your country."
            }
            DownloadFailure::Login => {
                "YouTube asks to sign in for this song. In Settings > Engine, choose the browser where you’re signed in to YouTube."
            }
            DownloadFailure::Cookies => {
                "Separatron couldn’t read the YouTube session of the browser chosen in Settings > Engine. Quit that browser and try again, or choose another one."
            }
            DownloadFailure::Network => "YouTube can’t be reached. Check your internet connection.",
            DownloadFailure::Outdated => {
                "YouTube changed something the downloader doesn’t know yet. Update it in Settings > Engine, or try again later."
            }
            DownloadFailure::Other => "The download failed.",
        }
    }

    /// Said after a download that went on without the account.
    pub const WITHOUT_ACCOUNT: &'static str = "Downloaded without your YouTube account: the session of the browser chosen in Settings > Engine couldn’t be read. With Safari, give Separatron Full Disk Access in System Settings > Privacy & Security.";

    /// True when a newer yt-dlp may fix it: the download is tried again once after an update.
    pub fn may_be_fixed_by_update(self) -> bool {
        matches!(self, DownloadFailure::Outdated | DownloadFailure::Other)
    }
}

/// One line `separatron_download.py` prints on stdout.
#[derive(Debug, Clone, PartialEq)]
pub enum DownloadEvent {
    Info {
        title: String,
        artist: String,
        duration: f64,
    },
    /// 0...1 of the file downloaded.
    Progress(f64),
    /// Something to tell once the song is in: `Cookies` when the browser's session couldn't be read and
    /// the song was downloaded without the account.
    Notice {
        failure: DownloadFailure,
        message: String,
    },
    /// The stream is being decoded into a FLAC file.
    Converting,
    Done {
        path: String,
    },
    Failed {
        failure: DownloadFailure,
        message: String,
    },
}

#[derive(Deserialize)]
struct Line {
    event: String,
    title: Option<String>,
    artist: Option<String>,
    duration: Option<f64>,
    fraction: Option<f64>,
    path: Option<String>,
    code: Option<String>,
    message: Option<String>,
}

impl DownloadEvent {
    /// Parses one stdout line. `None` for anything that is not an event.
    pub fn parse(line: &str) -> Option<Self> {
        if !line.starts_with('{') {
            return None;
        }
        let raw: Line = serde_json::from_str(line).ok()?;
        Some(match raw.event.as_str() {
            "info" => DownloadEvent::Info {
                title: raw.title.unwrap_or_default(),
                artist: raw.artist.unwrap_or_default(),
                duration: raw.duration.unwrap_or(0.0),
            },
            "progress" => DownloadEvent::Progress(raw.fraction?.clamp(0.0, 1.0)),
            "notice" => DownloadEvent::Notice {
                failure: DownloadFailure::from_code(raw.code.as_deref().unwrap_or("")),
                message: raw.message.unwrap_or_default(),
            },
            "converting" => DownloadEvent::Converting,
            "done" => DownloadEvent::Done { path: raw.path? },
            "error" => DownloadEvent::Failed {
                failure: DownloadFailure::from_code(raw.code.as_deref().unwrap_or("")),
                message: raw.message.unwrap_or_default(),
            },
            _ => return None,
        })
    }
}

/// When the downloader is updated: at most once a day, before a download.
pub struct DownloaderUpdates;

impl DownloaderUpdates {
    /// A day, in seconds.
    pub const INTERVAL: f64 = 24.0 * 60.0 * 60.0;

    /// `last_update` and `now` in seconds since 1970.
    pub fn is_due(last_update: Option<f64>, now: f64) -> bool {
        match last_update {
            None => true,
            Some(last) => now - last >= Self::INTERVAL || last > now,
        }
    }
}
