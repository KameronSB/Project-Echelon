#!/usr/bin/env python3
"""Build a release worker from the production local-presence algorithm itself.

The benchmark extracts the implementation between its named function boundaries;
its coordinate and unit types link to the same release workspace libraries.
No alternative implementation is used in timed runs.
"""
import argparse
import pathlib
import subprocess


WORKER = r'''
use ech_core::MicroHexCoord;
use ech_sim::UnitId;
use std::{collections::{BTreeMap, BTreeSet}, hint::black_box, time::Instant};

fn main() {
    let mut cases = Vec::new();
    for count in [1_000, 5_000, 10_000, 20_000] {
        // Independent local owner rosters, each with 100 physical Battalions
        // spread over 25 distinct cells. Each fixture uses the same group shape.
        let mut owners = Vec::new();
        for owner in 0..count / 100 {
            let mut cells = BTreeMap::<_, Vec<_>>::new();
            for unit in 0..100 {
                let cell = unit / 4;
                cells.entry(MicroHexCoord::new(owner * 10 + cell % 5, cell / 5))
                    .or_default().push(UnitId::new((owner * 100 + unit + 1) as u32));
            }
            owners.push(cells);
        }
        cases.push((format!("distributed-{count}"), owners));
    }
    // One dispersed effective command or unassigned presence. The retained
    // grouping cannot combine cells at this spacing; every seed is eligible.
    for count in [250, 500, 1_000] {
        let cells = (0..count).map(|i| {
            (MicroHexCoord::new((i % 40) * 4 - 80, (i / 40) * 4), vec![UnitId::new((i + 1) as u32)])
        }).collect();
        cases.push((format!("dispersed-{count}"), vec![cells]));
    }
    println!("case,repeat,units,cells,components,elapsed_ns,output_digest");
    for (name, owners) in cases {
        let cells: usize = owners.iter().map(BTreeMap::len).sum();
        let units: usize = owners.iter().flat_map(BTreeMap::values).map(Vec::len).sum();
        for repeat in 0..3 {
            let start = Instant::now();
            let groups: Vec<_> = owners.iter().map(|cells| bounded_local_presences(black_box(cells))).collect();
            let elapsed = start.elapsed().as_nanos();
            let components: usize = groups.iter().map(Vec::len).sum();
            let mut digest = 0xcbf29ce484222325u64;
            let mut hash = |v: u64| { digest ^= v; digest = digest.wrapping_mul(0x100000001b3); };
            for owner in &groups {
                hash(owner.len() as u64);
                for component in owner {
                    hash(component.len() as u64);
                    for (coordinate, ids) in component {
                        hash(coordinate.q() as u64); hash(coordinate.r() as u64);
                        hash(ids.len() as u64);
                        for id in ids { hash(id.value() as u64); }
                    }
                }
            }
            println!("{name},{repeat},{units},{cells},{components},{elapsed},{digest:016x}");
        }
    }
}
'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=pathlib.Path, help='production macro_units.rs')
    parser.add_argument('release_deps', type=pathlib.Path)
    parser.add_argument('output', type=pathlib.Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    text = args.source.read_text(encoding='utf-8')
    start = text.index('fn bounded_local_presences(')
    end = text.index('\nfn aggregate_local_formations(', start)
    source = args.output / 'local_presence_worker.rs'
    source.write_text(text[start:end] + '\n' + WORKER, encoding='utf-8')
    executable = args.output / 'local_presence_worker.exe'
    command = ['rustc', '+1.98.0', '--edition=2024', '-C', 'opt-level=3', str(source), '-o', str(executable), '-L', f'dependency={args.release_deps}']
    for name in ('ech_core', 'ech_sim'):
        library = max(args.release_deps.glob(f'lib{name}-*.rlib'), key=lambda p: p.stat().st_mtime)
        command.extend(['--extern', f'{name}={library}'])
    subprocess.run(command, check=True)


if __name__ == '__main__':
    main()
