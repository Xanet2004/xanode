"""Reproduce the v0.1.0 Core smoke and optional local-provider smoke without personal data."""
import argparse
import json
import math
import os
from pathlib import Path
import socket
import statistics
import subprocess
import tempfile
import time
import urllib.request
import uuid

OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def request(base, path, body=None, method=None):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(base + path, data=data, method=method, headers={"Content-Type": "application/json"})
    with OPENER.open(req, timeout=15) as response:
        return json.load(response)


def start(binary, root, config, base):
    env = dict(os.environ, XANODE_CONFIG=str(config), XANODE_DATA_DIR=str(root / "data"))
    proc = subprocess.Popen([str(binary)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    for _ in range(100):
        try:
            if request(base, "/health")["status"] == "ok":
                return proc
        except OSError:
            if proc.poll() is not None:
                break
            time.sleep(0.1)
    if proc.poll() is None:
        proc.terminate()
        proc.wait(timeout=10)
    raise RuntimeError("Core did not become ready")


def stop(proc):
    if proc.poll() is None:
        proc.terminate()
        proc.wait(timeout=10)


def conversation(base, profile, title):
    return request(base, "/conversations", {"title": title, "profile_id": profile})["id"]


def turn(base, conversation_id, profile, prompt, cancel=False):
    client_id = str(uuid.uuid4())
    started = time.perf_counter()
    value = request(base, f"/conversations/{conversation_id}/turns",
                    {"client_message_id": client_id, "profile_id": profile, "text": prompt})
    if cancel:
        request(base, f"/turns/{value['id']}/cancel", {})
    first = None
    with OPENER.open(base + f"/turns/{value['id']}/stream", timeout=180) as response:
        event = ""
        for line in response:
            line = line.decode().strip()
            if line.startswith("event:"):
                event = line[6:].strip()
            elif line.startswith("data:"):
                item = json.loads(line[5:])
                if item.get("text") and first is None:
                    first = (time.perf_counter() - started) * 1000
                if event in {"turn.completed", "turn.cancelled", "turn.failed"}:
                    return {"status": item["status"], "error": item.get("error"), "first_ms": first,
                            "total_ms": (time.perf_counter() - started) * 1000, "characters": len(item["text"])}
    raise RuntimeError("Missing terminal turn event")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True, type=Path)
    parser.add_argument("--provider", choices=("strata", "ollama"))
    parser.add_argument("--endpoint")
    parser.add_argument("--model")
    parser.add_argument("--context", type=int, default=4096)
    parser.add_argument("--output", type=int, default=256)
    parser.add_argument("--repetitions", type=int, default=5)
    args = parser.parse_args()
    if args.repetitions < 1:
        parser.error("Repetitions must be positive")
    if args.provider and not (args.endpoint and args.model):
        parser.error("Provider smoke requires an endpoint and model")
    with tempfile.TemporaryDirectory(prefix="xanode-chat-smoke-") as directory:
        root = Path(directory)
        config = root / "config.toml"
        selected_port = port()
        base = f"http://127.0.0.1:{selected_port}/v1"
        text = f'bind="127.0.0.1:{selected_port}"\n[[profiles]]\nid="mock"\nlabel="Mock"\nkind="mock"\nmodel="fixture"\ncontext_tokens=4096\nmax_output_tokens=256\n'
        if args.provider:
            text += f'\n[[profiles]]\nid="actual"\nlabel="Local model"\nkind={json.dumps(args.provider)}\nendpoint={json.dumps(args.endpoint)}\nmodel={json.dumps(args.model)}\ncontext_tokens={args.context}\nmax_output_tokens={args.output}\n'
        config.write_text(text, encoding="utf-8")
        proc = start(args.server.resolve(), root, config, base)
        try:
            first = conversation(base, "mock", "First synthetic conversation")
            second = conversation(base, "mock", "Second synthetic conversation")
            timings = [turn(base, first, "mock", "Synthetic hello") for _ in range(args.repetitions)]
            assert all(i["status"] == "committed" and i["first_ms"] is not None for i in timings)
            assert turn(base, second, "mock", "Cancel fixture", cancel=True)["status"] == "cancelled"
            stop(proc)
            proc = start(args.server.resolve(), root, config, base)
            assert len(request(base, "/conversations")) == 2
            page = request(base, f"/conversations/{first}/messages?limit=200")
            count = len(page["messages"])
            while page["next_before"] is not None:
                page = request(base, f"/conversations/{first}/messages?limit=200&before={page['next_before']}")
                count += len(page["messages"])
            assert count == 2 * args.repetitions
            first_times = sorted(i["first_ms"] for i in timings)
            result = {"mock_runs": args.repetitions, "restart_and_cancel": "passed",
                      "first_token_p50_ms": round(statistics.median(first_times), 2),
                      "first_token_p95_ms": round(first_times[math.ceil(0.95 * len(first_times)) - 1], 2),
                      "mock_nominal_first_chunk_delay_ms": 40,
                      "total_p50_ms": round(statistics.median(i["total_ms"] for i in timings), 2)}
            if args.provider:
                model = next(m for m in request(base, "/models") if m["id"] == "actual")
                result["actual"] = {"kind": args.provider, "capabilities": model["capabilities"], "probe_error": model["error"]}
                if model["capabilities"]["available"]:
                    actual = conversation(base, "actual", "Local provider smoke")
                    result["actual"]["turn"] = turn(base, actual, "actual", "Reply with a short friendly greeting.")
            print(json.dumps(result, indent=2))
            if args.provider and result["actual"].get("turn", {}).get("status") != "committed":
                raise SystemExit(2)
        finally:
            stop(proc)


if __name__ == "__main__":
    main()
