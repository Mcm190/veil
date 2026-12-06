"""Phone screens before a call: first run, Home and its states, Settings, Connection, nearby
calls, the calendar and pre-join. Drawn into a mkit Board by mobile_ui.py.

Phone Home follows mobile/home.rs: the logo and name up top, every control together at the
bottom in thumb reach, settings and the setup chip in the corners, no top bar or footer.
"""
from mkit import *  # noqa: F403 (the phone kit is this module's vocabulary)
from parts import spinner, status_icon
from parts import group as pgroup
from kit import field

LOGO, IDX = (147, 190, 96), 7  # the logo's box, and its place under any sheet's scrim
TODAY = [("10:30", "Design review"), ("14:00", "Pairing on CAL-01"), ("16:00", "Demo dry run")]


def group(y, rows, rh=50, fill=SURFACE, x=X, w=CW):
    return pgroup(x, y, w, rows, rh, fill)


def today(rows=TODAY, soon=False):
    out = [head(470, "Today", 20), text(270, 469, "Calendar", 14, 400, LINK, 80, "right"),
           icon(356, 473, "chev", 10, LINK)]
    for i, (at, title) in enumerate(rows):
        y = 494 + i * 46
        if i == 0 and soon:
            out += [rect(X, y, CW, 50, "#2B2A45", 25, "#4A47A0", "Soon capsule"),
                    circle(X + 16, y + 21, 8, ACCENT, "Live dot"),
                    text(X + 34, y + 14, "Design review in 4 min", 14, 600, TEXT),
                    *pill(X + CW - 84, y + 9, 72, 32, "Start", ACCENT, size=13)]
            continue
        out += [rect(X, y, CW, 40, TILE if i == 0 else PAGE, 10, name=f"Today {title}"),
                text(X + 12, y + 10, at, 15, 600, TEXT if i == 0 else MUTED),
                text(X + 72, y + 10, title, 15, 400, TEXT if i == 0 else MUTED)]
    return out


def home(lower=None, nearby=True, invite=None, error=None, chip=None):
    """Phone Home; `lower` replaces today's list, `invite` fills the field, `error` under it."""
    kids = [*round_button(36, 64, 40, "settings", RAISED, MUTED, 16, "Settings"),
            rect(*LOGO[:2], 96, 96, PAGE, name="Logo slot"),
            rect(220, 46, 154, 36, SURFACE, 18, LINE, "Setup chip"),
            circle(238, 60, 8, SPEAK, "Ready dot"), text(254, 54, "Default", 13, 400, MUTED),
            icon(350, 58, "chev", 10, MUTED),
            centre(306, "Sam", 24, 600, TEXT), icon(226, 314, "pencil", 13, MUTED)]
    kids += today() if lower is None else lower
    if nearby:
        kids += [icon(124, 648, "wifi", 14, LINK), text(146, 644, "Find nearby calls", 15, 400,
                                                         LINK)]
    f = field(X, 684, CW, invite or "Paste an invite link", muted=not invite, h=52)
    if error:
        f[0]["props"].update(stroke=DANGER, strokeWeight=1, strokeAlign="inside")
        kids.append(centre(740, error, 13, 400, DANGER))
    kids += f + round_button(348, 710, 36, "arrow", ACCENT, TEXT, 14, "Join")
    kids += primary("New call", glyph="video", y=PRIMARY_Y + (10 if error else 0))
    return kids + (chip or [])


def prejoin(title="New call", note=None, preview=None, devices="Joining as Sam"):
    """Phone pre-join (mobile/prejoin.rs): the preview takes the space; four round controls."""
    top = 112 if note else 96
    kids = [icon(14, 58, "back", 15, LINK), text(34, 54, "Home", 16, 400, LINK),
            centre(54, title, 17, 600, TEXT)]
    if note:
        kids.append(centre(80, note, 13))
    kids.append(rect(X, top, CW, 616 - top, TILE, 16, name="Preview"))
    kids += preview if preview is not None else avatar(MW / 2, top + (616 - top) / 2, 112, "SP",
                                                       "#5E8A2E")
    for i, (g, fill, col) in enumerate([("micoff", "#4A2A30", DANGER), ("video", RAISED, TEXT),
                                        ("smile", RAISED, TEXT), ("more", RAISED, TEXT)]):
        kids += round_button(MW / 2 - 99 + i * 66, 664, 52, g, fill, col, 18)
    return kids + [centre(712, devices, 13), *primary("Join now")]


def build(board):
    add = board.add
    hero = [centre(270, "Welcome to Veil", 28, 600, TEXT),
            centre(312, "Calls that stay between you and the people in them.", 15)]
    nf = field(X, 678, CW, "How others see you", muted=True, h=52)
    nf[0]["props"].update(stroke=ACCENT, strokeWeight=2, strokeAlign="inside")
    add("M01 First run", screen([text(290, 54, "Demo call", 15, 400, LINK, 80, "right"), *hero,
                                 centre(600, "No account. This device makes its own keys.", 13),
                                 text(X + 4, 654, "Your name", 13, 400, MUTED), *nf,
                                 *primary("Continue")]), (147, 140, 96))
    add("M02 Home", screen(home()), LOGO, IDX)
    add("M03 Home · starting soon", screen(home(today(soon=True))), LOGO, IDX)
    add("M04 Home · invite error", screen(home(invite="veil:7Hq2k4Fz91Ld…",
                                                error="This link has expired. Ask for a new one.")),
        LOGO, IDX)
    up = [rect(96, 96, 198, 34, SURFACE, 17, LINE, "Update chip"), circle(112, 109, 8, ACCENT, "Dot"),
          text(128, 103, "Veil 0.2.0 is out", 13, 400, LINK)]
    add("M05 Home · update", screen(home(chip=up)), LOGO, IDX)
    add("M06 Update", screen(home(chip=up) + sheet(470, "Update", None) + [
        icon(0, 530, "download", 30, ACCENT, MW), centre(578, "Veil 0.2.0", 20, 600, TEXT),
        centre(610, "You have 0.1.12. Update so you can open the newest invite links.", 14),
        centre(668, "What's new", 14, 400, LINK), *pair("Later", "Install")]), LOGO, IDX)
    s = sheet(440, "Setup") + [
        *group(496, [("Default · Internet + local", None, "tick"), ("Home · Local only", None, None),
                     ("Office · Own servers", None, None)], fill=TILE),
        *group(664, [("Manage connections", None, "chev"), ("Test connection", None, "chev")],
               fill=TILE)]
    add("M07 Home · setups", screen(home() + s), LOGO, IDX)

    # Settings: one grouped list, as on Home's gear.
    kids = nav("Settings") + [head(140, "Devices"),
                              *group(162, [("Camera", "Front", "chev"),
                                           ("Microphone", "Headset", "chev"),
                                           ("Speaker", "Phone", "chev")], 46),
                              head(316, "Sound"),
                              *group(338, [("Noise suppression", None, "on"),
                                           ("Cancel echo", None, "on"),
                                           ("Auto volume", None, "off")], 46),
                              head(492, "Calls"),
                              *group(514, [("Connection", "Default", "chev"),
                                           ("Lobby alerts", None, "on")], 46),
                              head(622, "This device"),
                              *group(644, [("Device key", "Copy", "chev"),
                                           ("Demo call", None, "chev"),
                                           ("Version", "0.1.12", None)], 46)]
    add("M08 Settings", screen(kids))

    kids = nav("Connection", "Settings") + [
        text(24, 134, "Changes apply to your next call.", 14, 400, MUTED),
        *group(170, [("Setup", "Default", "chev")]),
        head(242, "Servers"),
        *group(264, [("Rendezvous", "Veil's own", "chev"), ("Forwarder", "None", "chev"),
                     ("Public addresses", "Auto", "chev"), ("Call port", "Any", "chev")]),
        head(486, "Privacy"),
        *group(508, [("Hide my address", None, "on"), ("Open a router port", None, "off")]),
        centre(624, "Hide my address sends calls through a relay. Slightly slower.", 13),
        *primary("Test connection", RAISED)]
    add("M09 Connection", screen(kids))

    rows = [("ok", "Settings", "Valid"), ("ok", "Call port", "50123 open"),
            ("ok", "Local network", "Found"), ("ok", "Rendezvous", "42 ms"),
            ("note", "Forwarder", "None set"), ("warn", "Hosting", "Not checked")]
    kids = nav("Check", "Connection") + [text(24, 134, "Default · just now", 14, 400, MUTED),
                                         rect(X, 170, CW, 6 * 52, SURFACE, 16, name="Results")]
    for i, (state, label, detail) in enumerate(rows):
        ry = 170 + i * 52
        if i:
            kids.append(rect(X + 46, ry, CW - 46, 1, LINE, name="Separator"))
        kids += [status_icon(X + 18, ry + 18, state), text(X + 46, ry + 15, label, 15, 400, TEXT),
                 text(X + CW - 176, ry + 15, detail, 15, 400, MUTED, 160, "right")]
    kids += [centre(506, "A helper answering does not prove you can host, or that media gets "
                    "through.", 13), centre(690, "Connection report", 15, 400, LINK),
             *primary("Run again")]
    add("M10 Connection check", screen(kids))

    s = sheet(150, "Connection report") + [
        *seg(206, ["Call", "Check"], 0, X + 60, CW - 120),
        text(X + 4, 266, "Call in progress · 24:10", 16, 600, TEXT),
        text(X + 4, 290, "Internet and local · audio and video", 13, 400, MUTED),
        *group(320, [("Path", "Direct", None), ("Round trip", "38 ms", None),
                     ("Loss", "0.2 %", None), ("Relay", "Not used", None)], 44, TILE),
        head(512, "Include"),
        *group(534, [("IP addresses and ports", None, "off"), ("Device public keys", None, "off")],
               44, TILE),
        centre(640, "Recorded on this phone. Opening this sends nothing.", 13),
        *pair("Refresh", "Copy report")]
    add("M11 Connection report", screen(home() + s), LOGO, IDX)

    # Nearby: asked for, then found, then the host's code.
    srch = [*spinner(120, 656), text(140, 644, "Searching…", 15, 400, MUTED),
            text(238, 644, "Cancel", 15, 400, LINK)]
    add("M12 Nearby · searching", screen(home(nearby=False) + srch), LOGO, IDX)
    found = [head(470, "Nearby calls", 20), text(270, 469, "Stop", 14, 400, LINK, 80, "right")]
    for i, (title, host) in enumerate([("Weekly sync", "Alex's laptop"), ("Pairing", "Kenji's PC")]):
        y = 494 + i * 62
        found += [rect(X, y, CW, 54, TILE, 12, name=f"Found {title}"),
                  icon(X + 16, y + 19, "wifi", 15, LINK), text(X + 46, y + 8, title, 15, 600, TEXT),
                  text(X + 46, y + 29, host, 13, 400, MUTED), icon(X + CW - 26, y + 21, "chev", 11,
                                                                     MUTED)]
    found.append(centre(626, "Not verified. The host still admits you.", 13))
    add("M13 Nearby · found", screen(home(found, nearby=False)), LOGO, IDX)
    s = sheet(430, "Weekly sync") + [centre(482, "Type the code on the host's screen.", 14)]
    for i, digit in enumerate("1234  "):
        bx = X + 9 + i * 56 + (12 if i > 2 else 0)
        s += [rect(bx, 520, 48, 60, RAISED, 10, ACCENT if i == 4 else None, f"Digit {i}"),
              text(bx, 536, digit.strip(), 22, 600, TEXT, 48, "center")]
    s += [centre(600, "Alex's laptop · on this Wi-Fi", 13), *pair("Cancel", "Get invite")]
    add("M14 Nearby · code", screen(home(found, nearby=False) + s), LOGO, IDX)
    add("M15 Nearby · not verified", screen(home(found, nearby=False) + sheet(480, "Before you join",
                                                                               None) + [
        icon(0, 540, "warn", 30, WARN, MW), centre(590, "You have not verified this host", 17, 600,
                                                   TEXT),
        centre(622, "Anyone on this network can announce a call. The host still admits you.", 14),
        *pair("Cancel", "Continue")]), LOGO, IDX)

    # Calendar: the day by the hour; the week as an agenda, since seven columns do not fit.
    def cal_top(week):
        out = nav("Calendar", right=round_button(352, 104, 40, "plus", ACCENT, TEXT, 15, "New"))
        out += seg(140, ["Day", "Week"], 1 if week else 0)
        for i, (d, n) in enumerate(zip("MTWTFSS", range(7, 14))):
            cx = X + 4 + i * 50
            sel = n == 8 and not week
            if sel:
                out.append(rect(cx + 3, 196, 44, 52, ACCENT, 12, name="Selected day"))
            elif week:
                out.append(rect(cx + 3, 196, 44, 52, TILE, 12, name="Chosen week"))
            out += [text(cx, 202, d, 12, 600, TEXT if sel else MUTED, 50, "center"),
                    text(cx, 220, str(n), 16, 600 if n in (6, 8) else 400, TEXT, 50, "center")]
        return out

    kids = cal_top(False) + [text(X + 4, 268, "Tuesday 8 December", 17, 600, TEXT)]
    top, hh = 312, 50
    for i, hour in enumerate(range(8, 17)):
        y = top + i * hh
        kids += [text(X, y - 8, f"{hour:02d}:00", 12, 400, MUTED),
                 rect(X + 50, y, CW - 50, 1, LINE, name="Hour line")]
    for hour, minute, length, title, sub, dot in [(9, 0, 15, "Standup", "You host", ACCENT),
                                                   (10, 0, 60, "Planning with Grace", "From Grace",
                                                    SPEAK),
                                                   (15, 0, 45, "Demo dry run", "You host", ACCENT)]:
        y = top + (hour - 8 + minute / 60) * hh
        h = max(length / 60 * hh - 4, 20)
        kids += [rect(X + 56, y + 2, CW - 56, h, TILE, 8, name=f"Block {title}"),
                 rect(X + 56, y + 2, 3, h, dot, 0, name="Who hosts"),
                 text(X + 68, y + (6 if h > 30 else 3), title if h > 30 else f"{title} · {sub}",
                      13 if h <= 30 else 14, 600, TEXT)]
        if h > 30:
            kids.append(text(X + 68, y + 26, sub, 12, 400, MUTED))
    g = rect(X + 56, top + 5 * hh + 2, CW - 56, hh - 4, "#1F1E26", 8, ACCENT, "Free slot")
    g["props"].update(dashes=[6, 4])
    kids += [g, icon(X + 70, top + 5 * hh + 18, "plus", 12, LINK),
             text(X + 88, top + 5 * hh + 14, "Book 13:00", 14, 400, LINK)]
    add("M16 Calendar · day", screen(kids))
    kids = cal_top(True)
    y = 268
    for day, items in [("Mon 7", [("09:00", "Standup")]),
                       ("Tue 8", [("09:00", "Standup"), ("10:00", "Planning with Grace"),
                                  ("16:00", "Demo dry run")]),
                       ("Wed 9", [("09:00", "Standup"), ("14:00", "1:1 with Ada")]),
                       ("Thu 10", [("11:00", "Design crit")])]:
        kids.append(head(y, day))
        y += 22
        kids.append(rect(X, y, CW, 44 * len(items), SURFACE, 12, name=f"Day {day}"))
        for i, (at, title) in enumerate(items):
            kids += [text(X + 16, y + 12 + i * 44, at, 14, 600, MUTED),
                     text(X + 76, y + 12 + i * 44, title, 15, 400, TEXT)]
        y += 44 * len(items) + 16
    add("M17 Calendar · week", screen(kids))

    fx = X
    kids = sheet(56, "New meeting", None) + [
        text(fx + 4, 112, "Title", 13, 400, MUTED), *field(fx, 134, CW, "Design review"),
        text(fx + 4, 194, "When", 13, 400, MUTED),
        *field(fx, 216, 220, "Sun 6 Dec", trailing="cal"), *field(fx + 232, 216, CW - 232, "10:30"),
        text(fx + 4, 276, "Length", 13, 400, MUTED), *seg(298, ["15m", "30m", "45m", "1h", "More"], 3),
        text(fx + 4, 354, "Remind me", 13, 400, MUTED),
        *field(fx, 376, CW, "5 min before", trailing="down"),
        text(fx + 4, 436, "People", 13, 400, MUTED), *field(fx, 458, CW, "Names, optional", muted=True),
        text(fx + 4, 520, "+ Add notes", 15, 400, LINK), *pair("Cancel", "Save")]
    add("M18 New meeting", screen(home() + kids), LOGO, IDX)
    kids = sheet(330, "Design review") + [
        icon(X + 4, 386, "cal", 15, MUTED), text(X + 30, 382, "Today, 10:30 to 11:30", 15, 400, TEXT),
        circle(X + 8, 420, 8, ACCENT, "You host"), text(X + 30, 412, "You host · Ada, Grace", 15, 400,
                                                         TEXT),
        rect(X, 450, CW, 70, TILE, 12, name="Notes"),
        text(X + 14, 462, "Walk through the slimmer calendar and agree the entry point.", 14, 400,
             MUTED, CW - 28),
        *pill(X, 538, (CW - 12) / 2, 44, "Copy invitation", RAISED, weight=400, size=13),
        *pill(X + (CW + 12) / 2, 538, (CW - 12) / 2, 44, "Save .ics", RAISED, weight=400, size=13),
        centre(600, "Delete meeting", 15, 400, DANGER),
        centre(640, "Start call makes a fresh invite.", 13),
        *primary("Start call", glyph="video")]
    add("M19 Meeting details", screen(home() + kids), LOGO, IDX)

    # Pre-join and its checks.
    add("M20 Pre-join", screen(prejoin()))
    add("M21 Pre-join from a meeting", screen(prejoin("Design review", "You host · Ada, Grace")))
    blocked = [icon(0, 250, "camera", 34, MUTED, MW),
               centre(300, "Veil can't use your camera or microphone", 16, 600, TEXT),
               centre(328, "Allow it in Settings, or join with both off.", 14),
               *pill(115, 372, 160, 40, "Allow", RAISED, size=14)]
    kids = prejoin(preview=blocked, devices="No camera or microphone")
    next(k for k in kids if k["name"] == "Button video")["props"]["fill"] = "#4A2A30"
    add("M22 Pre-join · no access", screen(kids))
    s = sheet(470, "Options") + [head(520, "Data use"), *seg(542, ["Auto", "Saver", "Audio"], 0),
                                 *group(600, [("Keep going if I leave", None, "off"),
                                              ("Effects", "Blur", "chev"),
                                              ("Speaker", "Phone", "chev")], 48, TILE)]
    add("M23 Pre-join · options", screen(prejoin() + s))
    add("M24 Pre-join · router", screen(prejoin() + sheet(470, "Open a port?", None) + [
        icon(0, 530, "wifi", 30, ACCENT, MW),
        centre(578, "Guests can reach you directly, not through a relay. Veil asks your router "
               "once.", 14),
        centre(640, "Change it any time in Connection.", 13), *pair("Not now", "Allow")]))
