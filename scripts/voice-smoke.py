"""Synthetic, local-only voice backend smoke test; no files or device recordings."""

import argparse
import base64
import json
from pathlib import Path
import statistics
import subprocess
import sys
import time

import numpy as np


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--models", type=Path, required=True)
    parser.add_argument("--turns", type=int, default=2)
    args = parser.parse_args()
    if not 2 <= args.turns <= 20:
        parser.error("Use 2–20 synthetic turns")
    models = args.models.resolve()
    command = [sys.executable, str(Path(__file__).with_name("voice-worker.py")),
               "--stt", str(models / "whisper-tiny"),
               "--tts", str(models / "kokoro-v1.0.int8.onnx"),
               "--voices", str(models / "voices-v1.0.bin"), "--threads", "2"]
    fixtures = [
        ("The blue bicycle is next to the green door.", "af_heart", "en-us", "en", ("bicycle", "door")),
        ("La bicicleta azul está junto a la puerta verde.", "ef_dora", "es", "es", ("bicicleta", "puerta")),
    ]
    timings = []
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL, text=True, encoding="utf-8") as worker:
        def request(body):
            worker.stdin.write(json.dumps(body) + "\n")
            worker.stdin.flush()
            response = json.loads(worker.stdout.readline())
            if not response.get("ok"):
                raise RuntimeError(response.get("error"))
            return response

        for index in range(args.turns):
            text, voice, language, stt_language, keywords = fixtures[index % len(fixtures)]
            started = time.perf_counter()
            clip = request({"operation": "synthesize", "text": text, "voice": voice,
                            "language": language, "speed": 1.0})
            tts_seconds = time.perf_counter() - started
            pcm = np.frombuffer(base64.b64decode(clip["audio"]), dtype="<i2")
            assert clip["sample_rate"] == 24_000 and len(pcm) > 0
            samples = np.interp(np.arange(0, len(pcm), 1.5), np.arange(len(pcm)), pcm).astype("<i2")
            audio = base64.b64encode(samples.tobytes()).decode("ascii")
            assert request({"operation": "vad", "audio": audio})["speech"]
            started = time.perf_counter()
            result = request({"operation": "transcribe", "audio": audio, "language": stt_language})
            stt_seconds = time.perf_counter() - started
            assert all(keyword in result["text"].lower() for keyword in keywords), result["text"]
            timings.append({"language": stt_language, "tts_seconds": round(tts_seconds, 3),
                            "stt_seconds": round(stt_seconds, 3), "transcript": result["text"]})
        rng = np.random.default_rng(42)
        for data in (bytes(32_000), rng.integers(-20, 20, 16_000, dtype=np.int16).astype("<i2").tobytes()):
            audio = base64.b64encode(data).decode("ascii")
            assert not request({"operation": "vad", "audio": audio})["speech"]
            assert not request({"operation": "transcribe", "audio": audio, "language": "en"})["text"]
        worker.stdin.close()
    warm = [row["stt_seconds"] + row["tts_seconds"] for row in timings[1:]]
    print(json.dumps({"turns": timings, "warm_median_seconds": statistics.median(warm),
                      "silence_and_low_noise": "passed"}, indent=2, ensure_ascii=True))


if __name__ == "__main__":
    main()
