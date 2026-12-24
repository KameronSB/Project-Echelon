"""Validate rail_profile.ps1 results and emit one JSON record per trial and roster."""
import argparse
import json
import re
from pathlib import Path

from analyse_scalability import Capture, distribution, rows, summarize


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def check(condition, detail):
    if not condition:
        raise ValueError(detail)


def validate_sim(trace, count, interrupted):
    samples = trace["samples"]
    admitted = count * 4 // 5
    check(trace["debug"] is False and trace["units"] == count
          and trace["interrupted"] is interrupted, "wrong release trial")
    check(len(trace["authority"]) == 2 and
          all(re.fullmatch("[a-f0-9]{64}", h) for h in trace["authority"]), "missing authority")
    check(len(trace["idle_ns"]) == 240 and len(samples) == 128 and trace["admitted"] == admitted,
          "missing ticks or passengers")
    check(len(trace["control_ns"]) == 2 and trace["admission_ns"] > 0, "missing admission")
    # These disjoint parallel lines have exactly one origin/destination
    # station pair per ten-member Division. A search per ID is a regression.
    check(0 < trace["admission_work"]["searches"] <= admitted // 10,
          "unexpected search count for the shared corridor fixture")
    active = admitted
    previous_work = trace["admission_work"]
    for tick, sample in enumerate(samples, 241):
        check(sample["tick"] == tick and sample["tick_ns"] > 0, "invalid sample sequence")
        check(0 <= sample["active"] <= active, "unexpected passenger gain")
        active = sample["active"]
        check(all(0 <= sample[key] <= active for key in ("queued", "transit", "batches")),
              "rail counts exceed active passengers")
        check(all(sample["work"][key] >= v for key, v in previous_work.items()),
              "cumulative work decreased")
        previous_work = sample["work"]
    check(any(s["queued"] for s in samples), "never congested")
    check(any(s["battles"] == count // 200 and s["transit"] > 0 for s in samples[20:56]),
          "missing concurrent combat in closure window")
    check(trace["off_ground_end"] == samples[-1]["transit"] and active + trace["arrived_end"] == admitted,
          "passengers missing from final accounting")
    drain = trace["drain"]
    ticks = drain["extra_ticks"]
    remaining = drain["residual"]
    check(active == drain["active_start"] and 0 <= ticks <= 2000
          and 0 <= remaining <= active and sum(drain["waiting"].values()) == remaining
          and (remaining == 0 or ticks == 2000), "incomplete drain accounting")
    for point in drain["progress"]:
        check(0 <= point["active"] <= active, "drain roster grew")
        active = point["active"]
    check(active == remaining and (not ticks or drain["progress"][-1]["extra_ticks"] == ticks),
          "missing final drain sample")


def summary(trace, memory):
    samples = trace["samples"]
    worst = max(samples, key=lambda s: s["tick_ns"])
    prior = samples[worst["tick"] - 242]["work"] if worst["tick"] > 241 else trace["admission_work"]
    check(memory["samples"] > 0 and min(memory["peakWorkingBytes"], memory["sampledPrivateBytes"]) > 0,
          "missing memory evidence")
    return {
        "authority": trace["authority"],
        "executable_sha256": memory["executableSha256"],
        "process_peak_working_MiB": round(memory["peakWorkingBytes"] / 2**20, 2),
        "sampled_private_MiB": round(memory["sampledPrivateBytes"] / 2**20, 2),
        "admitted": trace["admitted"], "arrived_end": trace["arrived_end"],
        "off_ground_end": trace["off_ground_end"],
        "admission_ms": round(trace["admission_ns"] / 1e6, 4),
        "control_ms": [round(v / 1e6, 4) for v in trace["control_ns"]],
        "work_at_admission": trace["admission_work"], "work_end": samples[-1]["work"],
        "idle_tick_ms": distribution(t / 1e6 for t in trace["idle_ns"]),
        "rail_tick_ms": distribution(s["tick_ns"] / 1e6 for s in samples),
        "closure_window_ms": distribution(s["tick_ns"] / 1e6 for s in samples[20:56]),
        "tick_count": len(samples), "tick_wall_ms": round(sum(s["tick_ns"] for s in samples)/1e6, 4),
        "drain": trace["drain"],
        "load": {key: distribution(s[key] for s in samples)
                 for key in ("active", "batches", "queued", "transit", "due", "marching", "battles")},
        "worst_tick": {**worst, "work": {k: v - prior[k] for k, v in worst["work"].items()}},
    }


def validate_native(frames, trace):
    check(len(frames) == 900, "incomplete native script")
    tick = 0
    for i, frame in enumerate(frames):
        advance = int((i < 600 and i % 150 >= 90) or 720 <= i < 848)
        check(int(frame["frame"]) == i and int(frame["ticks"]) == advance
              and int(frame["tick_start"]) == tick and int(frame["tick_end"]) == tick + advance,
              f"incorrect native clock at frame {i}")
        tick += advance
        check(int(frame["backlog_ticks"]) == int(frame["accumulator_discard_ns"]) ==
              int(frame["accumulator_ns"]) == 0,
              f"discard or backlog at frame {i}")
        check(int(frame["real_delta_ns"]) == int(frame["virtual_delta_ns"]) == 31_250_000
              and int(frame["requested_ticks_per_second"]) == 32 * advance
              and frame["paused"] == ("false" if advance else "true"),
              f"wrong native driver at frame {i}")
        check(bool(int(frame["admission_ns"])) == (i in (719, 739, 775)), "different event schedule")
        if 720 <= i < 848:
            sample = trace["samples"][i-720]
            check(frame["view"].startswith("Auto - ") and int(frame["battles"]) == sample["battles"]
                  and int(frame["moving"]) == sample["marching"]
                  and abs(float(frame["zoom"]) - 0.85) <= 0.001, f"workload changed at frame {i}")


def native(root, trace):
    count = trace["units"]
    meta = read(root / "run.json")
    check(meta["physicalUnits"] == count and meta["scalability"] and not meta["screenshots"]
          and not meta["renderDiagnostics"], "wrong native workload")
    source, = (root / "manual").glob("ech-timing*.txt")
    text = source.read_text(encoding="utf-8")
    check(text.count('ECH_RAIL_SCALE=Some("1")') == text.count("present_mode=AutoNoVsync") == 2
          and text.count("physical_width: 1920, physical_height: 1080, scale_factor_override: Some(1.0)") == 2,
          "wrong native display or script")
    digests = re.findall(r'^authority_digest=Ok\("([a-f0-9]+)"\)$', text, re.MULTILINE)
    check(digests == trace["authority"] and text.count("debug_assertions=false") == 2
          and text.count(f"units={count}\n") == 2, "native and headless authority disagree")
    frames = rows(source.with_suffix(".csv"))
    for frame, scale in zip(frames, rows(source.with_suffix(".scale.csv")), strict=True):
        check(frame["frame"] == scale["frame"], "misaligned native scale measurements")
        frame.update(scale)
    validate_native(frames, trace)
    capture = Capture(root, meta, digests, frames, rows(source.parent / "memory-timeline.csv"), {})
    return {
        "executable_sha256": meta["executableSha256"], "ticks": int(frames[-1]["tick_end"]),
        "admission_ms": round(int(frames[719]["admission_ns"]) / 1e6, 4),
        "control_ms": [round(int(frames[i]["admission_ns"]) / 1e6, 4) for i in (739, 775)],
        "active": summarize(capture, 720, 848),
        "closure_window": summarize(capture, 740, 776),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("roots", nargs="+", type=Path)
    parser.add_argument("--counts", nargs="+", type=int, default=[1000, 5000, 10000, 20000])
    parser.add_argument("--sim-only", action="store_true")
    args = parser.parse_args()
    for count in args.counts:
        expected = {}
        for run, root in enumerate(args.roots, 1):
            result = {"units": count, "run": run}
            for case in ("clear", "interrupted"):
                directory = root / f"{case}-{count}"
                trace = read(directory / "trace.json")
                validate_sim(trace, count, case == "interrupted")
                result[case] = summary(trace, read(directory / "memory.json"))
                check(trace["authority"] == expected.setdefault(case, trace["authority"]),
                      f"authority mismatch for {case} on repeat")
                check(trace["drain"] == expected.setdefault(f"{case}_drain", trace["drain"]),
                      f"drain mismatch for {case} on repeat")
                work = [{k: v for k, v in s.items() if k != "tick_ns"} for s in trace["samples"]]
                check(work == expected.setdefault(f"{case}_work", work),
                      f"workload mismatch for {case} on repeat")
            check(result["clear"]["authority"][0] == trace["authority"][0]
                  and result["clear"]["authority"][1] != trace["authority"][1],
                  "expected common initial state and distinct closure history")
            if not args.sim_only:
                result["native"] = native(root / f"native-{count}", trace)
            for case in result.keys() & {"clear", "interrupted", "native"}:
                binary = result[case]["executable_sha256"]
                check(binary == expected.setdefault("app" if case == "native" else "sim", binary),
                      f"binary changed in {case}")
            print(json.dumps(result))


if __name__ == "__main__":
    main()
