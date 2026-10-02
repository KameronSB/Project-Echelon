"""Summarise the opt-in counter renderer probe; Python standard library only."""

import argparse
import csv
import math
from pathlib import Path
import statistics


def analyse(path):
    with path.open(newline="", encoding="utf-8") as source:
        rows = list(csv.DictReader(source))
    print(f"\n{path}")
    print("Named stages exclude camera transitions and screenshot frames.")
    print("Wall times are main-world observations, not GPU or presentation timings.")
    print("| Stage | Frames | Interval median / p95 ms | Schedule median / p95 ms |")
    print("|---|---:|---:|---:|")
    for stage in dict.fromkeys(row["stage"] for row in rows):
        if stage == "transition":
            continue
        group = [row for row in rows if row["stage"] == stage]
        observations = []
        for column in ["inter_frame_ns", "schedule_wall_ns"]:
            values = sorted(int(row[column]) / 1e6 for row in group)
            p95 = values[math.ceil(len(values) * 0.95) - 1]
            observations.append(f"{statistics.median(values):.3f} / {p95:.3f}")
        print(f"| {stage} | {len(group)} | {' | '.join(observations)} |")
    paused = [row for row in rows if 150 <= int(row["frame"]) <= 900]
    generations = sorted({int(row["macro_generation"]) for row in paused})
    print(f"Paused macro cache generations: {generations}")
    if rows and "micro_generation" in rows[0]:
        micro_generations = sorted({int(row["micro_generation"]) for row in paused})
        source_visits = sum(int(row["micro_source_visits"]) for row in paused)
        print(f"Paused tactical content generations: {micro_generations}; source visits: {source_visits}")
        updates = sorted(
            int(row["micro_last_update_us"])
            for row in rows
            if int(row["micro_source_visits"]) > 0
        )
        if updates:
            print(
                f"Substantive tactical cache updates: n={len(updates)}, "
                f"median={statistics.median(updates):.1f} us, "
                f"p95={updates[math.ceil(len(updates) * 0.95) - 1]} us"
            )
    if rows:
        print(f"Final authoritative tick: {rows[-1]['tick']}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("captures", nargs="+", type=Path)
    for capture in parser.parse_args().captures:
        analyse(capture)
