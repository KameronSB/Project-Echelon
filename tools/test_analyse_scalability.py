"""Regression checks for the paired native release comparison."""
from copy import deepcopy
from pathlib import Path
import unittest

from analyse_scalability import Capture, compare


def capture():
    camera = ("Transform { translation: Vec3(-6.2888393, 51.02814, 2.8470993), "
              "rotation: Quat(-0.57, 0.26, 0.20, 0.74), scale: Vec3(1.0, 1.0, 1.0) }")
    meta = dict(physicalUnits=5000, mapSha256="map", processor="cpu", logicalProcessors=24,
                renderDiagnostics=False, camera=[camera, camera], projection=["ortho"] * 2,
                resolution=[1080] * 2, present_mode=["AutoNoVsync"] * 2,
                clock=["start", "end"], view_override=["Auto"] * 2, executableSha256="V1")
    frame = dict(frame="494", tick_start="180", tick_end="180", backlog_ticks="0",
                 accumulator_discard_ns="0", real_delta_ns="30", virtual_delta_ns="30",
                 paused="true", speed="4", accumulator_ns="0", selected="0", moving="0",
                 battles="0", dense_stacks="0", requested_ticks_per_second="0",
                 zoom="2.5", visible_counters="2000")
    return Capture(Path("test"), meta, ["start", "finish"], [frame], [], {})


class Comparison(unittest.TestCase):
    def test_only_subpixel_translation_roundoff_is_allowed(self):
        a = capture()
        b = deepcopy(a)
        original = a.meta["camera"][0]
        b.meta["camera"][0] = original.replace("2.8470993", "2.8470984")
        compare(a, b)
        for change in (original.replace("2.8470993", "2.8472"),
                       original.replace("-0.57", "-0.58"), "invalid"):
            b.meta["camera"][0] = change
            with self.assertRaisesRegex(ValueError, "camera differs"):
                compare(a, b)

    def test_only_different_builds_outside_forced_crowding_can_regroup(self):
        a = capture()
        b = deepcopy(a)
        b.frames[0]["visible_counters"] = "1999"
        b.meta["executableSha256"] = "V2"
        with self.assertRaisesRegex(ValueError, "face count"):
            compare(a, b)
        a.frames[0]["frame"] = b.frames[0]["frame"] = "200"
        compare(a, b)
        b.meta["executableSha256"] = "V1"
        with self.assertRaisesRegex(ValueError, "face count"):
            compare(a, b)

    def test_authority_selection_activity_and_clock_still_match_exactly(self):
        a = capture()
        for field in ("selected", "moving", "battles", "tick_end", "backlog_ticks", "zoom"):
            b = deepcopy(a)
            b.frames[0][field] = "17"
            with self.subTest(field=field), self.assertRaises(ValueError):
                compare(a, b)
        b = deepcopy(a)
        b.digests[-1] = "different"
        with self.assertRaisesRegex(ValueError, "authority"):
            compare(a, b)


if __name__ == "__main__":
    unittest.main()
