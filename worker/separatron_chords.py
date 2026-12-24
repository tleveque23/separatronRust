#!/usr/bin/env python3
"""Separatron chord finder.

Reads a job as JSON on stdin (ChordJob in SeparatronKit/Chords.swift): the
audio files to mix, and where to write the chords. Mixes them in mono,
finds the chords with lv-chordia (MIT, Jiang et al., ISMIR 2019), and writes
[{"start": 0.0, "end": 2.5, "chord": "C:maj"}, ...] to the output file.
Prints one JSON event per line on stdout; library logs go to stderr.

    {"event": "progress", "fraction": 0.42}
    {"event": "done", "seconds": 12.3, "count": 87}
    {"event": "error", "message": "..."}
"""
import json
import os
import sys
import tempfile
import time

# Keep the real stdout for events, and send everything else to stderr.
EVENTS = os.fdopen(os.dup(1), "w", buffering=1, encoding="utf-8")
os.dup2(2, 1)
sys.stdout = sys.stderr

RATE = 22050


def emit(**fields):
    EVENTS.write(json.dumps(fields, ensure_ascii=False) + "\n")
    EVENTS.flush()


def progress(fraction):
    emit(event="progress", fraction=round(fraction, 3))


# How far each part goes, roughly as long as it takes: mixing the tracks, loading the five
# models, then the models one after the other (the first one also computes the spectrum).
MIXED, LOADED = 0.15, 0.25


def report_each_model(session):
    """Progress after each model of lv-chordia's ensemble (five), when it keeps them as before."""
    models = getattr(session, "_ensemble", None) or []
    for index, model in enumerate(models):
        infer = model.inference

        def inference(features, infer=infer, index=index):
            result = infer(features)
            progress(LOADED + (0.98 - LOADED) * (index + 1) / len(models))
            return result

        model.inference = inference


def read_lv_chordia_models():
    """Lets PyTorch read lv-chordia's models, which are in its old format (before 1.6).

    lv-chordia calls torch.load without weights_only, which is True by default since
    PyTorch 2.6, and PyTorch 2.16 refuses the old format with it ("Cannot use
    weights_only=True with a checkpoint that is not in the zipfile format"). The models
    come inside lv-chordia, installed from a pinned commit, so they are read as before.
    Only this worker's own process is changed.
    """
    import torch

    load = torch.load

    def load_trusted(*args, **kwargs):
        kwargs.setdefault("weights_only", False)
        return load(*args, **kwargs)

    torch.load = load_trusted


def mix(paths, target):
    """Sums the files in mono at 22.05 kHz, peak at 0.9, as a WAV file."""
    import librosa
    import numpy as np
    import soundfile

    # Mix stems at their shared native sample rate first, then resample once to 22.05 kHz.
    total = None
    native_rate = None
    for index, path in enumerate(paths):
        try:
            audio, sr = soundfile.read(path, dtype="float32", always_2d=False)
            if audio.ndim > 1:
                audio = np.mean(audio, axis=1, dtype=np.float32)
            if native_rate is None:
                native_rate = sr
            elif sr != native_rate:
                audio = librosa.resample(audio, orig_sr=sr, target_sr=native_rate)
        except Exception:
            # Fallback for formats soundfile cannot decode directly (e.g. m4a/aac).
            target_sr = native_rate or RATE
            audio, sr = librosa.load(path, sr=target_sr, mono=True)
            if native_rate is None:
                native_rate = sr
        progress(MIXED * (index + 1) / len(paths))
        if total is None:
            total = audio
        else:
            if len(audio) > len(total):
                audio, total = total, audio
            total[: len(audio)] += audio
    if total is not None and len(total) and native_rate and native_rate != RATE:
        total = librosa.resample(total, orig_sr=native_rate, target_sr=RATE)
    peak = float(np.max(np.abs(total))) if total is not None and len(total) else 0.0
    if peak > 0:
        total = total * (0.9 / peak)
    soundfile.write(target, total, RATE)


def main():
    started = time.monotonic()
    try:
        job = json.load(sys.stdin)
        inputs = [path for path in job["inputs"] if os.path.exists(path)]
        if not inputs:
            raise RuntimeError("No audio file to find the chords in.")
        read_lv_chordia_models()
        from lv_chordia import LVChordiaSession

        with tempfile.TemporaryDirectory() as folder:
            mixed = os.path.join(folder, "harmony.wav")
            mix(inputs, mixed)
            # lv-chordia runs on the CPU (it refuses MPS).
            with LVChordiaSession(chord_dict_name="submission", device="cpu") as session:
                progress(LOADED)
                report_each_model(session)
                found = session.infer(mixed)
        spans = [
            {"start": round(float(item["start_time"]), 3), "end": round(float(item["end_time"]), 3), "chord": str(item["chord"])}
            for item in found
        ]
        output = job["output"]
        partial = output + ".part"
        with open(partial, "w", encoding="utf-8") as file:
            json.dump(spans, file)
        os.replace(partial, output)
        progress(1.0)
        emit(event="done", seconds=round(time.monotonic() - started, 1), count=len(spans))
    except Exception as error:  # noqa: BLE001 - every failure becomes a message for the app
        emit(event="error", message=str(error) or type(error).__name__)
        sys.exit(1)


if __name__ == "__main__":
    main()
