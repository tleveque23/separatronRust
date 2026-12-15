#!/usr/bin/env python3
"""Separatron lyrics finder.

Reads a job as JSON on stdin (LyricsJob in SeparatronKit/Lyrics.swift): the
vocals track, the lyrics text when the app found it (LRCLIB), when each of its
lines starts and ends (`lineTimes`, from LRCLIB's synced lyrics), the model
folder, and where to write. With a text, times each word of it on the vocals
(stable-ts alignment: each line in its own time when there are line times);
without, or when the alignment loses the vocals, hears the words (Whisper turbo). Writes a
LyricsFile: {"source", "language", "lines": [{"start", "end", "words": [...]}]}.
Prints one JSON event per line on stdout; library logs go to stderr.

    {"event": "downloading", "model": "turbo"}
    {"event": "step", "index": 0, "count": 1, "model": "align"}
    {"event": "progress", "fraction": 0.42}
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
RATE = 16000  # Whisper's samples per second


def emit(**fields):
    EVENTS.write(json.dumps(fields, ensure_ascii=False) + "\n")
    EVENTS.flush()


class Progress:
    """Sends how far the step is, 0...1, when it moved a percent or more."""

    def __init__(self):
        self.sent = -1.0

    def __call__(self, done, total):
        fraction = min(max(float(done) / float(total), 0.0), 1.0) if total else 0.0
        if fraction - self.sent >= 0.01 or (fraction >= 1.0 > self.sent):
            self.sent = fraction
            emit(event="progress", fraction=round(fraction, 3))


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
    """Where Whisper runs: CUDA when PyTorch sees an NVIDIA card it can run on (Windows and
    Linux), the Mac's GPU (MPS) on a Mac, else the CPU. An old NVIDIA card (no code for it in
    this PyTorch) or one with little memory: the CPU.
    """
    if use_cuda():
        return "cuda"
    try:
        import torch

        if torch.backends.mps.is_available():
            return "mps"
    except Exception:  # noqa: BLE001
        pass
    return "cpu"


def load_model_on(stable_whisper, folder, chosen):
    """Whisper on a device. On MPS, two things of openai-whisper don't run there: the alignment
    heads are a sparse tensor (MPS has no sparse tensors), kept on the CPU, and the DTW turns the
    attention into float64 (MPS has none), given a CPU copy first."""
    if chosen != "mps":
        return stable_whisper.load_model(MODEL, download_root=folder, device=chosen)
    import stable_whisper.timing as timing

    model = stable_whisper.load_model(MODEL, download_root=folder, device="cpu")
    heads = model._buffers.pop("alignment_heads", None)
    model = model.to("mps")
    if heads is not None:
        model.alignment_heads = heads
    if not getattr(timing.dtw, "separatron_cpu", False):
        on_gpu = timing.dtw

        def dtw(x):
            return on_gpu(x.float().cpu())

        dtw.separatron_cpu = True
        timing.dtw = dtw
    return model


def load_model(stable_whisper, folder):
    chosen = device()
    if chosen != "cpu":
        try:
            return load_model_on(stable_whisper, folder, chosen)
        except Exception as error:  # noqa: BLE001 - not enough GPU memory: the CPU
            print(f"whisper on {chosen} failed, using the CPU: {error}", file=sys.stderr)
    return stable_whisper.load_model(MODEL, download_root=folder, device="cpu")


def falls_back(model, error):
    """True when a failure came from the GPU, so the CPU can do it: any failure on the Mac's GPU
    (MPS lacks some operations), a CUDA failure on an NVIDIA card (out of memory)."""
    where = str(getattr(model, "device", "cpu"))
    if where.startswith("mps"):
        # MPS's failures: an operation it lacks, a type it has not (float64).
        return isinstance(error, (RuntimeError, NotImplementedError, TypeError))
    return where != "cpu" and is_cuda_failure(f"{type(error).__name__}: {error}")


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
            if not falls_back(model, error):
                raise
            # The GPU failed on the way (out of memory, an operation MPS lacks): the processor,
            # from the start.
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
    language = None
    lines = []
    if text:
        emit(event="step", index=0, count=1, model="align")
        audio = stable_whisper.audio.prep_audio(job["vocals"])
        try:
            # The language of the text, heard in the first 30 s of the vocals.
            # detect_language takes a log-mel spectrogram, not the samples.
            import whisper

            clip = whisper.pad_or_trim(audio[: RATE * 30])
            mel = whisper.log_mel_spectrogram(clip, n_mels=model.dims.n_mels).to(model.device)
            _, probabilities = model.detect_language(mel)
            language = max(probabilities, key=probabilities.get)
        except Exception:  # noqa: BLE001 - align guesses the language itself
            language = None
        sung = [line.strip() for line in text.split("\n") if line.strip()]
        times = job.get("lineTimes") or []
        if len(times) == len(sung):
            # LRCLIB says when each line starts: each line is timed on its own.
            lines = align_lines(model, audio, sung, times, language or "en")
        else:
            lines = align_text(model, audio, text, language or "en")
        source = "lrclib" if lines else "transcribed"
    if not lines:
        emit(event="step", index=0, count=1, model="transcribe")
        result = model.transcribe(
            job["vocals"],
            word_timestamps=True,
            condition_on_previous_text=False,
            verbose=None,
            progress_callback=Progress(),
        )
        language = getattr(result, "language", None)
        lines = lines_of(result)

    return {"source": source, "language": language, "lines": lines}


def is_instant(word):
    return word["end"] - word["start"] < 0.02


def align_text(model, audio, text, language):
    """The whole text aligned on the whole song; none when it lost its place.

    The alignment can lose the vocals (a long solo, a repeated line) and then puts every
    word after that at the same time: more than a quarter of the words without length.
    """
    try:
        result = model.align(
            audio, text, language=language, original_split=True, verbose=None, progress_callback=Progress()
        )
    except Exception as error:  # noqa: BLE001 - a text that does not fit the vocals: hear the words instead
        if falls_back(model, error):
            raise
        print(f"alignment failed, transcribing: {error}", file=sys.stderr)
        return []
    if result is None:
        return []
    lines = lines_of(result)
    words = [word for line in lines for word in line["words"]]
    if not words or sum(1 for word in words if is_instant(word)) > len(words) / 4:
        print("alignment lost the vocals, transcribing", file=sys.stderr)
        return []
    return lines


def align_line(model, clip, line, language):
    """The words of one line in its clip of the vocals: stable-ts's align_words, one pass of the
    model on the clip, without align's searches for words it missed (the clip is the line's own)."""
    try:
        result = model.align_words(
            clip, [{"start": 0.0, "end": len(clip) / RATE, "text": line}], language, verbose=None, regroup=False
        )
    except (KeyError, IndexError, ValueError, ZeroDivisionError) as error:
        # align_words trips on some short lines (one "Ooh": KeyError 'tokens'): align searches.
        print(f"align_words failed on a line, using align: {error!r}", file=sys.stderr)
        return align_line_searching(model, clip, line, language)
    return [word for segment in result.segments for word in (segment.words or [])]


def align_line_searching(model, clip, line, language):
    """The words of one line with stable-ts's align, which searches again for words it missed."""
    result = model.align(clip, line, language=language, verbose=None)
    return [word for segment in (result.segments if result else []) for word in (segment.words or [])]


def align_lines(model, audio, sung, times, language, aligner=align_line):
    """Each line aligned on the vocals between its start and the next line's, with a second
    of margin. A line that can't be heard there keeps its words spread over that time."""
    length = audio.shape[-1] / RATE
    lines = []
    progress = Progress()
    for index, (line, time_span) in enumerate(zip(sung, times)):
        progress(index, len(sung))
        start = max(0.0, float(time_span["start"]))
        end = max(float(time_span.get("end") or 0), start + 1.0)
        begin, finish = max(0.0, start - 1.0), min(length, end + 1.0, start + 30.0)
        words = []
        if finish - begin > 0.2:
            try:
                timed = aligner(model, audio[int(begin * RATE) : int(finish * RATE)], line, language)
                words = [
                    {
                        "text": word.word.strip(),
                        "start": round(float(word.start) + begin, 3),
                        "end": round(float(word.end) + begin, 3),
                    }
                    for word in timed
                    if word.word.strip()
                ]
            except Exception as error:  # noqa: BLE001 - the line keeps LRCLIB's time
                if falls_back(model, error):
                    raise
                print(f"alignment of a line failed: {error}", file=sys.stderr)
        if not words or sum(1 for word in words if is_instant(word)) * 2 > len(words):
            words = spread(line, start, min(end, start + 0.4 * len(line.split()) + 0.6))
        lines.append({"start": words[0]["start"], "end": words[-1]["end"], "words": words})
    progress(len(sung), len(sung))
    return lines


def spread(line, start, end):
    """The words of a line evenly over a time."""
    texts = line.split()
    if not texts:
        return [{"text": line.strip(), "start": round(start, 3), "end": round(end, 3)}]
    step = (end - start) / len(texts)
    return [
        {"text": text, "start": round(start + index * step, 3), "end": round(start + (index + 1) * step, 3)}
        for index, text in enumerate(texts)
    ]


if __name__ == "__main__":
    main()
