"""Times the lyrics alignment of one song on this Mac: CPU vs MPS, align per line vs align_words.

Run with the engine's venv python, from the worker folder of the branch:
    <venv>/bin/python lyrics_bench.py <data folder> [lines]
"""
import glob
import json
import os
import sys
import time

data = sys.argv[1]
count = int(sys.argv[2]) if len(sys.argv) > 2 else 16

import torch  # noqa: E402

print("torch", torch.__version__, "threads", torch.get_num_threads(), "cpus", os.cpu_count(),
      "mps", torch.backends.mps.is_available(), flush=True)

song = None
for lyrics in sorted(glob.glob(os.path.join(data, "songs", "*", "lyrics.json")), key=os.path.getmtime, reverse=True):
    folder = os.path.dirname(lyrics)
    vocals = (glob.glob(os.path.join(folder, "stems", "leadVocals.*")) + glob.glob(os.path.join(folder, "stems", "vocals.*")))
    content = json.load(open(lyrics, encoding="utf-8"))
    if vocals and sum(1 for line in content.get("lines", []) if line.get("words")) >= count:
        song = (vocals[0], content)
        break
if not song:
    sys.exit("no song with lyrics and vocals")
vocals, content = song
lines = [line for line in content["lines"] if line.get("words")][:count]
sung = [" ".join(w["text"] for w in line["words"]) for line in lines]
times = [{"start": line["start"], "end": line["end"]} for line in lines]
language = content.get("language") or "en"
print("song", vocals, "lines", len(sung), "language", language, flush=True)

import stable_whisper  # noqa: E402

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import separatron_lyrics as worker  # noqa: E402

audio = stable_whisper.audio.prep_audio(vocals)
folder = os.path.join(data, "models", "whisper")


def first_words(result_lines):
    return [(w["text"], w["start"]) for line in result_lines[:3] for w in line["words"][:2]]


def run(label, device):
    started = time.monotonic()
    model = worker.load_model_on(stable_whisper, folder, device)
    loaded = time.monotonic()
    for name, aligner in (("align (now)", worker.align_line_searching), ("align_words", worker.align_line)):
        begun = time.monotonic()
        try:
            result = worker.align_lines(model, audio, sung, times, language, aligner)
            print(f"{label} {name}: {time.monotonic() - begun:.1f} s (load {loaded - started:.1f} s)", first_words(result), flush=True)
        except Exception as error:  # noqa: BLE001
            import traceback

            print(f"{label} {name}: FAILED {type(error).__name__}: {error}", flush=True)
            traceback.print_exc()
    del model


run("cpu", "cpu")
if torch.backends.mps.is_available():
    run("mps", "mps")
