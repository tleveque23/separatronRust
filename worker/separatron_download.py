#!/usr/bin/env python3
"""Separatron download worker.

Reads a job as JSON on stdin (DownloadJob in SeparatronKit/Download.swift):

    {"url": "https://music.youtube.com/watch?v=...", "outputDir": "/tmp/...",
     "cookiesFromBrowser": "safari"}          (or null: no account)

downloads the best audio stream of one song with yt-dlp, as it is sent (no lossy
encoding again), and prints one JSON event per line on stdout:

    {"event": "info", "title": "...", "artist": "...", "duration": 215.3}
    {"event": "progress", "fraction": 0.42}
    {"event": "notice", "code": "cookies", "message": "..."}   (the browser's session couldn't be read:
                                                               downloaded without the account)
    {"event": "converting"}                   (Opus or Vorbis, made a FLAC file)
    {"event": "done", "path": "/tmp/.../<id>.m4a"}
    {"event": "error", "code": "login", "message": "..."}

Error codes: invalid, unavailable, login, cookies, network, outdated, other.
AAC (.m4a) and MP3 are kept as they are. Other streams (Opus in WebM, the best
YouTube usually sends) are decoded once into a 24-bit FLAC file: no quality lost,
and every part of the app reads it. Library logs go to stderr.
"""
import json
import os
import re
import shutil
import subprocess
import sys
import time
from urllib.parse import urlparse

YOUTUBE_HOSTS = {
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtu.be",
    "www.youtu.be",
}

# Keep the real stdout for events, and send everything else to stderr.
EVENTS = os.fdopen(os.dup(1), "w", buffering=1, encoding="utf-8")
os.dup2(2, 1)
sys.stdout = sys.stderr

KEPT = {"m4a", "mp3"}
# "(Official Video)", "[Lyrics]"… after a music video's title.
NOISE = re.compile(r"\s*[(\[][^)\]]*\b(official|video|audio|lyrics?|clip|visuali[sz]er|hd|4k|remastered)\b[^)\]]*[)\]]",
                   re.IGNORECASE)


def emit(**fields):
    EVENTS.write(json.dumps(fields, ensure_ascii=False) + "\n")
    EVENTS.flush()


class Failed(Exception):
    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


def ffmpeg():
    """The FFmpeg the engine installed (imageio-ffmpeg), else one on the PATH."""
    try:
        import imageio_ffmpeg
        return imageio_ffmpeg.get_ffmpeg_exe()
    except Exception:
        pass
    folder = os.path.dirname(sys.executable)
    for name in ("ffmpeg", "ffmpeg.exe"):
        if os.path.exists(os.path.join(folder, name)):
            return os.path.join(folder, name)
    return shutil.which("ffmpeg") or "ffmpeg"


def deno():
    """The Deno that yt-dlp runs YouTube's player code with (the deno package)."""
    try:
        import deno as package
        return package.find_deno_bin()
    except Exception:
        return None


def error_code(message):
    """What went wrong, from yt-dlp's message."""
    text = message.lower()
    if "cookie" in text and ("could not" in text or "failed" in text or "permission" in text
                             or "operation not permitted" in text or "decrypt" in text or "keyring" in text):
        return "cookies"
    if any(part in text for part in ("sign in to confirm", "members-only", "members only", "join this channel",
                                     "premium", "age-restricted", "inappropriate for some users", "login required",
                                     "use --cookies")):
        return "login"
    if any(part in text for part in ("unsupported url", "is not a valid url", "incomplete youtube id")):
        return "invalid"
    if any(part in text for part in ("getaddrinfo", "nodename nor servname", "name or service not known",
                                     "timed out", "network is unreachable", "connection refused",
                                     "connection reset", "no address associated", "temporary failure in name resolution",
                                     "unable to download", "unable to connect to proxy", "urlopen error")):
        return "network"
    if any(part in text for part in ("requested format is not available", "signature", "nsig", "n challenge",
                                     "js challenge", "precondition check failed", "http error 403",
                                     "only images are available", "player response", "unable to extract")):
        return "outdated"
    if any(part in text for part in ("private video", "video unavailable", "is not available", "not available in your country", "has been removed",
                                     "copyright", "terminated", "does not exist", "is unavailable")):
        return "unavailable"
    return "other"


def clean(text):
    return re.sub(r"\s+", " ", str(text or "")).strip()


def song_info(info):
    """Title and artist as YouTube Music gives them, else the video's."""
    title = clean(info.get("track")) or clean(info.get("title"))
    artists = info.get("artists") or ([info["artist"]] if info.get("artist") else [])
    artist = ", ".join(clean(name) for name in artists if clean(name))
    if not artist:
        channel = clean(info.get("channel") or info.get("uploader"))
        artist = re.sub(r"\s*-\s*Topic$", "", channel)
        # "Artist - Title" videos.
        match = re.match(r"^(.+?)\s+[-–—]\s+(.+)$", title)
        if match and not info.get("track"):
            artist, title = match.group(1), match.group(2)
        title = clean(NOISE.sub("", title)) or title
    return title, artist


def to_flac(path):
    target = os.path.splitext(path)[0] + ".flac"
    result = subprocess.run(
        [ffmpeg(), "-nostdin", "-v", "error", "-y", "-i", path,
         "-map", "0:a:0", "-vn", "-c:a", "flac", "-sample_fmt", "s32", "-bits_per_raw_sample", "24", target],
        stdin=subprocess.DEVNULL, capture_output=True, text=True,
    )
    if result.returncode != 0 or not os.path.exists(target):
        detail = (result.stderr or "").strip().splitlines()[-3:]
        raise Failed("other", "Couldn't convert the audio.\n" + "\n".join(detail))
    os.remove(path)
    return target


def fetch(yt_dlp, url, options):
    """Downloads the song with these options. Returns the file's path."""
    try:
        with yt_dlp.YoutubeDL(options) as ydl:
            info = ydl.extract_info(url, download=False)
            if info.get("_type") == "playlist":
                entries = [entry for entry in (info.get("entries") or []) if entry]
                if not entries:
                    raise Failed("unavailable", "This playlist has no songs.")
                info = ydl.extract_info(entries[0].get("url") or entries[0].get("webpage_url"), download=False)
            title, artist = song_info(info)
            emit(event="info", title=title, artist=artist, duration=info.get("duration") or 0)
            info = ydl.process_ie_result(info, download=True)
            path = None
            for item in info.get("requested_downloads") or []:
                path = item.get("filepath") or path
            path = path or ydl.prepare_filename(info)
    except Failed:
        raise
    except Exception as error:  # yt_dlp.utils.DownloadError, ExtractorError, network errors
        message = re.sub(r"^ERROR:\s*", "", clean(error)) or type(error).__name__
        message = re.sub(r"\x1b\[[0-9;]*m", "", message)
        message = re.sub(r";?\s*please report this issue.*$", "", message, flags=re.IGNORECASE)
        raise Failed(error_code(message), message)

    return path


def validate_youtube_url(url):
    parsed = urlparse(str(url or "").strip())
    host = (parsed.hostname or "").lower()
    if parsed.scheme != "https" or host not in YOUTUBE_HOSTS:
        raise Failed("invalid", "Only HTTPS YouTube links are supported.")
    return str(url).strip()


def run(job):
    try:
        import yt_dlp
    except ImportError:
        raise Failed("outdated", "yt-dlp isn't installed.")

    url = validate_youtube_url(job.get("url"))
    out = job["outputDir"]
    os.makedirs(out, exist_ok=True)
    last = [0.0]

    def progress(status):
        if status.get("status") != "downloading":
            return
        total = status.get("total_bytes") or status.get("total_bytes_estimate")
        if not total:
            return
        now = time.monotonic()
        if now - last[0] > 0.25:
            last[0] = now
            emit(event="progress", fraction=round(min(status.get("downloaded_bytes", 0) / total, 1.0), 4))

    options = {
        # The best audio stream, as it is sent. Video only when there is no audio alone.
        "format": "bestaudio/best",
        "outtmpl": os.path.join(out, "%(id)s.%(ext)s"),
        "noplaylist": True,
        "quiet": True,
        "no_warnings": False,
        "noprogress": True,
        "progress_hooks": [progress],
        "ffmpeg_location": ffmpeg(),
        "retries": 3,
        "fragment_retries": 3,
        "overwrites": True,
        "allowed_extractors": ["youtube", "youtube:tab"],
    }
    runtime = deno()
    if runtime:
        options["js_runtimes"] = {"deno": {"path": runtime}}
    browser = job.get("cookiesFromBrowser")
    if browser:
        options["cookiesfrombrowser"] = (browser,)

    try:
        path = fetch(yt_dlp, url, options)
    except Failed as failure:
        if failure.code != "cookies" or not browser:
            raise
        # The browser's session can't be read (Safari without Full Disk Access, Chrome's locked
        # cookies on Windows…): the song downloads without the account, and the app says so.
        emit(event="notice", code="cookies", message=str(failure))
        options.pop("cookiesfrombrowser", None)
        path = fetch(yt_dlp, url, options)

    if not path or not os.path.exists(path):
        raise Failed("other", "The download left no file.")
    emit(event="progress", fraction=1.0)
    extension = os.path.splitext(path)[1].lstrip(".").lower()
    if extension not in KEPT:
        emit(event="converting")
        path = to_flac(path)
    emit(event="done", path=path)


def main():
    try:
        run(json.load(sys.stdin))
    except Failed as failure:
        emit(event="error", code=failure.code, message=str(failure))
        sys.exit(1)
    except Exception as error:  # Reported to the app, which shows it.
        import logging
        logging.exception("download failed")
        emit(event="error", code="other", message=str(error) or type(error).__name__)
        sys.exit(1)


if __name__ == "__main__":
    main()
