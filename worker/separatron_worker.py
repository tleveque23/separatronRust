#!/usr/bin/env python3
"""Separatron worker.

Reads a job as JSON on stdin (WorkerJob in SeparatronKit/WorkerProtocol.swift),
runs audio-separator one step after the other, each in its own child process
(fresh GPU memory; a GPU crash is retried on the CPU), and prints one JSON event per
line on stdout. Library logs go to stderr, so stdout carries only events.

An NVIDIA card this PyTorch can't run on (too old for its CUDA build, or too little
memory) is left out: the models run on the processor (separatron_gpu.py).

    {"event": "step", "index": 0, "count": 4, "model": "..."}       (again with "device": "cpu" on a retry)
    {"event": "downloading", "model": "..."}
    {"event": "progress", "fraction": 0.42}
    {"event": "stem", "kind": "vocals", "path": "/.../stems/vocals.flac"}
    {"event": "done", "seconds": 123.4}
    {"event": "error", "message": "..."}
"""
import collections
import json
import logging
import os
import re
import shutil
import signal
import subprocess
import sys
import threading
import time

import separatron_guitar
from separatron_gpu import cuda_refused, hide_cuda, is_cuda_failure

# Keep the real stdout for events, and send everything else to stderr.
EVENTS = os.fdopen(os.dup(1), "w", buffering=1, encoding="utf-8")
os.dup2(2, 1)
sys.stdout = sys.stderr

STEM_NAME = re.compile(r"_\(([^)]+)\)")


def emit(**fields):
    EVENTS.write(json.dumps(fields, ensure_ascii=False) + "\n")
    EVENTS.flush()


def report_progress():
    """Turns audio-separator's tqdm bars into progress events, at most 4 a second.

    Until `separator` is set (the model's download), each bar is reported as it is.
    After it, the step's bars add up to one 0 to 1: Demucs runs the song once per
    shift (2) and per model of a bag, each pass with its own bar, which made the
    progress start again from zero. The passes are counted at each new bar: newer
    audio-separators load the Demucs weights only when the separation starts."""
    state = {"separator": None, "passes": 1, "bars": []}
    try:
        import tqdm
    except ImportError:
        return state
    original = tqdm.tqdm.update
    last = [0.0]

    def update(self, n=1):
        result = original(self, n)
        if self.total:
            bar = min(self.n / self.total, 1.0)
            fraction = bar
            if state["separator"] is not None:
                bars = state["bars"]
                if not any(seen is self for seen in bars):
                    bars.append(self)
                    state["passes"] = model_passes(state["separator"])
                fraction = min((len(bars) - 1 + bar) / state["passes"], 1.0)
            now = time.monotonic()
            if now - last[0] > 0.25 or bar >= 1:
                last[0] = now
                emit(event="progress", fraction=round(fraction, 4))
        return result

    tqdm.tqdm.update = update
    return state


def model_passes(separator):
    """How many times the loaded model goes over the song, each with its own bar."""
    model = getattr(separator, "model_instance", None)
    demucs = getattr(model, "demucs_model_instance", None)
    if demucs is None:
        return 1
    bag = len(getattr(demucs, "models", None) or [demucs])
    return bag * max(getattr(model, "shifts", 1) or 1, 1)


def stem_kind(path, stems):
    """The track kind for an output file, from the '(Stem)' part of its name."""
    for name in reversed(STEM_NAME.findall(os.path.basename(path))):
        kind = stems.get(name.lower())
        if kind:
            return kind
    return None


def separate_step(spec):
    """Child process: runs one model on one file. Prints progress events, then
    {"event": "step_output", "tracks": {kind: path}}."""
    # Tests: SEPARATRON_FAKE_GPU_CRASH=1 aborts like the MPS bug, to check the retry.
    if os.environ.get("SEPARATRON_FAKE_GPU_CRASH") and spec.get("device") != "cpu":
        os.abort()
    if spec.get("device") == "cpu":
        # Hide the GPU from audio-separator, so the step runs on the processor.
        import torch
        torch.backends.mps.is_available = lambda: False
        hide_cuda()
    elif cuda_refused():
        # An NVIDIA card PyTorch can't use: the processor, and the worker says so. Without
        # an NVIDIA card nothing is said: a Mac runs the models on its GPU (MPS), and a PC
        # without a card was never offered one.
        hide_cuda()
        emit(event="gpu", usable=False)
    watch_parent()
    if spec["model"] == separatron_guitar.MODEL:
        emit(event="step_output", tracks=separatron_guitar.split(spec, emit))
        return
    progress = report_progress()
    from audio_separator.separator import Separator

    out = spec["out"]
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    separator = Separator(
        log_level=logging.WARNING,
        model_file_dir=spec["modelDir"],
        output_dir=out,
        output_format="FLAC",
        # Scale a track down only if it would clip, so the tracks keep
        # their balance and still add up to the mix.
        normalization_threshold=1.0,
    )
    separator.load_model(model_filename=spec["model"])
    progress["separator"] = separator
    tracks = {}
    for written in separator.separate(spec["source"]):
        path = written if os.path.isabs(written) else os.path.join(out, written)
        kind = stem_kind(path, spec["stems"])
        if kind:
            tracks[kind] = path
    emit(event="step_output", tracks=tracks)


def watch_parent():
    """Ends this child when the worker that started it is gone (cancelled)."""
    parent = os.getppid()

    def watch():
        while True:
            time.sleep(1)
            if os.getppid() != parent:
                os._exit(1)

    threading.Thread(target=watch, daemon=True).start()


# A tqdm bar: " 42%|████      | 50/120 [00:12<00:17, 4.09it/s]"
PROGRESS_BAR = re.compile(r"\s*\d+%\|[^|]*\|\s*\d+/\d+\s*\[[^\]]*\]")
NOISE = ("UserWarning", "warnings.warn", "resource_tracker", "leaked semaphore")


def readable(stderr_lines):
    """The useful part of a failed step's stderr: no progress bars, no warnings."""
    lines = []
    for raw in stderr_lines:
        for line in raw.replace("\r", "\n").split("\n"):
            line = PROGRESS_BAR.sub("", line).strip()
            if not line or any(word in line for word in NOISE):
                continue
            lines.append(line)
    keys = ("Error", "error", "assertion", "Exception", "Killed", "failed")
    useful = [line for line in lines if any(key in line for key in keys)] or lines
    return "\n".join(useful[-3:])


class StepFailed(Exception):
    def __init__(self, detail, crashed, cuda=False):
        super().__init__(detail)
        self.crashed = crashed
        # The NVIDIA card failed (out of memory, no code for it): the processor can do it.
        self.cuda = cuda


CURRENT_CHILD = [None]


def run_step(spec):
    """Runs one step in its own Python process, so each model starts with free
    GPU memory, and a GPU crash ends only that process."""
    child = subprocess.Popen(
        [sys.executable, os.path.abspath(__file__), "--step"],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, bufsize=1,
    )
    CURRENT_CHILD[0] = child
    tail = collections.deque(maxlen=60)

    def drain():
        for line in child.stderr:
            sys.stderr.write(line)
            tail.append(line)

    reader = threading.Thread(target=drain, daemon=True)
    reader.start()
    child.stdin.write(json.dumps(spec))
    child.stdin.close()
    tracks = None
    gpu_left_out = False
    for line in child.stdout:
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if event.get("event") == "step_output":
            tracks = event["tracks"]
        elif event.get("event") == "gpu":
            gpu_left_out = not event.get("usable", True)
            if gpu_left_out and "step" in spec:
                EVENTS.write(json.dumps(dict(spec["step"], device="cpu")) + "\n")
                EVENTS.flush()
        elif event.get("event") == "error":
            tail.append(event.get("message", ""))
        else:
            EVENTS.write(line if line.endswith("\n") else line + "\n")
            EVENTS.flush()
    status = child.wait()
    reader.join(timeout=2)
    CURRENT_CHILD[0] = None
    if status != 0 or tracks is None:
        # A negative status is a signal: the process crashed (a GPU assertion aborts).
        detail = readable(tail) or f"code {status}"
        raise StepFailed(detail, crashed=status < 0, cuda=is_cuda_failure("".join(tail)))
    return tracks, gpu_left_out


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


def readable_source(path, work):
    """The song as a file the models can read. audio-separator loads it with librosa,
    which reads only what libsndfile reads (WAV, FLAC, AIFF, MP3, Ogg): an .m4a file
    (AAC or Apple Lossless) is first decoded to a WAV file with FFmpeg."""
    try:
        import soundfile
        soundfile.info(path)
        return path
    except Exception:
        pass
    target = os.path.join(work, "source.wav")
    result = subprocess.run(
        [ffmpeg(), "-nostdin", "-v", "error", "-y", "-i", path,
         "-map", "0:a:0", "-vn", "-c:a", "pcm_f32le", target],
        stdin=subprocess.DEVNULL, capture_output=True, text=True,
    )
    if result.returncode != 0 or not os.path.exists(target):
        detail = (result.stderr or "").strip().splitlines()[-3:]
        raise RuntimeError("Couldn't read this audio file.\n" + "\n".join(detail))
    return target


def run(job):
    started = time.monotonic()
    work, stems_dir, model_dir = job["workDir"], job["stemsDir"], job["modelDir"]
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    os.makedirs(stems_dir, exist_ok=True)
    os.makedirs(model_dir, exist_ok=True)
    source = readable_source(job["input"], work)

    tracks = {}
    steps = job["steps"]
    # Once the card is left out or failed, the next steps go straight to the processor.
    on_cpu = False
    for index, step in enumerate(steps):
        announce = {"event": "step", "index": index, "count": len(steps), "model": step["model"]}
        emit(**(dict(announce, device="cpu") if on_cpu else announce))
        if not os.path.exists(os.path.join(model_dir, step["model"])):
            emit(event="downloading", model=step["model"])
        spec = {
            "source": source if step.get("input") is None else tracks[step["input"]],
            "out": os.path.join(work, f"step{index}"),
            "modelDir": model_dir,
            "model": step["model"],
            "stems": step["stems"],
            "step": announce,
        }
        if on_cpu:
            spec["device"] = "cpu"
        try:
            made, gpu_left_out = run_step(spec)
            on_cpu = on_cpu or gpu_left_out
        except StepFailed as failure:
            if on_cpu or not (failure.crashed or failure.cuda):
                raise RuntimeError(f"The model {step['model']} failed.\n{failure}")
            # The GPU path crashed (a PyTorch MPS bug) or the NVIDIA card failed (out of
            # memory, no code for it). Run the step again on the processor, and the next ones too.
            logging.warning("step %d failed on the GPU, retrying on the CPU: %s", index, failure)
            emit(**dict(announce, device="cpu"))
            on_cpu = True
            try:
                made, _ = run_step(dict(spec, device="cpu"))
            except StepFailed as again:
                raise RuntimeError(f"The model {step['model']} failed, on the GPU and then on the CPU.\n{again}")
        for kind, path in made.items():
            target = os.path.join(work, f"{kind}.flac")
            shutil.move(path, target)
            tracks[kind] = target

    missing = [kind for kind in job["keep"] if kind not in tracks]
    if missing:
        raise RuntimeError("Missing tracks: " + ", ".join(missing))
    for kind in job["keep"]:
        target = os.path.join(stems_dir, f"{kind}.flac")
        shutil.move(tracks[kind], target)
        emit(event="stem", kind=kind, path=target)
    if job.get("levels"):
        # Last: its file says that the guitars are split (separatron_guitar.py).
        shutil.move(os.path.join(work, f"step{len(steps) - 1}", "levels.json"), job["levels"])
    shutil.rmtree(work, ignore_errors=True)
    emit(event="done", seconds=round(time.monotonic() - started, 2))


def stop_child(signum, frame):
    """Cancelling the worker stops the step running in its child process."""
    child = CURRENT_CHILD[0]
    if child and child.poll() is None:
        child.terminate()
        try:
            child.wait(timeout=3)
        except subprocess.TimeoutExpired:
            # No wait after it: this handler may have interrupted a wait on the same child, whose lock it holds.
            child.kill()
    sys.exit(1)


def main():
    if "--step" in sys.argv:
        try:
            separate_step(json.load(sys.stdin))
        except Exception as error:
            logging.exception("step failed")
            emit(event="error", message=str(error) or type(error).__name__)
            sys.exit(1)
        return
    signal.signal(signal.SIGTERM, stop_child)
    try:
        run(json.load(sys.stdin))
    except Exception as error:  # Reported to the app, which shows it.
        logging.exception("separation failed")
        emit(event="error", message=str(error) or type(error).__name__)
        sys.exit(1)


if __name__ == "__main__":
    main()
