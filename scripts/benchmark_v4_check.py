#!/usr/bin/env python3
"""Prove the V4 catalog contract: size, identity, disjointness from V3, option support, coverage, pins and workflow."""
from collections import Counter, defaultdict
import json
from math import ceil, floor
import re
import sys
from xml.etree import ElementTree

from benchmark_fixtures import PILLOW_VERSION, ROOT
import benchmark_v2_catalog as v2
import benchmark_v3_catalog as v3
import benchmark_v4_catalog as v4

PARSER = ROOT / 'src/network/request'
COMPATIBILITY = ROOT / 'COMPATIBILITY.md'
VERSIONS = ROOT / 'benchmarks/versions-v4.json'
WORKFLOW = ROOT / '.github/workflows/benchmark-v4.yml'
DOCUMENT = ROOT / 'BENCHMARKS_V4.md'
# The public imgproxy documentation (docs.imgproxy.net/usage/processing, read on 2026-12-05):
# every processing option without the Pro badge, with its aliases ...
IMGPROXY_OSS = (
    ('resize', 'rs'), ('size', 's'), ('resizing_type', 'rt'), ('width', 'w'), ('height', 'h'),
    ('min-width', 'mw'), ('min-height', 'mh'), ('zoom', 'z'), ('dpr',), ('enlarge', 'el'),
    ('extend', 'ex'), ('extend_aspect_ratio', 'extend_ar', 'exar'), ('gravity', 'g'), ('crop', 'c'),
    ('trim', 't'), ('padding', 'pd'), ('auto_rotate', 'ar'), ('rotate', 'rot'), ('flip', 'fl'),
    ('background', 'bg'), ('blur', 'bl'), ('sharpen', 'sh'), ('pixelate', 'pix'), ('watermark', 'wm'),
    ('strip_metadata', 'sm'), ('keep_copyright', 'kcr'), ('strip_color_profile', 'scp'),
    ('preserve_hdr', 'ph'), ('enforce_thumbnail', 'eth'), ('quality', 'q'), ('format_quality', 'fq'),
    ('max_bytes', 'mb'), ('format', 'f', 'ext'), ('skip_processing', 'skp'), ('raw',),
    ('cachebuster', 'cb'), ('expires', 'exp'), ('filename', 'fn'), ('return_attachment', 'att'),
    ('preset', 'pr'), ('max_src_resolution', 'msr'), ('max_src_file_size', 'msfs'),
    ('max_animation_frames', 'maf'), ('max_animation_frame_resolution', 'mafr'),
    ('max_result_dimension', 'mrd'))
# ... and every name that carries the badge.
IMGPROXY_PRO = frozenset(
    'resizing_algorithm ra objects_position obj_pos op crop_aspect_ratio crop_ar car background_alpha bga '
    'adjust a brightness br contrast co saturation sa monochrome mc duotone dt unsharp_masking ush '
    'blur_areas ba blur_detections bd draw_detections dd crop_objects c_obj colorize col gradient gr '
    'watermark_url wmu watermark_text wmt watermark_size wms watermark_rotate wm_rot wmr watermark_shadow wmsh '
    'style st dpi color_profile cp icc autoquality aq jpeg_options jpgo png_options pngo webp_options webpo '
    'avif_options avifo page pg pages pgs disable_animation da video_thumbnail_second vts '
    'video_thumbnail_keyframes vtk video_thumbnail_tile vtt video_thumbnail_animation vta '
    'fallback_image_url fiu hashsum hs'.split())
IMGPROXY_GRAVITIES = frozenset('no so ea we noea nowe soea sowe ce sm fp'.split())  # obj and objw are Pro
IMGPROXY_RESIZE = frozenset(('fit', 'fill', 'fill-down', 'force', 'auto'))
IMGPROXY_BOOLEANS = frozenset(('1', 't', 'true', '0', 'f', 'false'))
# Open-source options V4 leaves out, and why.
EXCLUDED = {
    'watermark': 'needs a configured watermark image', 'preset': 'needs configured presets',
    'max_src_resolution': 'needs IMGPROXY_ALLOW_SECURITY_OPTIONS', 'max_src_file_size': 'same',
    'max_animation_frames': 'same', 'max_animation_frame_resolution': 'same', 'max_result_dimension': 'same',
    'max_bytes': 'server-specific quality search', 'skip_processing': 'returns the source bytes',
    'raw': 'returns the source bytes', 'enforce_thumbnail': 'no fixture embeds a thumbnail',
    'preserve_hdr': 'the pixel comparison is eight-bit', 'cachebuster': 'no pixel effect',
    'expires': 'no pixel effect', 'filename': 'response header only', 'return_attachment': 'response header only',
    'format': 'the catalog requests the container with the @extension suffix'}
# Values V4 may share with V3: the two ends of the quality range.
SHARED_SCALARS = {'quality': {1, 100}}
# Whole options strings V4 may share with V3: no option, and the two single-axis flips.
SHARED_OPTIONS = {(), (('flip', ('1', '0')),), (('flip', ('0', '1')),)}
SINGLE_OPTION_FAMILIES = {'identity', 'flip-only', 'tiny-identity', 'block-reencode-modern'}
MAX_PIXELS, MAX_FILE, MAX_DIMENSION, FOUR_K = 50_000_000, 64 * 1024 * 1024, 100_000, 3840 * 2160
SVG_SURFACE = v4.SVG_SURFACE  # the Cairo surface edge, kept as a conservative bound for vector renders
NUMBER = re.compile(r'\d+(\.\d+)?$')
FAILURES = []


def check(ok, message, samples=()):
    if not ok:
        FAILURES.append(message + ''.join(f'\n      {sample}' for sample in list(samples)[:5]))
    return ok


def match_arms(path):
    """Alias groups of the option dispatch in one parser source."""
    lines = (PARSER / path).read_text().splitlines()
    start = next(i for i, line in enumerate(lines) if line.strip() == 'match name {')
    indent = len(lines[start]) - len(lines[start].lstrip()) + 4
    groups = []
    for line in lines[start + 1:]:
        depth = len(line) - len(line.lstrip())
        if line.strip() and depth < indent:
            break
        if depth == indent and line.lstrip().startswith('"'):
            groups.append(tuple(re.findall(r'"([^"]+)"', line.split('=>')[0])))
    return groups


def function_body(text, name):
    return re.search(r'fn %s\(.*?\n}\n' % name, text, re.S).group(0)


def parser_rules():
    """What the Pixstride request parser accepts, read from its Rust source."""
    parse, extended, shared = ((PARSER / name).read_text() for name in ('parse.rs', 'extended.rs', 'watermark_spec.rs'))
    groups = match_arms('parse.rs') + match_arms('extended.rs')
    names = {name for group in groups for name in group}
    arms = lambda body: set(re.findall(r'"([^"]*)"(?=\s*(?:\||=>))', body))
    true = set(re.findall(r'"(\w+)"', re.search(r'(.*)=> Ok\(true\)', function_body(shared, 'boolean')).group(1)))
    return dict(groups=groups, aliases={name: group[0] for group in groups for name in group},
                resize=arms(parse) - names,
                gravities=arms(function_body(shared, 'gravity')) | set(re.findall(r'args\[0\] == "(\w+)"', extended)),
                booleans={value: value in true for value in arms(function_body(shared, 'boolean'))},
                formats=arms(function_body(shared, 'format')))


RULES = parser_rules()


def decimal(value, limit=MAX_DIMENSION):
    if not value.isascii() or not value.isdigit() or int(value) > limit:
        raise ValueError('invalid integer ' + value)
    return int(value)


def boolean(value):
    if value not in RULES['booleans'] or value not in IMGPROXY_BOOLEANS:
        raise ValueError('invalid boolean ' + value)
    return RULES['booleans'][value]


def number(value, zero=True, signed=False, limit=100_000.0):
    if not NUMBER.match(value[1:] if signed and value.startswith('-') else value):
        raise ValueError('invalid number ' + value)
    result = float(value)
    if abs(result) > limit or (not zero and result == 0):
        raise ValueError('number outside the supported range ' + value)
    return result


def gravity_options(args, offsets, smart=True):
    if not 1 <= len(args) <= 3 or args[0] not in RULES['gravities'] or args[0] not in IMGPROXY_GRAVITIES:
        raise ValueError('invalid gravity ' + ':'.join(args))
    if args[0] == 'sm':
        if len(args) != 1 or not smart:
            raise ValueError('smart gravity takes no offsets and cannot place a canvas')
        return ('sm', 0.0, 0.0)
    if args[0] == 'fp':
        if len(args) != 3:
            raise ValueError('focus point requires x and y')
        return ('fp', number(args[1], limit=1.0), number(args[2], limit=1.0))
    for index, value in enumerate(args[1:]):
        if value:
            offsets[index] = number(value, signed=True)
    return (args[0], *offsets)


def color(args):
    if len(args) == 1 and len(args[0]) in (3, 6) and re.fullmatch('[0-9a-fA-F]+', args[0]):
        text = args[0] if len(args[0]) == 6 else ''.join(2 * c for c in args[0])
        return tuple(bytes.fromhex(text))
    if len(args) == 3:
        return tuple(decimal(value, 255) for value in args)
    raise ValueError('invalid colour ' + ':'.join(args))


def parse(options):
    """Mirror of src/network/request/{parse,extended}.rs. Raises on anything Pixstride refuses."""
    st = dict(mode='fit', width=0, height=0, enlarge=False, fill_down=False, gravity=('ce', 0.0, 0.0),
              crop=None, crop_gravity=None, rotation=0, flip=[False, False], padding=(0, 0, 0, 0),
              background=None, blur=0.0, sharpen=0.0, pixelate=1, trim=None, quality=None, auto_rotate=True,
              strip_metadata=True, strip_color_profile=True, keep_copyright=False, dpr=1.0, zoom=(1.0, 1.0),
              min=[0, 0], extend=None, extend_aspect=None, format_quality=())
    offsets, crop_offsets, tokens = [0.0, 0.0], [0.0, 0.0], []
    if options and '' in options.split('/'):
        raise ValueError('empty option segment')

    def resize_type(value):
        if value not in RULES['resize'] or value not in IMGPROXY_RESIZE:
            raise ValueError('unsupported resize type ' + value)
        st.update(mode='fill' if value == 'fill-down' else value, fill_down=value == 'fill-down')

    def extend(values, aspect):
        if not 1 <= len(values) <= 4:
            raise ValueError('invalid extend arguments')
        enabled = boolean(values[0])
        st['extend_aspect' if aspect else 'extend'] = (
            enabled, gravity_options(values[1:], [0.0, 0.0], smart=False) if len(values) > 1 else ('ce', 0.0, 0.0))

    def sized(values, limit):
        if not 1 <= len(values) <= limit:
            raise ValueError('unsupported size arguments')
        for key, value in zip(('width', 'height'), values):
            if value:
                st[key] = decimal(value)
        if len(values) > 2 and values[2]:
            st['enlarge'] = boolean(values[2])
        if len(values) > 3 and values[3]:
            extend(values[3:], False)

    def one(values):
        if len(values) != 1:
            raise ValueError('one argument required')
        return values[0]

    for token in options.split('/') if options else ():
        name, *args = token.split(':')
        if not args or name not in RULES['aliases']:
            raise ValueError('not a Pixstride processing option: ' + token)
        option = RULES['aliases'][name]
        tokens.append((option, tuple(args), name))
        if option in EXCLUDED:
            raise ValueError(f'{option} is outside V4: {EXCLUDED[option]}')
        if option == 'resize':
            if not 1 <= len(args) <= 8:
                raise ValueError('unsupported resize arguments')
            if args[0]:
                resize_type(args[0])
            if len(args) > 1:
                sized(args[1:], 7)
        elif option == 'size':
            sized(args, 7)
        elif option == 'resizing_type':
            resize_type(one(args))
        elif option in ('width', 'height', 'min-width', 'min-height'):
            if option.startswith('min-'):
                st['min'][option == 'min-height'] = decimal(one(args))
            else:
                st[option] = decimal(one(args))
        elif option in ('enlarge', 'auto_rotate', 'strip_metadata', 'strip_color_profile', 'keep_copyright'):
            st[option] = boolean(one(args))
        elif option == 'gravity':
            st['gravity'] = gravity_options(args, offsets)
        elif option == 'crop':
            if not 1 <= len(args) <= 5:
                raise ValueError('invalid crop')
            st['crop'] = (number(args[0]), number(args[1]) if len(args) > 1 else (st['crop'] or (0, 0.0))[1])
            if len(args) > 2:
                st['crop_gravity'] = gravity_options(args[2:], crop_offsets)
        elif option == 'rotate':
            st['rotation'] = int(one(args)) % 360 if re.fullmatch(r'-?\d+', one(args)) else -1
            if st['rotation'] not in (0, 90, 180, 270):
                raise ValueError('rotation must be a multiple of 90')
        elif option == 'flip':
            if not 1 <= len(args) <= 2:
                raise ValueError('invalid flip')
            for index, value in enumerate(args):
                if value:
                    st['flip'][index] = boolean(value)
        elif option == 'padding':
            if not 1 <= len(args) <= 4:
                raise ValueError('invalid padding')
            given = [decimal(value) if value else None for value in args] + [None] * 4
            top = st['padding'][0] if given[0] is None else given[0]
            right = top if given[1] is None else given[1]
            st['padding'] = (top, right, top if given[2] is None else given[2], right if given[3] is None else given[3])
        elif option == 'background':
            st['background'] = color(args)
        elif option in ('blur', 'sharpen'):
            st[option] = number(one(args), limit=100.0)
        elif option == 'pixelate':
            st['pixelate'] = max(1, decimal(one(args), 1024))
        elif option == 'trim':
            if not 1 <= len(args) <= 4 or not args[0]:
                raise ValueError('unsupported trim arguments')
            st['trim'] = (decimal(args[0], 255), color(args[1:2]) if len(args) > 1 and args[1] else None,
                          *(bool(value) and boolean(value) for value in (list(args[2:]) + ['', ''])[:2]))
        elif option == 'quality':
            st['quality'] = decimal(one(args), 100)
        elif option == 'dpr':
            st['dpr'] = number(one(args), zero=False)
        elif option == 'zoom':
            if not 1 <= len(args) <= 2:
                raise ValueError('invalid zoom')
            st['zoom'] = (number(args[0], zero=False), number(args[-1], zero=False))
        elif option in ('extend', 'extend_aspect_ratio'):
            extend(args, option != 'extend')
        elif option == 'format_quality':
            if len(args) % 2 or len(args) > 22 or any(fmt not in RULES['formats'] for fmt in args[::2]):
                raise ValueError('format quality needs format/quality pairs')
            st['format_quality'] += tuple((fmt, decimal(value, 100)) for fmt, value in zip(args[::2], args[1::2]))
        else:
            raise ValueError('option without a V4 model: ' + option)
    st.update(flip=tuple(st['flip']), min=tuple(st['min']))
    return st, tokens


def half_up(n):
    """f64::round for the non-negative values of a resize plan."""
    return floor(n + 0.5)


def size(n):
    if not 0 <= n <= MAX_DIMENSION:
        raise ValueError('dimension outside the server limit')
    return max(1, round(n))


def work_fits(source, target):
    """Pixstride's separable-resize admission (geometry.rs resize_work_fits)."""
    (w, h), (tw, th) = source, target
    return h * tw <= 16_000_000 and w * h + 2 * h * tw + tw * th <= 100_000_000


def predict(source, st, vector=False):
    """Output size from Pixstride's own plan (scale.rs, geometry.rs), which mirrors imgproxy."""
    w, h = (source[1], source[0]) if st['rotation'] in (90, 270) else source
    full = (w, h)
    if st['crop']:
        w, h = (edge if value == 0 else max(1, half_up(edge * value)) if value < 1 else max(1, int(min(value, edge)))
                for edge, value in zip((w, h), st['crop']))
    src = (float(w), float(h))
    dst = [float(st[key]) or edge for key, edge in zip(('width', 'height'), src)]
    shrink = [src[0] / dst[0], src[1] / dst[1]]
    fill = st['mode'] == 'fill' or (st['mode'] == 'auto' and (src[0] >= src[1]) == (dst[0] >= dst[1]))
    if st['mode'] != 'force':
        shrink = [shrink[1] if not st['width'] else shrink[0] if not st['height'] else
                  min(shrink) if fill else max(shrink)] * 2
    shrink = [value / zoom for value, zoom in zip(shrink, st['zoom'])]
    dpr, extend = st['dpr'], bool(st['extend'] and st['extend'][0])
    if not st['enlarge'] and not vector:
        least = min(shrink)
        if least < 1:
            shrink = [value / least for value in shrink]
            if not extend:
                dpr /= least
        dpr = min(dpr, min(shrink))
    for axis in (0, 1):
        if st['min'][axis]:
            limit = src[axis] / st['min'][axis]
            if limit < shrink[axis]:
                shrink = [value * (limit / shrink[axis]) for value in shrink]
    scale = [1.0 / min(shrink[axis] / dpr, src[axis]) for axis in (0, 1)]
    target = [half_up(st['width'] * dpr * st['zoom'][0]), half_up(st['height'] * dpr * st['zoom'][1])]
    if max(target) > MAX_DIMENSION:
        raise ValueError('target outside the server limit')
    resized = (size(w * scale[0]), size(h * scale[1]))
    if vector:
        render = tuple(max(1, ceil(edge * max(scale))) for edge in full)
        if max(render) > SVG_SURFACE or render[0] * render[1] > MAX_PIXELS:
            raise ValueError(f'vector render {render[0]}x{render[1]} outside the renderer limits')
        # The uniform render, not the document, is what the other axis is resampled from.
        drawn = tuple(max(1, ceil(edge * max(scale))) for edge in (w, h))
        if resized != drawn and not work_fits(drawn, resized):
            raise ValueError(f'vector render {drawn[0]}x{drawn[1]} resized to {resized[0]}x{resized[1]} '
                             'exceeds the Pixstride resize budget')
    elif resized != (w, h) and not work_fits((w, h), resized):
        raise ValueError(f'resize {w}x{h} to {resized[0]}x{resized[1]} exceeds the Pixstride resize budget')
    w, h = resized
    tw, th = target[0] or w, target[1] or h
    if st['fill_down']:
        factor = min(w / tw, h / th, 1.0)
        tw, th = size(tw * factor), size(th * factor)
    w, h = max(1, min(w, tw)), max(1, min(h, th))
    for aspect in (False, True):
        option = st['extend_aspect' if aspect else 'extend']
        if not option or not option[0]:
            continue
        ew, eh = max(target[0], 1) if st['width'] else w, max(target[1], 1) if st['height'] else h
        if not aspect:
            w, h = max(w, ew), max(h, eh)
        elif st['width'] and st['height']:
            if w / h < ew / eh:
                w = size(h * (ew / eh))
            else:
                h = size(w / (ew / eh))
    top, right, bottom, left = (round(side * dpr) for side in st['padding'])
    w, h = w + left + right, h + top + bottom
    if max(w, h) > MAX_DIMENSION or w * h > MAX_PIXELS:
        raise ValueError('result outside the server limits')
    return w, h


def expected_dimensions(spec, st):
    source = v4.oriented(spec) if st['auto_rotate'] else tuple(spec['dimensions'])
    result = predict(source, st, spec['format'] == 'svg')
    if st['trim']:
        # The trimmed box is content-dependent: the request must fix the size for any box.
        boxes = {predict(box, st) for box in ((1, 1), (source[0] // 2 + 1, source[1] // 3 + 1), (7, 5000))}
        if boxes != {result}:
            raise ValueError('response size depends on the trimmed box')
    return result


def scalars(st):
    """Free scalar values of a request, by option."""
    found = defaultdict(set)
    for key in ('blur', 'sharpen'):
        if st[key]:
            found[key].add(st[key])
    for key, neutral in (('quality', None), ('pixelate', 1), ('background', None), ('dpr', 1.0),
                         ('zoom', (1.0, 1.0)), ('padding', (0, 0, 0, 0)), ('min', (0, 0))):
        if st[key] != neutral:
            found[key].add(st[key])
    found['quality'] |= {value for _, value in st['format_quality']}
    if st['trim']:
        found['trim'].add(st['trim'][0])
    if st['crop'] and min(st['crop']) < 1:
        found['crop fraction'].add(st['crop'])
    for gravity in (st['gravity'], st['crop_gravity'], *(option[1] for option in (st['extend'], st['extend_aspect']) if option)):
        if gravity and gravity[0] == 'fp':
            found['focus point'].add(gravity[1:])
        elif gravity and gravity[1:] != (0.0, 0.0):
            found['gravity offset'].add(gravity[1:])
    return found


def canonical(tokens):
    return tuple((option, args) for option, args, _ in tokens)


def frozen(st):
    return tuple(sorted((key, value) for key, value in st.items()))


def validate_v3_model(cases, specs):
    """The model must reproduce the sizes V3 already verified against imgproxy."""
    by_name = {spec['name']: spec for spec in specs}
    wrong, parsed = [], []
    for case in cases:
        try:
            st, tokens = parse(case['options'])
            spec = by_name[case['source']]
            source = v4.oriented(spec) if st['auto_rotate'] else tuple(spec['dimensions'])
            if list(predict(source, st, spec['format'] == 'svg')) != case['dimensions']:
                wrong.append(case['id'])
            parsed.append((st, tokens))
        except (ValueError, KeyError) as error:
            wrong.append(f'{case["id"]}: {error}')
    check(not wrong, f'the geometry model disagrees with {len(wrong)} V3 workloads', wrong)
    return parsed


def table(title, counts, columns=4, width=30):
    print(f'\n{title} ({len(counts)}; {sum(counts.values())} workloads)')
    items = [f'{key} {value}'.ljust(width) for key, value in counts.items()]
    for start in range(0, len(items), columns):
        print('  ' + ''.join(items[start:start + columns]).rstrip())


def grid(title, rows, columns, cell):
    print(f'\n{title}')
    print('  ' + ''.ljust(10) + ''.join(str(column).rjust(7) for column in columns))
    for row in rows:
        print('  ' + str(row).ljust(10) + ''.join(str(cell(row, column)).rjust(7) for column in columns))


def runner_checks(lock):
    """The image pins and the workflow that runs the catalog. Returns two summary lines."""
    import benchmark_v4_plan as plan
    pins = json.loads(VERSIONS.read_text())
    digest, own, reference = r'@sha256:[0-9a-f]{64}', pins.get('pixstride', {}), pins.get('imgproxy', {})
    check(set(pins) - {'corpus_sha256'} == {'schema_version', 'pixstride', 'imgproxy', 'pillow', 'catalog_sha256'}
          and pins['schema_version'] == 1 and pins['pillow'] == PILLOW_VERSION,
          'versions-v4.json: fields, schema version or Pillow version differ from the V3 pins')
    check(pins.get('catalog_sha256') == lock, 'versions-v4.json does not pin the catalog lock')
    check(set(reference) == {'version', 'image'} and re.fullmatch(
        r'docker\.io/darthsim/imgproxy:v' + re.escape(str(reference.get('version'))) + digest, str(reference.get('image'))),
          'versions-v4.json: imgproxy is not pinned by version tag and digest')
    check(f'imgproxy {reference.get("version")}' in DOCUMENT.read_text(), 'BENCHMARKS_V4.md names another imgproxy version')
    check(set(own) == {'version', 'revision', 'published', 'image'} and own['published'] is True
          and re.fullmatch(r'[0-9a-f]{40}', str(own['revision']))
          and re.fullmatch(r'ghcr\.io/lansbe/pixstride:' + re.escape(str(own['version'])) + digest, str(own['image'])),
          'versions-v4.json: Pixstride is not a published release pinned by version, revision and digest')
    corpus = pins.get('corpus_sha256')
    check('corpus_sha256' not in pins or (isinstance(corpus, str) and re.fullmatch(r'[0-9a-f]{64}', corpus)),
          'versions-v4.json: corpus_sha256 must be a SHA-256, or absent until a preflight has produced it')

    text = WORKFLOW.read_text()
    jobs = re.findall(r'^  collect-(\w+)-r(\d):\n(?:    .*\n)*?    env:\n      ARCH: (\w+)\n      REPETITION: (\d)\n', text, re.M)
    wanted = sorted((arch, str(rep), arch, str(rep)) for arch, _ in plan.ARCHES for rep in plan.REPETITIONS)
    check(sorted(jobs) == wanted and len(re.findall(r'^  collect-', text, re.M)) == len(wanted),
          'workflow: the collect jobs are not one per architecture and repetition', sorted(jobs))
    check(all(re.search(rf'^  collect-{arch}-r\d:\n(?:    .*\n)*?    runs-on: {re.escape(runner)}\n', text, re.M)
              for arch, runner in plan.ARCHES), 'workflow: a collect job runs on the wrong runner')
    shards = plan.collect_matrix('measure')['shard']
    check(shards == list(range(v4.SHARDS)) and len(shards) <= plan.MATRIX_LIMIT,
          'workflow: the planned shard matrix differs from the catalog shards or exceeds one job matrix')
    check(text.count('matrix: ${{ fromJSON(needs.corpus.outputs.shards) }}') == 1 and 'benchmark_v4_plan.py jobs' in text
          and text.count('strategy: *collect-strategy') == text.count('steps: *collect-steps') == len(wanted) - 1,
          'workflow: the collect jobs do not all share the planned shard matrix and the same steps')
    check(plan.collect_matrix('pilot') == dict(shard=[0]) and plan.repetitions('pilot') == plan.repetitions('preflight') == [1]
          and plan.repetitions('measure') == list(plan.REPETITIONS) == [1, 2, 3], 'workflow: pilot is not one shard, one repetition')
    groups = plan.reference_matrix()['include']
    for arch, _ in plan.ARCHES:
        covered = [shard for row in groups if row['arch'] == arch
                   for shard in range(int(row['shards'].split('-')[0]), int(row['shards'].split('-')[1]) + 1)]
        check(covered == list(range(v4.SHARDS)), f'workflow: the {arch} preflight groups do not partition the shards')
    check(len(groups) <= plan.MATRIX_LIMIT, 'workflow: too many preflight groups for one job matrix')
    uses = re.findall(r'^\s*- uses: (\S+)', text, re.M)
    check(uses and all(re.fullmatch(r'[\w./-]+@[0-9a-f]{40}', action) for action in uses),
          'workflow: an action is not pinned to a commit', [a for a in uses if not re.fullmatch(r'[\w./-]+@[0-9a-f]{40}', a)])
    check(re.search(r'^permissions:\n  contents: read\n', text, re.M) and text.count('permissions:') == 1
          and 'secrets.' not in text, 'workflow: permissions are wider than contents: read')
    check(re.search(r'^on:\n  workflow_dispatch:\n', text, re.M) and re.search(r"^  push:\n    tags: \['benchmark-v4-", text, re.M)
          and not re.search(r'^  (pull_request|schedule|workflow_run)', text, re.M)
          and re.search(r'options: \[preflight, pilot, measure\]', text),
          'workflow: triggers are not workflow_dispatch (preflight, pilot, measure) and benchmark-v4-* tags')
    return (f'imgproxy {reference.get("version")}, Pixstride {own.get("version")}, Pillow {pins.get("pillow")}, corpus checksum '
            + (corpus if corpus else 'not pinned: measure mode and timed runs of unreleased builds are refused'),
            f'{len(wanted)} collect jobs x {len(shards)} shards = {len(wanted) * len(shards)} measured shard jobs; '
            f'{len(groups)} preflight groups; {len(set(uses))} pinned actions')


def main():
    cases, specs = v4.catalog(), v4.fixture_specs()
    v3_cases, v3_specs = v3.catalog(), v3.fixture_specs()
    by_name = {spec['name']: spec for spec in specs}
    containers = tuple(dict.fromkeys(spec['format'] for spec in specs))

    # 1. Size, identity, ranking, determinism and lock.
    check(len(cases) == v4.CASE_COUNT == 25_000, f'{len(cases)} workloads instead of 25,000')
    ids = [case['id'] for case in cases]
    check(len(set(ids)) == len(ids), 'duplicate identifiers', [k for k, n in Counter(ids).items() if n > 1])
    check(all(re.fullmatch(r'v4-[a-z0-9]+(-[a-z0-9]+)*', key) for key in ids), 'identifier outside v4-[a-z0-9-]')
    check([case['rank'] for case in cases] == list(range(1, len(cases) + 1)), 'ranks are not 1..25,000')
    check(all(a['work_units'] <= b['work_units'] for a, b in zip(cases, cases[1:])), 'ranking is not by work units')
    check(Counter(case['tier'] for case in cases) == {tier: 2500 for tier in range(1, 11)}, 'tiers are not 10 x 2,500')
    shards = [v4.select_shard(cases, index) for index in range(v4.SHARDS)] if len(cases) == v4.CASE_COUNT else []
    check(sorted(case['id'] for shard in shards for case in shard) == sorted(ids) and {len(s) for s in shards} == {100},
          'the 250 shards do not partition the catalog into 100 workloads each')
    check(v4.digest(cases) == v4.digest(v4.catalog()), 'two expansions of the catalog differ')
    try:
        v4.verify_catalog()
        lock = v4.catalog_sha256()
    except (OSError, ValueError) as error:
        lock = None
        check(False, f'catalog lock: {error} (run scripts/benchmark_v4_catalog.py --write)')
    check(len(by_name) == len(specs) == 418, 'fixture names are not unique or their count changed')
    check(all(re.fullmatch(r'v4-[a-z0-9-]+-\d+x\d+\.[a-z]+', name) for name in by_name), 'fixture name outside the V4 pattern')
    check({case['source'] for case in cases} == set(by_name), 'a fixture has no workload, or a workload has no fixture')
    check(all(max(s['dimensions']) <= MAX_DIMENSION and s['frames'] * s['dimensions'][0] * s['dimensions'][1] <= MAX_PIXELS
              for s in specs), 'a fixture exceeds the 100,000 pixel edge or the 50,000,000 pixel admission limit')

    # 2. No overlap with V3 (or with the V2 fixtures V3 was built from).
    triples = {(case['source'], case['options'], case['format']) for case in v3_cases}
    shared_requests = [case['id'] for case in cases if (case['source'], case['options'], case['format']) in triples]
    check(not shared_requests, 'a V4 (source, options, format) request already exists in V3', shared_requests)
    shared_names = ({spec['name'] for spec in v3_specs} | {spec['name'] for spec in v2.fixture_specs()}) & set(by_name)
    check(not shared_names, 'fixture file name shared with V3 or V2', sorted(shared_names))
    check(not {spec['kind'] for spec in v3_specs} & {spec['kind'] for spec in specs}, 'fixture kind name shared with V3')
    shape = lambda spec, key: (spec[key], tuple(spec['dimensions']))
    kind_shapes = {shape(s, 'kind') for s in v3_specs} & {shape(s, 'kind') for s in specs}
    container_shapes = {shape(s, 'format') for s in v3_specs} & {shape(s, 'format') for s in specs}
    bare_shapes = {tuple(s['dimensions']) for s in v3_specs} & {tuple(s['dimensions']) for s in specs}
    check(not kind_shapes and not container_shapes, 'fixture dimensions shared with a V3 fixture of the same kind or container',
          sorted(kind_shapes | container_shapes))
    shared_ids = {case['id'] for case in v3_cases} & set(ids)
    check(not shared_ids, 'identifier shared with V3', sorted(shared_ids))
    check(all(set(case) == set(v3_cases[0]) for case in cases), 'a workload does not have the V3 fields')
    v3_parsed = validate_v3_model(v3_cases, v3_specs)
    v3_options = {case['options'] for case in v3_cases}
    v3_canonical = {canonical(tokens) for _, tokens in v3_parsed}
    v3_states = {frozen(st) for st, _ in v3_parsed}
    v3_scalars = defaultdict(set)
    for st, _ in v3_parsed:
        for key, values in scalars(st).items():
            v3_scalars[key] |= values

    # 3. Every request: parser support, open-source options, geometry, limits, budgets.
    oss = {name: group[0] for group in IMGPROXY_OSS for name in group}
    # Second witness: the open-source option matrix of COMPATIBILITY.md (rows numbered by lot).
    documented = set(re.findall(r'`([a-z_/-]+)`', ''.join(
        line.split('|')[2] for line in COMPATIBILITY.read_text().splitlines() if re.match(r'\| [\d/]+ \|', line))))
    documented = {name for group in documented for name in group.split('/')}
    check(set(RULES['aliases']) <= set(oss), 'the Pixstride parser accepts a name missing from the imgproxy OSS table',
          sorted(set(RULES['aliases']) - set(oss)))
    used, spellings, v4_scalars = Counter(), Counter(), defaultdict(set)
    shared_strings, shared_states, features = Counter(), Counter(), Counter()
    states = {}
    for case in cases:
        spec = by_name.get(case['source'])
        key, fmt, (w, h) = case['id'], case['format'], case['dimensions']
        if not check(spec is not None and case['source_dimensions'] == spec['dimensions']
                     and case['input_kind'] == spec['kind'] and case['scale'] == spec['scale'], f'{key}: source fields'):
            continue
        try:
            st, tokens = parse(case['options'])
            predicted = expected_dimensions(spec, st)
        except ValueError as error:
            check(False, f'{key}: {case["options"]}: {error}')
            continue
        states[key] = st
        check(list(predicted) == [w, h], f'{key}: declared {w}x{h}, model {predicted[0]}x{predicted[1]} for {case["options"]}')
        for option, _, name in tokens:
            used[option] += 1
            spellings[name] += 1
            check(name in oss and name not in IMGPROXY_PRO and name in documented,
                  f'{key}: {name} is not a documented imgproxy open-source option')
        check(len({option for option, _, _ in tokens}) == len(tokens), f'{key}: an option is repeated')
        large = case['category'] == 'large-output'
        check(fmt in v4.OUTPUTS and fmt in RULES['formats'] and max(w, h) <= v4.DIMENSION_LIMIT[fmt]
              and (fmt != 'avif' or min(w, h) >= 16) and (large or v4.fits(fmt, w, h))
              and (fmt not in ('bmp', 'tiff') or w * h * 4 + 4096 <= MAX_FILE), f'{key}: {w}x{h} {fmt} outside the output limits')
        check((w * h > FOUR_K) == large or case['category'] == 'matrix',
              f'{key}: outside the matrix, the large-output category alone exceeds 4K, and always does')
        filtered = bool(st['blur'] or st['sharpen'] or st['pixelate'] > 1)
        lossy = v4.BUDGET_CLASS.get(fmt, fmt) in v4.LOSSY
        mae, rmse = (6, 12) if lossy else (4, 10) if filtered or spec['format'] == 'svg' else (2, 5)
        exact = case['quality']['exact']
        budget = dict(exact=exact, mae=0 if exact else mae, rmse=0 if exact else rmse,
                      alpha_mae=0 if exact else 1, alpha_rmse=0 if exact else 3)
        check(case['quality'] == budget, f'{key}: quality budget differs from the V3 rule')
        moved = not (st['width'] or st['height'] or st['dpr'] != 1 or st['zoom'] != (1, 1) or any(st['min']) or filtered
                     or st['extend'] or st['extend_aspect'] or any(st['padding']) or st['trim'] or st['background']
                     or (st['crop'] and any(value != int(value) or 0 < value < 1 for value in st['crop'])))
        check(not exact or (moved and fmt in v4.LOSSLESS and spec['kind'] in v4.EXACT_KINDS and spec['bit_depth'] == 8),
              f'{key}: exact budget on a request that resamples, filters or encodes with loss')
        passes = case['pipeline_passes']
        check(case['work_units'] == spec['dimensions'][0] * spec['dimensions'][1] + w * h * (passes + v4.ENCODER_WORK[fmt]),
              f'{key}: work units')
        for name, values in scalars(st).items():
            v4_scalars[name] |= values
        if case['options'] in v3_options or canonical(tokens) in v3_canonical:
            shared_strings[case['options']] += 1
            check(canonical(tokens) in SHARED_OPTIONS and case['family'] in SINGLE_OPTION_FAMILIES,
                  f'{key}: options string {case["options"]!r} of family {case["family"]} also exists in V3')
        if frozen(st) in v3_states:
            shared_states[case['options']] += 1
            check(canonical(tokens) in SHARED_OPTIONS, f'{key}: {case["options"]!r} parses to a request V3 already makes')
        # Feature checklist.
        sw, sh = spec['dimensions']
        chain = len([1 for option, _, _ in tokens if option != 'quality'])
        features['resize ' + ('fill-down' if st['fill_down'] else st['mode'])] += bool(st['width'] or st['height'])
        for role, gravity in (('gravity', st['gravity'] if any(o == 'gravity' for o, _, _ in tokens) else None),
                              ('crop gravity', st['crop_gravity']), ('extend gravity', st['extend'] and st['extend'][1])):
            if gravity:
                features[f'{role} {gravity[0]}'] += 1
                features[f'{role} offsets'] += gravity[0] != 'fp' and gravity[1:] != (0.0, 0.0)
        for option, _, _ in tokens:
            features['option ' + option] += 1
        features[f'rotate {st["rotation"]}'] += 1
        if any(st['flip']):
            features['flip ' + ''.join(axis for axis, on in zip('hv', st['flip']) if on)] += 1
        features['upscale beyond source'] += w > sw and h > sh and not any(st['padding'])
        features['output beyond 4K'] += w * h > FOUR_K
        features['chain of 4+ operations'] += chain >= 4
        features['chain of 7+ operations'] += chain >= 7
        features['exact pixels'] += exact
        features['no auto-rotate on EXIF 5-8'] += not st['auto_rotate'] and spec['orientation'] >= 5
        features['fractional crop'] += bool(st['crop'] and min(st['crop']) < 1)
        features['trim equal sides'] += bool(st['trim'] and any(st['trim'][2:]))
        features['background R:G:B'] += any(o == 'background' and len(a) == 3 for o, a, _ in tokens)
        features['keep metadata'] += not st['strip_metadata']
        features['keep colour profile'] += not st['strip_color_profile']

    unused = sorted(set(oss.values()) - set(used) - set(EXCLUDED))
    check(not unused, 'an imgproxy open-source processing option is neither used nor excluded with a reason', unused)
    check(not set(used) & set(EXCLUDED), 'an excluded option is used', sorted(set(used) & set(EXCLUDED)))
    check(len(set(used)) == len(oss.values() - EXCLUDED.keys()) == 28, f'{len(set(used))} options used instead of 28')
    unspelled = sorted(name for name, option in RULES['aliases'].items() if option in used and name not in spellings)
    check(not unspelled, 'an alias of a used option has no workload', unspelled)
    shared = {name: sorted(v4_scalars[name] & v3_scalars[name]) for name in v4_scalars if v4_scalars[name] & v3_scalars[name]}
    check(all(set(values) <= SHARED_SCALARS.get(name, set()) for name, values in shared.items()),
          f'option values shared with V3 beyond the two ends of the quality range: {shared}')

    # 4. Coverage: no empty required cell.
    cells = defaultdict(Counter)
    for case in cases:
        spec = by_name[case['source']]
        if case['category'] == 'matrix':
            cells['kind x family x scale'][case['input_kind'], case['family'], case['scale']] += 1
        cells['kind x format'][case['input_kind'], case['format']] += 1
        cells['container x format'][spec['format'], case['format']] += 1
        cells['family x format'][case['family'], case['format']] += 1
        cells['scale x format'][case['scale'], case['format']] += 1
        cells['tier x format'][case['tier'], case['format']] += 1
        cells['tier x container'][case['tier'], spec['format']] += 1
        cells['kind x format x scale'][case['input_kind'], case['format'], case['scale']] += 1
        if not case['options'].replace('q:', '', 1).isdigit() and case['options']:
            continue
        cells['conversion only, container x format'][spec['format'], case['format']] += 1
    kinds, scales, tiers = [kind[0] for kind in v4.KINDS], range(1, len(v4.UNITS) + 1), range(1, 11)
    allowed = lambda family: ({'jpeg-quality': ('jpg',), 'webp-quality': ('webp',), 'avif-quality': ('avif',),
                               'format-quality': v4.LOSSY, 'extend-transparent': v4.ALPHA}.get(family) or (
        v4.LOSSLESS if family in ('crop-cardinal', 'rotate-only', 'flip-only', 'rotate-crop') else v4.OUTPUTS))
    required = {
        'kind x family x scale': [(k, f, s) for k in kinds for f in v4.FAMILIES for s in scales],
        'kind x format': [(k, f) for k in sorted({spec['kind'] for spec in specs if spec['scale']}) for f in v4.OUTPUTS],
        'container x format': [(c, f) for c in containers for f in v4.OUTPUTS],
        'conversion only, container x format': [(c, f) for c in containers for f in v4.OUTPUTS],
        'family x format': [(f, o) for f in v4.FAMILIES for o in allowed(f)],
        'scale x format': [(s, f) for s in range(len(v4.UNITS) + 1) for f in v4.OUTPUTS],
        'tier x format': [(t, f) for t in tiers for f in v4.OUTPUTS],
        'tier x container': [(t, c) for t in tiers for c in containers],
        'kind x format x scale': [(k, f, s) for k in kinds for f in v4.OUTPUTS for s in scales if f not in ('avif', 'gif') or s < 5],
    }
    for name, wanted in required.items():
        empty = [cell for cell in wanted if not cells[name][cell]]
        check(not empty, f'coverage {name}: {len(empty)} of {len(wanted)} required cells are empty', empty)
    matrix = cells['kind x family x scale']
    check(set(matrix.values()) == {v4.VARIANTS} and len(matrix) == len(required['kind x family x scale']),
          'a matrix cell does not hold exactly two variants')
    check(all(o in allowed(f) for f, o in cells['family x format'] if f in v4.FAMILIES), 'a family uses a format outside its set')
    categories = Counter(case['category'] for case in cases)
    check(categories == dict(matrix=24_000, tiny=300, **{'block-boundary': 360, 'extreme-aspect': 200,
                                                         'pixel-limit': 60, 'large-output': 80}), f'category counts {dict(categories)}')
    edge = Counter(spec['kind'].split('-')[0] for spec in specs if not spec['scale'])
    check(edge == dict(tiny=60, block=72, strip=40, huge=6), f'boundary fixtures {dict(edge)}')
    check(all(max(s['dimensions']) <= 16 for s in specs if s['kind'].startswith('tiny-')), 'a tiny source exceeds 16 pixels')
    check({d for s in specs if s['kind'].startswith('block-') for d in s['dimensions']}
          == {e + o for e in v4.BLOCK_EDGES for o in (-1, 0, 1)}, 'block fixtures do not straddle every coding-block edge')
    check(all(max(s['dimensions']) >= 256 * min(s['dimensions']) for s in specs if s['kind'].startswith('strip-'))
          and sum(max(s['dimensions']) >= 1000 * min(s['dimensions']) for s in specs) == 30, 'strip fixtures are not extreme')
    check(all(s['dimensions'][0] * s['dimensions'][1] > 15_000_000 for s in specs if s['kind'].startswith('huge-'))
          and sum(s['dimensions'][0] * s['dimensions'][1] >= 49_900_000 for s in specs) == 3, 'pixel-limit fixtures changed')
    check({s['orientation'] for s in specs} == set(range(1, 9)) and {s['bit_depth'] for s in specs} == {8, 16}
          and {s['frames'] for s in specs} == {1, 3}, 'EXIF orientations 1-8, 16-bit and multi-frame sources are not all present')
    wanted = (['resize ' + mode for mode in IMGPROXY_RESIZE] + ['option ' + option for option in set(oss.values()) - set(EXCLUDED)]
              + [f'{role} {g}' for role in ('gravity', 'crop gravity') for g in IMGPROXY_GRAVITIES]
              + [f'extend gravity {g}' for g in IMGPROXY_GRAVITIES - {'sm', 'fp'}]
              + ['gravity offsets', 'crop gravity offsets', 'extend gravity offsets', 'rotate 90', 'rotate 180', 'rotate 270',
                 'flip h', 'flip v', 'flip hv', 'upscale beyond source', 'output beyond 4K', 'chain of 4+ operations',
                 'chain of 7+ operations', 'exact pixels', 'no auto-rotate on EXIF 5-8', 'fractional crop',
                 'trim equal sides', 'background R:G:B', 'keep metadata', 'keep colour profile'])
    check(not [name for name in wanted if not features[name]], 'a required feature has no workload',
          [name for name in wanted if not features[name]])
    ladder = {fmt: sorted({states[c['id']]['quality'] for c in cases if c['format'] == fmt and c['id'] in states} - {None})
              for fmt in v4.LOSSY}
    check(all(values[0] == 1 and values[-1] == 100 and len(values) >= 18 for values in ladder.values()),
          f'quality does not span 1..100 with at least 18 settings for every lossy output: {ladder}')
    auto = Counter(case['dimensions'][0] >= case['dimensions'][1] for case in cases if case['family'] == 'auto')
    check(len(auto) == 2, 'auto resizing does not exercise both orientations')
    try:
        from benchmark_v4_fixtures import svg
        vectors = [spec for spec in specs if spec['format'] == 'svg']
        for spec in vectors:
            text = svg(spec)
            root = ElementTree.fromstring(text)
            tags = {element.tag.split('}')[-1] for element in root.iter()}
            names = {name.split('}')[-1] for element in root.iter() for name in element.attrib}
            check(root.tag.endswith('}svg') and [int(root.get('width')), int(root.get('height'))] == spec['dimensions']
                  and not tags & {'script', 'image', 'foreignObject', 'style', 'use'} and 'href' not in names
                  and not any(name.startswith('on') for name in names), f'{spec["name"]}: SVG recipe is not a plain static document')
    except Exception as error:  # the recipes are part of the contract: any failure is a violation
        vectors = []
        check(False, f'SVG recipes: {type(error).__name__}: {error}')

    # 5. Pins and workflow.
    try:
        pins_line, workflow_line = runner_checks(lock)
    except Exception as error:  # a missing or malformed file is a violation, not a crash
        pins_line = workflow_line = 'unavailable'
        check(False, f'pins and workflow: {type(error).__name__}: {error}')

    # 6. Summary.
    print(f'{v4.SUITE}: {len(cases)} workloads, {len(specs)} fixtures, {v4.SHARDS} shards, catalog sha256 {lock}')
    table('Category', dict(categories.most_common()), 6, 22)
    table('Source container', dict(Counter(by_name[c['source']]['format'] for c in cases).most_common()), 8, 13)
    table('Output format', v4.counts(cases, 'format'), 7, 13)
    table('Scale (0 = boundary fixtures)', v4.counts(cases, 'scale'), 6, 13)
    table('Tier (work-unit deciles)', dict(sorted(Counter(case['tier'] for case in cases).items())), 10, 9)
    table('Source kind', v4.counts(cases, 'input_kind'), 4, 28)
    table('Family', v4.counts(cases, 'family'), 4, 30)
    table('Processing option, canonical name', dict(used.most_common()), 4, 28)
    grid('Source container x output format', containers, v4.OUTPUTS, lambda r, c: cells['container x format'][r, c])
    grid('Conversion only (no option, or quality alone): source container x output format', containers, v4.OUTPUTS,
         lambda r, c: cells['conversion only, container x format'][r, c])
    grid('Scale x output format', range(6), v4.OUTPUTS, lambda r, c: cells['scale x format'][r, c])
    grid('Tier x output format', tiers, v4.OUTPUTS, lambda r, c: cells['tier x format'][r, c])
    print('\nRequired coverage cells')
    for name, wanted_cells in required.items():
        print(f'  {name}: {sum(1 for cell in wanted_cells if cells[name][cell])} of {len(wanted_cells)} filled')
    print('\nFeatures')
    for name in sorted(features):
        if not name.startswith('option '):
            print(f'  {name}: {features[name]}')
    print('  quality settings per lossy output: ' + ', '.join(f'{fmt} {len(v)} ({v[0]}..{v[-1]})' for fmt, v in ladder.items()))
    print(f'  static SVG recipes parsed: {len(vectors)}')
    print('\nOverlap with V3')
    print(f'  shared (source, options, format) requests: {len(shared_requests)} of {len(cases)}; '
          f'shared identifiers: {len(shared_ids)}; shared fixture names: {len(shared_names)}')
    print(f'  shared fixture dimensions within a kind: {len(kind_shapes)}; within a container: {len(container_shapes)}; '
          f'as a bare size, in another container: {sorted(bare_shapes)}')
    print(f'  options strings also present in V3, after alias normalization: {len(shared_strings)} '
          f'({sum(shared_strings.values())} workloads): ' + ', '.join(f'{k!r} x{n}' for k, n in shared_strings.most_common()))
    print(f'  requests that parse to a V3 request state: {len(shared_states)} strings, {sum(shared_states.values())} workloads')
    print('    justification: the empty string is the only way to ask for a pure conversion, and a flip has three')
    print('    possible values in all; every other V4 options string, and every V4 source file, is absent from V3')
    print(f'  option values shared with V3: {shared or "none"} (quality 1 and 100 are the ends of the range)')
    print(f'  V3 cross-check: the geometry model reproduces the declared size of {len(v3_parsed)} of {len(v3_cases)} V3 workloads')
    print(f'\nParser: {len(RULES["groups"])} Pixstride option groups read from src/network/request; '
          f'{len(used)} used under {len(spellings)} spellings, {len(EXCLUDED)} excluded with a reason, '
          f'{len(set(spellings) & IMGPROXY_PRO)} Pro-only')
    print(f'\nPins: {pins_line}')
    print(f'Workflow: {workflow_line}')
    if FAILURES:
        print(f'\nFAILED: {len(FAILURES)} violations')
        for failure in FAILURES[:60]:
            print('  - ' + failure)
        return 1
    print('\nOK: every check passed')
    return 0


if __name__ == '__main__':
    sys.exit(main())
