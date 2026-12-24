"""Splits a guitar track into acoustic guitar, electric guitar, and what is left.

The model is MVSep Mega 53 Stems v1 by Roman Solovyev (ZFTurbo, MIT repository): a
BS-RoFormer with 53 outputs, of which only the two guitars are kept. Its file is 1.4 GB,
but the shared layers and these two outputs are 102 MB: only they are downloaded, from the
author's release, and kept in the models folder.

separatron_worker.py calls `split` in the child process of a step, on the GPU or, when that
failed, on the processor. The same file is in the Swift app and the Rust app.
"""
import bisect
import hashlib
import io
import json
import os
import pickle
import re
import sys
import threading
import zipfile
from concurrent.futures import ThreadPoolExecutor

MODEL = "mvsep_mega53_guitars.pt"
URL = (
    "https://github.com/ZFTurbo/Music-Source-Separation-Training/releases/download/v1.0.21/"
    "mvsep_mega_model_bs_roformer_53_stems_v1.ckpt"
)
FILE_SIZE = 1_368_919_887
# What is downloaded of it, for the progress.
DOWNLOAD_SIZE = 106_460_000
# The kept tensors' SHA-256 (`fingerprint`), None to accept any.
FINGERPRINT = "781d0e8f8a398671deee1c393b93de124e400ec0802922569ee817d614b05144"
# The two guitars' places in the model's 53 outputs, in the order they are kept.
OUTPUTS = {"acoustic-guitar": 1, "electric-guitar": 16}

RATE = 44100
CHUNK = 882_000  # 20 s, the model's own setting, with half of it shared with the next one
STEP = CHUNK // 2
FADE = CHUNK // 10

# The `model` section of the model's configuration, with the two outputs kept.
CONFIG = dict(
    dim=256, depth=12, stereo=True, num_stems=len(OUTPUTS), time_transformer_depth=1,
    freq_transformer_depth=1, linear_transformer_depth=0,
    freqs_per_bands=(2,) * 24 + (4,) * 12 + (12,) * 8 + (24,) * 8 + (48,) * 8 + (128, 129),
    dim_head=64, heads=8, attn_dropout=0.0, ff_dropout=0.0, flash_attn=True, dim_freqs_in=1025,
    stft_n_fft=2048, stft_hop_length=512, stft_win_length=2048, stft_normalized=False,
    mask_estimator_depth=2, multi_stft_resolution_loss_weight=1.0,
    multi_stft_resolutions_window_sizes=(4096, 2048, 1024, 512, 256), multi_stft_hop_size=147,
    multi_stft_normalized=False, mlp_expansion_factor=2, use_torch_checkpoint=False, skip_connection=False,
)


class RemoteFile(io.RawIOBase):
    """A file on a server read in pieces, so only the pieces asked for are downloaded."""

    # What a read outside the pieces downloaded ahead asks for: the file's index is small.
    BLOCK = 256 * 1024
    # The pieces downloaded ahead: at most this long, and joined over gaps up to this one, which
    # cost less than one more request.
    PIECE = 4 * 1024 * 1024
    GAP = 64 * 1024
    CONNECTIONS = 8

    def __init__(self, url, size, on_bytes=lambda count: None):
        self.local = threading.local()
        self.url, self.size, self.on_bytes = url, size, on_bytes
        self.position = 0
        self.pieces = {}  # where each piece downloaded starts, and its bytes
        self.starts = []

    def download(self, spans):
        """Downloads these parts of the file (start, end) ahead of their reading, several at once: the
        tensors kept are scattered all over it."""
        joined = []
        for start, end in sorted(spans):
            if joined and start - joined[-1][1] <= self.GAP:
                joined[-1][1] = max(end, joined[-1][1])
            else:
                joined.append([start, end])
        parts = [(at, min(at + self.PIECE, end)) for start, end in joined for at in range(start, end, self.PIECE)]
        pool = ThreadPoolExecutor(self.CONNECTIONS)
        try:
            for (start, _), data in zip(parts, pool.map(lambda part: self.fetch(*part), parts)):
                self.on_bytes(len(data))
                self.keep(start, data)
        finally:
            pool.shutdown(cancel_futures=True)

    def keep(self, start, data):
        if start not in self.pieces:
            bisect.insort(self.starts, start)
        self.pieces[start] = data

    def readable(self):
        return True

    def seekable(self):
        return True

    def tell(self):
        return self.position

    def seek(self, offset, whence=io.SEEK_SET):
        self.position = offset + {io.SEEK_SET: 0, io.SEEK_CUR: self.position, io.SEEK_END: self.size}[whence]
        return self.position

    def readinto(self, buffer):
        if self.position >= self.size:
            return 0
        start, data = self.piece_at(self.position)
        offset = self.position - start
        part = data[offset:offset + len(buffer)]
        buffer[: len(part)] = part
        self.position += len(part)
        return len(part)

    def piece_at(self, position):
        # The last piece that starts before may be a short one, over a longer one: look at two.
        place = bisect.bisect_right(self.starts, position)
        for start in reversed(self.starts[max(place - 2, 0):place]):
            if position < start + len(self.pieces[start]):
                return start, self.pieces[start]
        data = self.fetch(position, min(position + self.BLOCK, self.size))
        self.on_bytes(len(data))
        self.keep(position, data)
        return position, data

    def fetch(self, start, end):
        import requests

        if not hasattr(self.local, "session"):
            self.local.session = requests.Session()  # one per connection
        for attempt in range(4):
            try:
                answer = self.local.session.get(self.url, headers={"Range": f"bytes={start}-{end - 1}"}, timeout=60, stream=True)
                with answer:
                    if answer.status_code != 206:
                        raise OSError(f"the server answered {answer.status_code}")
                    if not answer.headers.get("Content-Range", "").endswith(f"/{self.size}"):
                        raise OSError("the model's file has changed")
                    data = answer.content
                if len(data) != end - start:
                    raise OSError("the download stopped")
                return data
            except OSError as error:  # requests' errors are OSErrors
                failure = error
                if attempt < 3:
                    time.sleep(0.5 * (attempt + 1))
        raise RuntimeError(f"The guitar model couldn't be downloaded: {failure}")


class TensorIndex(pickle.Unpickler):
    """Reads the names of a checkpoint's tensors and where each one is, without its data. Only what
    a plain table of tensors needs is allowed: no other code can run from the file."""

    def find_class(self, module, name):
        import collections
        import torch

        if (module, name) == ("collections", "OrderedDict"):
            return collections.OrderedDict
        if (module, name) == ("torch._utils", "_rebuild_tensor_v2"):
            return lambda storage, offset, size, stride, *rest: (storage, offset, tuple(size), tuple(stride))
        if module == "torch" and name == "HalfStorage":
            return torch.float16
        raise pickle.UnpicklingError(f"unexpected {module}.{name} in the model")

    def persistent_load(self, saved):
        _, dtype, key, _, count = saved
        return dtype, key, count


def kept_name(name):
    """The name of a tensor in the model with two outputs, None for one that isn't kept."""
    found = re.match(r"mask_estimators\.(\d+)\.(.*)", name)
    if not found:
        return name
    places = list(OUTPUTS.values())
    place = int(found[1])
    return f"mask_estimators.{places.index(place)}.{found[2]}" if place in places else None


def read_kept(file):
    """The tensors kept, read from the author's checkpoint (`file`, local or on the server)."""
    import torch

    with zipfile.ZipFile(file) as archive:
        index_name = next(name for name in archive.namelist() if name.endswith("/data.pkl"))
        folder = index_name[: -len("data.pkl")]
        table = TensorIndex(io.BytesIO(archive.read(index_name))).load()
        wanted = {name: kept_name(name) for name in table}
        wanted = {name: kept for name, kept in wanted.items() if kept}
        place = {name: archive.getinfo(f"{folder}data/{table[name][0][1]}").header_offset for name in wanted}
        download = getattr(getattr(file, "raw", None), "download", None)
        if download:
            starts = sorted(item.header_offset for item in archive.infolist()) + [archive.start_dir]
            download((start, starts[bisect.bisect_right(starts, start)]) for start in place.values())
        tensors = {}
        for name in sorted(wanted, key=place.get):
            (dtype, key, count), offset, size, stride = table[name]
            data = bytearray(archive.read(f"{folder}data/{key}"))
            storage = torch.frombuffer(data, dtype=dtype, count=count)
            tensors[wanted[name]] = storage.as_strided(size, stride, offset).clone()
    return tensors


def fingerprint(tensors):
    digest = hashlib.sha256()
    for name in sorted(tensors):
        digest.update(name.encode())
        digest.update(tensors[name].contiguous().numpy().tobytes())
    return digest.hexdigest()


def model_file(folder, emit):
    """The model's file, downloaded the first time."""
    import torch

    path = os.path.join(folder, MODEL)
    if os.path.exists(path):
        return path
    done = [0]

    def on_bytes(count):
        done[0] += count
        emit(event="progress", fraction=round(min(done[0] / DOWNLOAD_SIZE, 1.0), 4))

    # SEPARATRON_GUITAR_CHECKPOINT: the author's file already on this computer, for tests.
    local = os.environ.get("SEPARATRON_GUITAR_CHECKPOINT")
    tensors = read_kept(local or io.BufferedReader(RemoteFile(URL, FILE_SIZE, on_bytes)))
    found = fingerprint(tensors)
    if FINGERPRINT and found != FINGERPRINT:
        raise RuntimeError("The guitar model's file isn't the one expected.")
    os.makedirs(folder, exist_ok=True)
    partial = f"{path}.{os.getpid()}.part"
    torch.save(tensors, partial)
    os.replace(partial, path)
    return path


def load_model(path, device):
    import torch
    from audio_separator.separator.uvr_lib_v5.roformer.bs_roformer import BSRoformer

    model = BSRoformer(**CONFIG)
    model.load_state_dict(torch.load(path, map_location="cpu", weights_only=True), strict=True)
    return model.eval().float().to(device)


def run_model(model, audio, device, on_progress):
    """Both guitars in `audio` (2 channels, samples): chunks of 20 s that overlap by half, faded
    into each other."""
    import numpy as np
    import torch

    # This BSRoformer calls istft without a length (its chunks come back 336 samples short) and
    # doesn't take out the mean of the sound, as the model was trained to.
    istft = torch.istft

    def whole_istft(spectrum, *args, **kwargs):
        spectrum = spectrum.clone()
        spectrum[..., 0, :] = 0
        kwargs["length"] = CHUNK
        return istft(spectrum, *args, **kwargs)

    length = audio.shape[1]
    padded = np.pad(audio, ((0, 0), (STEP, STEP + CHUNK)))
    if length > STEP:
        padded[:, :STEP] = audio[:, 1:STEP + 1][:, ::-1]
    window = np.ones(CHUNK, np.float32)
    window[:FADE] = np.linspace(0, 1, FADE)
    window[-FADE:] = np.linspace(1, 0, FADE)
    total = np.zeros((len(OUTPUTS), 2, padded.shape[1]), np.float32)
    weight = np.zeros(padded.shape[1], np.float32)
    starts = range(0, length + STEP, STEP)
    torch.istft = whole_istft
    try:
        with torch.inference_mode():
            for number, start in enumerate(starts, 1):
                part = torch.from_numpy(padded[None, :, start:start + CHUNK].copy()).to(device)
                total[..., start:start + CHUNK] += model(part).float().cpu().numpy()[0] * window
                weight[start:start + CHUNK] += window
                on_progress(number / len(starts))
    finally:
        torch.istft = istft
    return total[..., STEP:STEP + length] / np.maximum(weight[STEP:STEP + length], 1e-8)


def loudest_second(audio):
    """The level of the loudest second, in dBFS: a solo of a few seconds counts, a whole song's
    mean would hide it."""
    import numpy as np

    power = np.concatenate([[0.0], np.cumsum((audio.astype(np.float64) ** 2).mean(axis=0))])
    size = min(RATE, len(power) - 1)
    if size < 1:
        return -120.0
    loudest = max((power[size:] - power[:-size]).max() / size, 1e-12)
    return round(float(10 * np.log10(loudest)), 2)


def read_audio(path):
    import numpy as np
    import soundfile

    audio, rate = soundfile.read(path, dtype="float32", always_2d=True)
    audio = audio.T
    if rate != RATE:
        import librosa

        audio = librosa.resample(audio, orig_sr=rate, target_sr=RATE)
    return np.repeat(audio, 2, axis=0) if audio.shape[0] == 1 else audio[:2]


def best_device():
    import torch

    if torch.cuda.is_available():
        return "cuda"
    return "mps" if torch.backends.mps.is_available() else "cpu"


def announcement(spec, on_cpu):
    step = spec.get("step") or {"event": "step", "index": 0, "count": 1, "model": MODEL}
    return dict(step, device="cpu") if on_cpu else step


def on_best_device(path, audio, spec, emit):
    """Both guitars, on the GPU when there is one. A Mac whose GPU fails (its memory is shared: 8 GB
    can be too little) runs the model again on the processor; separatron_worker.py does it for
    NVIDIA cards."""
    import numpy as np

    def run(device):
        found = run_model(
            load_model(path, device), audio, device,
            lambda fraction: emit(event="progress", fraction=round(fraction, 4)),
        )
        if not np.isfinite(found).all():
            raise RuntimeError("The guitar model gave no sound.")
        return found

    device = "cpu" if spec.get("device") == "cpu" else best_device()
    if device == "mps":
        try:
            return run(device)
        except RuntimeError as error:
            print(f"the guitar model failed on the GPU, trying the processor: {error}", file=sys.stderr)
            emit(**announcement(spec, True))
            device = "cpu"
    return run(device)


def split(spec, emit):
    """Runs the step: writes the tracks and `levels.json` in `spec["out"]`, and returns the
    tracks, {kind: path}. `spec["stems"]` names the kind of each output and of the remainder."""
    import numpy as np
    import soundfile

    out = spec["out"]
    os.makedirs(out, exist_ok=True)
    if not os.path.exists(os.path.join(spec["modelDir"], MODEL)):
        path = model_file(spec["modelDir"], emit)
        # The download is over: the step itself starts.
        emit(**announcement(spec, spec.get("device") == "cpu"))
    else:
        path = os.path.join(spec["modelDir"], MODEL)
    audio = read_audio(spec["source"])
    guitars = on_best_device(path, audio, spec, emit)

    def on_grid(sound):
        # The values a 24-bit file holds, so the three tracks add up to the guitar track.
        return np.clip(np.round(sound.astype(np.float64) * 2**23) / 2**23, -1, 1 - 2**-23)

    made = {name: on_grid(guitar) for name, guitar in zip(OUTPUTS, guitars)}
    made["remainder"] = on_grid(audio - sum(made.values()))
    tracks, levels = {}, {"guitar": loudest_second(audio)}
    for name, sound in made.items():
        kind = spec["stems"][name]
        tracks[kind] = os.path.join(out, f"{kind}.flac")
        soundfile.write(tracks[kind], sound.T, RATE, subtype="PCM_24")
        levels[kind] = loudest_second(sound)
    with open(os.path.join(out, "levels.json"), "w", encoding="utf-8") as file:
        json.dump({"loudest": levels}, file, indent=2)
    return tracks
