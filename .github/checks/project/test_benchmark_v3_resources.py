"""Verify Linux accounting boundaries without a privileged container."""
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'scripts'))
from benchmark_v3_resources import SWAP_BYTES, host_swap_bytes, io_delta, io_snapshot, swap_peak


class ResourcesTests(unittest.TestCase):
    def test_readable_empty_io_new_device_reset_and_unavailable(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            devices = root / 'devices'
            disk = devices / '8:0'
            (disk / 'slaves').mkdir(parents=True)
            (disk / 'dev').write_text('8:0')
            self.assertIsNone(io_snapshot(root, devices))
            stat = root / 'io.stat'
            stat.write_text('')
            before = io_snapshot(root, devices)
            self.assertEqual(io_delta(before, before), (0, 0))
            stat.write_text('8:0 rbytes=64 wbytes=10 rios=3 wios=2 dbytes=44\n')
            after = io_snapshot(root, devices)
            self.assertEqual(io_delta(before, after), (64, 10))
            self.assertEqual(io_delta(after, before), (None, None))
            self.assertEqual(io_delta(after, {'8:0': dict(disk='8:0', read=3, write=11)}), (None, None))
            self.assertEqual(io_delta({}, {**after, '8:1': dict(disk='8:0', read=32, write=8)}), (None, None))
            (disk / 'slaves' / 'backing').touch()
            self.assertIsNone(io_snapshot(root, devices))

    def test_measured_zero_swap_requires_peak_counter_and_enabled_ancestors(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            parent = root / 'slice'
            group = parent / 'container'
            group.mkdir(parents=True)
            (group / 'memory.swap.max').write_text(str(SWAP_BYTES))
            (parent / 'memory.swap.max').write_text('max')
            self.assertIsNone(swap_peak(group, root))
            (group / 'memory.swap.peak').write_text('0')
            self.assertEqual(swap_peak(group, root), 0)
            (parent / 'memory.swap.max').write_text('0')
            self.assertIsNone(swap_peak(group, root))
            info = root / 'meminfo'
            info.write_text('SwapTotal:       1048576 kB\n')
            self.assertEqual(host_swap_bytes(info), SWAP_BYTES)
