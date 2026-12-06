"""Phone frames for the four requests of 06/12/2026 (desktop set: features_ui.py), plus the
phone's Focus stage in the FaceTime manner.

Usage: python build.py features_mobile.py features-m
Bento (screens/bento.rs) and Focus (mobile/focus.rs) are drawn from their real layout rules:
justified rows that keep each picture's shape, and a speaker who fills the stage with your
own picture in the bottom-right corner and the others small along the bottom.
"""
import sys

from kit import Board, field, switch
from justify import justified
from mkit import *  # noqa: F403 (the phone kit is this module's vocabulary)
from mobile_start import LOGO, IDX, home
from parts import group as pgroup

board = Board(MW, MH, 480)
add = board.add
NUMBER = ["37029", "81544", "60217", "93358", "10462", "75819",
          "44203", "68915", "27740", "59186", "31627", "08453"]
STATUS = [rect(X, 100, CW, 64, TILE, 12, name="Status"), icon(X + 18, 118, "shield", 22, SPEAK),
          text(X + 54, 110, "Encrypted", 15, 600, SPEAK),
          text(X + 54, 132, "Only people in this call can see it.", 13, 400, MUTED)]


def group(y, rows, rh=48, fill=TILE):
    return pgroup(X, y, CW, rows, rh, fill)


def security(states):
    """The Security sheet (mobile/security.rs). `states` maps initials to open or ok."""
    done = sum(1 for s in states.values() if s == "ok")
    s = sheet(44, "Security") + STATUS + [head(186, f"Verify people · {done} of 4")]
    y = 210
    for ini, name, colour, _ in PEOPLE[1:]:
        state = states.get(ini)
        h = 128 if state == "open" else 52
        s += [rect(X, y, CW, h, TILE if state == "open" else SURFACE, 12, name=f"Row {ini}"),
              *avatar(X + 28, y + 26, 32, ini, colour), text(X + 54, y + 16, name, 15, 400, TEXT)]
        if state == "ok":
            s += [icon(X + CW - 96, y + 19, "check", 12, SPEAK),
                  text(X + CW - 78, y + 17, "Verified", 13, 600, SPEAK)]
        else:
            s += [text(X + CW - 130, y + 17, "Not verified", 13, 400, MUTED, 100, "right"),
                  icon(X + CW - 22, y + 21, "down", 10, MUTED)]
        if state == "open":
            first = name.split()[0]
            s += [*pill(X + 12, y + 54, CW - 24, 40, f"Ask {first} to verify", ACCENT, size=14,
                        glyph="shield"),
                  centre(y + 102, "Swap codes in another app instead", 13, 400, LINK)]
        y += h + 8
    return s


def number(y):
    out = [rect(X, y, CW, 120, PAGE, 12, LINE, "Safety number")]
    for r in range(3):
        out.append(centre(y + 16 + r * 32, "   ".join(NUMBER[r * 4:r * 4 + 4]), 18, 600, TEXT))
    return out


# Verify: ask, asked, compare, verified, and the devices disagreeing.
add("F01 Verify · ask", screen(call() + security({"KW": "open"})))
ask = [rect(X, 92, CW, 150, SURFACE, 16, LINE, "Verify ask"),
       *avatar(X + 36, 128, 40, "KW", "#A83E6C"),
       text(X + 66, 110, "Kenji wants to verify you", 16, 600, TEXT),
       text(X + 66, 134, "You'll read one number aloud.", 13, 400, MUTED),
       *pill(X + 12, 182, (CW - 36) / 2, 44, "Not now", RAISED),
       *pill(X + 24 + (CW - 36) / 2, 182, (CW - 36) / 2, 44, "Accept", ACCENT)]
add("F02 Verify · request", screen(call() + ask))
add("F03 Verify · compare", screen(call() + sheet(250, "Verify Kenji", None) + [
    centre(300, "Read it aloud to each other, slowly. If nobody is in the middle, Kenji sees "
           "exactly this.", 14),
    *number(356),
    icon(86, 496, "check", 12, SPEAK), text(106, 493, "Kenji's Veil shows the same number", 13,
                                            400, MUTED),
    centre(528, "Only tap Same number once you have heard every group.", 13),
    *pair("Not the same", "Same number")]))
add("F04 Verify · verified", screen(call() + security({"KW": "ok"}) + toast(762, "Kenji is "
                                                                             "verified")))
add("F05 Verify · numbers differ", screen(call() + sheet(420, "Verify Kenji", None) + [
    icon(0, 476, "warn", 30, DANGER, MW), centre(524, "These numbers don't match", 20, 600, TEXT),
    centre(560, "Kenji's Veil shows a different number, so someone may be in the middle. Nobody "
           "was marked verified.", 14),
    *pair("Leave call", "Close")]))


def card(x, y, w, h, person, speaking=False, d=None, fill=TILE):
    ini, name, colour, muted = person
    t = rect(x, y, w, h, fill, 16, SPEAK if speaking else LINE if fill != TILE else None, f"Tile {ini}")
    if speaking:
        t["props"]["strokeWeight"] = 2
    label = name.split(" (")[0].split(" ")[0]
    lw = len(label) * 7.2 + (32 if muted else 16)
    out = [t, *avatar(x + w / 2, y + h / 2 - 6, d or min(64, w * 0.45), ini, colour)]
    if h > 90:
        out.append(rect(x + 8, y + h - 32, lw, 24, "#000000", 12, name="Label", opacity=0.45))
        if muted:
            out.append(icon(x + 15, y + h - 27, "micoff", 10, DANGER))
        out.append(text(x + (30 if muted else 16), y + h - 29, label, 12, 400, TEXT))
    return out


# Bento (screens/bento.rs): on a phone, Kenji's upright picture is the tallest card.
SHAPES = {"AM": 9 / 16, "AO": 16 / 9, "KW": 9 / 16, "LF": 16 / 9, "SP": 4 / 3}
cells = justified([SHAPES[p[0]] for p in PEOPLE], X, 92, CW, 644)
kids = call_header()
for (x, y, w, h), p in zip(cells, PEOPLE):
    kids += card(x, y, w, h, p, p[0] == "AO")
add("F06 Bento · phone upright", screen(kids + call_bar()))

# Focus (mobile/focus.rs, arrange): the speaker fills the stage edge to edge; you float in the
# bottom-right corner; the rest are small squares along the bottom, never under you.
top, bottom, inset = 92, 736, 16
hero = rect(0, top, MW, bottom - top, TILE, 16, SPEAK, "Speaker")
hero["props"]["strokeWeight"] = 2
yw = min(max(MW * 0.28, 72), 132)
yh = min(yw / (9 / 16), (bottom - top) * 0.3)
yw = yh * 9 / 16
you_x, you_y = MW - inset - yw, bottom - inset - yh
room = you_x - 8 - inset
small = min(88, (room - 8 * 2) / 3)
kids = call_header() + [hero, *avatar(MW / 2, 330, 140, "AO", "#A83E6C"),
                        rect(inset, top + 14, 118, 26, "#000000", 13, name="Label", opacity=0.45),
                        text(inset + 12, top + 18, "Amara Okafor", 13, 400, TEXT)]
others = [p for p in PEOPLE if p[0] not in ("AO", "AM")]
for i, p in enumerate(others):
    kids += card(inset + i * (small + 8), bottom - inset - small, small, small, p, d=36, fill=RAISED)
kids += card(you_x, you_y, yw, yh, PEOPLE[0], d=44, fill=RAISED)
add("F07 Focus · phone", screen(kids + call_bar()))

# Invite links are for one person (mobile/waiting.rs, mobile/people.rs).
host = call_header(demo=False) + own(92, 420) + [
    centre(528, "Waiting for others", 20, 600, TEXT),
    centre(558, "Each link lets one person in.", 14),
    centre(580, "Copy a fresh one for each guest.", 14)]
for i, (g, label, fill) in enumerate([("copy", "Copy link", ACCENT), ("qr", "QR code", RAISED),
                                      ("share", "Share", RAISED)]):
    cx = MW / 2 - 80 + i * 80
    host += round_button(cx, 646, 56, g, fill, TEXT, 18, label)
    host.append(text(cx - 40, 680, label, 12, 400, MUTED, 80, "center"))
add("F08 Invite · one person per link", screen(host + call_bar(dots=False)))
add("F09 Invite · link used", screen(call() + toast(100, "Priya used your link", "Copy new")))
add("F10 Invite · already used", screen(home(
    invite="veil:7Hq2k4Fz91Ld…", error="Already used. Ask the host for your own link.")),
    LOGO, IDX)

# Default can never be removed or changed (connection.rs, Store::DEFAULT_ID).
kids = nav("Connection", "Settings") + [
    text(24, 134, "Changes apply to your next call.", 14, 400, MUTED),
    *group(170, [("Setup", "Default", "chev")]), icon(X + CW - 116, 186, "lock", 12, MUTED),
    text(X + 4, 230, "Veil's own settings. Always here, never changed.", 13, 400, MUTED),
    head(272, "Servers"),
    *group(294, [("Rendezvous", "Veil's own", None), ("Forwarder", "None", None),
                 ("Public addresses", "Auto", None), ("Call port", "Any", None)]),
    centre(512, "Your changes go into a new setup. Default stays as it is.", 13),
    *primary("New setup from Default", glyph="plus")]
add("F11 Connection · Default", screen(kids))
s = sheet(440, "Setup") + [
    *group(496, [("Default · always here", None, "tick"), ("Home · Local only", None, None),
                 ("Office · Own servers", None, None)]),
    icon(X + CW - 64, 512, "lock", 12, MUTED),
    *group(664, [("Manage connections", None, "chev"), ("Test connection", None, "chev")])]
add("F12 Setups · Default locked", screen(home() + s), LOGO, IDX)

board.save(sys.argv[1])
