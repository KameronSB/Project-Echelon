"""Measure the change from V1 deployments to V1.1 sector staging.

Require exact V1 traces and work using a V1.1 control with the old policy.
Report changed fresh manual missions separately, including every changed
work column. Do not use this cross-policy report for same-policy comparisons.
"""

import argparse
import hashlib
import json
from pathlib import Path
from statistics import median

import command_ux_sim_compare as strict


# All 17 historical frontage traces and their exact observation counts. Every
# row begins with a pre-tick state, followed by one sample per fixed tick.
FRONT_STATES = {
    "AI-A": 385, "AI-B": 385, "Breakthrough": 289,
    "Fronts-1": 385, "Fronts-3": 385, "Fronts-5": 385,
    "Milan": 381, "Rejoin": 283, "Synthetic-1025-5": 193,
    "Synthetic-5125-12": 193, "V3-AI-A": 385, "V3-AI-B": 385,
    "V3-Dual": 296, "V3-Reduce": 283, "V3-Rejoin": 283,
    "V31-AI-A": 577, "V31-AI-B": 577,
}
# These cases author ordinary manual fronts on the supplied installed map.
# National-opponent cases do not receive the stamp on their AI-controlled side;
# synthetic cases have no V3 supply environment. Neither can use this exception.
STAMP_CASES = {
    "Breakthrough", "Fronts-1", "Fronts-3", "Fronts-5", "Milan", "Rejoin",
    "V3-Dual", "V3-Reduce", "V3-Rejoin",
}
# Physical rerouting occurs on four of the nine fresh manual frontages.
# Battle counts, ending backlogs and strength planner work are still exact.
ROUTING = {"routes", "searches", "nodes"}
CHANGED_WORK = {
    "Breakthrough": ROUTING | {"front_pending", "defensive_reviews"},
    "Fronts-5": ROUTING | {"front_pending", "offensive_reviews", "defensive_reviews"},
    "Rejoin": {"searches", "nodes"},
    "V3-Dual": ROUTING,
}
TIME_FIELDS = (
    "total_ns", "topology_ns", "offensive_ns", "defence_ns", "ai_ns",
    "movement_ns", "combat_ns", "army_ns", "strength_read_ns",
)
WORK_FIELDS = (
    "searches", "nodes", "projections", "offensive_reviews", "defensive_reviews",
    "army_reviews", "strength_assessments", "strength_sectors", "strength_cells",
    "strength_units", "strength_roster_nodes", "strength_opportunity_checks",
    "strength_donor_checks", "strength_reads",
)
BACKLOG_FIELDS = (
    "battles", "routes", "front_pending", "hq_pending", "commander_pending",
    "strength_pending", "strength_peak_pending",
)


def require(condition, description):
    if not condition:
        raise ValueError(description)


def trace(path, expected_states):
    raw = path.read_bytes()
    rows = []
    for line in raw.decode("ascii").splitlines():
        tick, digest = line.split()
        require(len(digest) == 64 and all(c in "0123456789abcdef" for c in digest),
                f"Invalid canonical digest in {path}")
        rows.append((int(tick), digest))
    require(len(rows) == expected_states, f"Unexpected authority sample count in {path}")
    first = rows[0][0]
    strict.require_equal([tick for tick, _ in rows], list(range(first, first + len(rows))),
                         f"{path}: ordered ticks")
    return raw, rows


def repeat_rows(path, authority):
    rows = strict.read_csv(path)
    require(rows, f"Missing timing rows in {path}")
    ticks = [tick for tick, _ in authority[1:]]
    expected = [(str(repeat), str(tick)) for repeat in range(1, 4) for tick in ticks]
    strict.require_equal([(row["repeat"], row["tick"]) for row in rows], expected,
                         f"{path}: exact three repeated tick intervals")
    fields = set(rows[0])
    require(fields == set(TIME_FIELDS) | set(WORK_FIELDS) | set(BACKLOG_FIELDS) | {"repeat", "tick"},
            f"Unexpected frontage CSV columns in {path}")
    require(all(set(row) == fields and all(int(value) >= 0 for value in row.values()) for row in rows),
            f"Malformed frontage measurements in {path}")
    stable = strict.stable_columns(rows)
    first = [{key: value for key, value in row.items() if key != "repeat"}
             for row in stable if row["repeat"] == "1"]
    for repeat in ("2", "3"):
        other = [{key: value for key, value in row.items() if key != "repeat"}
                 for row in stable if row["repeat"] == repeat]
        strict.require_equal(first, other, f"{path}: repeat {repeat} work and backlogs")
    return rows, stable


def quantiles(rows, field):
    # The original comparator uses nearest rank even for the median. Retain it
    # and also provide the conventional midpoint median for even sample counts.
    result = strict.nearest_rank(rows, field)
    result["midpoint_median"] = median(int(row[field]) for row in rows) / 1e6
    return result


def timing(rows):
    active = [row for row in rows if int(row["battles"]) or int(row["routes"])]
    strength_reads = [row for row in rows if int(row["strength_reads"])]
    result = {key: quantiles(rows, key) for key in TIME_FIELDS if key != "strength_read_ns"}
    result["strength_read_ns"] = quantiles(strength_reads, "strength_read_ns") if strength_reads else None
    result["active_tick_ns"] = quantiles(active, "total_ns") if active else None
    result["active_samples"] = len(active)
    result["strength_read_samples"] = len(strength_reads)
    return result


def work(rows):
    first = [row for row in rows if row["repeat"] == "1"]
    return {
        "totals": {key: sum(int(row[key]) for row in first) for key in WORK_FIELDS},
        "backlog_peaks": {key: max(int(row[key]) for row in first) for key in BACKLOG_FIELDS},
        "backlog_end": {key: int(first[-1][key]) for key in BACKLOG_FIELDS},
    }


def tails(rows):
    largest = sorted(rows, key=lambda row: (-int(row["total_ns"]), int(row["repeat"]), int(row["tick"])))[:8]
    return [{key: int(value) / 1e6 if key.endswith("_ns") else int(value)
             for key, value in row.items()} for row in largest]


def paired_hash(before, after):
    paired = "\n".join(f"{tick} {old} {new}" for (tick, old), (_, new) in zip(before, after, strict=True))
    return hashlib.sha256(paired.encode("ascii")).hexdigest()


def compare_fronts(reference, candidate, summary):
    reference_directory = strict.profile_directory(reference, "active") / "fronts"
    candidate_directory = strict.profile_directory(candidate, "active") / "fronts"
    expected = set(FRONT_STATES)
    for directory in (reference_directory, candidate_directory):
        for suffix in (".digests", ".csv"):
            strict.require_equal({path.stem for path in directory.glob(f"*{suffix}")}, expected,
                                 f"{directory}: expected all 17 {suffix} workloads")
    matching = 0
    changed = 0
    failures = []
    for case, expected_states in sorted(FRONT_STATES.items()):
        old_path = reference_directory / f"{case}.digests"
        new_path = candidate_directory / f"{case}.digests"
        old_raw, old_authority = trace(old_path, expected_states)
        new_raw, new_authority = trace(new_path, expected_states)
        strict.require_equal([tick for tick, _ in old_authority], [tick for tick, _ in new_authority],
                             f"{case}: identical authority keys/ticks")
        differences = [{"tick": tick, "before": old, "after": new}
                       for (tick, old), (_, new) in zip(old_authority, new_authority, strict=True)
                       if old != new]
        if case not in STAMP_CASES and old_raw != new_raw:
            failures.append(f"{case}: unexpected authority divergence outside manual-front stamp allowlist")
        matching += expected_states - len(differences)
        changed += len(differences)
        before, before_stable = repeat_rows(old_path.with_suffix(".csv"), old_authority)
        after, after_stable = repeat_rows(new_path.with_suffix(".csv"), new_authority)
        strict.require_equal([(row["repeat"], row["tick"]) for row in before],
                             [(row["repeat"], row["tick"]) for row in after],
                             f"{case}: identical timing keys/ticks")
        work_differences = {}
        first_work_divergence = None
        changed_work_rows = 0
        for old, new in zip(before_stable, after_stable, strict=True):
            row_diff = {field: [old[field], new[field]] for field in old if old[field] != new[field]}
            if row_diff:
                changed_work_rows += 1
                for field in row_diff:
                    work_differences[field] = work_differences.get(field, 0) + 1
                if first_work_divergence is None:
                    first_work_divergence = {"repeat": int(old["repeat"]), "tick": int(old["tick"]), "fields": row_diff}
        if set(work_differences) - CHANGED_WORK.get(case, set()):
            failures.append(f"{case}: unexpected change in work or backlog")
        if work(before)["backlog_end"] != work(after)["backlog_end"]:
            failures.append(f"{case}: ending backlog differs")
        old_sha = hashlib.sha256(old_raw).hexdigest()
        new_sha = hashlib.sha256(new_raw).hexdigest()
        summary[case] = {
            "before": timing(before),
            "after": timing(after),
            "ticks": expected_states - 1,
            "measured_repeats": 3,
            "authority_states_compared": expected_states,
            "authority_states_matching": expected_states - len(differences),
            "authority_states_differing": len(differences),
            "allowed_manual_front_policy_stamp": case in STAMP_CASES,
            "trace_sha256_before": old_sha,
            "trace_sha256_after": new_sha,
            "digest_pairs_sha256": paired_hash(old_authority, new_authority),
            "first_authority_divergence": differences[0] if differences else None,
            "last_authority_divergence": differences[-1] if differences else None,
            "exact_work_and_backlogs": not work_differences,
            "differing_work_rows": changed_work_rows,
            "differing_work_column_counts": work_differences,
            "first_work_divergence": first_work_divergence,
            "work_before": work(before),
            "work_after": work(after),
            "largest_ticks_ms_before": tails(before),
            "largest_ticks_ms_after": tails(after),
        }
        if old_raw == new_raw:
            summary[case]["trace_sha256"] = old_sha
    strict.require_equal(matching + changed, 6050, "all 6,050 frontage states")
    return matching, changed, failures


def compare_intelligence(reference, candidate, summary):
    """One installed-map Army attack also creates a manual frontline."""
    for name in ("intelligence_baseline", "intelligence_benchmark"):
        reports = [strict.read_json(strict.profile_directory(root, "intel") / f"{name}.json")
                   for root in (reference, candidate)]
        for old, new in zip(*(report["cases"] for report in reports), strict=True):
            key = f"{name}-{old['case']}-{old['physical_units']}"
            for field in ("case", "physical_units", "commandable_formations"):
                strict.require_equal(old[field], new[field], key)
            results = {}
            for label, case in (("before", old), ("after", new)):
                samples = case["samples"]
                require(len(samples) == 3, f"{key}: missing repeats")
                first = samples[0]
                stable = strict.stable_columns(first["phases"])
                for sample in samples[1:]:
                    for field in ("authority_digest", "authority_serialized_bytes"):
                        strict.require_equal(first[field], sample[field], key)
                    strict.require_equal(stable, strict.stable_columns(sample["phases"]), key)
                results[label] = {
                    "digest": first["authority_digest"],
                    "bytes": first["authority_serialized_bytes"],
                    "work": stable,
                    "time": strict.intelligence_quantiles(samples),
                }
            a, b = results["before"], results["after"]
            strict.require_equal(a["bytes"], b["bytes"], key)
            if old["case"] == "army_attack" and old["physical_units"] == 81:
                for x, y in zip(a["work"], b["work"], strict=True):
                    for row in (x, y):
                        if row["intelligence"]:
                            strict.require_equal(row["intelligence"]["final_backlog"], 0, key)
                    ignored = {"summary_children", "summary_units", "intelligence"}
                    strict.require_equal({k: v for k, v in x.items() if k not in ignored},
                                         {k: v for k, v in y.items() if k not in ignored}, key)
                    changed = {"affected", "candidates", "evaluations", "summary_reads", "ticks_evaluated"}
                    old_work, new_work = (row["intelligence"] or {} for row in (x, y))
                    strict.require_equal(set(old_work), set(new_work), key)
                    for field in sorted(set(old_work) - changed):
                        strict.require_equal(old_work[field], new_work[field], f"{key}: {field}")
            else:
                strict.require_equal(a["digest"], b["digest"], key)
                strict.require_equal(a["work"], b["work"], key)
            summary[key] = results


def check_manifest(reference, candidate):
    expected_congestion = {f"congestion-{size}.json" for size in (1000, 5000, 10000, 20000)}
    expected_march = {f"march-{size}.json" for size in (1000, 5000, 10000, 20000)} | {"choke-2000.json"}
    for root in (reference, candidate):
        strict.require_equal({path.name for path in root.glob("congestion-*.json")}, expected_congestion,
                             f"{root}: congestion workloads")
        march = strict.profile_directory(root, "march")
        strict.require_equal({path.name for path in march.glob("*.json") if path.stem.startswith(("march-", "choke-"))},
                             expected_march, f"{root}: reviewed marches and choke")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("control", type=Path, help="V1.1 with sector rear staging disabled")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    summary = {}
    checked = {}
    check_manifest(args.reference, args.control)
    control_states = strict.compare_congestion(args.reference, args.control, checked)
    control_states += strict.compare_marches(args.reference, args.control, checked)
    control_states += strict.compare_fronts(args.reference, args.control, checked)
    strict.require_equal(control_states, 7835, "same-policy authority states")
    strict.compare_intelligence(args.reference, args.control, checked)
    summary["same_policy_control"] = {
        "authority_states_matching": control_states,
        "exact_work_and_backlogs": True,
        "trace_hashes": {k: v.get("trace_sha256", v.get("authority_digest"))
                         for k, v in checked.items()},
    }
    check_manifest(args.reference, args.candidate)
    strict_states = strict.compare_congestion(args.reference, args.candidate, summary)
    strict_states += strict.compare_marches(args.reference, args.candidate, summary)
    strict.require_equal(strict_states, 1785, "unchanged congestion, march and choke states")
    matching, differing, failures = compare_fronts(args.reference, args.candidate, summary)
    compare_intelligence(args.reference, args.candidate, summary)
    strict.compare_allocations(args.reference, args.candidate, summary)
    states = strict_states + matching + differing
    strict.require_equal(states, 7835, "complete authority state suite")
    summary["authority_states_compared"] = states
    summary["authority_states_matching"] = strict_states + matching
    summary["authority_states_differing"] = differing
    summary["manual_front_stamp_allowlist"] = sorted(STAMP_CASES)
    summary["material_verification_failures"] = failures
    summary["timing_units"] = "Milliseconds; historical _ns field labels preserve the standard comparator's source-column names. Midpoint medians additionally reported for frontage timing."
    summary["repeat_verification"] = "Three timed frontage repetitions agree on every non-timing CSV column within each build. The producing Rust tests also assert final-state equality against their untimed complete authority trace."
    for group in ("", "march", "active", "intel"):
        summary[f"memory-{group or 'congestion'}"] = {
            label: strict.read_csv(strict.profile_directory(root, group) / "process.csv")
            for label, root in (("before", args.reference), ("after", args.candidate))
        }
    args.output.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    require(not failures, "; ".join(failures) + "; see written report")
    print(f"Control matched {control_states} states. Fresh runs matched {strict_states + matching} "
          f"of {states}. {differing} differ within the manual front cases. See report for work changes.")


if __name__ == "__main__":
    main()
