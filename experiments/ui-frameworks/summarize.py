"""Anonymize benchmark samples and summarize repeated runs without extrapolation."""

import argparse
import json
from collections import defaultdict
from pathlib import Path
from statistics import median, mean


def describe(values):
    values = [value for value in values if isinstance(value, (int, float))]
    if not values:
        return None
    return {
        "median": round(median(values), 2),
        "min": round(min(values), 2),
        "max": round(max(values), 2),
        "n": len(values),
    }


def per_run(row):
    samples = row.get("samples", [])
    frames = row.get("frameIntervals") or {}
    return {
        "startupMs": row.get("startupMs"),
        "interactiveMarkerMs": row.get("interactiveMarkerMs"),
        "privateMiB": median([item["privateMiB"] for item in samples]),
        "summedWorkingSetMiB": median([item["summedWorkingSetMiB"] for item in samples]),
        "cpuCorePercent": mean([item["cpuCorePercent"] for item in samples]),
        "processes": max(item["processes"] for item in samples),
        "firstPrivateMiB": samples[0]["privateMiB"],
        "lastPrivateMiB": samples[-1]["privateMiB"],
        "peakPrivateMiB": max(item["privateMiB"] for item in samples),
        "lastMinusFirstPrivateMiB": samples[-1]["privateMiB"] - samples[0]["privateMiB"],
        "frameP95Ms": frames.get("p95_ms"),
        "frameIntervals": frames.get("intervals"),
    }


def anonymize(raw):
    metadata = {key: raw[key] for key in (
        "schemaVersion", "os", "kernel", "logicalProcessors", "repetitions",
        "seconds", "extendedSeconds", "gpuMemory", "installedSize"
    )}
    runs = []
    grouped = defaultdict(list)
    for row in raw["runs"]:
        clean = {key: row.get(key) for key in (
            "candidate", "scenario", "repetition", "profileState", "executableMiB",
            "status", "startupMs", "interactiveMarkerMs", "samples", "frameIntervals", "windowStateVerified"
        )}
        if clean["candidate"] == "egui":
            clean["profileState"] = (
                "first launch; no app profile; OS caches unchanged"
                if clean["scenario"] == "startup" and clean["repetition"] == 1
                else "subsequent launch; no app profile"
            )
        # Errors can contain local paths; keep only the failed measurement state.
        runs.append(clean)
        if clean["status"] == "measured" and clean.get("samples"):
            grouped[clean["candidate"], clean["scenario"]].append(per_run(clean))
    summary = []
    for (candidate, scenario), items in sorted(grouped.items()):
        summary.append({
            "candidate": candidate,
            "scenario": scenario,
            "successfulRuns": len(items),
            **{metric: describe([item[metric] for item in items]) for metric in items[0]},
        })
    return {"metadata": metadata, "runs": runs, "summary": summary}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("output", type=Path)
    options = parser.parse_args()
    raw = json.loads(options.input.read_text(encoding="utf-8-sig"))
    result = anonymize(raw)
    options.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    failures = sum(row["status"] != "measured" for row in result["runs"])
    print(f"Anonymized {len(result['runs'])} runs; {failures} failed.")


if __name__ == "__main__":
    main()
