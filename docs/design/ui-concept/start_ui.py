"""Desktop screens before and around a call: first run, Home's states, Settings, nearby calls,
pre-join's checks, joining and the invite. Fills the gaps the earlier scripts left.

Usage: python build.py start_ui.py start   (or: python start_ui.py <steps.json>)
Each screen matches a real one in crates/veil-app (named in its comment), redrawn in the
concept's rules: one accent action, short labels, no banners, actions at the bottom.
"""
import sys

from kit import (ACCENT, DANGER, LINE, LINK, MUTED, RAISED, SPEAK, SURFACE, TEXT, TILE, WARN,
                 Board, avatar, circle, field, icon, pill, rect, round_button, switch, text)
from parts import (back, dialog, group, head, menu, pair, qr, spinner, status_icon)
from screens import H, LOGO_Y, W, call_view, home, prejoin

board = Board(W, H, 1400)
HOME_LOGO = (592, LOGO_Y, 96)


def drop(kids, *names):
    return [k for k in kids if k["name"] not in names]


def move(kids, dy, *names):
    for k in kids:
        if k["name"] in names:
            k["y"] += dy
    return kids


def find(kids, name):
    return next(k for k in kids if k["name"].startswith(name))


NEARBY = ("Icon wifi", "Find nearby calls")

# 1. First run (home.rs, no name yet): a name is all Veil needs. No account, no sign-in.
nf = field(480, 446, 320, "How others see you", muted=True, h=52)
nf[0]["props"].update(stroke=ACCENT, strokeWeight=2, strokeAlign="inside")
board.add("01 First run", [
    text(0, 320, "Welcome to Veil", 30, 600, TEXT, W, "center"),
    text(0, 364, "Calls that stay between you and the people in them.", 15, 400, MUTED, W,
         "center"),
    text(480, 422, "Your name", 13, 400, MUTED), *nf,
    *pill(480, 518, 320, 52, "Continue", ACCENT),
    text(0, 590, "No account. This device makes its own keys.", 13, 400, MUTED, W, "center"),
    text(0, 712, "Try a demo call", 14, 400, LINK, W, "center")], (592, 196, 96))

# 2. Home, a bad invite (home.rs checks it before any device starts): said where it was pasted.
kids = home()
bad = find(kids, "Paste an invite link")
bad.update(text="veil:7Hq2k4Fz91Ld…")
bad["props"]["fill"] = TEXT
find(kids, "Field")["props"].update(stroke=DANGER, strokeWeight=1, strokeAlign="inside")
kids = move(kids, 24, *NEARBY) + [
    text(480, 494, "This link has expired. Ask for a new one.", 13, 400, DANGER, 320, "center")]
board.add("02 Home · invite error", kids, HOME_LOGO, 3)

# 3. Home, an update is out (update/mod.rs): a quiet chip by Settings, never a banner.
upd = [rect(1010, 26, 186, 36, SURFACE, 18, LINE, "Update chip"),
       circle(1028, 40, 8, ACCENT, "New dot"),
       text(1044, 34, "Veil 0.2.0 is out", 13, 400, LINK)]
board.add("03 Home · update", home() + upd, HOME_LOGO, 3)

# 4. The update: what and why, then Install. The release key is checked before it installs.
d, x, y = dialog("Update", 440, 340, 230)
board.add("04 Update", home() + upd + d + [
    icon(x, y + 76, "download", 32, ACCENT, 440),
    text(x, y + 124, "Veil 0.2.0", 20, 600, TEXT, 440, "center"),
    text(x + 40, y + 156, "You have 0.1.12. Update so you can open the newest invite links.",
         14, 400, MUTED, 360, "center"),
    text(x, y + 206, "What's new", 14, 400, LINK, 440, "center"),
    *pair(x + 28, y + 340 - 72, 384, "Later", "Install and restart")], HOME_LOGO, 3)

# 5. Setups (home_setup.rs): the status chip opens the saved setups; one is active.
m, mh = menu(470, 720 - 12 - 245, 340, [
    ("head", "Setup"), ("tick", "Default · Internet + local", True),
    ("tick", "Home · Local only", False), ("tick", "Office · Own servers", False), ("sep",),
    ("row", "Manage connections", None), ("row", "Test connection", None)], "Setup menu")
board.add("05 Home · setups", home() + m, HOME_LOGO, 3)

# 6. Settings: the gear. Devices and sound (preferences.rs), calls, and this device's tools
# (home_tools.rs: device key, logs, demo, updates). Two columns, so nothing scrolls.
L, R, CW = 120, 660, 500
kids = back() + [text(L, 64, "Settings", 30, 600, TEXT),
                 rect(L, 136, CW, 240, TILE, 16, name="Preview"),
                 *avatar(L + CW / 2, 250, 96, "SP", "#5E8A2E"),
                 rect(L + 12, 336, 150, 28, "#000000", 14, name="Label", opacity=0.45),
                 icon(L + 24, 343, "mic", 12, TEXT)]
for i in range(8):
    kids.append(rect(L + 46 + i * 12, 345, 7, 10, SPEAK if i < 5 else LINE, 2, name="Level"))
kids += [head(L, 400, "Devices"),
         *group(L, 424, CW, [("Camera", "Built-in camera", "chev"),
                             ("Microphone", "Headset microphone", "chev"),
                             ("Speaker", "Headset", "chev")]),
         head(L, 604, "About"),
         *group(L, 628, CW, [("Version", "0.1.12", "chev"), ("Check for updates", None, "on")]),
         head(R, 136, "Calls"),
         *group(R, 160, CW, [("Connection", "Default", "chev"), ("Lobby alerts", None, "on")]),
         head(R, 288, "Sound"),
         *group(R, 312, CW, [("Noise suppression", None, "on"), ("Cancel echo", None, "on"),
                             ("Auto volume", None, "off")]),
         head(R, 492, "This device"),
         *group(R, 516, CW, [("Device key", "Copy", "chev"), ("Logs", "Open folder", "chev"),
                             ("Demo call", None, "chev")]),
         text(R + 4, 692, "Replace device key", 14, 400, DANGER)]
board.add("06 Settings", kids)

# 7. Connection check (connection/check.rs): one row per step, the result in words.
cx, cw = 340, 600
kids = back("Connection") + [text(cx, 64, "Connection check", 30, 600, TEXT),
                             text(cx, 108, "Default · Internet + local · just now", 14, 400,
                                  MUTED),
                             rect(cx, 152, cw, 6 * 56, SURFACE, 16, name="Results")]
rows = [("ok", "Settings", "Valid"), ("ok", "Call port", "Port 50123 open"),
        ("ok", "Local network", "Local address found"), ("ok", "Rendezvous", "Reached in 42 ms"),
        ("note", "Forwarder", "None set"), ("warn", "Hosting", "Join from a second device")]
for i, (state, label, detail) in enumerate(rows):
    ry = 152 + i * 56
    if i:
        kids.append(rect(cx + 52, ry, cw - 52, 1, LINE, name="Separator"))
    kids += [status_icon(cx + 22, ry + 20, state), text(cx + 52, ry + 17, label, 15, 400, TEXT),
             text(cx + cw - 300, ry + 17, detail, 15, 400, MUTED, 280, "right")]
kids += [text(cx, 508, "A helper answering does not prove you can host, or that media gets "
              "through.", 13, 400, MUTED, cw, "center"),
         *pair(cx + 100, 556, cw - 200, "Connection report", "Run again")]
board.add("07 Connection check", kids)

# 8. Connection report (diagnostics/review.rs): a snapshot to copy; nothing is sent.
d, x, y = dialog("Connection report", 560, 640, 80)
kids = call_view() + d + [rect(x + 180, y + 72, 200, 34, TILE, 10, name="Call or check"),
                          rect(x + 184, y + 76, 96, 26, RAISED, 8, name="Selected"),
                          text(x + 184, y + 80, "Call", 13, 600, TEXT, 96, "center"),
                          text(x + 280, y + 80, "Check", 13, 400, MUTED, 96, "center"),
                          text(x + 28, y + 128, "Call in progress · 24:10", 16, 600, TEXT),
                          text(x + 28, y + 152, "Internet and local calls · audio and video", 13,
                               400, MUTED),
                          *group(x + 28, y + 184, 504, fill=TILE, rows= [("Path", "Direct", None),
                                                        ("Round trip", "38 ms", None),
                                                        ("Loss", "0.2 %", None),
                                                        ("Relay", "Not used", None)], rh=44),
                          head(x + 28, y + 380, "Include"),
                          *group(x + 28, y + 404, 504, fill=TILE, rows= [("IP addresses and ports", None, "off"),
                                                        ("Device public keys", None, "off")], rh=44),
                          text(x + 28, y + 510, "Recorded on this device. Opening this report "
                               "sends nothing.", 13, 400, MUTED, 504, "center"),
                          *pair(x + 28, y + 568, 504, "Refresh", "Copy report")]
board.add("08 Connection report", kids)

# 9. Nearby, searching (nearby.rs): only when asked; stops after 20 seconds or on Cancel.
kids = drop(home(), *NEARBY) + [*spinner(564, 524), text(583, 512, "Searching…", 14, 400, MUTED),
                                text(679, 512, "Cancel", 14, 400, LINK)]
board.add("09 Nearby · searching", kids, HOME_LOGO, 3)

# 10. Nearby, found: calls on this Wi-Fi in Home's lower slot, in place of today's meetings.
found = [text(480, 516, "NEARBY CALLS", 12, 600, MUTED),
         text(704, 515, "Stop", 13, 400, LINK, 96, "right")]
for i, (title, host) in enumerate([("Weekly sync", "Alex's laptop"), ("Pairing", "Kenji's PC")]):
    ry = 540 + i * 52
    found += [rect(472, ry, 336, 46, TILE, 12, name=f"Found {title}"),
              dict(icon(488, ry + 15, "wifi", 14, LINK), name="Found icon"), text(516, ry + 4, title, 14, 600, TEXT),
              text(516, ry + 23, host, 12, 400, MUTED), icon(784, ry + 17, "chev", 10, MUTED)]
found.append(text(480, 652, "Not verified. The host still admits you.", 12, 400, MUTED, 320,
                  "center"))
board.add("10 Nearby · found", drop(home(found), *NEARBY), HOME_LOGO, 3)

# 11. Nearby code: the host shows a code; without it the host sends nothing.
d, x, y = dialog("Weekly sync", 420, 300, 250)
kids = drop(home(found), *NEARBY) + d + [
    text(x, y + 70, "Type the code on the host's screen.", 14, 400, MUTED, 420, "center")]
for i, digit in enumerate("1234  "):
    bx = x + 40 + i * 56 + (12 if i > 2 else 0) - 6
    box = rect(bx, y + 108, 48, 56, RAISED, 10, ACCENT if i == 4 else None, f"Digit {i}")
    kids += [box, text(bx, y + 122, digit.strip(), 22, 600, TEXT, 48, "center")]
kids += [text(x, y + 184, "Alex's laptop · on this Wi-Fi", 13, 400, MUTED, 420, "center"),
         *pair(x + 28, y + 300 - 72, 364, "Cancel", "Get invite")]
board.add("11 Nearby · code", kids, HOME_LOGO, 3)

# 12. Not verified: anyone on a network can announce a call; say so once, plainly.
d, x, y = dialog("Before you join", 420, 300, 250)
board.add("12 Nearby · not verified", drop(home(found), *NEARBY) + d + [
    icon(x, y + 72, "warn", 30, WARN, 420),
    text(x, y + 118, "You have not verified this host", 16, 600, TEXT, 420, "center"),
    text(x + 40, y + 148, "Anyone on this network can announce a call. The host still admits "
         "you.", 14, 400, MUTED, 340, "center"),
    *pair(x + 28, y + 300 - 72, 364, "Cancel", "Continue")], HOME_LOGO, 3)

# 13. Pre-join without camera or microphone access (diagnostics.rs names the fix).
kids = drop(prejoin(), "Avatar SP", "SP")
cam = next(k for k in kids if k["name"] == "Camera")
cam["props"]["fill"] = "#4A2A30"
find(kids, "Icon video")["props"]["fill"] = DANGER
find(kids, "Headset microphone  ·  Built-in")["text"] = "No access to camera or microphone"
kids += [icon(320, 170, "camera", 34, MUTED, 640),
         text(320, 222, "Veil can't use your camera or microphone", 16, 600, TEXT, 640, "center"),
         text(320, 248, "Allow it in system settings, or join with both off.", 14, 400, MUTED,
              640, "center"),
         *pill(560, 288, 160, 38, "Open settings", RAISED, size=14)]
board.add("13 Pre-join · no access", kids)

# 14. Pre-join options: data use, keep the call going, effects. Out of the way until asked.
m, mh = menu(490, 680 - 236, 300, [
    ("head", "Data use"), ("seg", ["Auto", "Saver", "Audio"], 0), ("sep",),
    ("switch", "Keep going if I leave", False), ("sep",), ("row", "Effects", "Blur"),
    ("row", "Speaker", "Headset")], "Options menu")
board.add("14 Pre-join · options", prejoin() + m)

# 15. Host, the firewall would block guests (firewall.rs): one row, one quiet fix.
kids = move(prejoin(), 44, "Button Join now", "Join now", "Options") + [
    rect(400, 584, 480, 48, TILE, 12, WARN, "Firewall row"),
    icon(418, 600, "shield", 16, WARN), text(446, 597, "Your firewall may block guests", 14, 400,
                                              TEXT),
    *pill(746, 592, 122, 32, "Allow guests", RAISED, size=13)]
board.add("15 Pre-join · firewall", kids)

# 16. Host's first call: may Veil open a port on the router (engine/router.rs)? Asked once.
d, x, y = dialog("Open a port?", 440, 290, 255)
board.add("16 Pre-join · router", prejoin() + d + [
    icon(x, y + 70, "wifi", 30, ACCENT, 440),
    text(x + 40, y + 116, "Guests can reach you directly, not through a relay. Veil asks your "
         "router once.", 14, 400, MUTED, 360, "center"),
    text(x, y + 176, "Change it any time in Connection.", 13, 400, MUTED, 440, "center"),
    *pair(x + 28, y + 290 - 72, 384, "Not now", "Allow")])


def own_stage(lines, timer=False):
    """The call before anyone else: your own picture, a status under it, the bar."""
    kids = call_view(people=[], dots=False, demo=False)
    if not timer:
        kids = drop(kids, "00:25")
    return kids + [rect(340, 104, 600, 450, TILE, 18, name="Own tile"),
                   *avatar(640, 316, 112, "SP", "#5E8A2E")] + lines


# 17. Connecting (CallStatus::Connecting).
board.add("17 Connecting", own_stage([*spinner(526, 604),
                                       text(548, 592, "Connecting to the host…", 16, 400, MUTED)]))

# 18. In the lobby (CallStatus::Lobby): waiting, and who decides.
board.add("18 Lobby · waiting", own_stage([
    text(0, 584, "Waiting for the host to let you in", 20, 600, TEXT, W, "center"),
    text(0, 620, "Alex Morgan is hosting. You can leave any time.", 14, 400, MUTED, W,
         "center")]))

# 19. Host, nobody yet (invite.rs): the invite is the stage until someone joins.
ix, iy, iw = 400, 112, 480
kids = call_view(people=[], dots=False) + [
    rect(ix, iy, iw, 424, SURFACE, 16, LINE, "Invite card"),
    text(ix, iy + 32, "Waiting for others to join", 20, 600, TEXT, iw, "center"),
    text(ix + 40, iy + 68, "Send this link. People wait in the lobby until you admit them.", 14,
         400, MUTED, iw - 80, "center"),
    *field(ix + 32, iy + 130, iw - 64, "veil:7Hq2k4Fz91Ld…", h=48),
    *pill(ix + 32, iy + 194, iw - 64, 48, "Copy invite link", ACCENT, glyph="copy"),
    text(ix, iy + 262, "QR code     ·     Full link", 14, 400, LINK, iw, "center"),
    rect(ix + 32, iy + 304, iw - 64, 1, LINE, name="Separator"),
    text(ix + 32, iy + 326, "Link works for 9:41", 14, 400, MUTED),
    text(ix + 32, iy + 370, "Until the call ends", 15, 400, TEXT),
    *switch(ix + iw - 76, iy + 366, False),
    rect(1040, 520, 212, 160, TILE, 16, name="Own tile"),
    *avatar(1146, 594, 64, "SP", "#5E8A2E")]
board.add("19 Host · waiting for others", kids)

# 20. Invite QR (invite_qr.rs): the whole signed invite, made here; nothing fetched.
d, x, y = dialog("Invite", 400, 520, 140)
board.add("20 Invite QR", kids + d + [
    *qr(x + 80, y + 84, 240),
    text(x, y + 352, "Scan with Veil on another device.", 14, 400, MUTED, 400, "center"),
    text(x, y + 376, "Works for 9:41", 13, 400, MUTED, 400, "center"),
    *pill(x + 28, y + 520 - 72, 344, 48, "Copy link", RAISED, glyph="copy")])

board.save(sys.argv[1])
