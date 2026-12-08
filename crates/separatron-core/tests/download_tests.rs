//! Port of the Swift app's `DownloadTests.swift`.

use separatron_core::{CookieBrowser, DownloadEvent, DownloadFailure, DownloadJob, DownloaderUpdates, MediaLink};
use std::path::Path;

#[test]
fn reads_youtube_song_links() {
    let music = Some("https://music.youtube.com/watch?v=dQw4w9WgXcQ".to_owned());
    assert_eq!(MediaLink::youtube("https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RDAMVMdQw4w9WgXcQ"), music);
    assert_eq!(MediaLink::youtube("  music.youtube.com/watch?v=dQw4w9WgXcQ \n"), music);
    let video = Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_owned());
    assert_eq!(MediaLink::youtube("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s"), video);
    assert_eq!(MediaLink::youtube("https://youtu.be/dQw4w9WgXcQ?si=abc"), video);
    assert_eq!(MediaLink::youtube("https://m.youtube.com/watch?v=dQw4w9WgXcQ"), video);
    assert_eq!(MediaLink::youtube("https://www.youtube.com/shorts/dQw4w9WgXcQ"), video);
    assert_eq!(MediaLink::youtube("HTTPS://YOUTUBE.COM/watch?v=dQw4w9WgXcQ"), video);
}

#[test]
fn refuses_other_links() {
    assert_eq!(MediaLink::youtube(""), None);
    assert_eq!(MediaLink::youtube("hello world"), None);
    assert_eq!(MediaLink::youtube("https://vimeo.com/123"), None);
    assert_eq!(MediaLink::youtube("https://www.youtube.com/watch?v=short"), None);
    assert_eq!(MediaLink::youtube("https://evil.com/?u=youtube.com/watch?v=dQw4w9WgXcQ"), None);
    assert_eq!(MediaLink::youtube("https://youtube.com@evil.com/watch?v=dQw4w9WgXcQ"), None);
    assert_eq!(MediaLink::youtube("https://music.youtube.com/playlist?list=OLAK5uy_abc"), None);
    assert!(MediaLink::is_playlist_only("https://music.youtube.com/playlist?list=OLAK5uy_abc"));
    assert!(MediaLink::is_playlist_only("music.youtube.com/browse/MPREb_abc"));
    assert!(!MediaLink::is_playlist_only("https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RD"));
    assert!(!MediaLink::is_playlist_only("https://vimeo.com/123?list=1"));
}

#[test]
fn parses_download_events() {
    assert_eq!(
        DownloadEvent::parse(r#"{"event":"info","title":"Take Five","artist":"Dave Brubeck","duration":324.5}"#),
        Some(DownloadEvent::Info { title: "Take Five".into(), artist: "Dave Brubeck".into(), duration: 324.5 })
    );
    assert_eq!(DownloadEvent::parse(r#"{"event":"progress","fraction":1.4}"#), Some(DownloadEvent::Progress(1.0)));
    assert_eq!(DownloadEvent::parse(r#"{"event":"converting"}"#), Some(DownloadEvent::Converting));
    assert_eq!(
        DownloadEvent::parse(r#"{"event":"done","path":"/tmp/x.m4a"}"#),
        Some(DownloadEvent::Done { path: "/tmp/x.m4a".into() })
    );
    assert_eq!(
        DownloadEvent::parse(r#"{"event":"error","code":"login","message":"Sign in"}"#),
        Some(DownloadEvent::Failed { failure: DownloadFailure::Login, message: "Sign in".into() })
    );
    assert_eq!(
        DownloadEvent::parse(r#"{"event":"error","code":"new","message":"?"}"#),
        Some(DownloadEvent::Failed { failure: DownloadFailure::Other, message: "?".into() })
    );
    assert_eq!(
        DownloadEvent::parse(r#"{"event":"notice","code":"cookies","message":"Operation not permitted"}"#),
        Some(DownloadEvent::Notice { failure: DownloadFailure::Cookies, message: "Operation not permitted".into() })
    );
    assert_eq!(DownloadEvent::parse("WARNING: something"), None);
}

#[test]
fn download_job_uses_the_worker_keys() {
    let job =
        DownloadJob::new("https://music.youtube.com/watch?v=dQw4w9WgXcQ", Path::new("/tmp/dl"), CookieBrowser::Firefox);
    let value = serde_json::to_value(&job).unwrap();
    assert_eq!(value["outputDir"], "/tmp/dl");
    assert_eq!(value["cookiesFromBrowser"], "firefox");
    assert_eq!(DownloadJob::new("https://a.b", Path::new("/t"), CookieBrowser::None).cookies_from_browser, None);
    assert_eq!(serde_json::to_string(&CookieBrowser::Firefox).unwrap(), r#""firefox""#);
}

#[test]
fn updates_the_downloader_once_a_day() {
    let now = 1_000_000.0;
    assert!(DownloaderUpdates::is_due(None, now));
    assert!(!DownloaderUpdates::is_due(Some(now - 3600.0), now));
    assert!(DownloaderUpdates::is_due(Some(now - 25.0 * 3600.0), now));
    assert!(DownloaderUpdates::is_due(Some(now + 3600.0), now));
}
