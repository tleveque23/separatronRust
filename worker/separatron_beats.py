#!/usr/bin/env python3
"""Separatron tempo finder.

Reads a job as JSON on stdin (TempoJob in SeparatronKit/Tempo.swift): the song's
audio file, the model folder, and where to write. Finds every beat and every
first beat of a bar with Beat This! (MIT, Foscarin, Schlüter and Widmer,
ISMIR 2024) and writes {"beats": [0.52, 1.03, ...], "downbeats": [0.52, ...]}
in seconds. The app works out the tempo from the beats.
Prints one JSON event per line on stdout; library logs go to stderr.

    {"event": "downloading", "model": "beat_this"}
    {"event": "progress", "fraction": 0.42}
    {"event": "done", "seconds": 8.1, "count": 412}
    {"event": "error", "message": "..."}
"""
import json
import os
import subprocess
import sys
import time
import warnings

# Keep the real stdout for events, and send everything else to stderr.
EVENTS = os.fdopen(os.dup(1), "w", buffering=1, encoding="utf-8")
os.dup2(2, 1)
sys.stdout = sys.stderr
warnings.filterwarnings("ignore")

RATE = 22050  # what Beat This! listens at
CHECKPOINT = "final0"


def emit(**fields):
    EVENTS.write(json.dumps(fields, ensure_ascii=False) + "\n")
    EVENTS.flush()


def progress(fraction):
    emit(event="progress", fraction=round(fraction, 3))


def ffmpeg():
    try:
        import imageio_ffmpeg

        return imageio_ffmpeg.get_ffmpeg_exe()
    except Exception:  # noqa: BLE001 - the one on PATH then
        return "ffmpeg"


def decode(path):
    """The song in mono at 22.05 kHz, as float32 samples. FFmpeg reads every format
    the app imports (WAV, FLAC, MP3, AAC, Apple Lossless, Opus)."""
    import numpy as np

    result = subprocess.run(
        [ffmpeg(), "-nostdin", "-v", "error", "-i", path, "-map", "0:a:0", "-vn",
         "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"],
        stdin=subprocess.DEVNULL, capture_output=True,
    )
    if result.returncode != 0 or not result.stdout:
        detail = (result.stderr or b"").decode("utf-8", "replace").strip().splitlines()[-3:]
        raise RuntimeError("Couldn't read this audio file.\n" + "\n".join(detail))
    return np.frombuffer(result.stdout, dtype=np.float32).copy()


def main():
    started = time.monotonic()
    try:
        job = json.load(sys.stdin)
        if not os.path.exists(job["input"]):
            raise RuntimeError("The song's audio file can’t be found.")
        signal = decode(job["input"])
        progress(0.2)
        if len(signal) < RATE * 2:
            raise RuntimeError("The song is too short to find its tempo.")

        import torch

        # The model (about 80 MB) is kept with the other models, downloaded once.
        folder = os.path.join(job["modelDir"], "beat_this")
        os.makedirs(folder, exist_ok=True)
        torch.hub.set_dir(folder)
        if not os.path.exists(os.path.join(folder, "checkpoints", f"beat_this-{CHECKPOINT}.ckpt")):
            emit(event="downloading", model="beat_this")
        from beat_this.inference import Audio2Beats

        # The CPU is fast enough (a few seconds a song) and the same on every computer.
        finder = Audio2Beats(checkpoint_path=CHECKPOINT, device="cpu", dbn=False)
        progress(0.4)
        beats, downbeats = finder(signal, RATE)
        found = {
            "beats": [round(float(t), 3) for t in beats],
            "downbeats": [round(float(t), 3) for t in downbeats],
        }
        output = job["output"]
        partial = output + ".part"
        with open(partial, "w", encoding="utf-8") as file:
            json.dump(found, file)
        os.replace(partial, output)
        progress(1.0)
        emit(event="done", seconds=round(time.monotonic() - started, 1), count=len(found["beats"]))
    except Exception as error:  # noqa: BLE001 - every failure becomes a message for the app
        emit(event="error", message=str(error) or type(error).__name__)
        sys.exit(1)


if __name__ == "__main__":
    main()
