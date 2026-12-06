"""Phone parts for mobile_ui.py: a 390x844 screen, its status bar, bottom sheets, the call.

Same palette and corner rule as kit.py. Phone rules: the main action sits at the bottom in
thumb reach (PRIMARY_Y), panels are bottom sheets with a grabber and Done (mobile/sheet.rs),
touch targets stay 44 or more, and nothing explains itself at length on screen.
"""
from kit import (ACCENT, DANGER, LINE, LINK, MUTED, PAGE, RAISED, SPEAK, SURFACE, TEXT, TILE,
                 WARN, avatar, circle, icon, pill, rect, round_button, text)
from screens import BACK, PEOPLE

MW, MH = 390, 844
X, CW = 16, 358            # content edge and width
PRIMARY_Y = 758            # the bottom action, above the home indicator
BAR_Y = 748                # the call bar


def screen(kids, dark_status=False):
    """Status bar on top, home indicator below; the screen's layers between them."""
    top = [text(28, 14, "9:41", 15, 600, TEXT),
           icon(316, 17, "wifi", 13, TEXT),
           rect(338, 18, 26, 12, PAGE, 3, TEXT, "Battery"),
           rect(340, 20, 18, 8, TEXT, 2, name="Battery level")]
    return top + kids + [rect(128, 830, 134, 5, TEXT, 3, name="Grabber home", opacity=0.6)]


def primary(label, fill=ACCENT, glyph=None, y=PRIMARY_Y):
    return pill(X, y, CW, 52, label, fill, glyph=glyph)


def pair(left, right, fill=ACCENT, y=PRIMARY_Y, h=52):
    half = (CW - 12) / 2
    return [*pill(X, y, half, h, left, RAISED), *pill(X + half + 12, y, half, h, right, fill)]


def nav(title, back="Home", right=None):
    """Back on the top left, a large title under it; `right` adds layers on the top row."""
    out = [icon(14, 58, BACK, 15, LINK), text(34, 54, back, 16, 400, LINK),
           text(20, 92, title, 30, 600, TEXT)]
    return out + (right or [])


def head(y, label, x=X):
    return text(x + 4, y, label.upper(), 12, 600, MUTED)


def sheet(top, title, done="Done"):
    """A bottom sheet over a dimmed page: grabber, centred title, Done on the right."""
    out = [rect(0, 0, MW, MH, "#000000", name="Scrim", opacity=0.55),
           rect(0, top, MW, MH - top + 24, SURFACE, 24, name="Sheet"),
           rect(MW / 2 - 18, top + 8, 36, 5, LINE, 3, name="Grabber"),
           text(70, top + 26, title, 17, 600, TEXT, MW - 140, "center")]
    if done:
        out.append(text(MW - 96, top + 26, done, 16, 400, LINK, 76, "right"))
    return out


def toast(y, message, action=None):
    w = len(message) * 7.4 + (104 if action else 40)
    x = (MW - w) / 2
    out = [rect(x, y, w, 44, RAISED, 22, LINE, "Toast"), text(x + 18, y + 12, message, 14, 400, TEXT)]
    if action:
        out += pill(x + w - 82, y + 6, 72, 32, action, ACCENT, size=13)
    return out


def call_header(title="Weekly sync", timer="00:25", demo=True, extra=None):
    out = [text(20, 54, title, 17, 600, TEXT), icon(124, 58, "lock", 13, SPEAK)]
    if timer:
        out.append(text(144, 54, timer, 15, 400, MUTED))
    if demo:
        out += [rect(196, 52, 52, 24, "#3A3222", 12, name="Demo chip"),
                text(196, 55, "Demo", 12, 600, WARN, 52, "center")]
    out += round_button(352, 64, 36, "flip", RAISED, TEXT, 14, "Flip camera")
    return out + (extra or [])


def call_bar(dots=True):
    """Mute, video, chat, people, more, then Leave: one row in thumb reach."""
    b, gap = 48, 10
    glyphs = [("micoff", "#4A2A30", DANGER), ("video", RAISED, TEXT), ("chat", RAISED, TEXT),
              ("people", RAISED, TEXT), ("more", RAISED, TEXT), ("hangup", DANGER, "#FFFFFF")]
    w = 6 * b + 5 * gap + 20
    x0 = (MW - w) / 2
    out = [rect(x0, BAR_Y, w, 68, SURFACE, 34, LINE, "Control bar")]
    for i, (g, fill, col) in enumerate(glyphs):
        cx = x0 + 10 + b / 2 + i * (b + gap)
        out += round_button(cx, BAR_Y + 34, b, g, fill, col, 17)
        if dots and g in ("chat", "people"):
            out.append(circle(cx + b / 2 - 12, BAR_Y + 14, 8, ACCENT if g == "chat" else WARN,
                              "Dot"))
    return out


def tile(x, y, w, h, person, d=64, speaking=False):
    ini, name, colour, muted = person
    t = rect(x, y, w, h, TILE, 16, SPEAK if speaking else None, f"Tile {ini}")
    if speaking:
        t["props"]["strokeWeight"] = 2
    label = name.split(" (")[0].split(" ")[0]
    lw = len(label) * 7.2 + (32 if muted else 16)
    out = [t, *avatar(x + w / 2, y + h / 2 - 6, d, ini, colour),
           rect(x + 8, y + h - 32, lw, 24, "#000000", 12, name="Label", opacity=0.45)]
    if muted:
        out.append(icon(x + 15, y + h - 27, "micoff", 10, DANGER))
    out.append(text(x + (30 if muted else 16), y + h - 29, label, 12, 400, TEXT))
    return out


def grid(people=PEOPLE, top=92, bottom=736):
    """Two columns; an odd last person takes the full width."""
    rows = [people[i:i + 2] for i in range(0, len(people), 2)]
    th = (bottom - top - 10 * (len(rows) - 1)) / len(rows)
    out = []
    for r, row in enumerate(rows):
        y = top + r * (th + 10)
        tw = (CW - 10) / 2 if len(row) == 2 else CW
        for j, p in enumerate(row):
            out += tile(X + j * (tw + 10), y, tw, th, p, speaking=p[0] == "AO")
    return out


def call(extra=None, dots=True, people=PEOPLE, header=None):
    """The phone call: header, grid, bar."""
    return call_header(**(header or {})) + grid(people) + (extra or []) + call_bar(dots)


def own(y=92, h=560, label="You"):
    """Your own picture filling the stage."""
    return [rect(X, y, CW, h, TILE, 16, name="Own tile"), *avatar(MW / 2, y + h / 2 - 10, 112,
                                                                  "SP", "#5E8A2E")]


def ticks(y, rows, x=X, w=CW):
    """Rows with a tick on the chosen one, as a group."""
    out = [rect(x, y, w, 48 * len(rows), TILE, 12, name="Choices")]
    for i, (label, on) in enumerate(rows):
        ry = y + i * 48
        if i:
            out.append(rect(x + 16, ry, w - 16, 1, LINE, name="Separator"))
        out.append(text(x + 16, ry + 14, label, 15, 400, TEXT))
        if on:
            out.append(icon(x + w - 32, ry + 16, "check", 14, ACCENT))
    return out


def slider(y, frac, x=X, w=CW):
    return [icon(x + 4, y - 7, "volume", 14, MUTED),
            rect(x + 30, y, w - 40, 4, LINE, 2, name="Track"),
            rect(x + 30, y, (w - 40) * frac, 4, ACCENT, 2, name="Level"),
            circle(x + 30 + (w - 40) * frac - 10, y - 8, 20, TEXT, "Thumb")]


def seg(y, labels, on, x=X, w=CW):
    out = [rect(x, y, w, 40, TILE, 10, name="Segmented")]
    sw = (w - 8) / len(labels)
    for i, s in enumerate(labels):
        if i == on:
            out.append(rect(x + 4 + i * sw, y + 4, sw, 32, RAISED, 8, name="Selected"))
        out.append(text(x + 4 + i * sw, y + 11, s, 14, 600 if i == on else 400,
                        TEXT if i == on else MUTED, sw, "center"))
    return out


def badge(glyph, colour, y=250):
    return [rect(MW / 2 - 44, y, 88, 88, TILE, 22, name="Badge"),
            icon(MW / 2 - 44, y + 24, glyph, 34, colour, 88)]


def centre(y, s, size=15, weight=400, colour=MUTED, x=24, w=MW - 48):
    return text(x, y, s, size, weight, colour, w, "center")


__all__ = ["ACCENT", "DANGER", "LINE", "LINK", "MUTED", "PAGE", "RAISED", "SPEAK", "SURFACE",
           "TEXT", "TILE", "WARN", "avatar", "circle", "icon", "pill", "rect", "round_button",
           "text", "PEOPLE", "MW", "MH", "X", "CW", "PRIMARY_Y", "BAR_Y", "screen", "primary",
           "pair", "nav", "head", "sheet", "toast", "call_header", "call_bar", "tile", "grid",
           "call", "own", "ticks", "slider", "seg", "badge", "centre"]
