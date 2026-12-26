"""Validate Project Echelon's local Equipment and Production V1 acceptance run.

Run from the repository root with the archived workers and target/ep1 captures
available. See commands.md for the capture setup and required external fixtures.
"""
from pathlib import Path
import json, re, hashlib, csv

r = Path("target/ep1")
ev = Path("docs/evidence/equipment-production-v1")
counts = [1000, 5000, 10000, 20000]


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def log(name):
    raw = (r / (name + ".log")).read_bytes()
    return raw.decode("utf-16" if raw.startswith(b"\xff\xfe") else "utf-8-sig", errors="replace")


def save(name, value):
    (ev / (name + ".json")).write_text(json.dumps(value, indent=2) + "\n", encoding="utf8")


def check_workers():
    rerun = {}
    for measured in load(ev/"headless.json")["matched_workers"]:
        case, count = measured["workload"].lower(), measured["divisions"]
        current = load(r / f"final-{case}-{count}.json")
        assert current["template_revisions"] == 64 and current["equal_final_authority_and_work"]
        for key in current.keys() - {"timings"}:
            assert current[key] == measured[key], (case, count, key)
        rerun[f"{case}-{count*10}"] = {k:current[k] for k in ["deployment_digest","final_digest","template_revisions","outcome"]}
    assert len(rerun) == 16
    return rerun

def check_logs():
    totals = {}
    for key in ("workspace", "workspace-final", "final-tests", "final-replay", "confirmed", "macro", "overview", "guided", "app-opt", "replay", "v21-opt", "v21-transport", "v21-corridor"):
        detail = log(key)
        results = re.findall(r"^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;", detail, re.M)
        assert results and "test result: FAILED" not in detail, key
        totals[key] = dict(zip(("passed", "failed", "ignored"),
                               [sum(map(int, group)) for group in zip(*results)]))
        totals[key]["result_lines"] = len(results)
    for key in ("release-client", "check-final", "clippy-final", "release-workers", "debug", "mapgen", "final-release", "final-check", "final-clippy"):
        assert "Finished " in log(key) and "\nwarning:" not in log(key), key
    codes = (r / "exit-codes.txt").read_text(encoding="utf-16").splitlines()
    required = {"final-check","final-clippy","final-tests","final-corridor","final-replay","final-release"}
    assert {row.split()[0] for row in codes if row.endswith(" 0")} == required
    assert all(row.endswith(" 0") for row in codes)
    runs = {}
    for name in GUIDES + GATES:
        detail = log(name)
        if "guide-" in name:
            assert "smoke PASS" in detail, name
            if "-industry-" in name or "-support-" in name or "-design-" in name:
                assert "observed all" in detail, name
        else:
            assert any(term in detail for term in ("gate PASS", "authority and selection preserved",
                                                  "overview capture: PASS")), name
        runs[name] = [line for line in detail.splitlines() if re.search(
            "guide step|recipients=|initial fronts=|occupants=|Echelon observed|smoke PASS|Echelon (saved|loaded): name=|gate assigned=| admission |"
            "contact at Micro|capture tick=|hold tick=|reassembled tick=|gate PASS|wheel levels=|"
            "overview capture: PASS|box selection|OS release expected|toolbar: .* clicked", line)]
    original = log("native-guide-roles-division")
    assert "browser pointer step 14 unavailable" in original
    assert "industry-line smoke PASS" in log("cargo-run")
    assert "105 states matched" in log("final-replay")
    assert "tick 222" in log("recheck-guide-roles-division")
    traces = {}
    for scenario in ("uncommanded", "hold", "capture-and-hold"):
        file = scenario + "-authority-digests.json"
        digest = sha(r / "candidate-replay" / file)
        assert digest == sha(r / "prior-replay" / file)
        traces[scenario] = digest
    prior, live = [load(r / (name + ".json"))["cases"][0] for name in ("prior", "legacy")]
    assert live["restart"]["checkpoint_read_from_existing_file"]
    assert live["restart"]["exact_continuation_ticks"] == 256
    assert live["restart"]["final_authority_digest"] == prior["restart"]["final_authority_digest"]
    assert live["outcome"] == prior["outcome"]
    binaries = ("base-app", "base-move", "base-replay", "trainer", "candidate-app",
                "candidate-move", "candidate-replay", "debug-client", "industry-desktop")
    hashes = {name: sha(r / (name + ".exe")) for name in binaries}
    assert hashes["candidate-app"] == hashes["industry-desktop"]
    assert hashes["candidate-app"] == sha(Path("target/pca/profile-build/release/ech_app.exe"))
    save("observations", dict(retried={"native-guide-roles-division": "step 14 timeout, unchanged release passed on isolated rerun"}, executable_sha256=hashes, test_results_including_children=totals,
                              legacy_trace_sha256=traces, restart=live["restart"],
                              outcome=live["outcome"], client_runs=runs, integrated_runs=check_workers()))
    print(len(runs), "observed sessions", totals)


def read_scale(label, n):
    folder = r / f"{label}-{n}"
    lines = [json.loads(line) for line in folder.with_suffix(".jsonl").read_text().splitlines()]
    m = lines[0]
    file, = (folder / "manual").glob("ech-timing*.txt")
    flags = [line for line in file.read_text(encoding="utf8").splitlines() if line.startswith(
        ("ECH_SCALE_", "artillery_", "operational_guns", "specialists=", "anti_tank_duties=",
         "engineer_duties=", "air_duties="))]
    work = re.findall(r"(movement_searches|movement_nodes_visited|command_summary_units|command_summary_children): (\d+)",
                      file.read_text(encoding="utf8"))
    assert len(work) == 8 and all(int(v) == 0 for _, v in work[:4])
    m["work"] = {k: int(v) for k, v in work[4:]}
    assert flags.count('ECH_SCALE_REDEPLOY=Some("1")') == 2
    if label.endswith("mix"):
        assert flags.count("ECH_SCALE_ROLES=1") == 2
    else:
        assert flags.count("ECH_SCALE_ARTILLERY=1") == 2
        assert flags.count(f"artillery_battalions={n // 10}") == 2
        assert int([s for s in flags if s.startswith("artillery_pulses=")][-1].split("=")[1]) > 0
    if label.endswith(("support", "repeat")):
        assert flags.count("ECH_SCALE_SUPPORT=1") == flags.count("air_duties=0") == 2
        for field in ("anti_tank_duties", "engineer_duties"):
            assert int([s for s in flags if s.startswith(field + "=")][-1].split("=")[1]) > 0
    md = load(folder / "run.json")
    exe = "base-app" if label.startswith("old") else "candidate-app"
    assert md["executableSha256"] == m["executable_sha256"] == sha(r / (exe + ".exe")).upper()
    m.update(side=exe, capture=folder.name, role_flags=flags, map_sha256=md["mapSha256"],
             co_resident_games=len(md["coResidentGames"]))
    with (folder / "manual/memory-timeline.csv").open(encoding="utf-8-sig") as file:
        m["peak_sampled_MiB"] = round(max(int(x["workingBytes"]) for x in csv.DictReader(file)
                                          if x["workingBytes"]) / 2**20, 1)
    phases = "strategic operational tactical crowded wheel selection movement movement.active dense combat".split()
    m["phases"] = {x["phase"]: x["baseline"]["runs"][0] for x in lines[1:] if x["phase"] in phases}
    assert m["ticks"] == 368 and len(m["phases"]) == len(phases)
    assert m["four_unit_stacks"] == n // 200 * 48
    assert m["phases"]["combat"]["battles_peak"] == n // 200
    assert not any(x["discarded_ns"] or x["backlog_max"] for x in m["phases"].values())
    csv_file, = [p for p in (folder / "manual").glob("ech-timing*.csv") if "scale" not in p.name]
    with csv_file.open(encoding="utf-8-sig") as file:
        rows = list(csv.DictReader(file))
    assert len(rows) == 900
    active = range(720, 720 + m["phases"]["movement.active"]["samples"])
    largest = max(active, key=lambda i: int(rows[i + 1]["inter_frame_ns"]))
    costs = {"batch_ns": 1e6, "update_ns": 1e6, "post_update_ns": 1e6, "schedule_wall_ns": 1e6,
             "micro_update_us": 1e3, "macro_update_us": 1e3, "formation_projection_us": 1e3}
    def measure(i):
        return {key.rsplit("_", 1)[0]: int(rows[i][key]) / scale for key, scale in costs.items()}
    m["movement_ms"] = dict(slowest_frame=largest, slowest=measure(largest),
                            mean={key: round(sum(measure(i)[key] for i in active) / len(active), 4)
                                  for key in measure(largest)})
    return m


def check_scale():
    matrix = {label: {n: read_scale(label, n) for n in counts}
              for label in ("oldsupport", "support", "oldrepeat", "repeat")}
    for label in ("support","repeat"):
        for n in counts:
            a, b = matrix["old" + label][n], matrix[label][n]
            for field in ("authority", "role_flags", "map_sha256", "ticks", "four_unit_stacks"):
                assert a[field] == b[field], (label, n, field)
            assert a["work"] == b["work"], (label, n, "movement and command work")
            for phase, first in a["phases"].items():
                second = b["phases"][phase]
                for metric in ("views", "macro_visits", "micro_visits", "roots_added",
                               "ticks", "battles_peak", "faces_max"):
                    assert first[metric] == second[metric], (label, n, phase, metric)
    for label in ("oldsupport","support","oldrepeat","repeat"):
        for n in counts:
            assert matrix[label][n]["authority"] == matrix["oldsupport"][n]["authority"]
            # Image traffic reflects the presentation cache. Report differences
            # separately instead of using upload counts as simulation inputs.
            p = matrix[label][n]["phases"]
            print(label,n,"wheel writes",p["wheel"]["image_writes"],"movement writes",p["movement"]["image_writes"])
    save("native", matrix)
    print("Verified", len(matrix) * len(counts), "render trials")


GUIDES = [
    "native-guide-industry-line",
    "native-guide-industry-factories",
    "native-guide-industry-switch",
    "native-guide-industry-steel",
    "native-guide-industry-guns",
    "native-guide-industry-infantry",
    "native-guide-industry-army",
    "native-guide-industry-company",
    "native-guide-industry-ai",
    "native-guide-industry-reload",
    "old-guide-design-allocation",
    "old-guide-design-fire",
    "old-guide-design-marker",
    "old-guide-design-halt",
    "old-guide-design-reload",

    "native-guide-design-regiment",
    "native-guide-design-division",
    "native-guide-design-guns",
    "native-guide-design-compare",
    "native-guide-design-allocation",
    "native-guide-design-brigade",
    "native-guide-design-reload",
    "native-guide-design-fire",
    "native-guide-design-halt",
    "native-guide-design-marker",
    "native-guide-support-at",
    "native-guide-support-armour",
    "native-guide-support-aa",
    "native-guide-support-division",
    "native-guide-support-defence",
    "native-guide-support-crossing",
    "native-guide-support-loan",
    "native-guide-support-reload",
    "native-guide-support-transport",
    "native-guide-fire-reserve",
    "native-guide-fire-organisation",
    "native-guide-fire-compare",
    "native-guide-fire-classes",
    "native-guide-fire-range",
    "native-guide-fire-regiment",
    "native-guide-fire-ammo",
    "native-guide-fire-heavy",
    "native-guide-fire-ai",
    "native-guide-fire-reload",
    "recheck-guide-roles-division",
    "native-guide-roles-loan",
    "native-guide-roles-transfer",
    "native-guide-roles-transport",
    "native-guide-roles-mobility",
    "native-guide-roles-terrain",
    "native-guide-roles-recon",
    "native-guide-roles-armour",
    "native-guide-redeploy-compare",
    "native-guide-redeploy-division",
    "native-guide-redeploy-army",
    "native-guide-redeploy-front",
    "native-guide-redeploy-redirect",
    "native-guide-redeploy-recover",
    "native-guide-redeploy-interrupt",
    "native-guide-redeploy-group",
    "native-guide-v12-loan",
    "native-guide-march-direct",
    "native-guide-v12-defended",
    "old-guide-fire-compare",
    "old-guide-support-reload",
    "old-guide-redeploy-division",
]
GATES = [
    "gates-A-assigned",
    "gates-B-assigned",
    "gates-A-unassigned",
    "gates-B-unassigned",
    "gates-A-stacked",
    "gates-B-stacked",
    "gates-A-selection",
    "gates-B-selection",
    "gates-A-redeploy",
    "gates-B-redeploy",
    "gates-wheelA",
    "gates-wheelB",
    "gates-italy",
]

if __name__ == "__main__":
    check_logs()
    check_scale()
