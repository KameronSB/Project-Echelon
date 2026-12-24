"""Reject incomplete or incomparable rail evidence before scoring it."""
import copy
import unittest

from analyse_rail import validate_native, validate_sim


class RailAnalysisTest(unittest.TestCase):
    def setUp(self):
        self.trace = {
            "debug": False, "units": 1000, "interrupted": True, "authority": ["a"*64, "b"*64],
            "idle_ns": [10]*240, "admitted": 800, "admission_ns": 100, "control_ns": [1, 2],
            "admission_work": {"searches": 80}, "arrived_end": 0, "off_ground_end": 20,
            "drain": {"active_start": 800, "extra_ticks": 2000, "residual": 3,
                      "waiting": {"Queued": 3}, "progress": [{"active": 3, "extra_ticks": 2000}]},
            "samples": [
                {"tick": i+241, "tick_ns": 1000, "active": 800, "queued": 10, "transit": 20,
                 "batches": 80, "battles": 5 if i >= 20 else 0, "marching": 1,
                 "work": {"searches": 80}} for i in range(128)
            ],
        }
        self.frames = []
        tick = 0
        for i in range(900):
            advance = int((i < 600 and i % 150 >= 90) or 720 <= i < 848)
            self.frames.append({
                "frame": i, "tick_start": tick, "tick_end": tick + advance, "ticks": advance,
                "paused": "false" if advance else "true", "requested_ticks_per_second": advance*32,
                "real_delta_ns": 31_250_000, "virtual_delta_ns": 31_250_000, "accumulator_ns": 0,
                "view": "Auto - Regiment",
                "admission_ns": int(i in (719, 739, 775)), "backlog_ticks": 0,
                "accumulator_discard_ns": 0, "moving": 1, "battles": 5 if i >= 740 else 0, "zoom": 0.85,
            })
            tick += advance

    def test_valid(self):
        validate_sim(self.trace, 1000, True)
        validate_native(self.frames, self.trace)

    def test_missing_load_or_invalid_sequence(self):
        for key, value in (("active", 801), ("queued", 0), ("battles", 0), ("transit", 0),
                           ("tick", 1), ("work", {"searches": 0})):
            with self.subTest(key=key), self.assertRaises(ValueError):
                trace = copy.deepcopy(self.trace)
                for sample in trace["samples"]:
                    sample[key] = value
                validate_sim(trace, 1000, True)

    def test_wrong_roster_or_release(self):
        for key, value in (("units", 5000), ("debug", True), ("admitted", 799),
                           ("arrived_end", 1), ("interrupted", False), ("authority", []),
                           ("admission_work", {"searches": 800}), ("off_ground_end", 19)):
            with self.subTest(key=key), self.assertRaises(ValueError):
                validate_sim({**self.trace, key: value}, 1000, True)

    def test_invalid_drain(self):
        for key, value in (("active_start", 799), ("extra_ticks", 19), ("waiting", {}),
                           ("residual", 0), ("progress", [])):
            with self.subTest(key=key), self.assertRaises(ValueError):
                drain = {**self.trace["drain"], key: value}
                validate_sim({**self.trace, "drain": drain}, 1000, True)

    def test_native_different_schedule_or_work(self):
        for key, value in (("ticks", 0), ("frame", 0), ("battles", 1), ("moving", 2),
                           ("zoom", 0.4), ("admission_ns", 10), ("backlog_ticks", 1),
                           ("accumulator_discard_ns", 1), ("paused", "true"),
                           ("requested_ticks_per_second", 16), ("view", "Tactical"),
                           ("virtual_delta_ns", 5)):
            with self.subTest(key=key), self.assertRaises(ValueError):
                frames = self.frames.copy()
                frames[740] = {**frames[740], key: value}
                validate_native(frames, self.trace)
