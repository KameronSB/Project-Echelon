"""Summarise Project Echelon's opt-in frame CSV; Python standard library only."""

import argparse
import csv
import math
from pathlib import Path
import statistics


def distribution(label, nanoseconds):
    values = sorted(value / 1_000_000 for value in nanoseconds)
    if not values:
        print(f"{label}: no samples")
        return

    def percentile(fraction):
        return values[max(0, math.ceil(len(values) * fraction) - 1)]

    print(
        f"{label}: n={len(values)} median={statistics.median(values):.3f} ms "
        f"p95={percentile(.95):.3f} ms p99={percentile(.99):.3f} ms "
        f"max={values[-1]:.3f} ms"
    )


def analyse(path):
    with path.open(newline="", encoding="utf-8") as source:
        rows = list(csv.DictReader(source))
    if not rows:
        raise ValueError(f"{path}: no captured frames")
    # Setup belongs to frame zero's work and frame one's preceding-frame delta.
    rows = rows[2:]
    if not rows:
        raise ValueError(f"{path}: capture has only setup/transition frames")
    print(f"\n{path} ({len(rows)} main-world frames; not GPU presentation timings)")
    print("Initial capture-setup frame and its following interval excluded.")

    def column(name):
        return [int(row[name] or 0) for row in rows]

    ticks = column("ticks")
    durations = [
        int(value)
        for row in rows
        for value in row["tick_durations_ns"].split(";")
        if value
    ]
    for label, name in [
        ("Real frame delta", "real_delta_ns"),
        ("First-to-First interval", "inter_frame_ns"),
        ("First-to-Last schedule wall time", "schedule_wall_ns"),
        ("Simulation batch", "batch_ns"),
    ]:
        distribution(label, column(name))
    distribution("Authoritative tick", durations)
    distribution(
        "Clock text change interval",
        [value for value in column("clock_change_interval_ns") if value > 0],
    )
    histogram = {count: ticks.count(count) for count in sorted(set(ticks))}
    print(f"Ticks/main-world frame: {histogram}")
    real_seconds = sum(column("real_delta_ns")) / 1_000_000_000
    requested = sum(
        int(row["real_delta_ns"]) / 1_000_000_000
        * int(row["requested_ticks_per_second"])
        for row in rows
    )
    print(
        f"Real window={real_seconds:.3f} s; requested tick budget={requested:.3f}; "
        f"achieved ticks={sum(ticks)}; "
        f"achieved rate={sum(ticks) / real_seconds if real_seconds else 0:.3f}/s"
    )
    print(
        f"Outstanding whole ticks: start={column('backlog_ticks')[0]} "
        f"end={column('backlog_ticks')[-1]} max={max(column('backlog_ticks'))}; "
        f"last fractional accumulator={column('accumulator_ns')[-1]} ns"
    )
    print(
        f"Real-minus-virtual time={sum(column('real_minus_virtual_ns')) / 1e9:.6f} s; "
        f"ECH accumulator ceiling discard={sum(column('accumulator_discard_ns')) / 1e9:.6f} s"
    )
    bad = sum(
        int(row["tick_end"]) - int(row["tick_start"]) != int(row["ticks"])
        or len([v for v in row["tick_durations_ns"].split(";") if v]) != int(row["ticks"])
        for row in rows
    )
    discontinuities = sum(
        left["tick_end"] != right["tick_start"] for left, right in zip(rows, rows[1:])
    )
    print(f"Tick accounting mismatches={bad}; between-frame discontinuities={discontinuities}")
    stalls = [row for row in rows if int(row["real_delta_ns"]) >= 100_000_000]
    print(f"Real frame stalls >=100 ms: {len(stalls)}; >=250 ms: "
          f"{sum(int(row['real_delta_ns']) >= 250_000_000 for row in rows)}")
    for row in sorted(stalls, key=lambda r: int(r["real_delta_ns"]), reverse=True)[:5]:
        print(f"  frame {row['frame']}: {int(row['real_delta_ns']) / 1e6:.3f} ms, "
              f"ticks={row['ticks']}, batch={int(row['batch_ns']) / 1e6:.3f} ms")
    print("Frame delta describes the preceding interval; batch/schedule describe this frame.")
    if len({(row["paused"], row["speed"]) for row in rows}) > 1:
        print("Mixed pause/speed settings: split conditions before comparing results.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("captures", nargs="+", type=Path)
    for capture in parser.parse_args().captures:
        analyse(capture)
