"""Writes a 20 s stereo WAV with a few tones, for the engine's real separation test."""
import math, struct, sys, wave

rate, seconds = 44100, 20
with wave.open(sys.argv[1], "wb") as out:
    out.setnchannels(2)
    out.setsampwidth(2)
    out.setframerate(rate)
    frames = bytearray()
    for i in range(rate * seconds):
        t = i / rate
        note = 220.0 * (2 ** ((int(t * 2) % 8) / 12))
        beat = 0.6 if (i % (rate // 2)) < rate // 20 else 0.0
        value = 0.25 * math.sin(2 * math.pi * note * t) + beat * math.sin(2 * math.pi * 60 * t)
        sample = int(max(-1.0, min(1.0, value)) * 32000)
        frames += struct.pack("<hh", sample, sample)
    out.writeframes(bytes(frames))
