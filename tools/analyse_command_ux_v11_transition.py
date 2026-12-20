"""Validate paired transition replay evidence and produce nearest-rank timing summaries."""
import argparse
import csv
import hashlib
import json
from collections import defaultdict
from pathlib import Path
from statistics import median


def quantiles(values):
    values = sorted(values)
    return {name: values[(len(values) * rank + 99) // 100 - 1] / 1e6
            for name, rank in (("median", 50), ("p95", 95), ("p99", 99), ("maximum", 100))}


def stable(row):
    return {key: value for key, value in row.items() if not key.endswith("_ns")}


def analyse(directory):
    groups = defaultdict(list)
    for name in ("reference-a", "candidate-a", "candidate-b", "reference-b"):
        for row in json.loads((directory / f"{name}.json").read_text(encoding="utf-8-sig")):
            groups[(name.split("-")[0], row["case"], row["side"])].append(row)
    summary = {}
    for (build, case, side), rows in sorted(groups.items()):
        authority = stable(rows[0])
        if any(stable(row) != authority for row in rows):
            raise ValueError(f"Non-repeatable authority/work in {build} {case} {side}")
        timings = {}
        for key in rows[0]:
            if key.endswith("_ns"):
                samples = []
                for row in rows:
                    value = row[key]
                    samples.extend(value if isinstance(value, list) else [value])
                timings[key.removesuffix("_ns") + "_ms"] = quantiles(samples)
        summary[f"{build}/{case}/{side}"] = {"samples": len(rows), "authority_and_work": authority, "timings": timings}
    with (directory / "process.csv").open(encoding="utf-8-sig", newline="") as source:
        process = list(csv.DictReader(source))
    unaffected = []
    for case in ("idle-army", "multi-root"):
        for side in ("SideA", "SideB"):
            before = summary[f"reference/{case}/{side}"]["authority_and_work"]
            after = summary[f"candidate/{case}/{side}"]["authority_and_work"]
            if before != after:
                raise ValueError(f"Unchanged {case} {side} authority or work differs")
            unaffected.append(f"{case}/{side}")
    mixed = {}
    reference = None
    for name in ("reference-a", "candidate-a", "candidate-b", "reference-b"):
        path = directory / f"mixed-{name}.json"
        if not path.exists():
            continue
        case = json.loads(path.read_text(encoding="utf-8-sig"))["cases"][0]
        authority = {"outcome": case["outcome"], "restart": case["restart"]}
        if reference is None:
            reference = authority
        elif authority != reference:
            raise ValueError(f"Mixed march authority, arrivals or work differs: {name}")
        mixed[name] = {field: {
            key: (max if key == "maximum" else median)(sample[field][key] for sample in case["timing"]) / 1e6
            for key in ("median", "p95", "p99", "maximum")
        } for field in ("preview_ns", "admission_ns", "tick_ns", "active_tick_ns")}
        mixed[name]["largest_ticks"] = [sample["largest_ticks"] for sample in case["timing"]]
    if reference is not None:
        mixed["shared_exact_outcome"] = reference["outcome"]
        trace = reference["restart"]["authority_trace"]
        mixed["identical_authority_samples"] = len(trace)
        mixed["authority_trace_sha256"] = hashlib.sha256("\n".join(trace).encode()).hexdigest()
    return {"transitions": summary, "mixed_march": mixed, "identical_unaffected_cases": unaffected, "whole_process_memory": process}


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    options = parser.parse_args()
    print(json.dumps(analyse(options.directory), indent=2))
