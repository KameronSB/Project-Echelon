"""Render the mixed-role headless release matrix using only the standard library.

python -B tools/summarise_battalion_roles.py target/sbr1/headless
Add --partial while workers are still writing reports.
"""

import argparse
import json
import math
import re
from pathlib import Path


CASES = ("mass", "mixed", "march", "combat", "loans")
DIVISIONS = (100, 500, 1000, 2000)


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def memory(path):
    peaks = {}
    for row in read(path) if path.exists() else []:
        size = row["divisions"]
        peak = row["peak_working_set_bytes"]
        if size in peaks or size != row["total_divisions"] or peak <= 0:
            raise ValueError(f"{path.name} has invalid or duplicate memory for {size} Divisions")
        peaks[size] = f"{peak / 2**20:.1f}"
    return peaks


def timings(runs, field, samples):
    values = []
    for run in runs:
        row = run[field]
        times = [row[key] for key in ("median", "p95", "p99", "maximum")]
        if (row["samples"] != samples or times != sorted(times)
                or any(t < 0 or not math.isfinite(t) for t in times)):
            raise ValueError(f"invalid {field} distribution")
        values.append(times)
    return " / ".join(f"{max(pair) / 1e6:.4f}" for pair in zip(*values))


def result(report, case, size, peak):
    units = size * 10
    runs = report["timings"]
    work = report["outcome"]
    digest = report["final_digest"]
    if (report["workload"].lower() != case or report["divisions"] != size
            or report["units"] != units or report["mixed_roles"] is not True
            or report["profile"] != "release"):
        raise ValueError("wrong workload, profile or roster")
    if (len(runs) != 2 or report["unmeasured_reference_trials"] != 1
            or report["equal_final_authority_and_work"] is not True
            or not re.fullmatch("[0-9a-f]{64}", digest)):
        raise ValueError("expected two verified repeats and a final authority digest")

    if case == "combat":
        completed, expected, label = work["completed_combats"], size // 2, "battles"
    elif case == "loans":
        completed, expected, label = work["returned_loans"], 24, "returns"
    else:
        completed, expected, label = work["arrived"], units, "arrivals"
        if work["ending_active_orders"] or work["redeployed"] != {
            "mass": units, "mixed": units // 2, "march": 0
        }[case]:
            raise ValueError("unexpected movement split or unfinished orders")
    active = work["last_active_tick"]
    ticks = work["ticks_delivered"]
    if completed != expected or ticks != 280 or not 0 < active <= ticks:
        raise ValueError("incomplete outcome or tick delivery")
    rates = [run["active_ticks_per_second"] for run in runs]
    if any(not math.isfinite(rate) or rate <= 0 for rate in rates):
        raise ValueError("invalid tick throughput")
    name = f"| {case.title()} | {units:,} |"
    return (
        f"{name} {active} / {ticks} | {timings(runs, 'active_tick_ns', active)} | "
        f"{timings(runs, 'all_tick_ns', ticks)} | {min(rates):,.1f} | {peak} |",
        f"{name} {completed:,} {label} | {work['admission_nodes']:,} / {work['admission_searches']:,} | "
        f"{work['tick_nodes']:,} / {work['tick_searches']:,} | {work['summary_units']:,} | "
        f"Pass `{digest[:12]}` |",
    )


def render(root, partial):
    rows, missing = [], []
    for case in CASES:
        peaks = memory(root / f"roles-{case}-process-memory.json")
        for size in DIVISIONS:
            path = root / f"roles-{case}-{size}-divisions.json"
            if not path.exists():
                missing.append(path.name)
                continue
            if size not in peaks:
                missing.append(f"{case} memory for {size} Divisions")
            try:
                rows.append(result(read(path), case, size, peaks.get(size, "pending")))
            except (KeyError, TypeError, ValueError) as error:
                raise ValueError(f"{path.name} failed validation ({error})") from error
    if not rows or (missing and not partial):
        raise ValueError(f"Missing reports or samples in {root} ({', '.join(missing)})")

    print("## Project Echelon headless mixed Battalion trials\n")
    if missing:
        print(f"**Partial results** cover {len(rows)} of 20 workloads. Outstanding memory reports are marked pending.\n")
    print("Mass redeploys everyone. Mixed splits the roster evenly between transport and march. "
          "March moves everyone on ordinary orders. All cases use the six Battalion types.\n")
    print("Each time is the higher of two release repeats for that statistic, in milliseconds. "
          "The table uses the lower active tick rate. Peak working set covers the whole worker, "
          "including the untimed reference. Active ticks began with movement, combat or outstanding loans.\n")
    print("| Case | Units | Active / delivered | Active p50 / p95 / p99 / max | All p50 / p95 / p99 / max | Active ticks/s | Peak MiB |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | ---: |")
    for timing, _ in rows:
        print(timing)
    print("\nRoute work counts nodes / searches. Pass means the worker verified final authority "
          "and work against the reference in both repeats. Each row shows the first 12 digest characters.\n")
    print("| Case | Units | Outcome | Admission routes | Tick routes | Unit summaries | Authority and work |")
    print("| --- | ---: | ---: | ---: | ---: | ---: | --- |")
    for _, work in rows:
        print(work)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--partial", action="store_true", help="allow missing reports during a run")
    args = parser.parse_args()
    try:
        render(args.directory, args.partial)
    except (OSError, KeyError, TypeError, ValueError) as error:
        parser.error(str(error))
