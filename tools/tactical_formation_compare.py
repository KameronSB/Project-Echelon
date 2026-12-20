"""Compare matched active tactical runs without assuming old and new decisions agree."""

import argparse
import csv
import json
import statistics
from pathlib import Path


def quantiles(samples):
    ordered = sorted(samples)
    if not ordered:
        raise ValueError("empty distribution")
    n = len(ordered)
    return {
        "samples": n,
        "median_ms": statistics.median(ordered) / 1e6,
        "p95_ms": ordered[(n * 95 + 99) // 100 - 1] / 1e6,
        "p99_ms": ordered[(n * 99 + 99) // 100 - 1] / 1e6,
        "max_ms": ordered[-1] / 1e6,
    }


def checkpoint(sample):
    """Keep occupancy evidence without publishing every individual member."""
    result = {k: v for k, v in sample.items() if k != "objectives"}
    result["physically_secured"] = sum(
        point["status"] == "Secured"
        and bool(point["holders"])
        and point["target_control"] == {"Controlled": point["side"]}
        for point in sample["objectives"]
    )
    return result


def read_case(folder, size):
    name = f"tactical-{size}"
    report = json.loads((folder / f"{name}.json").read_text(encoding="utf-8-sig"))
    case, = report["cases"]
    with (folder / "process.csv").open(encoding="utf-8-sig", newline="") as source:
        row, = (r for r in csv.DictReader(source) if r["worker"] == name)
    repeats = case["repeats"]
    if len(repeats) < 2 or case["physical_units"] != size:
        raise ValueError(f"{folder}/{name} requires matched repetitions")
    first = repeats[0]
    for run in repeats:
        for field in ("initial_digest", "map_fingerprint", "trace", "counts", "work", "battle_group_work"):
            if first[field] != run[field]:
                raise ValueError(f"{name} repetition differs in {field}")
        counts = run["counts"]
        if not (counts["point_combat_ids"] and counts["point_members_moved"]
                and counts["final_loan_groups"] == 0 and counts["initial_loan_groups"] == 2):
            raise ValueError(f"{name} lacks contact, movement or loan expiry")
    return {
        "repeats": len(repeats),
        "measured_ticks": case["measured_ticks"],
        "map_fingerprint": first["map_fingerprint"],
        "initial_digest": first["initial_digest"],
        "counts": first["counts"],
        "work": first["work"],
        "loan_work": first["battle_group_work"],
        "trace": [checkpoint(sample) for sample in first["trace"]],
        "time": {
            task: quantiles(ns for run in repeats for ns in run[task]["raw_ns"])
            for task in ("ticks", "admission", "preview")
        },
        "memory_bytes": {
            field: int(row[field]) for field in
            ("peak_working_set_bytes", "sampled_working_set_bytes", "sampled_private_bytes")
        },
    }, first["trace"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    result = {}
    for size in (1000, 5000, 10000, 20000):
        before, old_trace = read_case(args.baseline, size)
        after, new_trace = read_case(args.candidate, size)
        for key in ("repeats", "measured_ticks", "initial_digest", "map_fingerprint"):
            if before[key] != after[key]:
                raise ValueError(f"{size} unmatched {key}")
        for key in ("physical_units", "offensive_commands", "defensive_commands", "point_participants"):
            if before["counts"][key] != after["counts"][key]:
                raise ValueError(f"{size} unmatched {key}")
        changes = {}
        for old, new in zip(old_trace, new_trace, strict=True):
            if old["tick"] != new["tick"]:
                raise ValueError("unequal observation ticks")
            changes[old["tick"]] = [field for field in old if old[field] != new[field]]
        result[size] = {"before": before, "after": after, "changed_fields": changes}
        print(size, "tick ms", before["time"]["ticks"], "->", after["time"]["ticks"])
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
