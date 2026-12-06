#!/usr/bin/env python3
"""Keep the host's own processes off the two measured processors during a V4 collection.

The collector serves the three engines on the first two processors of the host and sends
its requests from the others. Nothing else on a runner is bound: its services run where
the kernel puts them, the two measured processors included. Run as root before the
collector, this binds the user-space threads that exist to the client processors. What
those threads start later inherits the binding. Kernel threads are left alone. So is
the container runtime: a container inherits the binding of the process that starts it,
and that binding would then disagree with the cpuset that gives the container the two
measured processors.

The collector is bound with everything else, so the layout is handed to it in
BENCHMARK_V4_PROCESSORS and `claim` gives it back the whole of it.
"""
import json
import os
from pathlib import Path
import sys

ENV = 'BENCHMARK_V4_PROCESSORS'
PASSES = 3
RUNTIME = ('docker', 'containerd')


def layout(available):
    """The collector's own split: two measured processors, the rest for the client."""
    available = sorted(available)
    service, client = available[:2], available[2:]
    if len(service) != 2 or not client:
        raise ValueError('The benchmark requires two service CPUs and at least one spare client CPU')
    return service, client


def user_threads(proc=Path('/proc')):
    """(thread id, process name) of every user-space thread outside the container runtime."""
    for entry in proc.iterdir():
        if not entry.name.isdigit():
            continue
        try:
            # Kernel threads have no command line.
            if not (entry / 'cmdline').read_bytes():
                continue
            if any(name in (entry / 'cgroup').read_text() for name in RUNTIME):
                continue
            name = (entry / 'comm').read_text().strip()
            threads = [int(task.name) for task in (entry / 'task').iterdir()]
        except OSError:
            continue  # the process ended meanwhile
        for thread in threads:
            yield thread, name


def confine(service, client, threads=user_threads, bind=None, bound_to=None):
    """Bind every user-space thread to the client processors. Returns the count and what refused."""
    bind, bound_to = bind or os.sched_setaffinity, bound_to or os.sched_getaffinity
    measured, moved = set(service), set()
    for _ in range(PASSES):
        # A thread started meanwhile by a parent that was not bound yet is caught by the next
        # pass. The last pass has to find nothing left to bind.
        left, found = {}, False
        for thread, name in threads():
            try:
                if bound_to(thread) & measured:
                    found = True
                    bind(thread, client)
                    moved.add(thread)
            except ProcessLookupError:
                continue
            except OSError:
                left[thread] = name
        if not found:
            break
    else:
        left = left or {0: 'a process that keeps starting unbound threads'}
    return len(moved), sorted(set(left.values()))


def claim(environ=os.environ, bind=None):
    """In the collector: take back the layout that `confine` recorded, if it ran."""
    value = environ.get(ENV)
    if value:
        (bind or os.sched_setaffinity)(0, {int(cpu) for cpu in value.split(',')})


def main():
    available = os.sched_getaffinity(0)
    try:
        service, client = layout(available)
    except ValueError as error:
        sys.exit(f'V4 host preparation failed: {error}')
    moved, refused = confine(service, client)
    print(json.dumps(dict(service_cpus=service, client_cpus=client, bound_threads=moved, refused=refused)))
    if refused:
        sys.exit('V4 host preparation failed: some processes can still run on the measured processors')
    line = f'{ENV}={",".join(map(str, sorted(available)))}\n'
    target = os.environ.get('GITHUB_ENV')
    if target:
        with open(target, 'a') as stream:
            stream.write(line)
    else:
        sys.stdout.write(line)


if __name__ == '__main__':
    main()
