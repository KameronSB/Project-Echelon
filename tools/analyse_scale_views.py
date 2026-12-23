"""Compare matched -ScaleViews runs. Inputs are output directory prefixes."""
import argparse
import csv
import json
import math
import re
from pathlib import Path

VIEWS = ("strategic", "operational", "tactical", "crowded")


def rows(path):
    with path.open(encoding="utf-8-sig", newline="") as stream:
        return list(csv.DictReader(stream))


def load(prefix, count):
    root = Path(f"{prefix}-{count}")
    meta = json.loads((root / "run.json").read_text(encoding="utf-8-sig"))
    if not meta["scaleViews"] or meta["physicalUnits"] != count:
        raise ValueError(f"{root}: scale or count mismatch")
    source, = (root / "manual").glob("ech-timing*.txt")
    report = source.read_text(encoding="utf-8")
    digests = re.findall(r"^authority_digest=Ok\((.*)\)$", report, re.MULTILINE)
    if len(digests) != 2 or f"units={count}\n" not in report:
        raise ValueError(f"{source}: missing state evidence")
    frames = rows(source.with_suffix(".csv"))
    if len(frames) != 600:
        raise ValueError(f"{source}: incomplete recording")
    for i, frame in enumerate(frames):
        if int(frame["frame"]) != i or frame["level"] != VIEWS[i // 150]:
            raise ValueError(f"{source}: unexpected view at frame {i}: {frame['level']}")
        if int(frame["ticks"]) != int(i % 150 >= 90):
            raise ValueError(f"{source}: unexpected tick delivery at frame {i}")
    return frames, rows(source.parent / "memory-timeline.csv"), digests


def summarize(capture, block):
    frames, memory, _ = capture
    view = frames[block * 150:(block + 1) * 150]
    start, end = int(view[0]["unix_ms"]), int(view[-1]["unix_ms"])
    samples = [m for m in memory if start <= int(m["unixMillis"]) <= end]
    if not samples:
        raise ValueError("No synchronized process samples")
    # Begin-frame intervals belong to the preceding frame. Exclude cross-view
    # intervals symmetrically, including the final frame with no successor.
    times = sorted(int(f["inter_frame_ns"]) / 1e6 for f in view[1:])
    quantiles = [times[math.ceil(q * len(times)) - 1] for q in (.5, .95, .99, 1)]
    return {
        **{key: round(value, 3) for key, value in zip(
            ("p50_ms", "p95_ms", "p99_ms", "max_ms"), quantiles)},
        "fps": round(1000 * len(times) / sum(times), 2),
        "rss_MiB": round(max(int(m["workingBytes"]) for m in samples) / 2**20, 1),
        "private_MiB": round(max(int(m["privateBytes"]) for m in samples) / 2**20, 1),
        "entities_max": max(int(f["entities"]) for f in view),
        "counters_max": max(int(f["visible_counters"]) for f in view),
        "unit_visits": sum(int(f["micro_source_visits"]) for f in view),
        "ticks": sum(int(f["ticks"]) for f in view),
        "backlog_max": max(int(f["backlog_ticks"]) for f in view),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline")
    parser.add_argument("candidate", nargs="?")
    parser.add_argument("--counts", nargs="+", type=int, default=[1000, 5000, 10000, 20000])
    args = parser.parse_args()
    for count in args.counts:
        before = load(args.baseline, count)
        after = load(args.candidate, count) if args.candidate else None
        if after:
            if before[2] != after[2]:
                raise ValueError(f"{count} units: authority digests differ")
            for left, right in zip(before[0], after[0]):
                for key in ("visible_counters", "tick_start", "tick_end", "backlog_ticks"):
                    if left[key] != right[key]:
                        raise ValueError(f"{count} units: {key} differs at frame {left['frame']}")
        for block, level in enumerate(VIEWS):
            result = {"units": count, "level": level, "baseline": summarize(before, block)}
            if after:
                result["candidate"] = summarize(after, block)
                result["p50_gain_pct"] = round(100 * (
                    1 - result["candidate"]["p50_ms"] / result["baseline"]["p50_ms"]), 1)
            print(json.dumps(result))


if __name__ == "__main__":
    main()
