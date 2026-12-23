"""Synthetic, local-only voice backend smoke test; no files or device recordings."""

import argparse
import base64
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import sys
import time

import numpy as np


def process_metrics(pid):
    """Return measured child CPU seconds and resident memory, where supported."""
    if os.name == "nt":
        import ctypes as c
        from ctypes import wintypes as w

        class Counters(c.Structure):
            _fields_ = [("cb", w.DWORD), ("PageFaultCount", w.DWORD),
                        ("PeakWorkingSetSize", c.c_size_t), ("WorkingSetSize", c.c_size_t),
                        ("QuotaPeakPagedPoolUsage", c.c_size_t), ("QuotaPagedPoolUsage", c.c_size_t),
                        ("QuotaPeakNonPagedPoolUsage", c.c_size_t), ("QuotaNonPagedPoolUsage", c.c_size_t),
                        ("PagefileUsage", c.c_size_t), ("PeakPagefileUsage", c.c_size_t),
                        ("PrivateUsage", c.c_size_t)]

        class ProcessEntry(c.Structure):
            _fields_ = [("dwSize", w.DWORD), ("cntUsage", w.DWORD),
                        ("th32ProcessID", w.DWORD), ("th32DefaultHeapID", c.c_size_t),
                        ("th32ModuleID", w.DWORD), ("cntThreads", w.DWORD),
                        ("th32ParentProcessID", w.DWORD), ("pcPriClassBase", w.LONG),
                        ("dwFlags", w.DWORD), ("szExeFile", w.WCHAR * 260)]

        kernel = c.windll.kernel32
        kernel.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
        kernel.OpenProcess.restype = w.HANDLE
        kernel.CloseHandle.argtypes = [w.HANDLE]
        kernel.GetProcessTimes.argtypes = [w.HANDLE] + [c.POINTER(w.FILETIME)] * 4
        # Windows virtual environments launch the real Python interpreter as a child.
        # Sample that interpreter, rather than the idle virtual-environment launcher.
        kernel.CreateToolhelp32Snapshot.argtypes = [w.DWORD, w.DWORD]
        kernel.CreateToolhelp32Snapshot.restype = w.HANDLE
        kernel.Process32FirstW.argtypes = [w.HANDLE, c.POINTER(ProcessEntry)]
        kernel.Process32NextW.argtypes = [w.HANDLE, c.POINTER(ProcessEntry)]
        snapshot = kernel.CreateToolhelp32Snapshot(2, 0)
        if snapshot != c.c_void_p(-1).value:
            try:
                entry = ProcessEntry()
                entry.dwSize = c.sizeof(entry)
                available = kernel.Process32FirstW(snapshot, c.byref(entry))
                while available:
                    if entry.th32ParentProcessID == pid and entry.szExeFile.lower().startswith("python"):
                        pid = entry.th32ProcessID
                        break
                    available = kernel.Process32NextW(snapshot, c.byref(entry))
            finally:
                kernel.CloseHandle(snapshot)
        handle = kernel.OpenProcess(0x0400 | 0x0010, False, pid)
        if not handle:
            return {}
        try:
            info = Counters(); info.cb = c.sizeof(info)
            api = c.windll.psapi.GetProcessMemoryInfo
            api.argtypes = [w.HANDLE, c.POINTER(Counters), w.DWORD]
            result = {}
            if api(handle, c.byref(info), info.cb):
                result.update(rss_mib=round(info.WorkingSetSize / 1048576, 2),
                              peak_rss_mib=round(info.PeakWorkingSetSize / 1048576, 2),
                              private_mib=round(info.PrivateUsage / 1048576, 2))
            created, exited, kernel_time, user_time = (w.FILETIME() for _ in range(4))
            if kernel.GetProcessTimes(handle, c.byref(created), c.byref(exited), c.byref(kernel_time), c.byref(user_time)):
                ticks = sum((item.dwHighDateTime << 32) + item.dwLowDateTime for item in (kernel_time, user_time))
                result["cpu_seconds"] = ticks / 10_000_000
            return result
        finally:
            kernel.CloseHandle(handle)
    if sys.platform.startswith("linux"):
        try:
            status = Path(f"/proc/{pid}/status").read_text()
            values = {line.split(":", 1)[0]: line.split(":", 1)[1].strip() for line in status.splitlines() if ":" in line}
            fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
            return {"rss_mib": round(int(values["VmRSS"].split()[0]) / 1024, 2),
                    "peak_rss_mib": round(int(values["VmHWM"].split()[0]) / 1024, 2),
                    "cpu_seconds": (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")}
        except (OSError, KeyError, ValueError, IndexError):
            return {}
    return {}


def percentile(values, percentile_value):
    ordered = sorted(values)
    return ordered[max(0, math.ceil(len(ordered) * percentile_value) - 1)]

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
        ("The blue bicycle is next to the green door.", "am_adam", "en-us", "en", ("bicycle", "door")),
        ("La bicicleta azul está junto a la puerta verde.", "em_alex", "es", "es", ("bicicleta", "puerta")),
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

        previous_cpu = 0.0
        for index in range(args.turns):
            text, voice, language, stt_language, keywords = fixtures[index % len(fixtures)]
            started = time.perf_counter()
            turn_started = started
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
            elapsed = time.perf_counter() - turn_started
            metrics = process_metrics(worker.pid)
            if "cpu_seconds" in metrics:
                metrics["cpu_single_core_percent"] = round((metrics["cpu_seconds"] - previous_cpu) * 100 / elapsed, 2)
                previous_cpu = metrics["cpu_seconds"]
            timings.append({"language": stt_language, "voice": voice, "tts_seconds": round(tts_seconds, 3),
                            "stt_seconds": round(stt_seconds, 3), "turn_seconds": round(elapsed, 3),
                            "transcript": result["text"], "worker_metrics": metrics})
        rng = np.random.default_rng(42)
        for data in (bytes(32_000), rng.integers(-20, 20, 16_000, dtype=np.int16).astype("<i2").tobytes()):
            audio = base64.b64encode(data).decode("ascii")
            assert not request({"operation": "vad", "audio": audio})["speech"]
            assert not request({"operation": "transcribe", "audio": audio, "language": "en"})["text"]
        worker.stdin.close()
    warm = [row["turn_seconds"] for row in timings[1:]]
    print(json.dumps({"turns": timings, "warm_median_seconds": statistics.median(warm),"warm_p95_seconds":percentile(warm,0.95),
                      "silence_and_low_noise": "passed"}, indent=2, ensure_ascii=True))


if __name__ == "__main__":
    main()
