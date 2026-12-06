"""Shared screens of the Veil UI concept: Home, Pre-join and the call view.

Used by ui_concept.py (the whole UI) and calendar_ui.py (the calendar on it), so both draw
the same screens. Each returns a list of layers for a 1280x800 frame.
"""
from kit import (ACCENT, DANGER, LINE, LINK, MUTED, PAGE, RAISED, SPEAK, SURFACE, TEXT, TILE,
                 WARN, avatar, circle, field, icon, pill, rect, round_button, text)

W, H = 1280, 800
BACK = ""  # Segoe Fluent ChevronLeft
PEOPLE = [("AM", "Alex Morgan (You)", "#A83E6C", True), ("AO", "Amara Okafor", "#A83E6C", False),
          ("KW", "Kenji Watanabe", "#A83E6C", False), ("LF", "Lucía Fernández", "#5B5BD6", True),
          ("SP", "Sam Patel", "#5E8A2E", False)]


TODAY = [("10:30", "Design review"), ("14:00", "Pairing on CAL-01"), ("16:00", "Demo dry run")]


def up_next(rows=TODAY):
    """Today's next meetings (at most 3) as quiet rows, and Calendar, which opens the calendar.

    With no meetings left today only the Calendar link shows.
    """
    x, w, y = 480, 320, 572
    out = [text(x, y, "TODAY" if rows else "NO MORE MEETINGS TODAY", 12, 600, MUTED),
           text(x + w - 96, y - 1, "Calendar", 13, 400, LINK, 80, "right"),
           icon(x + w - 12, y + 3, "chev", 10, LINK)]
    for i, (at, title) in enumerate(rows[:3]):
        ry = y + 22 + i * 30
        out += [rect(x - 8, ry, w + 16, 28, TILE if i == 0 else PAGE, 6, name=f"Today {title}"),
                text(x, ry + 5, at, 14, 600, TEXT if i == 0 else MUTED),
                text(x + 56, ry + 5, title, 14, 400, TEXT if i == 0 else MUTED)]
    return out


# Home's main group sits lower, so the space above it and below it to the meeting line match.
DY = 64
LOGO_Y = 120 + DY  # where the scripts place the real logo


def home(meeting=None):
    """Home: one column, one primary action. `meeting` replaces today's list (None: default)."""
    kids = [*round_button(1236, 44, 40, "settings", RAISED, MUTED, 16, "Settings"),
            rect(592, LOGO_Y, 96, 96, PAGE, name="Logo slot"),
            text(480, 244 + DY, "Sam", 24, 600, TEXT, 320, "center"),
            icon(686, 252 + DY, "pencil", 13, MUTED),
            *pill(480, 304 + DY, 320, 52, "New call", ACCENT, glyph="video"),
            *field(480, 372 + DY, 320, "Paste an invite link", muted=True, h=52),
            *round_button(774, 398 + DY, 36, "arrow", ACCENT, TEXT, 14, "Join"),
            icon(560, 452 + DY, "wifi", 14, LINK),
            text(582, 448 + DY, "Find nearby calls", 14, 400, LINK)]
    kids += up_next() if meeting is None else meeting
    kids += [rect(510, 720, 260, 36, SURFACE, 18, LINE, "Setup chip"),
             circle(530, 734, 8, SPEAK, "Ready dot"),
             text(546, 728, "Default · Internet + local", 13, 400, MUTED),
             icon(744, 732, "chev", 10, MUTED)]
    return kids


def prejoin(title="New call", note=None):
    """Pre-join: the preview is the screen; controls sit on it; one Join button."""
    kids = [icon(28, 30, BACK, 14, MUTED), text(48, 26, "Home", 14, 400, MUTED),
            text(0, 52, title, 24, 600, TEXT, W, "center")]
    if note:
        kids.append(text(0, 84, note, 13, 400, MUTED, W, "center"))
    top, ph = (116, 348) if note else (104, 360)
    kids += [rect(320, top, 640, ph, TILE, 24, name="Preview"),
             *avatar(640, top + 162, 112, "SP", "#5E8A2E"),
             *round_button(594, top + 312, 52, "micoff", "#4A2A30", DANGER, 18, "Mic"),
             *round_button(686, top + 312, 52, "video", RAISED, TEXT, 18, "Camera"),
             text(0, 486, "Headset microphone  ·  Built-in camera", 13, 400, MUTED, W, "center"),
             *field(480, 528, 320, "Sam"),
             *pill(480, 620, 320, 52, "Join now", ACCENT),
             text(0, 690, "Options", 14, 400, LINK, W, "center")]
    return kids


def call_view(grid_w=W, panel=False, header=None, people=PEOPLE, dots=True, demo=True):
    """The call: a quiet header, rounded tiles, one floating control bar.

    `header` adds layers to the header row, right of the Demo chip. With `people` empty the
    stage is left for the caller to draw; `dots` are the unread and waiting dots on the bar.
    """
    kids = [text(28, 22, "Weekly sync", 16, 600, TEXT),
            icon(134, 26, "lock", 13, SPEAK),
            text(156, 22, "00:25", 15, 400, MUTED)]
    if demo:
        kids += [rect(214, 20, 58, 24, "#3A3222", 12, name="Demo chip"),
                 text(214, 23, "Demo", 12, 600, WARN, 58, "center")]
    kids += header or []
    gap, top = 12, 72
    cols = 3 if not panel else 2
    tw = (grid_w - 56 - gap * (cols - 1)) / cols
    rows = [people[:cols], people[cols:]]
    if panel:
        rows = [people[:2], people[2:4], people[4:]]
    # Fill the height down to the control bar, keeping tiles no taller than 4:3.
    th = min(tw * 0.75,(700 - top - gap * (len(rows) - 1)) / len(rows))
    y = top
    for row in rows:
        x0 = (grid_w - (len(row) * tw + (len(row) - 1) * gap)) / 2
        for j, (ini, name, colour, muted) in enumerate(row):
            x = x0 + j * (tw + gap)
            speaking = ini == "AO"
            kids.append(rect(x, y, tw, th, TILE, 18, SPEAK if speaking else None, f"Tile {ini}"))
            if speaking:
                kids[-1]["props"]["strokeWeight"] = 2
            kids += avatar(x + tw / 2, y + th / 2 - 6, 84 if not panel else 64, ini, colour)
            lw = len(name) * 7.2 + (36 if muted else 16)
            kids.append(rect(x + 12, y + th - 36, lw, 26, "#000000", 13, name="Label", opacity=0.45))
            if muted:
                kids.append(icon(x + 20, y + th - 30, "micoff", 11, DANGER))
            kids.append(text(x + (40 if muted else 20), y + th - 32, name, 13, 400, TEXT))
        y += th + gap
    # Floating control bar: media | conversation, then Leave on its own.
    # Sized by its buttons: 9 px padding, 46 px buttons, 8 px gaps, a divider with 8 px either
    # side. Leave sits 8 px after it, and the whole group is centred.
    pad, b, gap = 9, 46, 8
    media = [("micoff", "#4A2A30", DANGER), ("video", RAISED, TEXT), ("share", RAISED, TEXT),
             ("smile", RAISED, TEXT)]
    talk = ["chat", "people", "more"]
    bw = pad * 2 + (len(media) + len(talk)) * b + (len(media) + len(talk) - 2) * gap + gap * 2 + 1
    leave_w = 108
    bx, by = 640 - (bw + gap + leave_w) / 2, 716
    kids.append(rect(bx, by, bw, 64, SURFACE, 32, LINE, "Control bar"))
    x = bx + pad
    for g, fill, col in media:
        kids += round_button(x + b / 2, by + 32, b, g, fill, col, 17)
        x += b + gap
    kids.append(rect(x, by + 16, 1, 32, LINE, name="Divider"))
    x += 1 + gap
    for g in talk:
        kids += round_button(x + b / 2, by + 32, b, g, RAISED, TEXT, 17)
        if dots and g in ("chat", "people"):
            kids.append(circle(x + b - 12, by + 12, 8, ACCENT if g == "chat" else WARN,
                               "Unread" if g == "chat" else "Waiting"))
        x += b + gap
    kids += pill(bx + bw + gap, by + 8, leave_w, 48, "Leave", DANGER, glyph="hangup")
    return kids
