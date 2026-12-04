"""Linux cgroup evidence and per-workload comparisons for the V3 resource score."""
from collections import Counter
from pathlib import Path
import re

SWAP_BYTES = 1024 ** 3
EXTRA = ('swap_peak_bytes', 'disk_read_bytes', 'disk_write_bytes')
METRICS = ('cpu_per_request', 'latency_p50', 'latency_p95', 'peak_memory', *EXTRA)
SIZE = 'encoded_bytes'
LABELS = ('CPU/request', 'HTTP p50', 'HTTP p95', 'Peak RAM', 'Peak swap',
          'Disk reads', 'Disk writes', 'Encoded response (descriptive)')
RESOURCE_METRICS = {'cpu_per_request', 'peak_memory', *EXTRA}
DEVICE = re.compile(r'[0-9]+:[0-9]+')
# Per-case flags accumulate across all required comparisons.
UNKNOWN, WORSE, EQUAL, BELOW_MARGIN, ZERO_PAIR = 1, 2, 4, 8, 16


def host_swap_bytes(meminfo=Path('/proc/meminfo')):
    for line in meminfo.read_text().splitlines():
        match = re.fullmatch(r'SwapTotal:\s+(\d+) kB', line)
        if match:
            return int(match[1]) * 1024
    raise ValueError('Cannot determine host swap capacity')


def swap_peak(group, cgroup_root=Path('/sys/fs/cgroup')):
    """Require a usable allowance through the entire cgroup hierarchy."""
    try:
        current = group
        if int((group / 'memory.swap.max').read_text()) != SWAP_BYTES:
            return None
        while current != cgroup_root:
            limit = (current / 'memory.swap.max').read_text().strip()
            if limit != 'max' and int(limit) < SWAP_BYTES:
                return None
            if current == current.parent:
                return None
            current = current.parent
        return int((group / 'memory.swap.peak').read_text())
    except (OSError, ValueError):
        return None


def io_snapshot(group, devices=Path('/sys/dev/block')):
    """Keep device identities. An empty readable io.stat means no charged I/O."""
    try:
        rows = {}
        for line in (group / 'io.stat').read_text().splitlines():
            device, *fields = line.split()
            if not DEVICE.fullmatch(device) or device in rows:
                raise ValueError('Invalid io.stat device')
            counters = dict(field.split('=', 1) for field in fields)
            read, write = (int(counters[k]) for k in ('rbytes', 'wbytes'))
            if min(read, write) < 0:
                raise ValueError('Negative io.stat counter')
            if not (read or write):
                continue
            node = (devices / device).resolve(strict=True)
            partition = (node / 'partition').is_file()
            disk = node.parent if partition else node
            # Stacked device accounting may charge the same transfer at multiple layers.
            # Decline ambiguous observations instead of adding device-mapper and backing bytes.
            if any((disk / 'slaves').iterdir()):
                return None
            parent = (disk / 'dev').read_text().strip()
            rows[device] = dict(read=read, write=write, disk=parent)
        return rows
    except (OSError, ValueError, KeyError):
        return None


def io_delta(before, after):
    if before is None or after is None:
        return None, None
    for snapshot in (before, after):
        if not isinstance(snapshot, dict):
            raise ValueError('Invalid V3 disk snapshot')
        for device, row in snapshot.items():
            if (not DEVICE.fullmatch(device) or not DEVICE.fullmatch(row['disk'])
                    or any(type(row[k]) is not int or row[k] < 0 for k in ('read', 'write'))):
                raise ValueError('Invalid V3 disk counter')
    if not before.keys() <= after.keys():
        return None, None
    if any(device != row['disk'] and row['disk'] in after for device, row in after.items()):
        return None, None
    reads = writes = 0
    for device, row in after.items():
        start = before.get(device, dict(read=0, write=0, disk=row['disk']))
        if start['disk'] != row['disk'] or any(row[k] < start[k] for k in ('read', 'write')):
            return None, None
        reads += row['read'] - start['read']
        writes += row['write'] - start['write']
    return reads, writes


def extra_values(entry):
    evidence = entry['resources']
    peak = evidence['swap_peak_bytes']
    if peak is not None and (type(peak) is not int or not 0 <= peak <= SWAP_BYTES):
        raise ValueError('Invalid V3 swap peak')
    return (peak, *io_delta(evidence['io_before'], evidence['io_after']))


def comparison(actual, reference, allow_zero=False):
    if actual is None or reference is None:
        return UNKNOWN
    if actual > reference:
        return WORSE
    if actual == reference:
        return ZERO_PAIR if allow_zero and actual == 0 else EQUAL
    return BELOW_MARGIN if actual * 4 > reference * 3 else 0


def record_comparison(flags, name, actual, reference, allow_zero=False):
    flag = comparison(actual, reference, allow_zero)
    flags[name] = flags.get(name, 0) | flag
    return flag


def minimum_cases(total, minimum_percent=None):
    if minimum_percent is None:
        return total * 90 // 100 + 1  # Historical target: strictly above 90%.
    if type(minimum_percent) is not int or not 1 <= minimum_percent <= 100:
        raise ValueError('Minimum passing percent must be an integer from 1 through 100')
    return (total * minimum_percent + 99) // 100


def scorecard(scores, invalid_mask, version, mode, minimum_percent=None):
    rows = {key: dict(strict_wins=0, quarter_wins=0, ties=0, regressions=0,
                         unavailable=0, invalid=0) for key in (*METRICS, SIZE)}
    if version == '3.2':
        for name in EXTRA:
            rows[name]['zero_zero_accepted'] = 0
    joint_strict = 0
    for score in scores.values():
        valid = not any(mask & invalid_mask for mask in score.trials.values())
        strict = True
        for name, row in rows.items():
            flags = score.resource_flags.get(name, UNKNOWN)
            if version == '3.0' and name in EXTRA:
                bucket = 'unavailable'
            elif not valid:
                bucket = 'invalid'
            elif flags & UNKNOWN:
                bucket = 'unavailable'
            elif flags & WORSE:
                bucket = 'regressions'
            elif flags & EQUAL or (flags & ZERO_PAIR and flags & BELOW_MARGIN):
                bucket = 'ties'
            elif flags & ZERO_PAIR:
                bucket = 'zero_zero_accepted'
            else:
                bucket = 'strict_wins'
                row['quarter_wins'] += int(not flags & BELOW_MARGIN)
            row[bucket] += 1
            if name != SIZE and bucket != 'strict_wins':
                strict = False
        joint_strict += strict
    total = len(scores)
    for name, row in rows.items():
        if row['unavailable'] == total:
            row.update(strict_percent=None, quarter_percent=None)
        else:
            row.update(strict_percent=100 * row['strict_wins'] / total,
                       quarter_percent=100 * row['quarter_wins'] / total)
        if version != '3.0' and name != SIZE:
            required = row['quarter_wins'] if name in RESOURCE_METRICS else row['strict_wins']
            if version == '3.2':
                required += row.get('zero_zero_accepted', 0)
                row['required_passes'] = required
            else:
                row['required_wins'] = required
            row.update(required_percent=100 * required / total,
                       qualified=required >= minimum_cases(total, minimum_percent) if mode == 'measure' else None)
    result = dict(metrics=rows, all_strict_wins=joint_strict if version != '3.0' else None)
    if version != '3.0':
        reference_floors = Counter(name for score in scores.values() for name in score.reference_zero)
        cases_at_floor = sum(bool(score.reference_zero) for score in scores.values())
        result.update(reference_zero_cases={name: reference_floors[name] for name in EXTRA},
                      cases_with_reference_zero=cases_at_floor)
        result['strict_win_ceiling' if version == '3.2' else 'joint_win_ceiling'] = total - cases_at_floor
    return result
