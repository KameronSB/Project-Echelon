#!/usr/bin/env python3
"""Summarize fixed room captures and assert matched workload digests/ticks."""
import argparse
import csv
import math
import pathlib
import re
import statistics


def quantiles(values):
    ordered = sorted(values)
    if not ordered:
        return '-'
    def rank(p):
        return ordered[max(0, math.ceil(p * len(ordered)) - 1)]
    return '/'.join(f'{v:.3f}' for v in (statistics.median(ordered), rank(.95), rank(.99), ordered[-1]))


def read_capture(case):
    capture, = [p for p in case.glob('ech-timing-*.csv') if not p.name.endswith('.render.csv')]
    with capture.open(newline='') as stream:
        rows = list(csv.DictReader(stream))
    return capture, rows


def render_summary(capture):
    path = capture.with_suffix('.render.csv')
    if not path.exists():
        return
    values = {}
    with path.open(newline='') as stream:
        for row in csv.DictReader(stream):
            name = row['path']
            time_sample = name.endswith(('/elapsed_gpu', '/elapsed_cpu'))
            pipeline_sample = name.startswith(('render/ui/', 'render/main_opaque_pass_3d/', 'render/main_transparent_pass_3d/')) and name.endswith(('/vertex_shader_invocations', '/clipper_primitives_out', '/fragment_shader_invocations'))
            if time_sample or pipeline_sample:
                values.setdefault(name, []).append(float(row['value']))
    for name, samples in sorted(values.items()):
        time_sample = name.endswith(('/elapsed_gpu', '/elapsed_cpu'))
        if not time_sample or statistics.median(samples) >= .050 or name.startswith('render/ui/'):
            print(f'  {name}: {quantiles(samples)}{" ms" if time_sample else " invocations/primitives"}')


def battle_memory(directory, scenes):
    """Compare interior windows after the one-second post-capture settling period."""
    timeline = directory / 'memory-timeline.csv'
    if not timeline.exists():
        return
    with timeline.open(encoding='utf-8-sig', newline='') as stream:
        samples = list(csv.DictReader(stream))
    with (directory / 'capture-times.csv').open(encoding='utf-8-sig', newline='') as stream:
        markers = {row['scene']: int(row['elapsedMilliseconds']) for row in csv.DictReader(stream)}
    if set(markers) != set(scenes):
        raise ValueError(f'{directory} has incomplete battle timing markers')
    for scene, marker in sorted(markers.items()):
        for column in ('workingBytes', 'privateBytes'):
            def window(start):
                values = [int(row[column]) / 2**20 for row in samples
                          if start <= int(row['elapsedMilliseconds']) - marker < start + 1000]
                if len(values) < 5:
                    raise ValueError(f'{scene} has too few process samples at {start} ms')
                return statistics.median(values)
            early, late = window(1500), window(4500)
            print(f'memory {scene} {column} MiB {early:.2f} -> {late:.2f} ({late-early:+.2f})')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('runs', type=pathlib.Path, nargs='+')
    args = parser.parse_args()
    checks = {}
    for run in args.runs:
        print(f'\n## {run.name}')
        for case in ('manual','milan','dual'):
            case_path = run / case
            if not case_path.exists():
                continue
            capture, rows = read_capture(case_path)
            metadata = capture.with_suffix('.txt').read_text(encoding='utf-8')
            digests = re.findall(r'authority_digest=Ok\("([0-9a-f]+)"\)', metadata)
            if len(rows) != 600 or [int(row['frame']) for row in rows] != list(range(600)) or len(digests) != 2:
                raise ValueError(f'{capture} has incomplete fixed workload')
            ticks = sum(int(row['ticks']) for row in rows)
            if ticks != 240:
                raise ValueError(f'{capture} delivered {ticks} ticks, expected 240')
            checkpoint = (digests, ticks, rows[-1]['tick_end'])
            comparison = 'recorded checkpoint' if case not in checks else 'matched previous checkpoint'
            if case in checks and checks[case] != checkpoint:
                raise ValueError(f'{capture} authority differs from reference capture')
            checks[case] = checkpoint
            print(f'{case}, {comparison}, {ticks} ticks, final {digests[-1]}')
            print('phase | inter-frame ms | main schedule ms | update ms | post update ms | tick ms | macro us sum | micro us sum | micro projection ms | formation projection ms | micro source visits | pixel uploads | pixel MiB | cloned MiB | ticks')
            for name, lower, upper in [('idle', 1, 120), ('pan',120,240),('browser',240,360),('running',360,600)]:
                phase = rows[lower:upper]
                def timing(key):
                    return quantiles([int(row[key]) / 1e6 for row in phase])
                tick_times = [int(ns) / 1e6 for row in phase for ns in row['tick_durations_ns'].split(';') if ns]
                def total(key):
                    return sum(int(row[key]) for row in phase)
                copied = sum(int(row.get("counter_clone_bytes", row["counter_upload_bytes"])) for row in phase)
                micro_projection = quantiles([int(row['micro_projection_us']) / 1000 for row in phase])
                formation_projection = quantiles([int(row['formation_projection_us']) / 1000 for row in phase])
                print(f'{name} | {timing("inter_frame_ns")} | {timing("schedule_wall_ns")} | {timing("update_ns")} | {timing("post_update_ns")} | {quantiles(tick_times)} | {total("macro_update_us")} | {total("micro_update_us")} | {micro_projection} | {formation_projection} | {total("micro_source_visits")} | {total("counter_uploads")} | {total("counter_upload_bytes") / 2**20:.3f} | {copied / 2**20:.3f} | {total("ticks")}')
            render_summary(capture)
        battle = run / 'battle' / 'frames.csv'
        if battle.exists():
            with battle.open(newline='') as stream:
                groups = {}
                for row in csv.DictReader(stream):
                    groups.setdefault(row['case'], []).append(row)
            with (battle.parent / 'summary.csv').open(newline='') as stream:
                summary = list(csv.DictReader(stream))
                assert len(summary) == len(groups) == 6 and all(row['authoritative_equal'] == 'true' and row['ticks'] == '5' for row in summary)
            battle_memory(battle.parent, groups)
            for case, rows in groups.items():
                print(f'battle {case}: frame {quantiles([float(row["frame_ms"]) for row in rows])}; update {quantiles([float(row["update_ms"]) for row in rows])}; post-update {quantiles([float(row["post_update_ms"]) for row in rows])} ms')


if __name__ == '__main__':
    main()
