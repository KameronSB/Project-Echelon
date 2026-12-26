"""Pair audited timing and allocator workers. No timings are acceptance limits."""

import argparse
import hashlib
import json
from pathlib import Path


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def require(condition, context):
    if not condition:
        raise ValueError(context)


def worker(folder, case, divisions, economy=True):
    prefix = ("equipment-" if economy else "") + f"templates-support-{case}-"
    result = read(folder / f"{prefix}{divisions}-divisions.json")
    memory = read(folder / f"{prefix}process-memory.json")
    matched = [m for m in memory if m["divisions"] == divisions]
    require(len(matched) == 1 and matched[0]["peak_working_set_bytes"] > 0, folder)
    require(result["profile"] == "release" and result["equal_final_authority_and_work"], folder)
    require(result["units"] == divisions * 10 and result["template_revisions"] == 64, folder)
    require(result["workload"].lower() == case, folder)
    outcome = result["outcome"]
    require(outcome["ticks_delivered"] == 280 and outcome["tick_searches"] == 0, folder)
    for timing in result["timings"]:
        require(timing["all_tick_ns"]["samples"] == outcome["ticks_delivered"], folder)
    return result, matched[0]["peak_working_set_bytes"]


def paired(root, case, divisions):
    timed, peak = worker(root / "timed", case, divisions)
    counted, _ = worker(root / "allocations", case, divisions)
    instrumentation, = counted.pop("timings")
    trials = timed.pop("timings")
    require(counted == timed and len(trials) == 2, f"{case}/{divisions} divergent workers")
    work = timed["equipment"]
    outcome = timed["outcome"]
    units = timed["units"]
    require(work["reviews"] == 70 and work["supply_visits"] == units * 70, case)
    for country in work["nations"]:
        opening = 9 if case == "shortage" else 96
        require(country["steel_consumed"] + country["steel_remaining"] == opening + 2 * 96, country)
        require(country["produced"] > 0, country)
    if case == "mixed":
        require(outcome["arrived"] == units and work["visited"] == 0, case)
        require(work["obstruction_cells_checked"] == units, case)
    elif case == "combat":
        require(outcome["completed_combats"] == divisions // 2, case)
        require(all(n["lost"] > 0 for n in work["nations"]), case)
    elif case == "shortage":
        require(all(n["missing"] > 0 for n in work["nations"]), case)
        require(0 < work["issued"] < units and work["visited"] <= units * 70, case)
    else:
        require(outcome["issue_ticks"] == 1 and outcome["peak_issue"] == units, case)
        require(work["issued"] == work["visited"] == work["recipients"] == units, case)

    requests = [request for _, request in instrumentation["allocation_ticks"]]
    require(len(requests) == 280, case)
    calls, sizes = zip(*requests)
    timed["timings"] = trials
    timed["peak_working_set_bytes"] = peak
    timed["allocation_requests"] = {
        "admission_calls_and_bytes": instrumentation["allocation_admission"],
        "tick_calls": sum(calls),
        "tick_bytes": sum(sizes),
        "maximum_tick_calls": max(calls),
        "maximum_tick_bytes": max(sizes),
    }
    return timed


def controls(root, first, second, case):
    before, peak1 = worker(root / first, case, 2000, False)
    after, peak2 = worker(root / second, case, 2000, False)
    for key in ["deployment_digest", "final_digest", "artillery", "specialists"]:
        require(before[key] == after[key], key)
    for key, value in before["outcome"].items():
        if first == "before" and key == "summary_units":
            require(value > after["outcome"][key], key)
        else:
            require(value == after["outcome"][key], key)
    before["peak_working_set_bytes"] = peak1
    after["peak_working_set_bytes"] = peak2
    return {first: before, second: after}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--controls", action="store_true", help="also compare archived 20k controls")
    args = parser.parse_args()
    rows = [
        paired(args.root, case, divisions)
        for case in ("mixed", "combat", "shortage", "burst")
        for divisions in (100, 500, 1000, 2000)
    ]
    files = ["economy.exe", "counted/counter.exe"]
    report = {"matched_workers": rows}
    if args.controls:
        files += ["reference.exe", "movement.exe", "controls/before.exe", "controls/after.exe"]
        report["movement"] = [controls(args.root, "control", "edge", case) for case in ("mixed", "mass")]
        report["supply"] = controls(args.root, "before", "after", "mixed")
    report["sha256"] = {
        name: hashlib.sha256((args.root / name).read_bytes()).hexdigest() for name in files
    }
    args.output.parent.mkdir(exist_ok=True, parents=True)
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8", newline="\n")
    for row in rows:
        timings = row["timings"]
        tail = [
            max(t["active_tick_ns"][k] for t in timings) / 1e6
            for k in ("median", "p95", "p99", "maximum")
        ]
        rate = min(t["active_ticks_per_second"] for t in timings)
        latency = " / ".join(f"{x:.4f}" for x in tail)
        peak = row["peak_working_set_bytes"] / 2**20
        alloc = row["allocation_requests"]
        visits = row["equipment"]["visited"]
        print(f'| {row["workload"]} | {row["units"]:,} | {latency} | {rate:,.1f} | {peak:.1f} '
              f'| {alloc["tick_calls"]:,} / {alloc["tick_bytes"] / 2**20:.2f} | {visits:,} |')


if __name__ == "__main__":
    main()
