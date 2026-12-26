"""Measure the retained UI and count Rust allocation requests in a second worker.

Run from the workspace root. Only a disposable copy of ech_app is instrumented.
"""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import uuid


# The production workspace forbids unsafe Rust. This stand-alone worker links
# the same compiled dependencies. It delegates every pointer and layout to System.
COUNTER = """
mod requests {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static CALLS: AtomicU64 = AtomicU64::new(0);
    static BYTES: AtomicU64 = AtomicU64::new(0);
    pub fn totals() -> (u64, u64) { (CALLS.load(Relaxed), BYTES.load(Relaxed)) }
    fn record(size: usize) {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(size as u64, Relaxed);
    }
    #[global_allocator]
    static ALLOCATOR: Count = Count;
    struct Count;
    unsafe impl GlobalAlloc for Count {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            record(l.size());
            unsafe { System.alloc(l) }
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            record(l.size());
            unsafe { System.alloc_zeroed(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { System.dealloc(p,l) } }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
            record(size);
            unsafe { System.realloc(p,l,size) }
        }
    }
}
use requests::totals as allocation_totals;
"""


def workers(target, scratch):
    build = subprocess.run([
        "cargo", "test", "-p", "ech_app", "--release", "--no-run", "--locked",
        "--offline", "-j2", "--target-dir", target, "--message-format=json",
    ], stdout=subprocess.PIPE, encoding="utf8")
    messages = [json.loads(line) for line in build.stdout.splitlines()]
    for msg in messages:
        if msg["reason"] == "compiler-message":
            print(msg["message"]["rendered"])
    build.check_returncode()
    app = Path("crates/ech_app")
    shutil.copytree(app / "src", scratch / app / "src")
    shutil.copytree("assets/fonts", scratch / "assets/fonts")
    fixture = Path("crates/ech_sim/examples/support/personnel_fixture.rs")
    (scratch / fixture.parent).mkdir(parents=True)
    shutil.copyfile(fixture, scratch / fixture)
    probe = scratch / app / "src/ux_measurements.rs"
    code = probe.read_text(encoding="utf8")
    stub = "fn allocation_totals() -> (u64, u64) {\n    (0, 0)\n}"
    if code.count(stub) != 1:
        raise ValueError("Missing measurement stub")
    probe.write_text(code.replace(stub, COUNTER), encoding="utf8")

    args = ["rustc", "--edition=2024", "--test", "-C", "opt-level=3", "-C", "codegen-units=2",
            "-L", f"dependency={target / 'release/deps'}"]
    for msg in messages:
        if msg["reason"] == "build-script-executed":
            for path in msg["linked_paths"]:
                args += ["-L", path]
        elif msg["reason"] == "compiler-artifact":
            name = msg["target"]["name"]
            if name == "ech_app" and msg["executable"]:
                timed = Path(msg["executable"])
            if name in ("ech_core", "ech_sim", "bevy", "blake3", "accesskit"):
                for f in msg["filenames"]:
                    if f.endswith(".rlib"):
                        args += ["--extern", f"{name}={f}"]
    counted = scratch / "counted.exe"
    subprocess.run([*args, probe.with_name("main.rs"), "-o", counted], check=True,
                   env=dict(os.environ, CARGO_MANIFEST_DIR=str(app.resolve())))
    return timed, counted


def run(executable):
    # PeakWorkingSetSize is the third field of Windows PROCESS_MEMORY_COUNTERS.
    with subprocess.Popen([
        executable, "ux_measurements::retained_panel_measurement",
        "--exact", "--ignored", "--nocapture", "--test-threads=1",
    ], stdout=subprocess.PIPE, encoding="utf8") as proc:
        output, _ = proc.communicate()
        if proc.returncode:
            raise RuntimeError(output)
        counters = (ctypes.c_size_t * 10)()
        size = ctypes.sizeof(counters)
        if not ctypes.windll.psapi.GetProcessMemoryInfo(
                ctypes.c_void_p(int(proc._handle)), counters, size):
            raise ctypes.WinError()
        peak = counters[1]
    rows = {}
    for line in output.splitlines():
        if "UX " not in line:
            continue
        fields = dict(x.split("=") for x in line.split("UX ", 1)[1].split())
        if "large" in fields:
            case = "large" if fields["large"] == "true" else "small"
            rows[case] = {"digest": fields["digest"], "phases": {}}
        else:
            phase = fields.pop("phase")
            rows[case]["phases"][phase] = {k: int(v) for k, v in fields.items()}
    if not peak or set(rows) != {"large", "small"}:
        raise ValueError(output)
    return rows, peak


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target_dir", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if os.name != "nt" or ctypes.sizeof(ctypes.c_size_t) != 8:
        parser.error("Process memory recording requires 64-bit Windows")
    target = args.target_dir.resolve()
    target.mkdir(exist_ok=True, parents=True)
    scratch = target / f"ux-worker-{uuid.uuid4().hex[:10]}"
    scratch.mkdir()
    try:
        timed, counter = workers(target, scratch)
        results, peak = run(timed)
        allocations, _ = run(counter)
        for case, item in results.items():
            measured = allocations[case]
            if (item["digest"] != measured["digest"]
                    or item["phases"].keys() != measured["phases"].keys()):
                raise ValueError("Different cases or authority")
            for phase, row in item["phases"].items():
                stats = measured["phases"][phase]
                if any(row[k] != stats[k] for k in ("n", "entities")):
                    raise ValueError(f"{case} {phase} workload differs")
                for k in ("calls", "bytes"):
                    row[k] = stats[k]
                row["updates_per_second"] = round(row["n"] * 1e9 / row["total_ns"], 1)
            if not item["phases"]["production_open"]["calls"]:
                raise ValueError("Inactive allocation counter")
        report = {
            "peak_working_set_bytes": peak,
            "workers_sha256": {
                k: hashlib.sha256(path.read_bytes()).hexdigest()
                for k, path in [("timed", timed), ("counted", counter)]
            },
            "cases": results,
        }
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf8", newline="\n")
    except BaseException:
        print(f"Kept worker for diagnostics at {scratch}")
        raise
    if scratch.resolve().parent == target:
        shutil.rmtree(scratch)


if __name__ == "__main__":
    main()
