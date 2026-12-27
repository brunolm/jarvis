"""Speaks text in cloned voices. Started by Jarvis; runs in voice-env.

Usage: voice_server.py MODEL REFERENCE_WAV..., with each reference's transcript next to it as .txt.

Reads one JSON object per line from stdin, with the "text" to speak and the "reference" to clone.
Answers each with frames on stdout as audio is made: sample rate and sample count as little-endian
uint32, then that many float32 mono samples. An empty frame ends each answer, and one is also sent at
startup when the model is ready.
"""

import json
import os
import struct
import sys
from pathlib import Path

# Libraries print to stdout, which would corrupt the frames, so they get stderr instead.
frames = os.fdopen(os.dup(1), "wb")
os.dup2(2, 1)

import numpy as np
from faster_qwen3_tts import FasterQwen3TTS
from huggingface_hub import snapshot_download

CODES_PER_SECOND = 12.5
CODES_PER_CHUNK = 6


def send(samples, sample_rate):
    data = np.asarray(samples, dtype="<f4").tobytes()
    frames.write(struct.pack("<II", sample_rate, len(data) // 4) + data)
    frames.flush()


def max_codes(text):
    """Allows about half normal speaking speed, so a runaway generation is cut off."""
    seconds = 4 + len(text) / 7
    return int(seconds * CODES_PER_SECOND)


def main():
    transcripts = {
        reference: Path(reference).with_suffix(".txt").read_text(encoding="utf-8").strip()
        for reference in sys.argv[2:]
    }
    # A local folder, unlike a model name, loads without contacting the hub.
    tts = FasterQwen3TTS.from_pretrained(snapshot_download(sys.argv[1], local_files_only=True))

    def speak(text, reference):
        return tts.generate_voice_clone_streaming(
            text=text,
            language="English",
            ref_audio=reference,
            ref_text=transcripts[reference],
            max_new_tokens=max_codes(text),
            chunk_size=CODES_PER_CHUNK,
        )

    # Each voice is slow the first time it is used.
    for reference in transcripts:
        for _ in speak("Getting ready.", reference):
            pass
    send([], 0)
    for line in sys.stdin.buffer:
        request = json.loads(line)
        for samples, sample_rate, _ in speak(request["text"], request["reference"]):
            if len(samples):
                send(samples, sample_rate)
        send([], 0)


if __name__ == "__main__":
    main()
