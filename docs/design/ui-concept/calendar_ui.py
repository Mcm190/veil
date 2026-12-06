"""The calendar (CAL-01) on the whole-UI concept: Home's quiet line, then sheets.

Usage: python calendar_ui.py <veil-256.png> <out.json> [ids of frames 1, 2, 4, 5]
Then: figcraft-cli run out.json --out calendar-ui.figcraft
Frame ids for the logo come from a dry run without them, as in ui_concept.py.
Rules: no rail, badge or standing banner; one accent action per screen; actions at the bottom.
"""
import json
import sys

from kit import (ACCENT, DANGER, LINE, LINK, MUTED, RAISED, SPEAK, SURFACE, TEXT, TILE,
                 circle, field, frame, icon, pill, rect, round_button, text)
from screens import LOGO_Y, H, W, call_view, home, prejoin

LOGO, OUT = sys.argv[1], sys.argv[2]
LOGO_IN = [int(i) for i in sys.argv[3:7]]  # frames 1, 2, 4 and 5 (3 is a page)
STEP = 1400
steps = []
SX, SW = 400, 480  # every sheet: centred, 480 wide


def scrim():
    return rect(0, 0, W, H, "#000000", name="Scrim", opacity=0.55)


def sheet(y, h, title, add=False):
    """A sheet over Home: grabber, large title, close; with `add`, a + as its one accent."""
    out = [scrim(), rect(SX, y, SW, h, SURFACE, 24, LINE, f"Sheet {title}"),
           rect(SX + SW / 2 - 18, y + 8, 36, 4, LINE, 2, name="Grabber"),
           text(SX + 28, y + 30, title, 28, 600, TEXT)]
    right = SX + SW - 42
    if add:
        out += round_button(right, y + 48, 38, "plus", ACCENT, TEXT, 15, "New meeting")
        right -= 48
    out += round_button(right, y + 48, 38, "close", RAISED, MUTED, 12, "Close")
    return out


def over_home(layers):
    """Home with the meeting line, dimmed under a sheet."""
    return home() + layers


# 1. Home: today's next meetings as quiet rows; Calendar opens the calendar.
frame(steps, "1 Home · today", 0, home(), W, H)

# 2. Under 5 minutes to go: the first row becomes a capsule with one action.
cx, cw = 640 - 210, 420
soon = [text(480, 560, "TODAY", 12, 600, MUTED),
        text(704, 559, "Calendar", 13, 400, LINK, 80, "right"),
        icon(788, 563, "chev", 10, LINK),
        rect(cx, 582, cw, 44, "#2B2A45", 22, "#4A47A0", "Soon capsule"),
        circle(cx + 20, 600, 8, ACCENT, "Live dot"),
        text(cx + 38, 593, "Design review starts in 4 min", 14, 600, TEXT),
        *pill(cx + cw - 120, 588, 76, 32, "Start", ACCENT, size=13),
        icon(cx + cw - 32, 599, "close", 11, MUTED)]
for i, (at, title) in enumerate([("14:00", "Pairing on CAL-01"), ("16:00", "Demo dry run")]):
    soon += [text(480, 640 + i * 30, at, 14, 600, MUTED), text(536, 640 + i * 30, title, 14, 400, MUTED)]
frame(steps, "2 Home · starting soon", STEP, home(soon), W, H)

# 3. Calendar: a month to pick a day, the day's hours to book into. New meeting is the accent.
kids = [icon(28, 30, "", 14, MUTED), text(48, 26, "Home", 14, 400, MUTED),
        text(64, 64, "Calendar", 30, 600, TEXT),
        text(888, 74, "Import .ics", 14, 400, LINK, 140, "right"),
        *pill(1056, 62, 160, 44, "New meeting", ACCENT, glyph="plus")]
# Month: Monday first; December 2026 starts on a Tuesday.
mx, my, cell = 64, 140, 48
kids += [text(mx, my, "December 2026", 17, 600, TEXT),
         icon(mx + 7 * cell - 56, my + 5, "", 12, MUTED),
         icon(mx + 7 * cell - 24, my + 5, "chev", 12, MUTED)]
for i, d in enumerate("MTWTFSS"):
    kids.append(text(mx + i * cell, my + 40, d, 12, 600, MUTED, cell, "center"))
busy = {1, 3, 6, 7, 8, 9, 10, 14, 15, 16, 17, 21, 22}
for n in range(35):
    day = n  # 0 is Mon 30 Nov
    x, y = mx + (n % 7) * cell, my + 66 + (n // 7) * 44
    num, inside = (30, False) if day == 0 else ((day, True) if day <= 31 else (day - 31, False))
    if inside and num == 8:
        kids.append(rect(x + 6, y, cell - 12, 36, ACCENT, 10, name="Selected day"))
    elif inside and num == 6:
        kids.append(rect(x + 6, y, cell - 12, 36, TILE, 10, LINE, "Today"))
    colour = TEXT if inside else LINE
    kids.append(text(x, y + 8, str(num), 14, 600 if num in (6, 8) and inside else 400, colour, cell,
                     "center"))
    if inside and num in busy and num != 8:
        kids.append(circle(x + cell / 2 - 2, y + 30, 4, MUTED, "Has meetings"))
kids += [rect(mx, 432, 7 * cell, 1, LINE, name="Separator"),
         text(mx, 452, "COMING UP", 12, 600, MUTED)]
for i, (when, title, dot) in enumerate([("Today 10:30", "Design review", ACCENT),
                                        ("Today 14:00", "Pairing on CAL-01", SPEAK),
                                        ("Mon 09:00", "Standup", ACCENT)]):
    y = 478 + i * 52
    kids += [circle(mx, y + 8, 8, dot, "Who hosts"), text(mx + 18, y, title, 14, 600, TEXT),
             text(mx + 18, y + 20, when, 13, 400, MUTED)]
# The day: hours down the side, meetings as blocks, a free slot offers to book.
dx, dw, top, hh, start = 448, 768, 184, 54, 8
kids.append(text(dx, 140, "Tuesday 8 December", 20, 600, TEXT))
for i, hour in enumerate(range(start, start + 11)):
    y = top + i * hh
    kids += [text(dx, y - 8, f"{hour:02d}:00", 12, 400, MUTED),
             rect(dx + 56, y, dw - 56, 1, LINE, name="Hour line")]
blocks = [(9, 0, 15, "Standup", "You host · every weekday", ACCENT),
          (10, 0, 60, "Planning with Grace", "From Grace", SPEAK),
          (16, 0, 45, "Demo dry run", "You host", ACCENT)]
for hour, minute, length, title, sub, dot in blocks:
    y = top + (hour - start + minute / 60) * hh
    h = max(length / 60 * hh - 4, 22)
    kids += [rect(dx + 64, y + 2, dw - 72, h, TILE, 8, name=f"Block {title}"),
             rect(dx + 64, y + 2, 3, h, dot, 0, name="Who hosts")]
    if h >= 40:
        kids += [text(dx + 78, y + 8, title, 14, 600, TEXT), text(dx + 78, y + 28, sub, 12, 400, MUTED)]
    else:
        kids.append(text(dx + 78, y + 4, f"{title}  ·  {sub}", 12, 600, TEXT))
ghost = rect(dx + 64, top + (13 - start) * hh + 2, dw - 72, hh - 4, "#1F1E26", 8, ACCENT, "Free slot")
ghost["props"].update(dashes=[6, 4])
kids += [ghost, icon(dx + 80, top + (13 - start) * hh + 20, "plus", 12, LINK),
         text(dx + 100, top + (13 - start) * hh + 16, "Book 13:00", 14, 400, LINK)]
frame(steps, "3 Calendar", 2 * STEP, kids, W, H)

# 4. New meeting: five fields with defaults; notes folded; Cancel and Save at the bottom.
y0, sh = 56, 688  # the tall sheet
kids = over_home(sheet(y0, sh, "New meeting"))
fx, fw = SX + 28, SW - 56


def label(y, s):
    return text(fx, y, s, 13, 400, MUTED)


kids += [label(y0 + 92, "Title"), *field(fx, y0 + 114, fw, "Design review"),
         label(y0 + 176, "When"),
         rect(fx, y0 + 198, 264, 44, RAISED, 12, name="Date"),
         text(fx + 16, y0 + 209, "Sun 6 Dec", 15, 400, TEXT),
         icon(fx + 236, y0 + 213, "cal", 13, MUTED),
         rect(fx + 276, y0 + 198, fw - 276, 44, RAISED, 12, name="Time"),
         text(fx + 276, y0 + 209, "10:30", 15, 600, TEXT, fw - 276, "center"),
         label(y0 + 260, "Length"),
         rect(fx, y0 + 282, fw, 44, TILE, 12, name="Length")]
seg = (fw - 8) / 5
for i, s in enumerate(["15m", "30m", "45m", "1h", "More"]):
    on = s == "1h"
    if on:
        kids.append(rect(fx + 4 + i * seg, y0 + 286, seg, 36, RAISED, 10, name="Selected"))
    kids.append(text(fx + 4 + i * seg, y0 + 294, s, 14, 600 if on else 400, TEXT if on else MUTED,
                     seg, "center"))
kids += [label(y0 + 344, "Remind me"), *field(fx, y0 + 366, fw, "5 min before", trailing="down"),
         label(y0 + 428, "People"), *field(fx, y0 + 450, fw, "Names, optional", muted=True),
         text(fx, y0 + 516, "+ Add notes", 14, 400, LINK),
         *pill(fx, y0 + sh - 76, (fw - 12) / 2, 52, "Cancel", RAISED),
         *pill(fx + (fw + 12) / 2, y0 + sh - 76, (fw - 12) / 2, 52, "Save", ACCENT)]
frame(steps, "4 New meeting", 3 * STEP, kids, W, H)

# 5. Details: one primary action; the rest is secondary or quiet.
dy, dh = 150, 520
kids = over_home(sheet(dy, dh, "Design review"))
kids += [icon(fx, dy + 92, "cal", 15, MUTED),
         text(fx + 26, dy + 88, "Today, 10:30 – 11:30", 15, 400, TEXT),
         text(fx + 26, dy + 112, "Europe/London", 13, 400, MUTED),
         circle(fx + 4, dy + 150, 8, ACCENT, "You host"),
         text(fx + 26, dy + 142, "You host · Ada, Grace", 15, 400, TEXT),
         rect(fx, dy + 184, fw, 76, TILE, 14, name="Notes"),
         text(fx + 16, dy + 198, "Walk through the slimmer calendar and agree the entry point.",
              14, 400, MUTED, fw - 32),
         *pill(fx, dy + 284, fw, 52, "Start call", ACCENT, glyph="video"),
         *pill(fx, dy + 348, (fw - 12) / 2, 44, "Copy invitation", RAISED, weight=400, glyph="copy"),
         *pill(fx + (fw + 12) / 2, dy + 348, (fw - 12) / 2, 44, "Save .ics", RAISED, weight=400),
         text(SX, dy + 420, "Delete meeting", 14, 400, DANGER, SW, "center"),
         text(SX + 28, dy + 456, "Start call makes a fresh invite. Send it from the call.",
              13, 400, MUTED, SW - 56, "center")]
frame(steps, "5 Meeting details", 4 * STEP, kids, W, H)

# 6. Starting it: the usual pre-join, named after the meeting.
frame(steps, "6 Pre-join from a meeting", 5 * STEP,
      prejoin("Design review", "You host · Ada, Grace"), W, H)

# 7. A meeting coming up while you are in another call: a quiet chip in the header.
chip = [rect(290, 18, 268, 28, TILE, 14, LINE, "Next meeting chip"),
        icon(304, 25, "cal", 12, MUTED),
        text(324, 22, "Planning with Grace · in 5 min", 13, 400, MUTED),
        icon(538, 26, "close", 9, MUTED)]
frame(steps, "7 In a call · next meeting", 6 * STEP, call_view(header=chip), W, H)

# 0. Notes: the flow and the rules, on one board.
notes = [("Where it lives", "No rail. Home shows today's meetings as quiet rows under the main "
          "actions. Under 5 minutes the first becomes a capsule with Start."),
         ("Calendar", "Home lists today's next three meetings; Calendar opens a page with the month "
          "and the chosen day by the hour. Click a free hour to book it, or New meeting."),
         ("New meeting", "Five fields with defaults (1 h, 5 min reminder). Length is segmented. "
          "Notes are folded away. Cancel and Save sit at the bottom, in thumb reach."),
         ("Details", "Start call is the one primary action and opens the usual pre-join. Copy "
          "invitation and Save .ics are secondary. Delete is quiet red text."),
         ("In a call", "A meeting coming up shows as a small chip in the header, never a banner "
          "over the call. Dismiss with x; it never interrupts audio or video."),
         ("Kept from CAL-01", "Plans only: invites are made when the call starts. Local file. "
          "Imported meetings are someone else's and update by UID.")]
kids = [text(48, 40, "Calendar on the new UI", 30, 600, TEXT),
        text(48, 86, "Rams for function, Apple's rules, Samsung One UI for execution.", 14, 400,
             MUTED)]
y = 128
for head, body in notes:
    kids += [rect(48, y, 1184, 92, SURFACE, 16, LINE, head),
             text(72, y + 18, head, 16, 600, TEXT),
             text(260, y + 18, body, 14, 400, MUTED, 950)]
    y += 102
frame(steps, "0 Notes", -STEP, kids, W, H)

# The real logo in the Home-based frames, just above its slot (index 3), so a sheet's scrim covers it.
for fid in LOGO_IN:
    steps.append({"command": "image.place", "params": {
        "path": LOGO, "parent": fid, "x": 592, "y": LOGO_Y, "width": 96, "height": 96,
        "name": "Veil logo", "mode": "fit"}})
    steps.append({"command": "node.reparent", "params": {"parent": fid, "index": 3}})

with open(OUT, "w", encoding="utf-8") as f:
    json.dump(steps, f, ensure_ascii=False, indent=1)
