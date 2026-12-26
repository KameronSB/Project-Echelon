"""Rebuild the Project Echelon V1.1 acceptance records after commands.md."""
import csv
import hashlib
import json
import math
import re
from pathlib import Path

r = Path("target/ux11")
ev = Path("docs/evidence/production-formation-ux-v1-1")
prior = ev.parent / "equipment-production-v1"
lessons = "ux-production ux-factories ux-switch ux-shortage ux-library ux-infantry ux-guns ux-support ux-brigade ux-reload ux-orders ux-country-b".split()
regressions = "industry-line industry-factories industry-switch industry-steel industry-guns industry-infantry industry-army industry-company industry-ai industry-reload design-regiment design-division design-guns design-compare design-allocation design-brigade design-reload design-fire design-halt design-marker roles-transfer v12-loan march-direct redeploy-division".split()


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def save(name, value):
    (ev / (name + ".json")).write_text(json.dumps(value, indent=2) + "\n", encoding="utf8", newline="\n")


def log(name):
    raw = (r / (name + ".log")).read_bytes()
    return raw.decode("utf-16" if raw.startswith(b"\xff\xfe") else "utf-8-sig", errors="replace")


def tests():
    counts = {}
    for name in ("ship-tests", "accepted-macro", "accepted-overview", "accepted-app-opt",
                 "final-replay", "v21-opt", "v21-transport", "v21-corridor"):
        detail = log(name)
        # Replay tests can spawn nested test processes. Count each Cargo
        # target's closing summary once, without also counting its children.
        targets = re.split(r"^ *Running ", detail, flags=re.M)[1:]
        pattern = r"^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;"
        results = [re.findall(pattern, target, re.M)[-1] for target in targets]
        assert results and "test result: FAILED" not in detail, name
        counts[name] = dict(zip(("passed", "failed", "ignored"), [sum(map(int, g)) for g in zip(*results)]))
    for name in ("ship-check", "ship-clippy", "release-accepted", "release-workers", "final-mapgen"):
        assert "Finished " in log(name) and "\nwarning:" not in log(name), name
    assert log("final-replay").count("105 states matched") == 2
    assert "49 legacy and 49 designer states matched" in log("final-replay")
    assert "ux-factories smoke PASS" in log("cargo-run")
    for key in ("production_owns_escape_over_assignment_search",
                "workspace_pause_is_display_only_and_restores_the_running_clock",
                "search_and_card_copy_preserve_history_and_cancel_keeps_the_draft"):
        assert key + " ... ok" in log("ship-tests")
    return counts


def guide(name, width=1920):
    details = log(name)
    assert "smoke PASS" in details and "panicked at" not in details, name
    if "-ux-" in name or "-industry-" in name or "-design-" in name:
        assert "observed all" in details, name
        with (r / name / "05-complete.ppm").open("rb") as f:
            assert f.readline() == b"P6\n" and f.readline() == f"{width} {width*9//16}\n".encode(), name
    return [line.removeprefix("Project Echelon ") for line in details.splitlines()
            if re.search(r"Echelon observed|Echelon (?:saved|loaded): name=|smoke PASS", line)]


def clients():
    runs = {}
    for key in lessons + regressions:
        name = "native-guide-" + key
        if key != "design-halt":
            runs[name] = guide(name)
    for key in lessons + ["design-halt", "design-fire", "design-marker"]:
        name = "accept-guide-" + key
        runs[name] = guide(name)
    for width in (1280, 1920, 2560):
        for scale in ("1", "1.25"):
            if (width, scale) != (1920, "1"):
                for prefix in ("w", "confirm"):
                    for key in ("guns", "factories", "reload"):
                        name = f"{prefix}{width}-{scale}-guide-ux-{key}"
                        runs[name] = guide(name, width)
    for country in "AB":
        name = f"zoom-wheel{country}"
        assert "authority and selection preserved" in log(name)
        runs[name] = [s for s in log(name).splitlines() if "wheel levels=" in s]
    return runs


def replay():
    results = {}
    for scenario in ("uncommanded", "hold", "capture-and-hold"):
        name = scenario + "-authority-digests.json"
        results[scenario] = sha(r / "prior-replay" / name)
        assert results[scenario] == sha(r / "candidate-replay" / name)
    base, new = [read(r / (name + ".json"))["cases"][0] for name in ("prior", "legacy")]
    assert new["restart"]["checkpoint_read_from_existing_file"]
    assert new["restart"]["exact_continuation_ticks"] == 256
    assert new["restart"]["final_authority_digest"] == base["restart"]["final_authority_digest"]
    assert new["outcome"] == base["outcome"]
    workers = {}
    for ref in read(prior / "headless.json")["matched_workers"]:
        if ref["divisions"] != 2000:
            continue
        case = ref["workload"].lower()
        measured = read(r / f"final-{case}-2000.json")
        assert measured["equal_final_authority_and_work"] and measured["units"] == 20_000
        for key in measured.keys() - {"timings"}:
            assert measured[key] == ref[key], (case, key)
        workers[case] = {k: measured[k] for k in ("deployment_digest", "final_digest", "timings")}
    assert len(workers) == 4
    return dict(trace_sha256=results, restart=new["restart"], workers=workers)


def frames():
    data = {}
    for lesson, phases in [("factories", {0:"closed", 1:"production"}),
                           ("guns", {0:"closed_again", 1:"library", 13:"designer"})]:
        name = "profile-guide-ux-" + lesson
        guide(name)
        peak = int((r / (name + ".rss")).read_text())
        for i, label in phases.items():
            values = sorted(int(x) for x in (r/name/f"frame-ns-{i}.txt").read_text().splitlines())
            assert len(values) == 200 and min(values) > 0 and peak > 0
            data[label] = dict(n=len(values), fps=round(len(values)*1e9/sum(values), 2),
                               session_peak_MiB=round(peak / 2**20, 1),
                               frame_ms={key:round(values[math.ceil(p*len(values))-1]/1e6, 4)
                                         for key, p in zip(("p50","p95","p99","max"),(.5,.95,.99,1))})
    return data


def scale(label, exe):
    folder = r / f"{label}-20000"
    summary, *phases = [json.loads(s) for s in folder.with_suffix(".jsonl").read_text().splitlines()]
    assert summary["executable_sha256"] == sha(r / (exe + ".exe")).upper()
    assert summary["ticks"] == 368 and summary["four_unit_stacks"] == 4800
    summary["map"] = read(folder / "run.json")["mapSha256"]
    details, = (folder / "manual").glob("ech-timing*.txt")
    raw = details.read_text(encoding="utf8")
    assert raw.count("ECH_SCALE_SUPPORT=1") == raw.count('ECH_SCALE_REDEPLOY=Some("1")') == 2
    work = re.findall(r"(movement_searches|movement_nodes_visited|command_summary_units|command_summary_children): (\d+)", raw)
    assert len(work) == 8
    summary["work"] = {k:int(v) for k,v in work[4:]}
    summary["phases"] = {p["phase"]: p["baseline"]["runs"][0] for p in phases
                         if p["phase"] in ("movement.active", "combat", "wheel", "strategic", "movement")}
    assert len(summary["phases"]) == 5
    assert all(not p["discarded_ns"] and not p["backlog_max"] for p in summary["phases"].values())
    samples = summary["phases"]["movement.active"]["samples"]
    csv_file, = [p for p in (folder / "manual").glob("ech-timing*.csv") if "scale" not in p.name]
    with csv_file.open(encoding="utf-8-sig") as f:
        rows = list(csv.DictReader(f))
    assert len(rows) == 900
    active = rows[720:720+samples]
    costs = {"batch_ns":1e6, "update_ns":1e6, "post_update_ns":1e6,
             "micro_update_us":1e3, "macro_update_us":1e3, "formation_projection_us":1e3}
    summary["active_mean_ms"] = {k:round(sum(int(row[k]) for row in active)/div/samples,4)
                                 for k,div in costs.items()}
    with (folder/"manual/memory-timeline.csv").open(encoding="utf-8-sig") as f:
        summary["peak_MiB"] = round(max(int(x["workingBytes"]) for x in csv.DictReader(f)
                                         if x["workingBytes"])/2**20, 1)
    return summary


def paired():
    before, after = scale("baseline","base-app"), scale("candidate","accepted")
    for field in ("map","authority","ticks","work","four_unit_stacks"):
        assert before[field] == after[field], field
    for phase, values in before["phases"].items():
        for field in ("views","macro_visits","micro_visits","ticks","battles_peak","faces_max"):
            assert values[field] == after["phases"][phase][field], (phase,field)
    for case in ("small", "large"):
        a,b = [read(ev/f"retained-{k}.json")["cases"][case] for k in ("before","after")]
        assert a["digest"] == b["digest"]
    return dict(before=before, after=after)


if __name__ == "__main__":
    executable_sha256 = {k:sha(r/(k+".exe")) for k in ("base-app", "review-client", "accepted", "zoom-client")}
    save("observations", dict(executable_sha256=executable_sha256, tests=tests(), replay=replay(),
                              clients=clients(), frames=frames(), movement=paired()))
    print("Project Echelon acceptance records verified")
