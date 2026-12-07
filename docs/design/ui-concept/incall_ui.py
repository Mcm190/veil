"""Desktop screens inside and after a call that the earlier scripts left out: the bar's menus,
the person menu, the lobby, group checks, screen sharing, Focus, stats, reconnecting, handing
over and the ways a call can end.

Usage: python build.py incall_ui.py incall   (or: python incall_ui.py <steps.json>)
Each screen matches a real one in crates/veil-app (named in its comment), in the concept's
rules: one accent action, short labels, no banners, actions at the bottom.
"""
import sys

from kit import (ACCENT, DANGER, LINE, LINK, MUTED, PAGE, RAISED, SPEAK, SURFACE, TEXT, TILE,
                 WARN, Board, avatar, circle, icon, pill, rect, round_button, switch, text)
from parts import (IW, PH, PW, PX, PY, X0, dialog, menu, pair, shell, spinner, toast)
from screens import H, PEOPLE, W, call_view

board = Board(W, H, 1400)
MIC, CAM, MORE = 415.5, 469.5, 748.5  # control bar button centres (screens.call_view)

# 1. Audio menu (controls.rs): devices as tick lists, volumes, the two sound switches.
m, mh = menu(MIC - 32, 716 - 12 - 422, 320, [
    ("head", "Microphone"), ("tick", "Headset microphone", True),
    ("tick", "Built-in microphone", False), ("slider", "", 0.7), ("sep",),
    ("head", "Speaker"), ("tick", "Headset", True), ("tick", "Speakers", False),
    ("slider", "", 0.55), ("sep",), ("switch", "Noise suppression", True),
    ("switch", "Remove others' noise", False)], "Audio menu")
board.add("01 Audio menu", call_view() + m)

# 2. Video menu: camera, data use (data_use.rs), mirror, and the way into Effects.
m, mh = menu(CAM - 40, 716 - 12 - 300, 320, [
    ("head", "Camera"), ("tick", "Built-in camera", True), ("tick", "Desk camera", False),
    ("sep",), ("head", "Data use"), ("seg", ["Auto", "Saver", "Audio"], 0), ("sep",),
    ("switch", "Mirror my video", True), ("row", "Effects", "Blur")], "Video menu")
board.add("02 Video menu", call_view() + m)

# 3. Person menu (person_menu.rs): yours first, then the host's, then moderator actions in red.
m, mh = menu(940, 150, 300, [
    ("name", "Kenji Watanabe"), ("slider", "", 0.8), ("switch", "Mute for me", False),
    ("sep",), ("switch", "Moderator", False), ("sep",), ("danger", "Mute for everyone"),
    ("danger", "Remove from call")], "Person menu")
board.add("03 Person menu", call_view() + m)

# 4. Someone waiting (lobby_alert.rs): a short notice with Admit; the system notifies too.
board.add("04 Someone waiting", call_view() + toast(84, "Priya Shah is waiting", "Admit"))

# 5. Turning the lobby off asks first (lobby_gate.rs); turning it on does not.
kids = shell("People", ("Copy invite link", RAISED, "copy")) + [
    rect(X0, PY + 76, IW, 56, TILE, 12, name="Lobby row"),
    text(X0 + 16, PY + 86, "Lobby", 15, 400, TEXT),
    text(X0 + 16, PY + 106, "Guests wait until you admit them", 12, 400, MUTED),
    *switch(X0 + IW - 60, PY + 91, True),
    text(PX + 24, PY + 156, "IN THIS CALL · 5", 12, 600, MUTED)]
y = PY + 184
for ini, name, colour, muted in PEOPLE:
    kids += [*avatar(X0 + 28, y + 18, 36, ini, colour), text(X0 + 58, y + 8, name, 15, 400, TEXT),
             icon(X0 + IW - 30, y + 11, "micoff" if muted else "mic", 14,
                  DANGER if muted else MUTED)]
    y += 52
d, x, y = dialog("Turn off the lobby?", 440, 250, 260)
kids += d + [text(x + 40, y + 76, "Guests with a valid link join straight away, without you "
                  "admitting them.", 14, 400, MUTED, 360, "center"),
             *pair(x + 28, y + 250 - 72, 384, "Cancel", "Turn off")]
board.add("05 Turn off the lobby", kids)

# 6. Security, everyone at once (group_check.rs): one message each, posted in a group chat.
kids = shell("Security", ("Check codes", ACCENT, None)) + [
    rect(X0, PY + 76, IW, 64, TILE, 12, name="Status"),
    icon(X0 + 18, PY + 94, "shield", 22, SPEAK),
    text(X0 + 54, PY + 86, "Encrypted", 15, 600, SPEAK),
    text(X0 + 54, PY + 108, "Only people in this call can see it.", 13, 400, MUTED),
    text(PX + 24, PY + 160, "CHECK EVERYONE AT ONCE", 12, 600, MUTED),
    *pill(X0, PY + 184, IW, 36, "1  Copy my group message", RAISED, size=13, glyph="copy"),
    text(X0, PY + 228, "Post it in a group chat you all trust.", 12, 400, MUTED),
    rect(X0, PY + 256, IW, 80, RAISED, 12, name="Pasted"),
    text(X0 + 14, PY + 266, "2  Paste what everyone posted", 13, 400, MUTED),
    text(X0 + 14, PY + 290, "Amara: veil-group 4821 9930…\nKenji: veil-group 7730 1184…", 12,
         400, TEXT, IW - 28),
    text(PX + 24, PY + 356, "PEOPLE · 2 OF 4 VERIFIED", 12, 600, MUTED)]
y = PY + 380
for (ini, name, colour, _), done in zip(PEOPLE[1:], [True, True, False, False]):
    kids += [*avatar(X0 + 18, y + 18, 28, ini, colour), text(X0 + 42, y + 8, name, 14, 400, TEXT),
             text(X0 + IW - 120, y + 9, "Verified" if done else "Not yet", 13, 400,
                  SPEAK if done else MUTED, 100, "right")]
    if done:
        kids.append(icon(X0 + IW - 14, y + 12, "check", 12, SPEAK))
    y += 40
board.add("06 Security · everyone", kids)

# 7. Share picker (share.rs): Screen or Application, live thumbnails, nothing sent until Share.
d, x, y = dialog("Share", 880, 600, 96)
kids = call_view() + d + [rect(x + 340, y + 70, 200, 34, TILE, 10, name="Tabs"),
                          text(x + 344, y + 78, "Screen", 13, 400, MUTED, 96, "center"),
                          rect(x + 440, y + 74, 96, 26, RAISED, 8, name="Selected"),
                          text(x + 440, y + 78, "Application", 13, 600, TEXT, 96, "center")]
apps = ["Slides · Q4 plan", "Browser · docs", "Notes", "Terminal", "Spreadsheet", "Mail"]
for i, label in enumerate(apps):
    tx, ty = x + 48 + (i % 3) * 268, y + 128 + (i // 3) * 196
    on = i == 0
    kids.append(rect(tx, ty, 248, 150, TILE, 12, ACCENT if on else None, f"Thumb {label}"))
    if on:
        kids[-1]["props"]["strokeWeight"] = 2
    kids += [rect(tx + 14, ty + 14, 220, 122, "#F4F3F8" if i in (0, 4) else "#2B2A33", 6,
                  name="Window"),
             rect(tx + 26, ty + 28, 120, 8, "#C9C7D6" if i in (0, 4) else LINE, 4, name="Line"),
             rect(tx + 26, ty + 44, 170, 6, "#DCDAE6" if i in (0, 4) else LINE, 3, name="Line"),
             text(tx, ty + 158, label, 13, 600 if on else 400, TEXT if on else MUTED, 248,
                  "center")]
dx = 640 - 319.5
kids += [*pill(dx, y + 524, 140, 44, "Cancel", RAISED, size=14),
         *pill(dx + 152, y + 524, 140, 44, "Select area", RAISED, size=14),
         text(dx + 304, y + 536, "Computer sound", 14, 400, TEXT),
         *switch(dx + 430, y + 533, False),
         rect(dx + 486, y + 530, 1, 32, LINE, name="Divider"),
         *pill(dx + 499, y + 524, 140, 44, "Share", ACCENT, size=14)]
board.add("07 Share picker", kids)


def slide(x, y, w, h):
    """A light shared slide: what someone else's screen looks like on the stage."""
    return [rect(x, y, w, h, "#F4F3F8", 8, name="Shared screen"),
            text(x + w * 0.07, y + h * 0.1, "Q4 plan", 34, 600, "#1B1A22"),
            text(x + w * 0.07, y + h * 0.1 + 52, "Three things ship before the break.", 18, 400,
                 "#55536A")] + [
        rect(x + w * 0.07, y + h * 0.42 + i * 54, w * (0.6 - i * 0.12), 30, c, 6, name="Bar")
        for i, c in enumerate(["#6E6AF0", "#8683F5", "#B1AEF8"])]


def strip(x, y0, w, h, people):
    """Small tiles in a column beside the stage."""
    out = []
    for i, (ini, name, colour, muted) in enumerate(people):
        ty = y0 + i * (h + 12)
        out += [rect(x, ty, w, h, TILE, 14, SPEAK if ini == "AO" else None, f"Small {ini}"),
                *avatar(x + w / 2, ty + h / 2 - 8, 52, ini, colour),
                text(x + 12, ty + h - 26, name.split(" (")[0], 12, 400, TEXT)]
    return out


# 8. Someone else's share (share.rs, share_sound.rs): drawn whole, never cropped; their
# sound has its own volume, for you only, in a strip at its corner.
kids = call_view(people=[]) + slide(28, 76, 960, 600) + [
    rect(28 + 12, 76 + 600 - 38, 150, 28, "#000000", 14, name="Label", opacity=0.55),
    text(28 + 24, 76 + 600 - 33, "Amara's screen", 13, 400, TEXT),
    rect(988 - 172, 88, 160, 32, "#000000", 16, name="Sound chip", opacity=0.6),
    icon(988 - 160, 96, "volume", 13, TEXT),
    rect(988 - 136, 103, 100, 4, LINE, 2, name="Track"),
    rect(988 - 136, 103, 70, 4, ACCENT, 2, name="Level")] + strip(1004, 76, 248, 141,
                                                                    PEOPLE[:4])
board.add("08 Watching a share", kids)

# 9. Your share (share_bar.rs): a small bar over your other apps; kept out of the capture.
kids = [rect(0, 0, W, H, "#2A3040", name="Desktop"),
        rect(80, 96, 1120, 660, "#F4F3F8", 12, name="Other app"),
        rect(80, 96, 1120, 40, "#E4E2EC", 12, name="Title bar")] + slide(160, 170, 960, 540)
bx = 340
kids += [rect(bx, 20, 600, 52, SURFACE, 14, LINE, "Share bar")]
kids += [circle(bx + 16 + (i % 2) * 7, 36 + (i // 2) * 7, 4, MUTED, "Grip") for i in range(6)]
kids += [circle(bx + 44, 41, 10, DANGER, "Live dot"),
         text(bx + 62, 35, "Sharing screen", 14, 600, TEXT),
         rect(bx + 180, 32, 1, 28, LINE, name="Divider"),
         text(bx + 196, 35, "Sound", 14, 400, TEXT), *switch(bx + 248, 33, True)]
kids += [rect(bx + 302 + i * 6, 46 - i * 2, 4, 8 + i * 2, SPEAK if i < 4 else LINE, 2,
              name="Level") for i in range(6)]
kids += [rect(bx + 348, 32, 1, 28, LINE, name="Divider"),
         *pill(bx + 362, 28, 80, 36, "Change", RAISED, size=13),
         *pill(bx + 450, 28, 64, 36, "Hide", RAISED, size=13),
         *pill(bx + 522, 28, 64, 36, "Stop", DANGER, size=13)]
board.add("09 Sharing your screen", kids)

# 10. Focus (speaker.rs): the speaker fills the stage, the rest in a column; layout in the
# header beside the time.
seg = [rect(1060, 16, 192, 32, TILE, 10, name="Layout"),
       text(1064, 22, "Gallery", 13, 400, MUTED, 92, "center"),
       rect(1156, 20, 92, 24, RAISED, 8, name="Selected"),
       text(1156, 22, "Focus", 13, 600, TEXT, 92, "center")]
speaker = rect(28, 72, 964, 628, TILE, 18, SPEAK, "Speaker")
speaker["props"]["strokeWeight"] = 2
kids = call_view(people=[], header=seg) + [
    speaker, *avatar(510, 370, 160, "AO", "#A83E6C"),
    rect(40, 660, 132, 28, "#000000", 14, name="Label", opacity=0.45),
    text(52, 665, "Amara Okafor", 13, 400, TEXT)]
others = [p for p in PEOPLE if p[0] != "AO"]
kids += strip(1004, 72, 248, 148, others)
board.add("10 Focus", kids)

# 11. Stats (stats.rs): off by default; Ctrl+Shift+D. Per person: path, trip, loss, rates.
sx, sy = 40, 84
cols = [("", 0), ("Path", 120), ("Round trip", 210), ("Loss", 300), ("Down / up", 370),
        ("Video", 500)]
rows = [("You", "", "", "", "1.4 Mb/s up", "720p 30"),
        ("Amara", "Direct", "38 ms", "0.2 %", "1.1 / 0.2", "720p 30"),
        ("Kenji", "Relayed", "64 ms", "1.1 %", "0.9 / 0.2", "540p 24"),
        ("Lucía", "Direct", "41 ms", "0.0 %", "0.0 / 0.2", "Off"),
        ("Sam", "Punched", "52 ms", "0.4 %", "1.0 / 0.2", "720p 30")]
kids = call_view() + [rect(sx, sy, 600, 44 + len(rows) * 30, "#000000", 12, name="Stats",
                           opacity=0.9)]
for label, cx in cols:
    kids.append(text(sx + 16 + cx, sy + 14, label, 12, 600, MUTED))
for r, row in enumerate(rows):
    for (label, cx), value in zip(cols, row):
        kids.append(text(sx + 16 + cx, sy + 42 + r * 30, value, 13, 600 if not cx else 400,
                         TEXT))
board.add("11 Stats", kids)

# 12. Reconnecting (CallStatus::Reconnecting): the call stays; a quiet line says what is up.
kids = call_view() + [rect(0, 64, W, 640, PAGE, name="Dim", opacity=0.45),
                      rect(510, 84, 260, 40, RAISED, 20, LINE, "Status chip"),
                      *spinner(538, 104, 18),
                      text(556, 94, "Reconnecting to the host…", 14, 400, TEXT)]
board.add("12 Reconnecting", kids)

# 13. Hand over hosting (handover_ui.rs): the host leaves a persistent call; Automatic first.
d, x, y = dialog("Leave the call", 460, 470, 150)
kids = call_view() + d + [text(x + 40, y + 70, "Pick who hosts next, so the call goes on.", 14,
                               400, MUTED, 380, "center")]
choices = [("Automatic (best connection)", None), ("Amara Okafor", 3), ("Kenji Watanabe", 2),
           ("Lucía Fernández", 1)]
for i, (label, bars) in enumerate(choices):
    ry = y + 108 + i * 52
    on = i == 0
    kids += [rect(x + 28, ry, 404, 44, TILE if on else SURFACE, 12, name=f"Choice {i}"),
             circle(x + 44, ry + 13, 18, SURFACE, "Radio", ACCENT if on else LINE),
             text(x + 74, ry + 11, label, 15, 400, TEXT)]
    if on:
        kids.append(circle(x + 49, ry + 18, 8, ACCENT, "Radio dot"))
    if bars:
        kids += [rect(x + 380 + b * 9, ry + 26 - b * 5, 6, 8 + b * 5,
                      [DANGER, WARN, SPEAK][bars - 1] if b < bars else LINE, 2, name="Bar")
                 for b in range(3)]
kids += [*pair(x + 28, y + 470 - 112, 404, "Cancel", "Hand over and leave"),
         text(x, y + 470 - 44, "End call for everyone", 14, 400, DANGER, 460, "center")]
board.add("13 Hand over hosting", kids)

# 14. Your relay changes (handover_ui.rs): a new host can mean a new relay; you choose.
d, x, y = dialog("Your relay changes", 440, 280, 250)
board.add("14 Relay changes", call_view() + d + [
    icon(x, y + 70, "shield", 28, WARN, 440),
    text(x + 40, y + 112, "Amara hosts now. Calls go through Amara's relay, which can see your "
         "IP address.", 14, 400, MUTED, 360, "center"),
    *pair(x + 28, y + 280 - 72, 384, "Leave", "Stay")])


def ended(glyph, colour, title, sub, buttons, report=False):
    """The end of a call that did not end well: what happened, and the ways on."""
    kids = [rect(592, 200, 96, 96, TILE, 24, name="Badge"), icon(592, 228, glyph, 36, colour, 96),
            text(0, 324, title, 30, 600, TEXT, W, "center"),
            text(0, 368, sub, 15, 400, MUTED, W, "center")]
    if len(buttons) == 1:
        kids += pill(530, 430, 220, 48, buttons[0], ACCENT)
    else:
        kids += pair(476, 430, 328, *buttons, h=48)
    if report:
        kids.append(text(0, 502, "Connection report", 14, 400, LINK, W, "center"))
    return kids


# 15-17. Ended with a reason (CallStatus::Ended): removed, not let in, or unreachable.
board.add("15 Removed", ended("block", MUTED, "You were removed",
                              "Alex Morgan removed you from Weekly sync.", ["Back to home"]))
board.add("16 Not let in", ended("people", MUTED, "The host didn't let you in",
                                 "Weekly sync · you can ask again with the same link.",
                                 ["Ask again", "Back to home"]))
board.add("17 Couldn't reach the host", ended(
    "wifi", WARN, "Couldn't reach the host", "The link may have expired, or the host has left.",
    ["Try again", "Back to home"], report=True))

board.save(sys.argv[1])
