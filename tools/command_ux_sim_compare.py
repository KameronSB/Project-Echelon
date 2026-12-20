"""Compare two saved, serial command-UX release profile windows.

Every authoritative trace and non-timing work/backlog column must match before
this script emits a report. Timing cells in the report are milliseconds.
"""

import argparse
import csv
import hashlib
import json
from pathlib import Path
from statistics import median


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def read_csv(path):
    with path.open(encoding="utf-8-sig", newline="") as source:
        return list(csv.DictReader(source))


def require_equal(reference, candidate, description):
    if reference != candidate:
        raise ValueError(f"Authority or work differs: {description}")


def profile_directory(root, group):
    directory = root / group
    return directory if directory.is_dir() else root


def repeat_quantiles(repeats, field):
    return {
        key: (max if key == "maximum" else median)(
            repeat[field][key] for repeat in repeats
        ) / 1e6
        for key in ("median", "p95", "p99", "maximum")
    }


def nearest_rank(rows, field):
    values = sorted(int(row[field]) for row in rows)
    count = len(values)
    if not count:
        raise ValueError(f"No measurements for {field}")
    return {
        key: values[(count * percentile + 99) // 100 - 1] / 1e6
        for key, percentile in (
            ("median", 50), ("p95", 95), ("p99", 99), ("maximum", 100)
        )
    }


def stable_columns(rows):
    return [
        {key: value for key, value in row.items() if not key.endswith("_ns")}
        for row in rows
    ]


def recorded_trace_hash(trace):
    return hashlib.sha256("\n".join(trace).encode()).hexdigest()


def compare_congestion(reference, candidate, summary):
    states = 0
    for path in sorted(reference.glob("congestion-*.json")):
        before = read_json(path)
        after = read_json(candidate / path.name)
        for setting in ("physical_units", "ticks", "repeats", "warmups"):
            require_equal(before[setting], after[setting], f"{path.stem}: {setting}")
        require_equal(before["outcome"], after["outcome"], path.stem)
        require_equal(before["authority_trace"], after["authority_trace"], path.stem)
        states += len(before["authority_trace"])
        fields = ("admission_ns", "tick_ns", "active_tick_ns")
        summary[path.stem] = {
            "ticks": len(before["outcome"]["backlog"]) - 1,
            "active_samples": before["timing"][0]["active_tick_ns"]["samples"],
            "before": {key: repeat_quantiles(before["timing"], key) for key in fields},
            "after": {key: repeat_quantiles(after["timing"], key) for key in fields},
            "work": before["outcome"],
            "trace_sha256": recorded_trace_hash(before["authority_trace"]),
        }
    return states


def compare_marches(reference, candidate, summary):
    states = 0
    for path in sorted(profile_directory(reference, "march").glob("*.json")):
        if not path.stem.startswith(("march-", "choke-")):
            continue
        old_report = read_json(path)
        new_report = read_json(profile_directory(candidate, "march") / path.name)
        for setting in ("profile", "route_mode", "ticks", "timed_repeats", "unmeasured_warmups", "replacement"):
            require_equal(old_report[setting], new_report[setting], f"{path.stem}: {setting}")
        before = old_report["cases"][0]
        after = new_report["cases"][0]
        for setting in ("divisions", "total_divisions", "members", "marching_members", "map_cells", "map_fingerprint"):
            require_equal(before[setting], after[setting], f"{path.stem}: {setting}")
        require_equal(before["outcome"], after["outcome"], path.stem)
        require_equal(before["restart"], after["restart"], path.stem)
        trace = before["restart"]["authority_trace"]
        if not trace:
            raise ValueError("Use --trace for reviewed-march authority comparison")
        states += len(trace)
        fields = ("preview_ns", "admission_ns", "tick_ns", "active_tick_ns")
        summary[path.stem] = {
            "ticks": len(trace) - 1,
            "active_samples": before["timing"][0]["active_tick_ns"]["samples"],
            "before": {key: repeat_quantiles(before["timing"], key) for key in fields},
            "after": {key: repeat_quantiles(after["timing"], key) for key in fields},
            "work": before["outcome"],
            "trace_sha256": recorded_trace_hash(trace),
        }
    return states


def compare_fronts(reference, candidate, summary):
    states = 0
    reference_directory = profile_directory(reference, "active") / "fronts"
    candidate_directory = profile_directory(candidate, "active") / "fronts"
    for path in sorted(reference_directory.glob("*.digests")):
        other = candidate_directory / path.name
        trace = path.read_bytes()
        require_equal(trace, other.read_bytes(), path.stem)
        states += len(trace.splitlines())
        before = read_csv(path.with_suffix(".csv"))
        after = read_csv(other.with_suffix(".csv"))
        require_equal(stable_columns(before), stable_columns(after), path.stem)
        fields = (
            "total_ns", "topology_ns", "offensive_ns", "defence_ns", "ai_ns",
            "movement_ns", "combat_ns", "army_ns",
        )
        work_fields = (
            "searches", "nodes", "projections", "offensive_reviews",
            "defensive_reviews", "army_reviews",
        )
        first_repeat = [row for row in before if row["repeat"] == "1"]
        summary[path.stem] = {
            "before": {key: nearest_rank(before, key) for key in fields},
            "after": {key: nearest_rank(after, key) for key in fields},
            "ticks": len(first_repeat),
            "work": {key: sum(int(row[key]) for row in first_repeat) for key in work_fields},
            "trace_sha256": hashlib.sha256(trace).hexdigest(),
        }
    return states


def intelligence_quantiles(samples):
    fields = ("median_tick_ns", "p95_tick_ns", "p99_tick_ns", "max_tick_ns")
    return {
        phase["phase"]: {
            key: median(sample["phases"][index][key] for sample in samples) / 1e6
            for key in fields
        }
        for index, phase in enumerate(samples[0]["phases"])
    }


def compare_intelligence(reference, candidate, summary):
    for name in ("intelligence_baseline", "intelligence_benchmark"):
        before = read_json(profile_directory(reference, "intel") / f"{name}.json")
        after = read_json(profile_directory(candidate, "intel") / f"{name}.json")
        for old, new in zip(before["cases"], after["cases"], strict=True):
            key = f"{name}-{old['case']}-{old['physical_units']}"
            old_samples = old["samples"]
            new_samples = new["samples"]
            for a, b in zip(old_samples, new_samples, strict=True):
                require_equal(a["authority_digest"], b["authority_digest"], key)
                require_equal(a["authority_serialized_bytes"], b["authority_serialized_bytes"], key)
                require_equal(stable_columns(a["phases"]), stable_columns(b["phases"]), key)
            summary[key] = {
                "authority_digest": old_samples[0]["authority_digest"],
                "before": intelligence_quantiles(old_samples),
                "after": intelligence_quantiles(new_samples),
            }


def compare_allocations(reference, candidate, summary):
    old_path = reference / "alloc-20000.json"
    new_path = candidate / "alloc-20000.json"
    if not old_path.exists() and not new_path.exists():
        return
    before = read_json(old_path)
    after = read_json(new_path)
    require_equal(before["outcome"], after["outcome"], "allocator observation")
    require_equal(before["authority_trace"], after["authority_trace"], "allocator observation")
    summary["allocations"] = {
        label: {
            key: value for key, value in report["timing"][0].items()
            if key.endswith("_bytes")
        }
        for label, report in (("before", before), ("after", after))
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    summary = {}
    states = compare_congestion(args.reference, args.candidate, summary)
    states += compare_marches(args.reference, args.candidate, summary)
    states += compare_fronts(args.reference, args.candidate, summary)
    compare_intelligence(args.reference, args.candidate, summary)
    summary["authority_states_compared"] = states
    # Expected full suite: four 65-state congestion traces, four 281-state
    # march traces, one 401-state choke trace, and 6,050 frontage states.
    if states != 7835:
        raise ValueError(f"Expected 7835 authority states; found {states}")
    for group in ("", "march", "active", "intel"):
        summary[f"memory-{group or 'congestion'}"] = {
            label: read_csv(profile_directory(root, group) / "process.csv")
            for label, root in (("before", args.reference), ("after", args.candidate))
        }
    compare_allocations(args.reference, args.candidate, summary)
    summary["timing_units"] = (
        "Milliseconds; source metric names ending in _ns identify the original input columns, converted here to ms."
    )
    args.output.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(f"Compared {states} authority states and all common per-tick work/backlogs.")


if __name__ == "__main__":
    main()
