"""The call stage's justified rows, ported from `layout::justified` in crates/veil-app.

Each card keeps its picture's shape (width over height), so someone on a phone held upright
gets a tall card beside the wide ones instead of a cropped strip. Every way to break the list
into rows is tried; the winner has the largest sum of log card areas, so a split that gives
one card the stage and crushes the rest into a strip loses. The block is centred.
Returns (x, y, w, h) per aspect, in order. Kept in step with layout.rs by hand.
"""
import math


def _rows(mask, count):
    rows, n = [], 0
    for i in range(count):
        n += 1
        if i + 1 == count or mask & (1 << i):
            rows.append(n)
            n = 0
    return rows


def _heights(aspects, rows, width, gap):
    out, start = [], 0
    for n in rows:
        out.append(max(width - gap * (n - 1), 1.0) / sum(aspects[start:start + n]))
        start += n
    return out


def justified(aspects, x, y, w, h, gap=12.0):
    aspects = [min(max(a, 0.25), 4.0) for a in aspects]
    count = len(aspects)
    best = None
    for mask in range(1 << (count - 1)):
        rows = _rows(mask, count)
        heights = _heights(aspects, rows, w, gap)
        room = max(h - gap * (len(rows) - 1), 1.0)
        scale = min(room / sum(heights), 1.0)
        shown, start = 0.0, 0
        for n, rh in zip(rows, heights):
            shown += sum(math.log(max(a * (rh * scale) ** 2, 1.0)) for a in aspects[start:start + n])
            start += n
        if best is None or shown > best[0]:
            best = (shown, rows, scale)
    _, rows, scale = best
    heights = [rh * scale for rh in _heights(aspects, rows, w, gap)]
    top = y + max((h - sum(heights) - gap * (len(rows) - 1)) / 2, 0)
    cells, start = [], 0
    for n, rh in zip(rows, heights):
        row = aspects[start:start + n]
        width = sum(a * rh for a in row) + gap * (n - 1)
        left = x + max((w - width) / 2, 0)
        for a in row:
            cells.append((left, top, a * rh, rh))
            left += a * rh + gap
        top += rh + gap
        start += n
    return cells
