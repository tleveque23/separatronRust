#!/usr/bin/env python3
"""Separatron lyrics finder.

Reads a job as JSON on stdin (LyricsJob in SeparatronKit/Lyrics.swift): the
vocals track, the lyrics text when the app found it (LRCLIB), the model folder,
and where to write. With a text, times each word of it on the vocals
(stable-ts alignment); without, hears the words (Whisper turbo). Writes a
LyricsFile: {"source", "language", "lines": [{"start", "end", "words": [...]}]}.
Prints one JSON event per line on stdout; library logs go to stderr.

    {"event": "downloading", "model": "turbo"}
    {"event": "step", "index": 0, "count": 1, "model": "align"}
    {"event": "done", "seconds": 42.0}
    {"event": "error", "message": "..."}
"""
import json
import os
import sys
import time
import warnings

from separatron_gpu import is_cuda_failure, use_cuda

# Keep the real stdout for events, and send everything else to stderr.
EVENTS = os.fdopen(os.dup(1), "w", buffering=1, encoding="utf-8")
os.dup2(2, 1)
sys.stdout = sys.stderr
warnings.filterwarnings("ignore")

MODEL = "turbo"
MODEL_FILE = "large-v3-turbo.pt"


def emit(**fields):
    EVENTS.write(json.dumps(fields, ensure_ascii=False) + "\n")
    EVENTS.flush()


def lines_of(result):
    """The result's segments as lines of timed words, without empty ones."""
    lines = []
    for segment in result.segments:
        words = [
            {"text": word.word.strip(), "start": round(float(word.start), 3), "end": round(float(word.end), 3)}
            for word in (segment.words or [])
            if word.word.strip()
        ]
        if words:
            lines.append({"start": words[0]["start"], "end": words[-1]["end"], "words": words})
    return lines


def device():
    """CUDA when PyTorch sees an NVIDIA card it can run on (Windows and Linux), else the CPU.

    Whisper on the CPU takes minutes for a song; on MPS it fails, so a Mac keeps the CPU.
    An old card (no code for it in this PyTorch) or one with little memory: the CPU.
    """
    return "cuda" if use_cuda() else "cpu"


def load_model(stable_whisper, folder):
    chosen = device()
    if chosen != "cpu":
        try:
            return stable_whisper.load_model(MODEL, download_root=folder, device=chosen)
        except Exception as error:  # noqa: BLE001 - not enough GPU memory: the CPU
            print(f"whisper on {chosen} failed, using the CPU: {error}", file=sys.stderr)
    return stable_whisper.load_model(MODEL, download_root=folder, device="cpu")


def main():
    started = time.monotonic()
    try:
        job = json.load(sys.stdin)
        if not os.path.exists(job["vocals"]):
            raise RuntimeError("The vocals track can’t be found.")
        import stable_whisper

        folder = os.path.join(job["modelDir"], "whisper")
        os.makedirs(folder, exist_ok=True)
        if not os.path.exists(os.path.join(folder, MODEL_FILE)):
            emit(event="downloading", model=MODEL)
        model = load_model(stable_whisper, folder)
        try:
            lyrics = find_lyrics(model, job)
        except Exception as error:  # noqa: BLE001
            if str(getattr(model, "device", "cpu")) == "cpu" or not is_cuda_failure(f"{type(error).__name__}: {error}"):
                raise
            # The card failed on the way (out of memory): the processor, from the start.
            print(f"whisper on the GPU failed, using the CPU: {error}", file=sys.stderr)
            del model
            model = stable_whisper.load_model(MODEL, download_root=folder, device="cpu")
            lyrics = find_lyrics(model, job)

        output = job["output"]
        partial = output + ".part"
        with open(partial, "w", encoding="utf-8") as file:
            json.dump(lyrics, file, ensure_ascii=False)
        os.replace(partial, output)
        emit(event="done", seconds=round(time.monotonic() - started, 1))
    except Exception as error:  # noqa: BLE001 - every failure becomes a message for the app
        emit(event="error", message=str(error) or type(error).__name__)
        sys.exit(1)


def find_lyrics(model, job):
    """The words of the vocals, timed: the text aligned when there is one, else heard."""
    import stable_whisper

    text = (job.get("text") or "").strip()
    source = "transcribed"
    result = None
    if text:
        emit(event="step", index=0, count=1, model="align")
        try:
            # The language of the text, heard in the first 30 s of the vocals.
            # detect_language takes a log-mel spectrogram, not the samples.
            import whisper

            audio = stable_whisper.audio.prep_audio(job["vocals"])
            clip = whisper.pad_or_trim(audio[: 16000 * 30])
            mel = whisper.log_mel_spectrogram(clip, n_mels=model.dims.n_mels).to(model.device)
            _, probabilities = model.detect_language(mel)
            language = max(probabilities, key=probabilities.get)
        except Exception:  # noqa: BLE001 - align guesses the language itself
            language = None
        try:
            result = model.align(job["vocals"], text, language=language or "en", original_split=True, verbose=None)
            source = "lrclib"
        except Exception as error:  # noqa: BLE001 - a text that does not fit the vocals: hear the words instead
            print(f"alignment failed, transcribing: {error}", file=sys.stderr)
            result = None
    if result is None or not lines_of(result):
        emit(event="step", index=0, count=1, model="transcribe")
        result = model.transcribe(job["vocals"], word_timestamps=True, condition_on_previous_text=False, verbose=None)
        source = "transcribed"

    return {"source": source, "language": getattr(result, "language", None), "lines": lines_of(result)}


if __name__ == "__main__":
    main()
