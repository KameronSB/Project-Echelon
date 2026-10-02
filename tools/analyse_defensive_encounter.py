"""Summarize identical headless encounter runs without treating timings as rules."""
import argparse
import csv
import json
import math
import re
from pathlib import Path
from statistics import median


CASES = ("adequate", "gap", "overextended")
TOTALS = (
    "new_response_decisions", "response_arrivals", "new_incoming_targets",
    "new_physical_arrivals", "target_changes", "order_revision_changes", "order_replacements",
    "defensive_reconsiderations", "defensive_routes", "front_line_routes",
    "coverage_repairs", "headquarters_routes",
)


def read(path):
    with path.open(newline="", encoding="utf-8-sig") as source:
        return list(csv.DictReader(source))


def ranges(ticks):
    result = []
    for tick in ticks:
        if result and result[-1][1] + 1 == tick:
            result[-1][1] = tick
        else:
            result.append([tick, tick])
    return result


def summarize(rows):
    samples = [row for row in rows if int(row["tick"]) > 0]
    # A state at tick t applies to [t, t+1); the final endpoint has no duration.
    intervals = rows[:-1]
    times = sorted(int(row["tick_us"]) for row in samples)
    last_300 = samples[-300:]
    return {
        "ticks": len(samples),
        "tick_us_median": median(times),
        "tick_us_p95": times[math.ceil(len(times) * 0.95) - 1],
        "tick_us_max": max(times),
        "first_active_combat": next((int(r["tick"]) for r in samples if int(r["active_combats"])), None),
        "first_full_physical_occupancy": next((int(r["tick"]) for r in rows if int(r["required"]) > 0 and r["occupied"] == r["required"]), None),
        "unoccupied_snapshot_tick_ranges_inclusive": ranges([int(r["tick"]) for r in rows if int(r["required"]) > int(r["occupied"])]),
        "zero_required_snapshot_tick_ranges_inclusive": ranges([int(r["tick"]) for r in rows if int(r["required"]) == 0]),
        "unoccupied_position_ticks_known": sum(int(row["required"]) - int(row["occupied"]) for row in intervals),
        "ticks_with_empty_positions": ranges([int(r["tick"]) for r in samples if int(r["empty"])]),
        "empty_position_ticks": sum(int(row["empty"]) for row in samples),
        "incoming_position_ticks": sum(int(row["incoming"]) for row in samples),
        "totals": {field: sum(int(row[field]) for row in samples) for field in TOTALS},
        "last_300_ticks": {
            "range_inclusive": [int(last_300[0]["tick"]), int(last_300[-1]["tick"])],
            "totals": {field: sum(int(row[field]) for row in last_300) for field in TOTALS},
        },
        "side_a_battalion_target_history": target_history(rows),
        "final": {key: int(rows[-1][key]) for key in ("tick", "required", "occupied", "incoming", "empty", "covered", "thin", "gap", "critical_gap", "active_combats")},
    }


def target_history(rows):
    histories = {}
    for row in rows:
        for unit in row["unit_orders"].split("EncounterUnitObservation { ")[1:]:
            if "faction: SideA," not in unit or "role: Battalion," not in unit:
                continue
            uid = re.search(r"unit: UnitId\((\d+)\)", unit).group(1)
            order = unit.split("order: ", 1)[1].split(", order_issued_at:", 1)[0]
            match = re.search(r"Some\(MicroHexCoord \{ q: (-?\d+), r: (-?\d+) \}\)", order)
            target = list(map(int, match.groups())) if match else None
            sequence = histories.setdefault(uid, [])
            if not sequence or sequence[-1]["target"] != target:
                sequence.append({"tick": int(row["tick"]), "target": target})
    return histories


def compare(before, after):
    if len(before) != len(after):
        raise ValueError("before/after traces have different lengths")
    differing = []
    columns = set()
    for old, new in zip(before, after):
        if old["tick"] != new["tick"]:
            raise ValueError("before/after ticks differ")
        changed = [key for key in old if key != "tick_us" and old[key] != new[key]]
        if changed:
            differing.append(int(old["tick"]))
            columns.update(changed)
    return {"differing_tick_ranges": ranges(differing), "differing_columns": sorted(columns)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    report = {"note": "Same scenario/map/profile/machine required. Wall-clock observations are not deterministic limits; target/order changes include both factions and HQs.", "cases": {}}
    for case in CASES:
        before, after = (read(directory / f"{case}.csv") for directory in (args.before, args.after))
        report["cases"][case] = {"before": summarize(before), "after": summarize(after), "trace_comparison_without_timing": compare(before, after)}
    text = json.dumps(report, indent=2) + "\n"
    if args.output:
        args.output.write_text(text, encoding="utf-8")
    else:
        print(text, end="")


if __name__ == "__main__":
    main()
