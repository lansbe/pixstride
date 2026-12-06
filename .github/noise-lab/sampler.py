#!/usr/bin/env python3
"""Ten times a second: processor time by CPU, by control group and by process."""
import json
import os
import sys
import time

GROUPS = '/sys/fs/cgroup'


def per_cpu():
    out = {}
    for line in open('/proc/stat'):
        if line.startswith('cpu') and line[3].isdigit():
            f = line.split()
            out[f[0][3:]] = list(map(int, f[1:9]))
    return out


def group_usage():
    out = {}
    names = ['']
    for top in ('system.slice', 'user.slice', 'init.scope', 'docker'):
        names.append(top)
        try:
            names += [top + '/' + n for n in os.listdir(f'{GROUPS}/{top}') if os.path.isdir(f'{GROUPS}/{top}/{n}')]
        except OSError:
            pass
    for name in names:
        try:
            for line in open(f'{GROUPS}/{name}/cpu.stat'):
                if line.startswith('usage_usec'):
                    out[name or '/'] = int(line.split()[1])
                    break
        except OSError:
            pass
    return out


def processes():
    out = {}
    for name in os.listdir('/proc'):
        if not name.isdigit():
            continue
        try:
            data = open(f'/proc/{name}/stat').read()
        except OSError:
            continue
        r = data.rfind(')')
        f = data[r + 2:].split()
        out[name] = (data[data.find('(') + 1:r], int(f[11]) + int(f[12]), f[36], f[15], f[38])
    return out


def soft():
    out = {}
    lines = open('/proc/softirqs').read().splitlines()
    for line in lines[1:]:
        f = line.split()
        out[f[0].rstrip(':')] = list(map(int, f[1:]))
    return out


def group_of(pid, cache={}):
    if pid not in cache:
        try:
            cache[pid] = open(f'/proc/{pid}/cgroup').read().strip().split('::')[-1][-60:]
        except OSError:
            cache[pid] = '?'
    return cache[pid]


def main():
    out = open(sys.argv[1], 'w')
    previous = processes()
    while not os.path.exists(sys.argv[1] + '.stop'):
        time.sleep(0.1)
        now = processes()
        moved = []
        for pid, (comm, ticks, cpu, prio, rt) in now.items():
            delta = ticks - previous.get(pid, (0, 0))[1]
            if delta > 0:
                moved.append([pid, comm, delta, cpu, prio, rt, group_of(pid)])
        previous = now
        out.write(json.dumps([time.time(), per_cpu(), group_usage(), moved, soft()], separators=(',', ':')) + '\n')
    out.close()


if __name__ == '__main__':
    main()
