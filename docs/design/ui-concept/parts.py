"""Desktop parts shared by start_ui.py and incall_ui.py: dialogs, menus, settings groups.

Every part returns layers for a 1280x800 frame, in the house rules of kit.py (soft corners,
one accent action, short labels). `dialog` follows screens/dialog.rs: a card over the dimmed
page, close at the top left beside a centred title, the main action on the right.
"""
import random

from kit import (ACCENT, DANGER, LINE, LINK, MUTED, PAGE, RAISED, SPEAK, SURFACE, TEXT, TILE,
                 circle, icon, pill, rect, round_button, switch, text)
from screens import BACK, H, W, call_view

PX, PY, PW, PH = 920, 72, 344, 628  # the in-call side panel
X0, IW = PX + 16, PW - 32


def scrim(opacity=0.55):
    return rect(0, 0, W, H, "#000000", name="Scrim", opacity=opacity)


def dialog(title, w, h, y=None):
    """The house dialog; returns (layers, x, y) so callers place content inside it."""
    x, y = (W - w) / 2, (H - h) / 2 if y is None else y
    return [scrim(), rect(x, y, w, h, SURFACE, 16, LINE, f"Dialog {title}"),
            *round_button(x + 34, y + 34, 32, "close", RAISED, MUTED, 11, "Close"),
            text(x + 60, y + 24, title, 18, 600, TEXT, w - 120, "center")], x, y


def pair(x, y, w, left, right, fill=ACCENT, h=44):
    """Two buttons of one width either side of the centre line; the main one on the right."""
    half = (w - 12) / 2
    return [*pill(x, y, half, h, left, RAISED, size=14),
            *pill(x + half + 12, y, half, h, right, fill, size=14)]


def back(label="Home"):
    return [icon(28, 30, BACK, 14, MUTED), text(48, 26, label, 14, 400, MUTED)]


def head(x, y, label):
    return text(x + 4, y, label.upper(), 12, 600, MUTED)


def group(x, y, w, rows, rh=52, fill=SURFACE):
    """A grouped list. Each row: (label, value, kind), kind one of chev, on, off, tick, None."""
    out = [rect(x, y, w, rh * len(rows), fill, 16, name="Group")]
    for i, (label, value, kind) in enumerate(rows):
        ry = y + i * rh
        if i:
            out.append(rect(x + 20, ry, w - 20, 1, LINE, name="Separator"))
        out.append(text(x + 20, ry + (rh - 20) / 2, label, 15, 400, TEXT))
        right = x + w - 20
        if kind in ("on", "off"):
            out += switch(right - 44, ry + (rh - 26) / 2, kind == "on")
            right -= 56
        elif kind == "chev":
            out.append(icon(right - 10, ry + (rh - 12) / 2, "chev", 11, MUTED))
            right -= 22
        elif kind == "tick":
            out.append(icon(right - 14, ry + (rh - 16) / 2, "check", 14, ACCENT))
            right -= 26
        if value:
            out.append(text(right - 220, ry + (rh - 20) / 2, value, 15, 400, MUTED, 220, "right"))
    return out


def menu(x, y, w, items, name="Menu"):
    """A pop-up menu built like call_menus.rs: headings, tick rows, sliders, switches, red rows.

    Items: ("name", s) | ("head", s) | ("tick", s, on) | ("row", s, value) | ("slider", s, frac) |
    ("switch", s, on) | ("seg", [labels], i) | ("danger", s) | ("sep",). Returns (layers, height).
    """
    sizes = {"name": 36, "head": 30, "tick": 38, "row": 38, "slider": 44, "switch": 42, "seg": 46,
             "danger": 38, "sep": 13}
    h = 12 + sum(sizes[i[0]] for i in items)
    out = [rect(x, y, w, h, SURFACE, 16, LINE, name)]
    cy = y + 8
    for item in items:
        kind = item[0]
        if kind == "name":
            out.append(text(x + 18, cy + 9, item[1], 15, 600, TEXT))
        elif kind == "head":
            out.append(text(x + 18, cy + 10, item[1].upper(), 11, 600, MUTED))
        elif kind == "tick":
            if item[2]:
                out.append(icon(x + 16, cy + 12, "check", 13, ACCENT))
            out.append(text(x + 42, cy + 9, item[1], 14, 400, TEXT))
        elif kind == "row":
            out.append(text(x + 42, cy + 9, item[1], 14, 400, TEXT))
            if item[2]:
                out.append(text(x + w - 160, cy + 9, item[2], 14, 400, MUTED, 120, "right"))
            out.append(icon(x + w - 30, cy + 13, "chev", 10, MUTED))
        elif kind == "slider":
            out += [icon(x + 16, cy + 13, "volume", 13, MUTED),
                    rect(x + 42, cy + 20, w - 66, 4, LINE, 2, name="Track"),
                    rect(x + 42, cy + 20, (w - 66) * item[2], 4, ACCENT, 2, name="Level"),
                    circle(x + 42 + (w - 66) * item[2] - 8, cy + 14, 16, TEXT, "Thumb")]
        elif kind == "switch":
            out += [text(x + 42, cy + 11, item[1], 14, 400, TEXT),
                    *switch(x + w - 60, cy + 8, item[2])]
        elif kind == "seg":
            labels, on = item[1], item[2]
            out.append(rect(x + 12, cy + 4, w - 24, 36, TILE, 10, name="Segmented"))
            seg = (w - 32) / len(labels)
            for i, s in enumerate(labels):
                if i == on:
                    out.append(rect(x + 16 + i * seg, cy + 8, seg, 28, RAISED, 8, name="Selected"))
                out.append(text(x + 16 + i * seg, cy + 13, s, 13, 600 if i == on else 400,
                                TEXT if i == on else MUTED, seg, "center"))
        elif kind == "danger":
            out.append(text(x + 42, cy + 9, item[1], 14, 400, DANGER))
        elif kind == "sep":
            out.append(rect(x + 12, cy + 6, w - 24, 1, LINE, name="Separator"))
        cy += sizes[kind]
    return out, h


def shell(title, action=None, sub=None, grid=True):
    """An in-call side panel beside the shrunk grid (as panels_ui.py draws them)."""
    kids = (call_view(900, panel=True) if grid else []) + [
        rect(PX, PY, PW, PH, SURFACE, 16, LINE, f"Panel {title}"),
        text(PX + 24, PY + 22, title, 22, 600, TEXT),
        *round_button(PX + PW - 38, PY + 38, 34, "close", RAISED, MUTED, 12, "Close")]
    if sub:
        kids.append(text(PX + 24, PY + 54, sub, 13, 400, MUTED))
    if action:
        label, fill, glyph = action
        kids += pill(X0, PY + PH - 64, IW, 48, label, fill, glyph=glyph)
    return kids


def toast(y, message, action=None, cx=640):
    """A short notice that goes by itself; at most one quiet action."""
    w = len(message) * 7.6 + (120 if action else 48)
    x = cx - w / 2
    out = [rect(x, y, w, 44, RAISED, 22, LINE, "Toast"), text(x + 20, y + 12, message, 14, 400, TEXT)]
    if action:
        out += pill(x + w - 92, y + 6, 80, 32, action, ACCENT, size=13)
    return out


def spinner(cx, cy, d=22):
    """A ring with a bright arc start: still pictures of a spinner."""
    return [circle(cx - d / 2, cy - d / 2, d, PAGE, "Spinner", LINE),
            circle(cx - 3, cy - d / 2 - 1, 6, ACCENT, "Spinner head")]


def qr(x, y, size, seed=7, n=25):
    """A stand-in QR: finder squares in three corners, seeded modules elsewhere."""
    m = size / n
    out = [rect(x - 12, y - 12, size + 24, size + 24, "#FFFFFF", 12, name="QR card")]
    rnd = random.Random(seed)
    finder = [(0, 0), (n - 7, 0), (0, n - 7)]

    def in_finder(i, j):
        return any(fx <= i < fx + 7 and fy <= j < fy + 7 for fx, fy in finder)

    for fx, fy in finder:
        out += [rect(x + fx * m, y + fy * m, 7 * m, 7 * m, "#111111", name="Finder"),
                rect(x + (fx + 1) * m, y + (fy + 1) * m, 5 * m, 5 * m, "#FFFFFF", name="Finder"),
                rect(x + (fx + 2) * m, y + (fy + 2) * m, 3 * m, 3 * m, "#111111", name="Finder")]
    for j in range(n):
        for i in range(n):
            if not in_finder(i, j) and rnd.random() < 0.45:
                out.append(rect(x + i * m, y + j * m, m, m, "#111111", name="Module"))
    return out


def status_icon(x, y, state):
    """A check, a warning or a cross for check results."""
    glyph, colour = {"ok": ("check", SPEAK), "note": ("info", MUTED), "warn": ("warn", "#E8B34B"),
                     "fail": ("close", DANGER)}[state]
    return icon(x, y, glyph, 14, colour)


def tone_link(x, y, s, w=None, align="left"):
    return text(x, y, s, 14, 400, LINK, w, align)
