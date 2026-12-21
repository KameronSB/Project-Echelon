"""Pair fixed-frame physical rosters and the existing V1.1 control workloads."""

import argparse
import json
import re
from pathlib import Path

from tactical_v11_compare import (
    SIZES, compare_points, compare_transfers, csv_rows, quantiles, read_text, require,
)


def physical(folder, size):
    capture, = (folder / "manual").glob("ech-timing-*.txt")
    info = read_text(capture)
    frames = csv_rows(capture.with_suffix(".csv"))
    memory, = (row for row in csv_rows(folder / "memory.csv") if row["case"] == "manual")
    digests = re.findall(r'authority_digest=Ok\("([0-9a-f]+)"\)', info)
    require(re.findall(r"^units=(\d+)$", info, re.MULTILINE) == [str(size)] * 2,
            f"{folder}: incorrect unit count")
    require(len(digests) == 2 and digests[0] != digests[1], f"{folder}: missing progression")
    require([int(row["frame"]) for row in frames] == list(range(600)), f"{folder}: incomplete")
    require(memory["case"] == "manual" and int(memory["samples"]) > 0, f"{folder}: no samples")
    ticks = 0
    durations = []
    for row in frames:
        require(int(row["tick_start"]) == ticks, f"{folder}: inconsistent tick boundary")
        ticks += int(row["ticks"])
        require(int(row["tick_end"]) == ticks, f"{folder}: missing ticks")
        if int(row["ticks"]):
            require(int(row["ticks"]) == 1, f"{folder}: unexpected fixed step")
            durations.append(int(row["tick_durations_ns"]))
    require(ticks == 240, f"{folder}: expected 240 real simulation steps")
    return {
        "authority": digests,
        "tick_ms": quantiles(durations),
        "frame_ms": quantiles(int(row["inter_frame_ns"]) for row in frames[1:]),
        "running_frame_ms": quantiles(int(row["inter_frame_ns"]) for row in frames[360:]),
        "idle_frame_ms": quantiles(int(row["inter_frame_ns"]) for row in frames[1:120]),
        "pan_frame_ms": quantiles(int(row["inter_frame_ns"]) for row in frames[120:240]),
        "browser_frame_ms": quantiles(int(row["inter_frame_ns"]) for row in frames[240:360]),
        "post_update_ms": quantiles(int(row["post_update_ns"]) for row in frames),
        "peak_backlog_ticks": max(int(row["backlog_ticks"]) for row in frames),
        "discarded_ns": sum(int(row["accumulator_discard_ns"]) for row in frames),
        "peak_working_bytes": int(memory["peakWorkingBytes"]),
        "sampled_private_bytes": int(memory["sampledPrivateBytes"]),
    }


def battles(folder):
    frames = csv_rows(folder / "battle" / "frames.csv")
    result = {}
    for case in csv_rows(folder / "battle" / "summary.csv"):
        key = case["case"]
        require(case["authoritative_equal"] == "true" and case["ticks"] == "5",
                f"{key}: battle simulation differs")
        sample = [row for row in frames if row["case"] == key]
        require(len(sample) == int(case["frames"]) and key not in result,
                f"{key}: inconsistent frame count")
        result[key] = {
            "size": [int(case["width"]), int(case["height"])],
            "scale": float(case["effective_scale"]),
            "frame_ms": quantiles((float(row["frame_ms"]) for row in sample), 1),
        }
    require(len(result) == 6, "Expected six battle views")
    memory, = (row for row in csv_rows(folder / "memory.csv") if row["case"] == "battle")
    return {"cases": result, "peak_working_bytes": int(memory["peakWorkingBytes"])}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--large-baseline", type=Path, help="Separate 20k capture directory")
    args = parser.parse_args()
    free_play = {}
    battle = {}
    for label, version in (("before", "base"), ("after", "candidate")):
        folder = args.root / f"{version}-render"
        free_play[label] = physical(folder, 78)
        battle[label] = battles(folder)
    require(free_play["before"]["authority"] == free_play["after"]["authority"],
            "Free Play authority changed")
    for name, before in battle["before"]["cases"].items():
        after = battle["after"]["cases"][name]
        require(all(before[k] == after[k] for k in ("size", "scale")), f"{name}: view changed")
    scales = {}
    for size in SIZES:
        before = args.root / "physical-base" / str(size)
        if size == 20000 and args.large_baseline:
            before = args.large_baseline
        old = physical(before, size)
        new = physical(args.root / "physical-candidate" / str(size), size)
        require(old["authority"] == new["authority"], f"{size}: unmatched roster authority")
        scales[size] = {"before": old, "after": new}
    transfers = compare_transfers(args.root)
    sweep = compare_points(args.root)
    cases = sweep.pop("cases")
    sweep["identical_contact_and_disposition"] = sum(
        all(row["before"][key] == row["after"][key] for key in
            ("first_target_contact", "disposition", "ticks", "control", "hq_safe_all_ticks"))
        for row in cases
    )
    sweep["matching_cases_by_field"] = {
        key: sum(row["before"][key] == row["after"][key] for row in cases)
        for key in ("admitted", "moved_members", "occupying_ids", "first_target_contact",
                    "ticks", "disposition", "reason", "control", "hq_safe_all_ticks")
    }
    require(sweep["safety_nonregression"], "Point sweep regression")
    for size, result in transfers.items():
        require(result["exact_cross_build_authority"] and result["exact_cross_build_work"],
                f"{size}: transfer authority or work changed")
    summary = {"free_play": free_play, "battle": battle, "physical": scales,
               "transfers": transfers, "point_sweep": sweep}
    args.output.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
