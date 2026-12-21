"""Compare paired V1.1 mass transfer, pointer and tactical point evidence."""

import argparse
import csv
import io
import json
import statistics
from collections import Counter
from pathlib import Path


SIZES = (1000, 5000, 10000, 20000)
SIDES = ("SideA", "SideB")
TARGETS = tuple((q, r) for r in (2, 0, -3, 5) for q in range(1, 5))
MODES = ("dense", "sparse", "rapid-two-samples", "ctrl-click")
MEMORY_FIELDS = (
    "peak_working_set_bytes", "sampled_working_set_bytes", "sampled_private_bytes",
)
DRAW_WORK = ("movement_searches", "frontline_projections",
             "offensive_reconsiderations", "headquarters_solves")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_text(path):
    data = path.read_bytes()
    if data.startswith((b"\xff\xfe", b"\xfe\xff")):
        return data.decode("utf-16")
    return data.decode("utf-8-sig")


def csv_rows(path):
    return list(csv.DictReader(io.StringIO(read_text(path), newline="")))


def unique(rows, key, label):
    indexed = {}
    for row in rows:
        identity = key(row)
        require(identity not in indexed, f"{label}: duplicate {identity}")
        indexed[identity] = row
    return indexed


def boolean(value):
    require(value.lower() in ("true", "false"), f"invalid boolean {value!r}")
    return value.lower() == "true"


def quantiles(samples, divisor=1e6):
    ordered = sorted(samples)
    count = len(ordered)
    require(count > 0, "empty timing distribution")
    return {
        "samples": count,
        "median": statistics.median(ordered) / divisor,
        "p95": ordered[(count * 95 + 99) // 100 - 1] / divisor,
        "p99": ordered[(count * 99 + 99) // 100 - 1] / divisor,
        "max": ordered[-1] / divisor,
    }


def transfer(folder, size):
    label = f"transfers-{size}"
    path = folder / f"{label}.json"
    report = json.loads(read_text(path))
    case, = report["cases"]
    outcome = case["outcome"]
    repeats = case["timing"]
    require(report["route_mode"] == "active mass transfers", f"{path}: incorrect workload")
    require(report["timed_repeats"] == len(repeats) and repeats
            and report["unmeasured_warmups"] >= 1,
            f"{path}: insufficient matching repetitions")
    # The fixture adds two physical Corps HQs to the chosen Division count.
    require(case["members"] == size + 2, f"{path}: unexpected roster size")
    require(case["divisions"] == min(200, size // 50), f"{path}: incorrect active workload")
    require(case["exact_repeated_authority_and_work"] is True,
            f"{path}: repeated simulation authority or work changed")
    require(outcome["active_plans"] == case["divisions"]
            and outcome["transferred_roots"] == case["divisions"] * 2
            and outcome["arrived_members"] == case["divisions"] * 10
            and outcome["pending_handoffs"] == outcome["ending_movement_backlog"] == 0,
            f"{path}: transfer failed physical arrival or retained backlog")
    require(outcome["trace"][-1] == [report["ticks"], case["final_authority_digest"]],
            f"{path}: incomplete authority trace")
    for run in repeats:
        require(len(run["raw_preview_ns"]) == len(run["raw_admission_ns"])
                == outcome["completed_commands"], f"{path}: missing command timing")
        require(len(run["raw_tick_ns"]) == report["ticks"], f"{path}: missing tick timing")
    memory_file = folder / "memory.csv"
    if not memory_file.exists():
        memory_file = folder / "process.csv"
    memory_index = unique(csv_rows(memory_file), lambda row: row["worker"], str(memory_file))
    memory = memory_index[label]
    return {
        "physical_units": case["members"],
        "active_divisions": case["divisions"],
        "map_cells": case["map_cells"],
        "map_fingerprint": case["map_fingerprint"],
        "initial_authority": case["initial_authority_digest"],
        "final_authority": case["final_authority_digest"],
        "measured_ticks": report["ticks"],
        "repeats": len(repeats),
        "unmeasured_warmups": report["unmeasured_warmups"],
        "exact_repeated_authority_and_work": True,
        "outcome": outcome,
        "time_ms": {
            key: quantiles(sample for run in repeats for sample in run[f"raw_{key}_ns"])
            for key in ("preview", "admission", "tick")
        },
        "memory_bytes": {key: int(memory[key]) for key in MEMORY_FIELDS},
        "memory_samples": int(memory["samples"]),
    }


def compare_transfers(root):
    result = {}
    for size in SIZES:
        before = transfer(root / "transfers-base", size)
        after = transfer(root / "transfers-candidate", size)
        for key in ("repeats", "unmeasured_warmups", "measured_ticks", "initial_authority", "map_fingerprint",
                    "map_cells", "physical_units", "active_divisions"):
            require(before[key] == after[key], f"transfer {size}: unmatched {key}")
        changed = [key for key in before["outcome"]
                   if before["outcome"][key] != after["outcome"][key]]
        authority = (before["final_authority"] == after["final_authority"]
                     and before["outcome"]["transfer_digest"] == after["outcome"]["transfer_digest"]
                     and before["outcome"]["trace"] == after["outcome"]["trace"])
        result[size] = {
            "before": before,
            "after": after,
            "exact_cross_build_authority": authority,
            "exact_cross_build_work": before["outcome"]["work"] == after["outcome"]["work"],
            "changed_outcome_fields": changed,
        }
    return result


def drawing(path):
    parsed = {}
    rows = unique(csv_rows(path), lambda row: (row["side"], float(row["zoom_span"]), row["mode"]), str(path))
    expected = {(side, zoom, mode) for side in SIDES for zoom in (36., 80.) for mode in MODES}
    require(set(rows) == expected, f"{path}: missing or extra drawing cases")
    for key, row in rows.items():
        samples = int(row["pointer_samples"])
        first = [int(ns) for ns in row["initial_update_ns"].split("|")]
        warm = [int(ns) for ns in row["warm_update_ns"].split("|")]
        require(len(first) == samples + 1 and len(warm) == (samples + 1) * 12,
                f"{path}/{key}: incomplete repeated pointer updates")
        edges = row["ordered_edges"].split("|") if row["ordered_edges"] else []
        require(int(row["edge_count"]) == len(edges) and len(edges) == len(set(edges)),
                f"{path}/{key}: incomplete or duplicate boundary identities")
        parsed[key] = {
            "initial_authority": row["initial_authority"],
            "viewport": [int(row["viewport_width"]), int(row["viewport_height"])],
            "pointer_samples": samples,
            "repeat_preview_equivalence": True,
            "ready": boolean(row["ready"]),
            "complete_reference": boolean(row["complete_reference"]),
            "edge_count": len(edges),
            "ordered_edges": edges,
            "draft_revisions": int(row["draft_revisions"]),
            "work": {field: int(row[field]) for field in DRAW_WORK},
            "first_stroke_update_ms": quantiles(first),
            "warm_update_ms": quantiles(warm),
        }
    return parsed


def compare_drawing(root):
    before = drawing(root / "drawing-base.json")  # Historical name, CSV content.
    after = drawing(root / "drawing-candidate.csv")
    result = []
    for key in sorted(before):
        old, new = before[key], after[key]
        for field in ("initial_authority", "viewport", "pointer_samples"):
            require(old[field] == new[field], f"drawing {key}: unmatched {field}")
        require(not any(old["work"].values()) and not any(new["work"].values()),
                f"drawing {key}: pointer input dispatched simulation work")
        if key[2] != "ctrl-click":
            require(new["ready"] and new["complete_reference"],
                    f"drawing {key}: incomplete candidate reference")
        else:
            require(new["ready"] and new["edge_count"] >= 16,
                    f"drawing {key}: Ctrl-click retained an incomplete fragment")
            require(old["ordered_edges"] and old["ordered_edges"][0] in new["ordered_edges"],
                    f"drawing {key}: connected candidate loses original seed")
        result.append({
            "side": key[0], "zoom_span": key[1], "mode": key[2],
            "before": old, "after": new,
            "exact_ordered_geometry": old["ordered_edges"] == new["ordered_edges"],
        })
    return result


def point_rows(path):
    rows = unique(csv_rows(path), lambda row: (row["side"], int(row["formation"]), int(row["q"]), int(row["r"])), str(path))
    expected = {(side, offset + formation, q * sign, r * sign)
                for side, offset, sign in (("SideA", 100, 1), ("SideB", 200, -1))
                for formation in (10, 12, 15) for q, r in TARGETS}
    require(set(rows) == expected, f"{path}: not the matched 96-case sweep")
    for key, row in rows.items():
        for field in ("ticks", "admitted", "moved_members", "occupying_members", "organised_at_target", "hq_q", "hq_r"):
            row[field] = int(row[field])
        for field in ("first_contact", "first_target_contact"):
            row[field] = int(row[field]) if row[field] else None
            require(row[field] is None or 0 <= row[field] <= row["ticks"],
                    f"{path}/{key}: invalid contact timing")
        row["hq_safe_all_ticks"] = boolean(row["hq_safe_all_ticks"])
        ids = [int(id_) for id_ in row["occupying_ids"].split("|") if id_]
        require(len(ids) == len(set(ids)) == row["occupying_members"],
                f"{path}/{key}: participant occupancy does not match physical IDs")
        row["occupying_ids"] = ids
        require(row["organised_at_target"] <= row["occupying_members"]
                and row["moved_members"] <= row["admitted"], f"{path}/{key}: invalid count")
        if row["disposition"] == "Secured":
            require(row["control"] == f"Some(Controlled({key[0]}))"
                    and row["organised_at_target"] > 0 and row["moved_members"] > 0
                    and row["phase"] == "Holding", f"{path}/{key}: unsupported secured claim")
        elif row["disposition"].endswith("Rejected"):
            require(row["reason"] and row["ticks"] == row["admitted"] == 0,
                    f"{path}/{key}: rejected case has unexplained or active authority")
        else:
            require(row["ticks"] == 480, f"{path}/{key}: unmatched terminal observation")
        for field in ("side", "formation", "q", "r"):
            del row[field]
    return rows


def point_counts(rows):
    values = list(rows.values())
    secured = [row for row in values if row["disposition"] == "Secured"]
    return {
        "dispositions": dict(Counter(row["disposition"] for row in values)),
        "wait_reasons": dict(Counter(row["reason"] for row in values
                                     if row["disposition"] == "Waiting" and row["reason"])),
        "rejection_reasons": dict(Counter(row["reason"] for row in values
                                          if row["disposition"].endswith("Rejected"))),
        "secured_ticks": quantiles((row["ticks"] for row in secured), divisor=1) if secured else None,
        "physical_target_occupations": sum(row["occupying_members"] > 0 for row in values),
        "physically_moved_members": sum(row["moved_members"] for row in values),
        "with_contact": sum(row["first_contact"] is not None for row in values),
        "with_target_contact": sum(row["first_target_contact"] is not None for row in values),
        "hq_safe_cases": sum(row["hq_safe_all_ticks"] for row in values),
        "decision_reason_case_counts": dict(Counter(reason for row in values
             for reason in set(participant.rsplit(":", 1)[-1] for participant in row["decisions"].split("|") if participant))),
    }


def compare_points(root):
    before = point_rows(root / "sweep-base.csv")
    after = point_rows(root / "sweep-candidate.csv")
    cases = []
    for key in sorted(before):
        old, new = before[key], after[key]
        require(old["initial_authority"] == new["initial_authority"], f"sweep/{key}: unmatched initial authority")
        cases.append({
            "side": key[0], "formation": key[1], "q": key[2], "r": key[3],
            "before": old, "after": new,
        })
    def identities(predicate):
        return [[case[key] for key in ("side", "formation", "q", "r")]
                for case in cases if predicate(case["before"], case["after"])]

    hq_regressions = identities(lambda old, new: old["hq_safe_all_ticks"] and not new["hq_safe_all_ticks"])
    newly_admitted = identities(lambda old, new: old["disposition"].endswith("Rejected")
                               and not new["disposition"].endswith("Rejected"))
    newly_rejected = identities(lambda old, new: not old["disposition"].endswith("Rejected")
                               and new["disposition"].endswith("Rejected"))
    lost_captures = identities(lambda old, new: old["disposition"] == "Secured"
                              and new["disposition"] != "Secured")
    return {
        "matched_cases": len(cases),
        "before": point_counts(before),
        "after": point_counts(after),
        "by_side": {side: {"before": point_counts({key: row for key, row in before.items() if key[0] == side}),
                           "after": point_counts({key: row for key, row in after.items() if key[0] == side})}
                    for side in SIDES},
        "newly_secured": identities(lambda old, new: old["disposition"] != "Secured" and new["disposition"] == "Secured"),
        "formerly_secured": lost_captures,
        "newly_admitted": newly_admitted,
        "newly_rejected": newly_rejected,
        "hq_safety_regressions": hq_regressions,
        "safety_nonregression": not any((hq_regressions, newly_admitted, newly_rejected, lost_captures)),
        "secured_claims_physically_supported": True,
        "exact_final_authority_cases": sum(case["before"]["final_authority"] == case["after"]["final_authority"] for case in cases),
        "cases": cases,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("measurement_directory", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    transfers = compare_transfers(args.measurement_directory)
    drawing_results = compare_drawing(args.measurement_directory)
    points = compare_points(args.measurement_directory)
    result = {"active_transfers": transfers, "drawing": drawing_results, "point_sweep": points}
    args.output.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    require(all(pair["exact_cross_build_authority"] and pair["exact_cross_build_work"] for pair in transfers.values()),
            "matched active transfer authority or work changed; see written summary")
    require(points["safety_nonregression"], "sweep safety regression; see written summary")
    print(f"Matched {len(transfers)} transfer workloads, {len(drawing_results)} pointer cases and {points['matched_cases']} tactical points.")


if __name__ == "__main__":
    main()
