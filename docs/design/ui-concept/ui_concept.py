"""Whole-UI concept for Veil: Rams for function, Apple's rules, One UI execution.

Usage: python ui_concept.py <veil-256.png> <out.json> [home_frame_id ended_frame_id]
Then: figcraft-cli run out.json --out ui-concept.figcraft
Frame ids for the logo come from a dry run without them (a fresh document numbers layers in
order); without ids the logo is left out.
"""
import json
import sys

from kit import (ACCENT, DANGER, LINE, LINK, MUTED, PAGE, RAISED, SPEAK, SURFACE, TEXT, TILE,
                 WARN, avatar, circle, field, frame, icon, pill, rect, round_button, switch, text)

LOGO, OUT = sys.argv[1], sys.argv[2]
LOGO_IN = [int(i) for i in sys.argv[3:5]]
W, H, STEP = 1280, 800, 1400
steps = []
PEOPLE = [("AM", "Alex Morgan (You)", "#A83E6C", True), ("AO", "Amara Okafor", "#A83E6C", False),
          ("KW", "Kenji Watanabe", "#A83E6C", False), ("LF", "Lucía Fernández", "#5B5BD6", True),
          ("SP", "Sam Patel", "#5E8A2E", False)]


def at(i):
    return i * STEP


# 1. Home: one column, one primary action. Setup becomes a status chip; Settings a gear.
kids = [*round_button(1236, 44, 40, "settings", RAISED, MUTED, 16, "Settings"),
        rect(592, 120, 96, 96, PAGE, name="Logo slot"),
        text(480, 244, "Sam", 24, 600, TEXT, 320, "center"),
        icon(686, 252, "pencil", 13, MUTED),
        *pill(480, 304, 320, 52, "New call", ACCENT, glyph="video"),
        *field(480, 372, 320, "Paste an invite link", muted=True, h=52),
        *round_button(774, 398, 36, "arrow", ACCENT, TEXT, 14, "Join"),
        icon(560, 452, "wifi", 14, LINK),
        text(582, 448, "Find nearby calls", 14, 400, LINK),
        icon(566, 650, "cal", 14, MUTED),
        text(588, 646, "Design review · 10:30", 14, 400, MUTED),
        rect(510, 720, 260, 36, SURFACE, 18, LINE, "Setup chip"),
        circle(530, 734, 8, SPEAK, "Ready dot"),
        text(546, 728, "Default · Internet + local", 13, 400, MUTED),
        icon(744, 732, "chev", 10, MUTED)]
frame(steps, "1 Home", at(0), kids, W, H)

# 2. Pre-join: the preview is the screen; controls sit on it; one Join button.
kids = [icon(28, 30, "", 14, MUTED), text(48, 26, "Home", 14, 400, MUTED),
        text(0, 52, "New call", 24, 600, TEXT, W, "center"),
        rect(320, 104, 640, 360, TILE, 24, name="Preview"),
        *avatar(640, 270, 112, "SP", "#5E8A2E"),
        *round_button(594, 420, 52, "micoff", "#4A2A30", DANGER, 18, "Mic"),
        *round_button(686, 420, 52, "video", RAISED, TEXT, 18, "Camera"),
        text(0, 486, "Headset microphone  ·  Built-in camera", 13, 400, MUTED, W, "center"),
        *field(480, 528, 320, "Sam"),
        *pill(480, 620, 320, 52, "Join now", ACCENT),
        text(0, 690, "Options", 14, 400, LINK, W, "center")]
frame(steps, "2 Pre-join", at(1), kids, W, H)


def call_view(grid_w=W, panel=False):
    """The call: a quiet header, rounded tiles, one floating control bar."""
    kids = [text(28, 22, "Weekly sync", 16, 600, TEXT),
            icon(134, 26, "lock", 13, SPEAK),
            text(156, 22, "00:25", 15, 400, MUTED),
            rect(214, 20, 58, 24, "#3A3222", 12, name="Demo chip"),
            text(214, 23, "Demo", 12, 600, WARN, 58, "center")]
    gap, top = 12, 72
    cols = 3 if not panel else 2
    tw = (grid_w - 56 - gap * (cols - 1)) / cols
    rows = [PEOPLE[:cols], PEOPLE[cols:]]
    if panel:
        rows = [PEOPLE[:2], PEOPLE[2:4], PEOPLE[4:]]
    # Fill the height down to the control bar, keeping tiles no taller than 16:10.
    th = min(tw * 0.625, (700 - top - gap * (len(rows) - 1)) / len(rows))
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
    bx, by = 640 - 262, 716
    kids.append(rect(bx, by, 524, 64, SURFACE, 32, LINE, "Control bar"))
    for k, (g, fill, col) in enumerate([("micoff", "#4A2A30", DANGER), ("video", RAISED, TEXT),
                                        ("share", RAISED, TEXT), ("smile", RAISED, TEXT)]):
        kids += round_button(bx + 36 + k * 56, by + 32, 46, g, fill, col, 17)
    kids.append(rect(bx + 262, by + 16, 1, 32, LINE, name="Divider"))
    for k, g in enumerate(["chat", "people", "more"]):
        kids += round_button(bx + 300 + k * 56, by + 32, 46, g, RAISED, TEXT, 17)
    kids.append(circle(bx + 314, by + 12, 9, ACCENT, "Unread"))
    kids.append(circle(bx + 370, by + 12, 9, WARN, "Waiting"))
    kids += pill(bx + 524 + 16, by + 8, 108, 48, "Leave", DANGER, glyph="hangup")
    return kids


# 3. Call.
frame(steps, "3 Call", at(2), call_view(), W, H)

# 4. Call with People: a floating panel; the lobby asks first; invite at thumb reach.
px, py, pw, ph = 912, 72, 344, 628
kids = call_view(900, panel=True) + [
    rect(px, py, pw, ph, SURFACE, 22, LINE, "People panel"),
    text(px + 24, py + 22, "People", 22, 600, TEXT),
    *round_button(px + pw - 38, py + 38, 34, "close", RAISED, MUTED, 12),
    rect(px + 16, py + 76, pw - 32, 120, TILE, 16, name="Lobby"),
    *avatar(px + 52, py + 112, 40, "PS", "#2F7FC1"),
    text(px + 84, py + 94, "Priya Shah", 15, 600, TEXT),
    text(px + 84, py + 116, "Waiting · 0:22", 13, 400, WARN),
    *pill(px + 32, py + 146, 140, 38, "Admit", ACCENT, size=14),
    *pill(px + 180, py + 146, 132, 38, "Decline", RAISED, size=14),
    text(px + 24, py + 218, "IN THIS CALL · 5", 12, 600, MUTED)]
y = py + 248
for ini, name, colour, muted in PEOPLE:
    kids += avatar(px + 44, y + 18, 36, ini, colour)
    kids += [text(px + 74, y + 8, name, 15, 400, TEXT),
             icon(px + pw - 48, y + 11, "micoff" if muted else "mic", 14, DANGER if muted else MUTED)]
    y += 52
kids += pill(px + 16, py + ph - 68, pw - 32, 48, "Copy invite link", RAISED, glyph="copy")
frame(steps, "4 People", at(3), kids, W, H)

# 5. Security: reached from the lock in the header; a sheet, one job: verify people.
sx, sy, sw, sh = 400, 90, 480, 600
kids = call_view() + [rect(0, 0, W, H, "#000000", name="Scrim", opacity=0.55),
                      rect(sx, sy, sw, sh, SURFACE, 24, LINE, "Security sheet"),
                      rect(sx + sw / 2 - 18, sy + 8, 36, 4, LINE, 2, name="Grabber"),
                      *round_button(sx + sw - 40, sy + 40, 34, "close", RAISED, MUTED, 12),
                      icon(sx, sy + 40, "shield", 40, SPEAK, sw),
                      text(sx, sy + 98, "Encrypted", 26, 600, TEXT, sw, "center"),
                      text(sx + 40, sy + 136, "Only the people in this call can see or hear it.",
                           14, 400, MUTED, sw - 80, "center"),
                      text(sx + 28, sy + 186, "VERIFY PEOPLE · 0 OF 4", 12, 600, MUTED)]
y = sy + 214
for ini, name, colour, _ in PEOPLE[1:]:
    kids += [rect(sx + 16, y, sw - 32, 60, TILE, 14, name=f"Row {ini}"),
             *avatar(sx + 52, y + 30, 36, ini, colour),
             text(sx + 82, y + 20, name, 15, 400, TEXT),
             *pill(sx + sw - 120, y + 14, 88, 32, "Verify", RAISED, size=13)]
    y += 68
kids += [text(sx + 28, sy + sh - 52, "Swap codes over an app you already trust.", 13, 400, MUTED,
              sw - 56, "center")]
frame(steps, "5 Security", at(4), kids, W, H)

# 6. Connection: grouped settings list, switches not checkboxes, values not placeholders.
cx, cw = 340, 600
kids = [icon(28, 30, "", 14, MUTED), text(48, 26, "Home", 14, 400, MUTED),
        text(cx, 64, "Connection", 30, 600, TEXT),
        text(cx, 108, "Changes apply to your next call.", 14, 400, MUTED),
        rect(cx, 152, cw, 52, SURFACE, 16, name="Setup row"),
        text(cx + 20, 167, "Setup", 15, 400, TEXT),
        text(cx + cw - 160, 167, "Default", 15, 400, MUTED, 120, "right"),
        icon(cx + cw - 32, 171, "down", 12, MUTED),
        text(cx + 4, 232, "SERVERS", 12, 600, MUTED),
        rect(cx, 256, cw, 208, SURFACE, 16, name="Servers group")]
for i, (label, value) in enumerate([("Rendezvous and relay", "Veil's own"), ("Forwarder", "None"),
                                    ("Public addresses", "Automatic"), ("Call port", "Any")]):
    y = 256 + i * 52
    if i:
        kids.append(rect(cx + 20, y, cw - 20, 1, LINE, name="Separator"))
    kids += [text(cx + 20, y + 15, label, 15, 400, TEXT),
             text(cx + cw - 200, y + 15, value, 15, 400, MUTED, 160, "right"),
             icon(cx + cw - 30, y + 19, "chev", 11, MUTED)]
kids += [text(cx + 4, 492, "PRIVACY", 12, 600, MUTED),
         rect(cx, 516, cw, 132, SURFACE, 16, name="Privacy group"),
         text(cx + 20, 530, "Hide my address", 15, 400, TEXT),
         text(cx + 20, 552, "Calls go through a relay. Slightly slower.", 13, 400, MUTED),
         *switch(cx + cw - 64, 539, True),
         rect(cx + 20, 582, cw - 20, 1, LINE, name="Separator"),
         text(cx + 20, 600, "Open a port on my router", 15, 400, TEXT),
         *switch(cx + cw - 64, 597, False),
         text(cx + 4, 664, "Leave a server blank to use Veil's own.", 13, 400, MUTED)]
frame(steps, "6 Connection", at(5), kids, W, H)

# 7. Call ended: what happened, two ways on.
kids = [rect(592, 200, 96, 96, PAGE, name="Logo slot"),
        text(0, 324, "Call ended", 30, 600, TEXT, W, "center"),
        text(0, 368, "Weekly sync · 24:10", 15, 400, MUTED, W, "center"),
        *pill(476, 430, 156, 48, "Rejoin", RAISED),
        *pill(648, 430, 156, 48, "Done", ACCENT)]
frame(steps, "7 Call ended", at(6), kids, W, H)

# 0. Audit: what changes on each screen, and why.
notes = [
    ("Home", "One column, one primary action. The Active setup card becomes a status chip at the "
     "bottom; Settings is a gear. The invite field joins on its own arrow, so Join is not a "
     "separate button. Nearby becomes a link. The meeting line appears only when one is due."),
    ("Pre-join", "The preview is the screen. Mic and camera sit on it as round toggles, devices "
     "are one quiet line, and Persistent call and Data use move under Options."),
    ("Call", "Header keeps the title, a lock and the time; the people count and network icon "
     "leave (People and a weak-network notice cover them). The Demo banner becomes a chip. One "
     "floating bar: media, then conversation, then Leave on its own. Effects and Data use move "
     "into the camera and More menus; Security opens from the lock. Badges become dots."),
    ("People", "A floating panel with margins, lobby first with Admit as the one accent. Remove "
     "moves to each person's menu so rows are calm. Copy invite link sits at the bottom, in "
     "thumb reach."),
    ("Security", "A sheet with one job: verify people. Code swapping opens per person, so the "
     "list stays short."),
    ("Connection", "A grouped settings list: values instead of KEY@HOST:PORT placeholders, "
     "switches instead of checkboxes, no Save button; changes apply to the next call."),
    ("Call ended", "Two choices, nothing else."),
]
kids = [text(48, 40, "Whole-UI concept · audit", 30, 600, TEXT),
        text(48, 86, "Rams for function, Apple's rules, Samsung One UI for execution. Palette and "
             "fonts unchanged.", 14, 400, MUTED)]
y = 128
for head, body in notes:
    kids += [rect(48, y, 1184, 84, SURFACE, 16, LINE, head),
             text(72, y + 16, head, 16, 600, TEXT),
             text(240, y + 16, body, 14, 400, MUTED, 970)]
    y += 92
frame(steps, "0 Audit", -STEP, kids, W, H)

for fid, (x, y) in zip(LOGO_IN, [(592, 120), (592, 200)]):
    steps.append({"command": "image.place", "params": {
        "path": LOGO, "parent": fid, "x": x, "y": y, "width": 96, "height": 96,
        "name": "Veil logo", "mode": "fit"}})

with open(OUT, "w", encoding="utf-8") as f:
    json.dump(steps, f, ensure_ascii=False, indent=1)
