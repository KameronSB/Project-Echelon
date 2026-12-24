#!/usr/bin/env python3
"""Validate and summarize matching -Scalability output prefixes as JSON Lines.

python tools/analyse_scalability.py before1 after1 --repeat before2 after2
Each prefix identifies directories named <prefix>-1000, ...-5000, ...-10000,
...-20000. A baseline prefix alone is useful for the initial smoke run.
"""
import argparse
from collections import Counter, defaultdict
import csv
from dataclasses import dataclass
import json
import math
from pathlib import Path
import re
from statistics import median

VIEWS = ("strategic", "operational", "tactical", "crowded")
PHASES = [(name, 150*i, 150*i+150) for i, name in enumerate(VIEWS)]
for i, name in enumerate(VIEWS):
    offset = 150 * i
    for part, start, end in (
        ("stationary", 0, 30), ("pan", 30, 60), ("oob", 60, 90), ("running", 90, 150)
    ):
        PHASES.append((f"{name}.{part}", offset + start, offset + end))
PHASES.extend([
    ("selection", 600, 648), ("wheel", 648, 720), ("movement", 720, 784),
    ("dense", 784, 836), ("combat", 836, 900)
])


@dataclass
class Capture:
    root: Path
    meta: dict
    digests: list
    frames: list
    memory: list
    render: dict


def rows(path):
    with path.open(encoding="utf-8-sig", newline="") as stream:
        return list(csv.DictReader(stream))


def load(prefix, count):
    root = Path(f"{prefix}-{count}")
    meta = json.loads((root / "run.json").read_text(encoding="utf-8-sig"))
    if meta.get("screenshots") or any((root / "manual").glob("proof-*.ppm")):
        raise ValueError(f"{root}: screenshot run cannot be scored")
    if not meta["scalability"] or meta["physicalUnits"] != count:
        raise ValueError(f"{root}: wrong script or roster")
    source, = (root / "manual").glob("ech-timing*.txt")
    text = source.read_text(encoding="utf-8")
    digests = re.findall(r'^authority_digest=Ok\("([a-f0-9]+)"\)$', text, re.MULTILINE)
    if (len(digests) != 2 or text.count(f"units={count}\n") != 2
            or text.count("debug_assertions=false") != 2):
        raise ValueError(f"{source}: missing release authority evidence")
    for field in ("camera", "projection", "resolution", "present_mode", "clock", "view_override"):
        ends = re.findall(rf"^{field}=(.+)$", text, re.MULTILINE)
        if len(ends) != 2:
            raise ValueError(f"{source}: missing {field} at start or finish")
        meta[field] = ends
    frames = rows(source.with_suffix(".csv"))
    scale = rows(source.with_suffix(".scale.csv"))
    if len(frames) != 900 or len(scale) != len(frames):
        raise ValueError(f"{source}: incomplete recording")
    elapsed = 0
    for i, (frame, sample) in enumerate(zip(frames, scale)):
        if int(frame["frame"]) != i or int(sample["frame"]) != i:
            raise ValueError(f"{source}: unexpected frame {i}")
        frame.update(sample)
        ticks = int((i < 600 and i % 150 >= 90) or 720 <= i < 784 or i >= 836)
        if (int(frame["ticks"]) != ticks or int(frame["tick_start"]) != elapsed
                or int(frame["tick_end"]) != elapsed + ticks):
            raise ValueError(f"{source}: unexpected tick delivery on frame {i}")
        elapsed += ticks
        if 600 <= i < 720:
            expected = (count // 200 // 2 * 200 + 1 + min(15, (i - 600) // 3) % 10)
            if int(frame["selected"]) != expected:
                raise ValueError(f"{source}: selection changed on frame {i}")
        if "live_entities" in frame and not 0 < int(frame["live_entities"]) <= int(frame["entities"]):
            raise ValueError(f"{source}: invalid live entity count at frame {i}")
        if not frame["view"] or float(frame["zoom"]) <= 0:
            raise ValueError(f"{source}: missing camera evidence on frame {i}")
        if i < 600 and not math.isclose(float(frame["zoom"]), (2.5, .85, .4, 2.5)[i//150], rel_tol=.001):
            raise ValueError(f"{source}: incorrect fixed camera scale on frame {i}")
        if 450 <= i < 600 and frame["level"] != "crowded":
            raise ValueError(f"{source}: missing forced tactical view at {i}")
    zoom = [float(f["zoom"]) for f in frames[648:720]]
    if min(zoom) > .41 or max(zoom) < 2.45 or len(set(zoom)) < 14:
        raise ValueError(f"{source}: wheel script did not sweep the camera range")
    if (int(frames[720]["moving"]) < count * .95 or int(frames[783]["moving"])
            or int(frames[835]["dense_stacks"]) != 48 * (count // 200)
            or int(frames[836]["battles"]) != count // 200):
        raise ValueError(f"{source}: incomplete mass movement, stacks or contact workload")
    render = defaultdict(list)
    if meta["renderDiagnostics"]:
        for row in rows(source.with_suffix(".render.csv")):
            path = row["path"]
            if path.endswith(("/elapsed_cpu", "/elapsed_gpu")):
                render[int(row["frame"])].append((path, float(row["value"])))
    return Capture(root, meta, digests, frames, rows(source.parent / "memory-timeline.csv"), render)


def same_camera(left, right):
    """Require matching rotation and scale, allowing subpixel f32 translation noise."""
    pattern = r"Transform \{ translation: Vec3\(([^,]+), ([^,]+), ([^)]+)\)(, rotation: .+)"
    a, b = re.fullmatch(pattern, left), re.fullmatch(pattern, right)
    if not a or not b or a[4] != b[4]:
        return False
    return all(abs(float(a[i]) - float(b[i])) <= 1e-6 for i in (1, 2, 3))


def compare(a, b):
    for key in ("physicalUnits", "mapSha256", "processor", "logicalProcessors", "renderDiagnostics",
                "projection", "resolution", "present_mode", "clock", "view_override"):
        if a.meta[key] != b.meta[key]:
            raise ValueError(f"{b.root}: {key} differs from {a.root}")
    if a.digests != b.digests:
        raise ValueError(f"{b.root}: authority digests differ from {a.root}")
    for left, right in zip(a.meta["camera"], b.meta["camera"], strict=True):
        if not same_camera(left, right):
            raise ValueError(f"{b.root}: camera differs from {a.root}")
    repeat = a.meta["executableSha256"] == b.meta["executableSha256"]
    for left, right in zip(a.frames, b.frames):
        for key in ("tick_start", "tick_end", "backlog_ticks", "accumulator_discard_ns",
                    "real_delta_ns", "virtual_delta_ns", "paused", "speed", "accumulator_ns",
                    "selected", "moving", "battles", "dense_stacks", "requested_ticks_per_second"):
            if left[key] != right[key]:
                raise ValueError(f"{b.root}: {key} differs at frame {left['frame']}")
        if not math.isclose(float(left["zoom"]), float(right["zoom"]), rel_tol=1e-5):
            raise ValueError(f"{b.root}: camera changed at frame {left['frame']}")
        if repeat or 450 <= int(left["frame"]) < 600:
            if left["visible_counters"] != right["visible_counters"]:
                raise ValueError(f"{b.root}: face count changed at frame {left['frame']}")


def distribution(values):
    ordered = sorted(values)
    return {key: round(ordered[math.ceil(q * len(ordered)) - 1], 4)
            for key, q in (("p50", .5), ("p95", .95), ("p99", .99), ("max", 1))} if ordered else {}


def summarize(data, start, end):
    frames = data.frames[start:end]
    # First-to-First intervals measure the previous frame. As in V1, exclude
    # cross-phase intervals. Command setup in Last is recorded separately.
    times = [int(f["inter_frame_ns"]) / 1e6 for f in frames[1:]]
    if start == 720 and end < 784:
        # Include the terminal arrival interval, still inside the same view.
        times.append(int(data.frames[end]["inter_frame_ns"]) / 1e6)
    low, high = (int(f["unix_ms"]) for f in (frames[0], frames[-1]))
    memory = [s for s in data.memory if low <= int(s["unixMillis"]) <= high]
    if not memory:
        raise ValueError(f"{data.root}: missing process samples at {start}..{end}")
    def peak(key):
        return max(int(f[key]) for f in frames)
    def total(key):
        return sum(int(f[key]) for f in frames)
    render = defaultdict(list)
    for i in range(start, end):
        for key, value in data.render.get(i, []):
            render[key].append(value)
    before = data.frames[max(0, start - 1)]
    return {
        "samples": len(times), "frame_ms": distribution(times),
        "fps": round(1000 * len(times) / sum(times), 3),
        "views": dict(Counter(f["view"] for f in frames)),
        "main_ms": distribution(int(f["schedule_wall_ns"]) / 1e6 for f in frames if not int(f["admission_ns"])),
        "update_ms": distribution(int(f["update_ns"]) / 1e6 for f in frames),
        "post_ms": distribution(int(f["post_update_ns"]) / 1e6 for f in frames),
        "tick_ms": distribution(int(t) / 1e6 for f in frames for t in f["tick_durations_ns"].split(";") if t),
        "render_ms": {path: distribution(values) for path, values in sorted(render.items())},
        "rss_MiB": round(max(int(s["workingBytes"]) for s in memory) / 2**20, 1),
        "private_MiB": round(max(int(s["privateBytes"]) for s in memory) / 2**20, 1),
        "entity_slots_max": peak("entities"), "faces_max": peak("visible_counters"),
        "live_entities_max": peak("live_entities") if "live_entities" in frames[0] else None,
        "roots_added": peak("counter_roots_total") - int(before["counter_roots_total"]),
        "roots_created_total": peak("counter_roots_total"),
        "image_writes": total("counter_uploads"), "image_bytes": total("counter_upload_bytes"),
        "image_clone_bytes": total("counter_clone_bytes"),
        "micro_visits": total("micro_source_visits"),
        "macro_visits": peak("macro_source_visits_total") - int(before["macro_source_visits_total"]),
        "ticks": total("ticks"), "backlog_max": peak("backlog_ticks"),
        "discarded_ns": total("accumulator_discard_ns"),
        "moving_peak": peak("moving"), "battles_peak": peak("battles"),
        "active_movement_frames": sum(int(f["moving"]) > 0 for f in frames),
        "active_battle_frames": sum(int(f["battles"]) > 0 for f in frames),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline")
    parser.add_argument("candidate", nargs="?")
    parser.add_argument("--repeat", nargs=2, action="append", default=[], metavar=("BASE", "CANDIDATE"))
    parser.add_argument("--counts", nargs="+", type=int, default=[1000, 5000, 10000, 20000])
    args = parser.parse_args()
    if args.repeat and not args.candidate:
        parser.error("--repeat requires paired prefixes")
    pairs = [(args.baseline, args.candidate), *args.repeat]
    for count in args.counts:
        trials = defaultdict(list)
        for index, (base, candidate) in enumerate(pairs):
            for side, prefix in (("baseline", base), ("candidate", candidate)):
                if not prefix:
                    continue
                data = load(prefix, count)
                if not index and side == "baseline":
                    reference = data
                else:
                    compare(reference, data)
                if index and trials[side][0].meta["executableSha256"] != data.meta["executableSha256"]:
                    raise ValueError(f"{data.root}: repeated {side} binary changed")
                if index and side == "candidate":
                    compare(trials[side][0], data)
                trials[side].append(data)
                print(json.dumps({
                    "units": count, "side": side, "repeat": index+1,
                    "executable_sha256": data.meta["executableSha256"],
                    "authority": data.digests,
                    "movement_admission_ms": int(data.frames[719]["admission_ns"]) / 1e6,
                    "stack_check_and_attack_admission_ms": int(data.frames[835]["admission_ns"]) / 1e6,
                    "four_unit_stacks": int(data.frames[835]["dense_stacks"]),
                    "ticks": int(data.frames[-1]["tick_end"]),
                    "started_unix_ms": int(data.frames[0]["unix_ms"]),
                }))
        arrival = next(i for i in range(720, 784) if not int(reference.frames[i]["moving"]))
        for phase, start, end in [*PHASES, ("movement.active", 720, arrival + 1)]:
            result = {"units": count, "phase": phase}
            for side, runs in trials.items():
                results = [summarize(run, start, end) for run in runs]
                result[side] = {
                    "runs": results,
                    "median_fps": round(median(r["fps"] for r in results), 3),
                    "median_frame_ms": {k: round(median(r["frame_ms"][k] for r in results), 4)
                                        for k in ("p50", "p95", "p99", "max")},
                }
            if candidate:
                result["fps_ratio"] = round(result["candidate"]["median_fps"] / result["baseline"]["median_fps"], 3)
            print(json.dumps(result))


if __name__ == "__main__":
    main()
