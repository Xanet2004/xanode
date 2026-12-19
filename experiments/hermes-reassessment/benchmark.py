"""Run single-process isolated backend comparisons and verify mock contracts."""

import argparse
import http.client
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from statistics import median

import psutil


def request(port, method, path, body=None):
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    connection.request(method, path, body=json.dumps(body) if body is not None else None,
                       headers={"Content-Type": "application/json"})
    return connection, connection.getresponse()


def json_request(port, method, path, body=None):
    connection, response = request(port, method, path, body)
    try:
        return response.status, json.loads(response.read()) if response.status < 400 else None
    finally:
        connection.close()


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def sample(process):
    tree = {member.pid: member for member in [process, *process.children(recursive=True)]}
    private = resident = 0
    cpu = {}
    for pid, member in tree.items():
        try:
            memory = member.memory_info()
            private += memory.private if hasattr(memory, "private") else member.memory_full_info().uss
            resident += memory.rss
            elapsed = member.cpu_times()
            cpu[pid] = elapsed.user + elapsed.system
        except (psutil.NoSuchProcess, psutil.AccessDenied):
            continue
    return {"privateMiB": round(private / 2**20, 2), "summedWorkingSetMiB": round(resident / 2**20, 2),
            "processes": len(cpu), "cpu": cpu}


def cpu_delta(before, after, duration):
    return round(100 * sum(max(0, after["cpu"][pid] - before["cpu"][pid])
                           for pid in before["cpu"].keys() & after["cpu"].keys()) / duration, 2)


def safe_environment(root):
    # Explicit allowlist prevents forwarding active account/API/provider secrets.
    keys = ("SYSTEMROOT", "WINDIR", "COMSPEC", "PATH", "PATHEXT", "SYSTEMDRIVE", "OS", "PROCESSOR_ARCHITECTURE")
    env = {key: os.environ[key] for key in keys if key in os.environ}
    home = root / "home"
    home.mkdir(exist_ok=True)
    for key in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "HERMES_HOME", "TEMP", "TMP"):
        env[key] = str(home)
    return env


def launch(command, env, work, port):
    log = (work / "process.log").open("ab")
    start = time.perf_counter()
    proc = psutil.Popen(command, env=env, cwd=work, stdout=log, stderr=log)
    try:
        while time.perf_counter() - start < 15:
            if proc.poll() is not None:
                raise RuntimeError("Backend exited before readiness; inspect local process.log")
            try:
                status, payload = json_request(port, "GET", "/v1/health")
                if status == 200 and payload["status"] == "ok":
                    return proc, log, round((time.perf_counter() - start) * 1000, 2)
            except (OSError, http.client.HTTPException):
                pass
            time.sleep(0.025)
        raise RuntimeError("Readiness timeout")
    except Exception:
        stop(proc, log)
        raise


def stop(proc, log):
    try:
        if proc.poll() is None:
            children = proc.children(recursive=True)
            for child in reversed(children):
                try:
                    child.terminate()
                except psutil.NoSuchProcess:
                    pass
            proc.terminate()
            _, remaining = psutil.wait_procs(children, timeout=5)
            for child in remaining:
                try:
                    child.kill()
                except psutil.NoSuchProcess:
                    pass
            psutil.wait_procs(remaining, timeout=5)
            try:
                proc.wait(timeout=5)
            except psutil.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=5)
    finally:
        log.close()


def stream_turn(port, turn_id, cancel=False, conversation="study"):
    payload = {"workspace": "fixture", "conversation": conversation, "turn": turn_id, "text": "synthetic input", "tool": "echo"}
    start = time.perf_counter()
    connection, response = request(port, "POST", "/turn", payload)
    try:
        assert response.status == 200
        first = json.loads(response.readline())
        first_ms = (time.perf_counter() - start) * 1000
        assert first["event"] == "token"
        if cancel:
            assert json_request(port, "POST", "/cancel", {"turn": turn_id})[0] == 200
        events = [first, *(json.loads(line) for line in response if line.strip())]
        assert events[-1]["event"] == ("cancelled" if cancel else "completed")
        if not cancel:
            assert sum(event["event"] == "token" for event in events) == 8
            assert events[-1]["result"] == "synthetic input"
        return round(first_ms, 2), round((time.perf_counter() - start) * 1000, 2)
    finally:
        connection.close()


def run(candidate, args, work, repetition):
    port = free_port()
    database = work / "fixture.db"
    env = safe_environment(work)
    baseline = candidate == "rust-health-baseline"
    if baseline:
        # The existing server resolves OS Known Folders before reading its explicit
        # synthetic config. Preserve only directory-discovery environment fields.
        for key in ("USERPROFILE", "APPDATA", "LOCALAPPDATA", "HOMEDRIVE", "HOMEPATH"):
            if key in os.environ:
                env[key] = os.environ[key]
        config = work / "config.toml"
        config.write_text(f'bind = "127.0.0.1:{port}"\n')
        env["XANODE_CONFIG"] = str(config)
        command = [str(args.baseline)]
    elif candidate == "rust-equivalent":
        command = [str(args.rust), str(port), str(database)]
    else:
        command = [sys.executable, "-I", "-B", str(Path(__file__).with_name("python_backend.py").resolve()), "--port", str(port), "--database", str(database)]
        if candidate == "python-hermes-components":
            command += ["--hermes-root", str(args.hermes)]
    process, log, started = launch(command, env, work, port)
    try:
        start = time.perf_counter()
        initial = sample(process)
        time.sleep(0.6)
        idle = sample(process)
        idle_cpu = cpu_delta(initial, idle, time.perf_counter() - start)
        timings = []
        first_tokens = []
        stream_times = []
        active_start = time.perf_counter()
        for _ in range(20):
            begin = time.perf_counter()
            assert json_request(port, "GET", "/v1/health")[0] == 200
            timings.append((time.perf_counter() - begin) * 1000)
        if not baseline:
            forbidden = {"workspace": "fixture", "conversation": "study", "turn": "denied", "text": "test", "tool": "filesystem"}
            assert json_request(port, "POST", "/turn", forbidden)[0] == 403
            assert json_request(port, "POST", "/turn", {**forbidden, "workspace": "other", "tool": "echo"})[0] == 403
            assert json_request(port, "GET", "/history?workspace=other&conversation=study")[0] == 403
            if candidate == "python-hermes-components":
                assert json_request(port, "GET", "/components")[1] == {"provider": "study", "skill": "study-echo", "streaming": True}
            for index in range(5):
                first, duration = stream_turn(port, f"turn-{index}", conversation=f"study-{index % 2}")
                first_tokens.append(first)
                stream_times.append(duration)
            stream_turn(port, "cancelled", cancel=True, conversation="study-0")
            assert len(json_request(port, "GET", "/history?workspace=fixture&conversation=study-0")[1]) == 3
            assert len(json_request(port, "GET", "/history?workspace=fixture&conversation=study-1")[1]) == 2
        active = sample(process)
        active_cpu = cpu_delta(idle, active, time.perf_counter() - active_start)
        time.sleep(0.5)
        after = sample(process)
        record = {"candidate": candidate, "repetition": repetition, "startupMs": started,
                  "idlePrivateMiB": idle["privateMiB"], "idleSummedWorkingSetMiB": idle["summedWorkingSetMiB"],
                  "idleCpuCorePercent": idle_cpu, "requestCpuCorePercent": active_cpu,
                  "postWorkPrivateMiB": after["privateMiB"], "postWorkSummedWorkingSetMiB": after["summedWorkingSetMiB"],
                  "processes": max(idle["processes"], active["processes"]), "healthMedianMs": round(median(timings), 3),
                  "firstTokenMedianMs": median(first_tokens) if first_tokens else None,
                  "streamMedianMs": median(stream_times) if stream_times else None, "policyCancellationPersistence": None if baseline else "passed"}
    finally:
        stop(process, log)
    process, log, warm = launch(command, env, work, port)
    try:
        if not baseline:
            assert len(json_request(port, "GET", "/history?workspace=fixture&conversation=study-0")[1]) == 3
        record["repeatStartupMs"] = warm
    finally:
        stop(process, log)
    return record


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--rust", type=Path, required=True)
    parser.add_argument("--hermes", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--repetitions", type=int, default=3)
    args = parser.parse_args()
    args.baseline = args.baseline.resolve()
    args.rust = args.rust.resolve()
    args.hermes = args.hermes.resolve()
    args.output = args.output.resolve()
    results = []
    for candidate in ("rust-health-baseline", "rust-equivalent", "python-equivalent", "python-hermes-components"):
        for index in range(args.repetitions):
            work = Path(tempfile.mkdtemp(prefix="xanode-backend-study-"))
            result = run(candidate, args, work, index + 1)
            results.append(result)
            args.output.write_text(json.dumps({"schemaVersion": 1, "runs": results}, indent=2) + "\n", encoding="utf-8")
            print(candidate, index + 1, "passed", flush=True)


if __name__ == "__main__":
    main()
