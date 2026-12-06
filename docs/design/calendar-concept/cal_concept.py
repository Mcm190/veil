"""Builds a FigCraft run script for the Veil calendar concept (CAL-01, clean version).

Usage: python cal_concept.py <logo.png> <out.json>
Every layer is absolutely placed inside its frame; colours are Veil's theme.rs palette.
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), os.pardir, "ui-concept"))
from kit import write_steps  # noqa: E402 (shared with the ui-concept scripts)

LOGO, OUT = sys.argv[1], sys.argv[2]

PAGE, SURFACE, RAISED, TILE, LINE = "#17161C", "#222129", "#2E2D37", "#292831", "#3D3B47"
TEXT, MUTED, ACCENT, DANGER, SPEAK = "#F3F2F7", "#A7A5B4", "#6E6A F0".replace(" ", ""), "#D13438", "#4CC38A"
FONT, ICON = "Segoe UI", "Segoe Fluent Icons"
CAL, CHEV, CLOSE, PLUS, VIDEO, LINK, WIFI = "", "", "", "", "", "", ""
W, H = 1008, 697

steps = []


def rect(x, y, w, h, fill, r=0, stroke=None, name=None, opacity=None):
    props = {"fill": fill, "cornerRadius": r}
    if r:
        props["cornerSmoothing"] = 0.6  # Apple-style continuous corners
    if stroke:
        props.update(stroke=stroke, strokeWeight=1, strokeAlign="inside")
    if opacity is not None:
        props["opacity"] = opacity
    return {"type": "rectangle", "x": x, "y": y, "width": w, "height": h,
            "name": name or "Shape", "props": props}


def ellipse(x, y, d, fill, name="Dot"):
    return {"type": "ellipse", "x": x, "y": y, "width": d, "height": d, "name": name,
            "props": {"fill": fill}}


def text(x, y, s, size=14, weight=400, color=TEXT, w=None, align="left", font=FONT, name=None):
    props = {"fontFamily": font, "fontSize": size, "fontWeight": weight, "fill": color,
             "textAlign": align}
    node = {"type": "text", "x": x, "y": y, "text": s, "name": name or s[:32], "props": props}
    if w:
        node["width"] = w
        props["textAutoResize"] = "height"
    return node


def icon(x, y, glyph, size=16, color=TEXT):
    return text(x, y, glyph, size, 400, color, font=ICON, name="Icon")


def button(x, y, w, h, label, fill, color=TEXT, glyph=None, weight=600, size=14, r=10):
    out = [rect(x, y, w, h, fill, r, name=f"Button {label}")]
    ty = y + (h - size * 1.35) / 2
    if glyph:
        out.append(icon(x + w / 2 - (len(label) * size * 0.27) - 14, ty + 2, glyph, size, color))
        out.append(text(x + 12, ty, label, size, weight, color, w - 24, "center"))
    else:
        out.append(text(x, ty, label, size, weight, color, w, "center"))
    return out


def frame(name, x, children, w=W, h=H, fill=PAGE):
    steps.append({"command": "node.create", "params": {
        "type": "frame", "name": name, "x": x, "y": 0, "width": w, "height": h,
        "props": {"fill": fill, "clip": True}, "children": children, "select": False}})


def home(up_next):
    """Home exactly as today, without the rail, plus `up_next` layers under the cards."""
    lx, rx, cy = 72, 616, 244
    kids = [{"type": "rectangle", "x": 0, "y": 0, "width": 1, "height": 1, "name": "spacer",
             "props": {"fill": PAGE, "opacity": 0}}]
    kids += [rect(lx, cy, 511, 401, SURFACE, 16, LINE, "Start card"),
             text(lx, cy + 22, "Your name", 14, 400, MUTED, 511, "center"),
             rect(lx + 135, cy + 47, 240, 34, RAISED, 8),
             text(lx + 135, cy + 55, "Sam", 14, 400, TEXT, 240, "center"),
             *button(lx + 135, cy + 102, 240, 40, "New call", ACCENT, glyph=VIDEO, weight=400),
             rect(lx + 20, cy + 172, 471, 1, LINE),
             text(lx, cy + 196, "Join a call", 18, 400, TEXT, 511, "center"),
             rect(lx + 135, cy + 233, 240, 34, RAISED, 8),
             text(lx + 135, cy + 241, "Paste an invite link (veil:...)", 14, 400, MUTED, 240, "center"),
             *button(lx + 135, cy + 284, 240, 40, "Join", RAISED, glyph=LINK, weight=400),
             *button(lx + 135, cy + 340, 240, 40, "Find nearby calls", RAISED, glyph=WIFI, weight=400),
             rect(rx, cy, 319, 401, SURFACE, 16, LINE, "Setup card"),
             text(rx, cy + 22, "Active setup", 20, 400, TEXT, 319, "center"),
             text(rx + 20, cy + 64, "Switch to a saved setup for your next call.", 14, 400, MUTED, 279, "center"),
             rect(rx + 20, cy + 179, 279, 1, LINE),
             text(rx, cy + 196, "Your setup", 16, 400, TEXT, 319, "center"),
             rect(rx + 40, cy + 220, 240, 36, RAISED, 8),
             text(rx + 54, cy + 229, "Default", 14, 400, TEXT),
             text(rx + 60, cy + 264, "Calls\nJoining\nServers\nHosting", 12, 400, MUTED),
             text(rx + 150, cy + 264, "Internet + local\nDirect allowed\nBuilt in\nNot verified", 14, 400, TEXT),
             text(rx, cy + 358, "Manage connections", 14, 400, "#8683F5", 319, "center")]
    kids.append({"type": "rectangle", "x": 441, "y": 92, "width": 126, "height": 126,
                 "name": "Logo slot", "props": {"fill": PAGE}})
    return kids + up_next


def scrim():
    return rect(0, 0, W, H, "#000000", name="Scrim", opacity=0.55)


def sheet(x, y, w, h, title, action=None):
    """A centred sheet: large title on top, content below, actions at the bottom (One UI)."""
    out = [rect(x, y, w, h, SURFACE, 22, LINE, f"Sheet {title}"),
           rect(x + w / 2 - 18, y + 8, 36, 4, LINE, 2, name="Grabber"),
           text(x + 28, y + 30, title, 26, 600, TEXT)]
    if action:
        out += [ellipse(x + w - 64, y + 30, 36, RAISED, "Add"),
                icon(x + w - 54, y + 39, action, 16)]
    out += [ellipse(x + w - 64 - (44 if action else 0), y + 30, 36, RAISED, "Close"),
            icon(x + w - 55 - (44 if action else 0), y + 40, CLOSE, 14, MUTED)]
    return out


# 1. Home, a meeting later today: one quiet line, nothing else changes.
up_next = [icon(398, 667, CAL, 14, MUTED),
           text(420, 664, "Design review · 10:30", 14, 400, MUTED),
           icon(578, 668, CHEV, 11, MUTED)]
frame("1 Home · up next", 0, home(up_next))

# 2. Home, starting in under 5 minutes: the same line becomes a capsule with one action.
soon = [rect(312, 656, 384, 36, "#2B2A45", 18, "#4A47A0", "Soon capsule"),
        ellipse(330, 670, 8, ACCENT, "Live dot"),
        text(346, 664, "Design review starts in 4 min", 14, 600, TEXT),
        rect(578, 661, 70, 26, ACCENT, 13, name="Start"),
        text(578, 665, "Start", 13, 600, TEXT, 70, "center"),
        icon(662, 668, CLOSE, 11, MUTED)]
frame("2 Home · starting soon", W + 120, home(soon))

# 3. Meetings sheet: an agenda list, no grid.
sx, sy, sw, sh = 284, 48, 440, 600
rows = [("Today", [("10:30", "Design review", "You host", ACCENT),
                   ("14:00", "Pairing on CAL-01", "From Ada", SPEAK)]),
        ("Tomorrow", [("09:00", "Standup", "You host · daily", ACCENT)]),
        ("Tue 8 Dec", [("10:00", "Planning with Grace", "From Grace", SPEAK),
                       ("16:00", "Demo Friday dry run", "You host", ACCENT)])]
kids = home([]) + [scrim()] + sheet(sx, sy, sw, sh, "Meetings", PLUS)
y = sy + 92
for day, items in rows:
    kids.append(text(sx + 28, y, day.upper(), 12, 600, MUTED))
    y += 26
    for i, (t, title, sub, dot) in enumerate(items):
        kids += [rect(sx + 16, y, sw - 32, 58, RAISED if (day, i) == ("Today", 0) else SURFACE, 14,
                      name=f"Row {title}"),
                 text(sx + 32, y + 18, t, 15, 600, TEXT),
                 ellipse(sx + 92, y + 25, 8, dot),
                 text(sx + 110, y + 9, title, 15, 600, TEXT),
                 text(sx + 110, y + 31, sub, 13, 400, MUTED),
                 icon(sx + sw - 44, y + 22, CHEV, 12, MUTED)]
        y += 62
    y += 10
kids += [rect(sx + 20, sy + sh - 64, sw - 40, 1, LINE),
         text(sx + 28, sy + sh - 44, "Import .ics", 14, 400, "#8683F5"),
         text(sx + sw - 220, sy + sh - 44, "Plans only. No invites kept.", 13, 400, MUTED, 192, "right")]
frame("3 Meetings", 2 * (W + 120), kids)

# 4. New meeting sheet: five fields, sensible defaults, notes folded away.
kids = home([]) + [scrim()] + sheet(sx, sy, sw, sh, "New meeting")


def field(y, label, value, muted=False, chevron=True):
    out = [text(sx + 28, y, label, 13, 400, MUTED),
           rect(sx + 28, y + 22, sw - 56, 44, RAISED, 12, name=f"Field {label}"),
           text(sx + 44, y + 33, value, 15, 400, MUTED if muted else TEXT)]
    if chevron:
        out.append(icon(sx + sw - 56, y + 37, CHEV, 11, MUTED))
    return out


kids += field(sy + 88, "Title", "Design review", chevron=False)
kids += [text(sx + 28, sy + 170, "When", 13, 400, MUTED),
         rect(sx + 28, sy + 192, 236, 44, RAISED, 12, name="Date"),
         text(sx + 44, sy + 203, "Sun 6 Dec", 15, 400, TEXT),
         rect(sx + 272, sy + 192, 140, 44, RAISED, 12, name="Time"),
         text(sx + 272, sy + 203, "10:30", 15, 600, TEXT, 140, "center")]
kids += [text(sx + 28, sy + 252, "Length", 13, 400, MUTED),
         rect(sx + 28, sy + 274, sw - 56, 40, TILE, 12, name="Segmented length")]
for i, label in enumerate(["15m", "30m", "45m", "1h", "More"]):
    seg = (sw - 64) / 5
    if label == "1h":
        kids.append(rect(sx + 32 + i * seg, sy + 278, seg, 32, ACCENT, 9, name="Selected"))
    kids.append(text(sx + 32 + i * seg, sy + 285, label, 14, 600 if label == "1h" else 400,
                     TEXT if label == "1h" else MUTED, seg, "center"))
kids += field(sy + 330, "Remind me", "5 min before")
kids += field(sy + 412, "People", "Optional", muted=True, chevron=False)
kids += [text(sx + 28, sy + 492, "+ Add notes", 14, 400, "#8683F5")]
kids += button(sx + 28, sy + sh - 72, 180, 44, "Cancel", RAISED, r=12)
kids += button(sx + sw - 208, sy + sh - 72, 180, 44, "Save", ACCENT, r=12)
frame("4 New meeting", 3 * (W + 120), kids)

# 5. Meeting details: one primary action.
kids = home([]) + [scrim()] + sheet(sx, sy + 80, sw, 440, "Design review")
dy = sy + 80
kids += [icon(sx + 28, dy + 84, CAL, 15, MUTED),
         text(sx + 52, dy + 80, "Today, 10:30 – 11:30", 15, 400, TEXT),
         text(sx + 52, dy + 104, "Europe/London", 13, 400, MUTED),
         ellipse(sx + 32, dy + 142, 8, ACCENT),
         text(sx + 52, dy + 134, "You host · Ada, Grace", 15, 400, TEXT),
         rect(sx + 28, dy + 176, sw - 56, 72, TILE, 12, name="Notes"),
         text(sx + 44, dy + 188, "Walk through the slimmer calendar and agree the entry point.",
              14, 400, MUTED, sw - 88)]
kids += button(sx + 28, dy + 268, sw - 56, 48, "Start call", ACCENT, glyph=VIDEO, r=12)
kids += button(sx + 28, dy + 326, (sw - 64) / 2, 40, "Copy invitation", RAISED, weight=400, r=12)
kids += button(sx + 36 + (sw - 64) / 2, dy + 326, (sw - 64) / 2, 40, "Save .ics", RAISED, weight=400, r=12)
kids += [text(sx, dy + 390, "Delete meeting", 14, 400, DANGER, sw, "center")]
frame("5 Meeting details", 4 * (W + 120), kids)

# 6. Ethos board.
notes = [
    ("Rams: less, but better", "The calendar only exists to start a call on time. No grid, no mini month, "
     "no working hours. A list of what is next does the job."),
    ("Rams: unobtrusive", "Home stays exactly as it is. No rail, no badge, no standing banner. One quiet line "
     "appears only when a meeting is coming, and becomes a capsule only in the last 5 minutes."),
    ("Apple: clarity and deference", "Sheets over Home, not a new page. Large title, plain rows, one accent "
     "action per screen. Continuous corners (smoothing 0.6). Defaults chosen for you: 1 h, 5 min reminder."),
    ("Samsung One UI: execution", "Title at the top, actions at the bottom within thumb reach. Big rounded "
     "rows (58 px) and 44 px controls. Segmented length instead of a dropdown."),
    ("Veil rules kept", "Plans only: invites are made when the call starts. Local file. Import .ics stays, "
     "as a quiet link. Short labels; detail in tooltips."),
]
kids = [text(48, 40, "Calendar concept · ethos", 28, 600, TEXT)]
y = 104
for head, body in notes:
    kids += [rect(48, y, 912, 100, SURFACE, 16, LINE, head),
             text(72, y + 18, head, 16, 600, TEXT),
             text(72, y + 46, body, 14, 400, MUTED, 864)]
    y += 112
frame("0 Ethos", -(W + 120), kids)

# The real logo (crates/veil-app/assets/veil-256.png) on every Home-based frame, at page
# coordinates over its slot. Frames 3 to 5 have the scrim over Home, so dim the logo there too.
# shortcut: frame ids are what a fresh document hands out (seen in a dry run); if the frame
# trees change, re-read them from the run output.
FRAME_IDS = [2, 35, 71, 145, 209]
for fid in FRAME_IDS:
    steps.append({"command": "image.place", "params": {
        "path": LOGO, "parent": fid, "x": 441, "y": 92, "width": 126, "height": 126,
        "name": "Veil logo", "mode": "fit"}})
    # Just above the logo slot, so a sheet's scrim stays on top of it.
    steps.append({"command": "node.reparent", "params": {"parent": fid, "index": len(home([]))}})
write_steps(OUT, steps, indent=1)
