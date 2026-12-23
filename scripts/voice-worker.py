"""Optional local speech worker. JSON lines over stdio; no audio files or network calls."""

import argparse
import base64
import contextlib
import json
import os
import sys
from pathlib import Path

MAX_INPUT = 3_900_000
MAX_SAMPLES = 60 * 16_000
MAX_TEXT = 1_000


class SpeechError(Exception):
    """A bounded safe failure code for the Core."""


def pcm_samples(encoded):
    import numpy as np

    if not isinstance(encoded, str) or len(encoded) > MAX_INPUT:
        raise SpeechError("invalid_audio")
    try:
        data = base64.b64decode(encoded, validate=True)
    except (ValueError, TypeError) as exc:
        raise SpeechError("invalid_audio") from exc
    if not data or len(data) % 2 or len(data) > MAX_SAMPLES * 2:
        raise SpeechError("invalid_audio")
    return np.frombuffer(data, dtype="<i2").astype(np.float32) / 32768.0


class SpeechWorker:
    def __init__(self, stt_path, tts_path, voices_path, threads):
        self.stt_path = stt_path
        self.tts_path = tts_path
        self.voices_path = voices_path
        self.threads = threads
        self.stt = None
        self.tts = None

    def recognize(self, request):
        from faster_whisper import WhisperModel

        samples = pcm_samples(request.get("audio"))
        language = request.get("language") or None
        if language not in (None, "en", "es"):
            raise SpeechError("unsupported_language")
        if self.stt is None:
            self.stt = WhisperModel(str(self.stt_path), device="cpu", compute_type="int8",
                                    cpu_threads=self.threads, local_files_only=True)
        segments, _ = self.stt.transcribe(samples, language=language, beam_size=1,
                                           vad_filter=True, condition_on_previous_text=False,
                                           without_timestamps=True, temperature=0)
        text = " ".join(segment.text.strip() for segment in segments).strip()
        if len(text) > 4000:
            raise SpeechError("transcript_limit")
        return {"text": text}

    def speech_present(self, request):
        from faster_whisper.vad import VadOptions, get_speech_timestamps

        samples = pcm_samples(request.get("audio"))
        if len(samples) < 512:
            return {"speech": False}
        regions = get_speech_timestamps(samples, VadOptions(min_speech_duration_ms=64,
                                                            min_silence_duration_ms=96))
        return {"speech": bool(regions)}

    def synthesize(self, request):
        import numpy as np
        import onnxruntime as rt
        from kokoro_onnx import Kokoro
        from kokoro_onnx.config import MAX_PHONEME_LENGTH

        text, voice, language, speed = (request.get(key) for key in ("text", "voice", "language", "speed"))
        if (not isinstance(text, str) or not text.strip() or len(text) > MAX_TEXT
                or not isinstance(voice, str) or len(voice) > 64
                or language not in ("en-us", "en-gb", "es")
                or not isinstance(speed, (int, float)) or not 0.5 <= speed <= 2.0):
            raise SpeechError("invalid_synthesis")
        if self.tts_path is None or self.voices_path is None:
            raise SpeechError("voice_unavailable")
        if self.tts is None:
            options = rt.SessionOptions()
            options.intra_op_num_threads = self.threads
            options.inter_op_num_threads = 1
            session = rt.InferenceSession(str(self.tts_path), sess_options=options,
                                          providers=["CPUExecutionProvider"])
            self.tts = Kokoro.from_session(session, str(self.voices_path))
        phonemes = self.tts.tokenizer.phonemize(text, language)
        if len(phonemes) >= MAX_PHONEME_LENGTH:
            raise SpeechError("synthesis_text_limit")
        samples, rate = self.tts.create(phonemes, voice=voice, speed=speed,
                                        lang=language, is_phonemes=True)
        if rate != 24_000 or len(samples) > rate * 30:
            raise SpeechError("synthesis_audio_limit")
        audio = np.clip(samples, -1.0, 1.0)
        pcm = (audio * 32767).astype("<i2").tobytes()
        return {"audio": base64.b64encode(pcm).decode("ascii"), "sample_rate": rate}

    def dispatch(self, request):
        if not isinstance(request, dict):
            raise SpeechError("invalid_request")
        operation = request.get("operation")
        if operation == "transcribe":
            return self.recognize(request)
        if operation == "vad":
            return self.speech_present(request)
        if operation == "synthesize":
            return self.synthesize(request)
        raise SpeechError("unsupported_operation")


def local_path(raw):
    if raw is None:
        return None
    path = Path(raw)
    if not path.is_absolute() or not path.exists():
        raise argparse.ArgumentTypeError("Model must exist at an absolute local path")
    return path


def main():
    os.environ["HF_HUB_OFFLINE"] = "1"
    os.environ["TRANSFORMERS_OFFLINE"] = "1"
    parser = argparse.ArgumentParser()
    parser.add_argument("--stt", type=local_path, required=True)
    parser.add_argument("--tts", type=local_path)
    parser.add_argument("--voices", type=local_path)
    parser.add_argument("--threads", type=int, default=2)
    args = parser.parse_args()
    if not 1 <= args.threads <= 8:
        parser.error("Invalid thread limit")
    worker = SpeechWorker(args.stt, args.tts, args.voices, args.threads)
    while True:
        line = sys.stdin.buffer.readline(MAX_INPUT + 2048)
        if not line:
            break
        if len(line) >= MAX_INPUT + 2048:
            break
        try:
            request = json.loads(line)
            with contextlib.redirect_stdout(sys.stderr):
                result = worker.dispatch(request)
            response = {"ok": True, **result}
        except SpeechError as exc:
            response = {"ok": False, "error": str(exc)}
        except Exception:
            response = {"ok": False, "error": "speech_backend_unavailable"}
        sys.stdout.write(json.dumps(response) + "\n")
        sys.stdout.flush()


if __name__ == "__main__":
    main()
