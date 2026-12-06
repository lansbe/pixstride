"""The V4 host preparation binds user-space threads to the client processors and hands the layout on."""
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'scripts'))
import benchmark_v4_host as host


class Host:
    """Threads by id: name, the processors each may use, and whether the kernel lets it be bound."""

    def __init__(self, threads):
        self.threads = threads

    def list(self):
        return [(thread, entry[0]) for thread, entry in self.threads.items()]

    def bound_to(self, thread):
        if thread not in self.threads:
            raise ProcessLookupError
        return self.threads[thread][1]

    def bind(self, thread, cpus):
        name, _, movable = self.threads[thread]
        if not movable:
            raise PermissionError
        self.threads[thread] = (name, set(cpus), movable)


class HostPreparation(unittest.TestCase):
    def test_the_layout_is_the_collectors_own_split(self):
        self.assertEqual(host.layout({3, 0, 2, 1}), ([0, 1], [2, 3]))
        self.assertEqual(host.layout({4, 5, 6}), ([4, 5], [6]))
        for available in ({0, 1}, {0}, set()):
            with self.assertRaises(ValueError):
                host.layout(available)

    def test_every_thread_that_may_use_a_measured_processor_is_bound_to_the_client(self):
        everything = {0, 1, 2, 3}
        machine = Host({1: ('systemd', set(everything), True), 20: ('provjobd', set(everything), True),
                        21: ('provjobd', {1}, True), 30: ('dockerd', {2, 3}, True)})
        moved, refused = host.confine([0, 1], [2, 3], machine.list, machine.bind, machine.bound_to)
        self.assertEqual((moved, refused), (3, []))
        self.assertEqual({entry[1] == {2, 3} for entry in machine.threads.values()}, {True})

    def test_a_thread_that_ends_is_skipped_and_one_that_refuses_is_named(self):
        machine = Host({7: ('agent', {0, 1, 2, 3}, False), 8: ('helper', {0, 2}, True)})
        threads = lambda: [*machine.list(), (99, 'gone')]
        moved, refused = host.confine([0, 1], [2, 3], threads, machine.bind, machine.bound_to)
        self.assertEqual((moved, refused), (1, ['agent']))

    def test_user_threads_skip_kernel_threads_and_the_container_runtime(self):
        with tempfile.TemporaryDirectory() as root:
            for pid, cmdline, group, tasks in (
                    (1, b'/sbin/init\0', '0::/init.scope', (1,)), (2, b'', '0::/', (2,)),
                    (40, b'agent\0', '0::/system.slice/hosted-compute-agent.service', (40, 41)),
                    (50, b'dockerd\0', '0::/system.slice/docker.service', (50, 51)),
                    (60, b'shim\0', '0::/system.slice/containerd.service', (60,)),
                    (70, b'server\0', '0::/system.slice/docker-0123abcd.scope', (70,))):
                process = Path(root, str(pid))
                for task in tasks:
                    (process / 'task' / str(task)).mkdir(parents=True)
                (process / 'cmdline').write_bytes(cmdline)
                (process / 'cgroup').write_text(group + '\n')
                (process / 'comm').write_text(f'name{pid}\n')
            Path(root, 'meminfo').write_text('')
            self.assertEqual(sorted(host.user_threads(Path(root))), [(1, 'name1'), (40, 'name40'), (41, 'name40')])

    def test_the_collector_takes_the_recorded_layout_back(self):
        calls = []
        host.claim({host.ENV: '0,1,2,3'}, lambda *args: calls.append(args))
        host.claim({}, lambda *args: calls.append(args))
        self.assertEqual(calls, [(0, {0, 1, 2, 3})])


if __name__ == '__main__':
    unittest.main()
