"""Drawing helpers for FigCraft run scripts: Veil's palette (theme.rs) and layer builders.

Every helper returns node.create params (or a list of them) positioned inside a frame.
write_steps is the only way a script writes its output: it refuses paths outside the temp
folder and docs/design, so a mistyped or hostile argument cannot write elsewhere.
"""
import json
import os
import sys
import tempfile

# Where a script may write: the temp folder (build.py) and the concept folders (docs/design).
TEMP_ROOT = os.path.realpath(tempfile.gettempdir()) + os.sep
DESIGN_ROOT = os.path.realpath(os.path.join(os.path.dirname(__file__), os.pardir)) + os.sep


def write_steps(path, data, indent=None):
    """Write `data` as JSON to `path`, only inside the temp folder or docs/design."""
    real = os.path.realpath(path)
    if not (real.startswith(TEMP_ROOT) or real.startswith(DESIGN_ROOT)):
        sys.exit(f"refusing to write outside the temp folder or docs/design: {path}")
    with open(real, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=indent)

PAGE, SURFACE, RAISED, TILE, LINE = "#17161C", "#222129", "#2E2D37", "#292831", "#3D3B47"
TEXT, MUTED, ACCENT, LINK = "#F3F2F7", "#A7A5B4", "#6E6AF0", "#8683F5"
DANGER, SPEAK, WARN = "#D13438", "#4CC38A", "#E8B34B"
FONT, ICON = "Segoe UI", "Segoe Fluent Icons"

# Segoe Fluent Icons code points.
G = {
    "cal": "", "chev": "", "down": "", "close": "", "plus": "",
    "video": "", "link": "", "wifi": "", "mic": "", "micoff": "",
    "share": "", "smile": "", "chat": "", "people": "", "more": "",
    "lock": "", "settings": "", "hangup": "", "pencil": "",
    "arrow": "", "check": "", "copy": "", "shield": "", "info": "",
}


G.update({
    "back": "", "warn": "", "refresh": "", "search": "",
    "volume": "", "folder": "", "key": "", "sync": "",
    "block": "", "error": "", "clock": "", "grid": "",
    "full": "", "flip": "", "qr": "", "download": "",
    "camera": "", "speaker": "", "send": "", "hand": "",
})

CHIPS = ("chip", "capsule", "switch", "grabber")


def soft(r, w, h, name):
    """Restrained corners (design-ethos): the radius a shape gets, from the one it asked for.

    Only chips, switches and grabbers stay capsules. Other capsules become rounded
    rectangles: buttons 10, small labels 6, bars 14. Sheets and panels 16, tiles and rows 12,
    controls 10. Small radii are kept.
    """
    if any(c in name.lower() for c in CHIPS):
        return r
    if r * 2 >= min(w, h) - 1:
        side = min(w, h)
        return 6 if side <= 28 else 14 if side >= 56 else 10
    if r >= 20:
        return 16
    if r >= 16:
        return 12
    if r >= 12:
        return 10
    return r


def rect(x, y, w, h, fill, r=0, stroke=None, name="Shape", opacity=None):
    r = soft(r, w, h, name)
    props = {"fill": fill, "cornerRadius": r}
    if r:
        props["cornerSmoothing"] = 0.6  # continuous corners
    if stroke:
        props.update(stroke=stroke, strokeWeight=1, strokeAlign="inside")
    if opacity is not None:
        props["opacity"] = opacity
    return {"type": "rectangle", "x": x, "y": y, "width": w, "height": h, "name": name,
            "props": props}


def circle(x, y, d, fill, name="Circle", stroke=None):
    props = {"fill": fill}
    if stroke:
        props.update(stroke=stroke, strokeWeight=2, strokeAlign="inside")
    return {"type": "ellipse", "x": x, "y": y, "width": d, "height": d, "name": name,
            "props": props}


def text(x, y, s, size=14, weight=400, color=TEXT, w=None, align="left", font=FONT, name=None):
    props = {"fontFamily": font, "fontSize": size, "fontWeight": weight, "fill": color,
             "textAlign": align}
    node = {"type": "text", "x": x, "y": y, "text": s, "name": name or s[:32], "props": props}
    if w:
        node["width"] = w
        props["textAutoResize"] = "height"
    return node


def icon(x, y, glyph, size=16, color=TEXT, w=None):
    """A glyph; with `w`, centred in a box that wide starting at x."""
    return text(x, y, G.get(glyph, glyph), size, 400, color, w, "center" if w else "left",
                ICON, "Icon " + glyph)


def round_button(cx, cy, d, glyph, fill=RAISED, color=TEXT, size=18, name=None):
    """A square icon button with restrained corners, centred on (cx, cy)."""
    return [rect(cx - d / 2, cy - d / 2, d, d, fill, round(d * 0.24), name=name or f"Button {glyph}"),
            icon(cx - d / 2, cy - size * 0.62, glyph, size, color, d)]


def pill(x, y, w, h, label, fill, color=TEXT, weight=600, size=14, glyph=None, name=None):
    """A capsule button with an optional leading glyph."""
    out = [rect(x, y, w, h, fill, h / 2, name=name or f"Button {label}")]
    ty = y + (h - size * 1.33) / 2
    if glyph:
        # Glyph and label centred together; Segoe UI averages about 0.55 em per character.
        group = size + 8 + len(label) * size * 0.55
        gx = x + (w - group) / 2
        out.append(icon(gx, ty + 2, glyph, size, color))
        out.append(text(gx + size + 8, ty, label, size, weight, color))
    else:
        out.append(text(x, ty, label, size, weight, color, w, "center"))
    return out


def field(x, y, w, value, muted=False, h=44, trailing=None):
    out = [rect(x, y, w, h, RAISED, 12, name="Field"),
           text(x + 16, y + (h - 19) / 2, value, 15, 400, MUTED if muted else TEXT)]
    if trailing:
        out.append(icon(x + w - 34, y + (h - 16) / 2, trailing, 12, MUTED))
    return out


def switch(x, y, on):
    out = [rect(x, y, 44, 26, ACCENT if on else LINE, 13, name="Switch")]
    out.append(circle(x + (21 if on else 3), y + 3, 20, "#FFFFFF", "Knob"))
    return out


def avatar(cx, cy, d, initials, fill):
    return [circle(cx - d / 2, cy - d / 2, d, fill, f"Avatar {initials}"),
            text(cx - d / 2, cy - d * 0.27, initials, d * 0.36, 600, "#FFFFFF", d, "center")]


class Board:
    """Frames laid out in a row, and where the real logo goes in them (for build.py)."""

    def __init__(self, w, h, step):
        self.w, self.h, self.step, self.steps, self.logos = w, h, step, [], []

    def add(self, name, kids, logo=None, index=None):
        """`logo` is (x, y, size); `index` its place among the children (None: on top)."""
        if logo:
            self.logos.append([len(self.steps), *logo, index])
        frame(self.steps, name, len(self.steps) * self.step, kids, self.w, self.h)

    def save(self, path):
        write_steps(path, self.steps)
        write_steps(path + ".logos", self.logos)


def frame(steps, name, x, children, w, h, fill=PAGE):
    steps.append({"command": "node.create", "params": {
        "type": "frame", "name": name, "x": x, "y": 0, "width": w, "height": h,
        "props": {"fill": fill, "clip": True}, "children": children, "select": False}})
