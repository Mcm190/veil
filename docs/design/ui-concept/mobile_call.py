"""Phone screens from joining to the end of a call: waiting, the call and Focus, every panel
as a bottom sheet, sharing, stats, reconnecting, handing over and the ways a call ends.
Drawn into a mkit Board by mobile_ui.py.

Phone rules (mobile/*.rs, redrawn): the bar is one row in thumb reach; panels rise from the
bottom and keep the call visible above them; the main action is the bottom button.
"""
from mkit import *  # noqa: F403 (the phone kit is this module's vocabulary)
from kit import field, switch
from parts import qr, spinner
from parts import group as pgroup


def group(y, rows, rh=48, fill=TILE):
    return pgroup(X, y, CW, rows, rh, fill)


def slide(x, y, w, h):
    """Someone's shared slide, light, as it arrives."""
    return [rect(x, y, w, h, "#F4F3F8", 8, name="Shared screen"),
            text(x + 18, y + 18, "Q4 plan", 20, 600, "#1B1A22"),
            text(x + 18, y + 48, "Three things ship before the break.", 12, 400, "#55536A")] + [
        rect(x + 18, y + 90 + i * 30, w * (0.7 - i * 0.14), 18, c, 4, name="Bar")
        for i, c in enumerate(["#6E6AF0", "#8683F5", "#B1AEF8"])]


def waiting_own(lines):
    return call_header(timer=None, demo=False) + own() + lines + call_bar(dots=False)


def ended(glyph, colour, title, sub, buttons, report=False, logo=False):
    kids = [] if logo else badge(glyph, colour)
    kids += [centre(360, title, 26, 600, TEXT), centre(402, sub, 15)]
    if report:
        kids.append(centre(700, "Connection report", 15, 400, LINK))
    kids += primary(buttons[0]) if len(buttons) == 1 else pair(*buttons)
    return screen(kids)


def build(board):
    add = board.add
    add("M25 Connecting", screen(waiting_own([*spinner(98, 690),
                                              text(118, 678, "Connecting to the host…", 16, 400,
                                                   MUTED)])))
    add("M26 Lobby · waiting", screen(waiting_own([
        centre(670, "Waiting for the host to let you in", 17, 600, TEXT),
        centre(698, "Alex Morgan is hosting.", 14)])))

    # Host, nobody yet (mobile/waiting.rs): your picture, a short title, round invite controls.
    host = call_header(demo=False) + own(92, 452) + [centre(560, "Waiting for others", 20, 600,
                                                            TEXT),
                                                     centre(590, "Link works for 9:41", 14)]
    for i, (g, label, fill) in enumerate([("copy", "Copy link", ACCENT), ("qr", "QR code", RAISED),
                                          ("share", "Share", RAISED)]):
        cx = MW / 2 - 80 + i * 80
        host += round_button(cx, 650, 56, g, fill, TEXT, 18, label)
        host.append(text(cx - 40, 684, label, 12, 400, MUTED, 80, "center"))
    host += call_bar(dots=False)
    add("M27 Host · waiting for others", screen(host))
    add("M28 Invite", screen(host + sheet(240, "Invite") + [
        *qr(MW / 2 - 105, 312, 210), centre(552, "Scan with Veil on another device.", 14),
        *group(590, [("Until the call ends", None, "off")]),
        centre(652, "Link works for 9:41", 13), *primary("Copy link", glyph="copy")]))

    add("M29 Call", screen(call()))
    sp = rect(X, 92, CW, 520, TILE, 16, SPEAK, "Speaker")
    sp["props"]["strokeWeight"] = 2
    focus = call_header() + [sp, *avatar(MW / 2, 340, 132, "AO", "#A83E6C"),
                             rect(X + 10, 576, 118, 26, "#000000", 13, name="Label", opacity=0.45),
                             text(X + 22, 580, "Amara Okafor", 13, 400, TEXT),
                             rect(266, 470, 92, 124, RAISED, 12, LINE, "Own picture"),
                             *avatar(312, 524, 48, "AM", "#A83E6C")]
    others = [p for p in PEOPLE if p[0] not in ("AO", "AM")]
    tw = (CW - 20) / 3
    for i, p in enumerate(others):
        focus += tile(X + i * (tw + 10), 624, tw, 108, p, 44)
    add("M30 Focus", screen(focus + call_bar()))
    chip = [rect(55, 100, 280, 34, SURFACE, 17, LINE, "Next meeting chip"),
            icon(71, 109, "cal", 12, MUTED), text(91, 107, "Planning with Grace · in 5 min", 13,
                                                  400, MUTED),
            icon(313, 111, "close", 9, MUTED)]
    add("M31 In a call · next meeting", screen(call(chip)))

    # Panels, as bottom sheets.
    s = sheet(44, "Chat") + [centre(104, "Only people in this call. Not kept after it ends.", 13)]
    y = 144
    for ini, name, colour, at, body, mine in [
            ("AO", "Amara Okafor", "#A83E6C", "10:31", "Can everyone see the slides?", False),
            ("KW", "Kenji Watanabe", "#A83E6C", "10:31", "Yes, all good here.", False),
            (None, "You", None, "10:32", "Great. I'll start with the calendar concept.", True),
            ("LF", "Lucía Fernández", "#5B5BD6", "10:33", "Sharing the notes link after.", False)]:
        if mine:
            s += [text(X, y, at, 12, 400, MUTED, CW, "right"),
                  rect(MW - X - 250, y + 20, 250, 54, "#2B2A45", 12, name="My message"),
                  text(MW - X - 238, y + 28, body, 14, 400, TEXT, 226)]
            y += 92
            continue
        s += [*avatar(X + 16, y + 14, 32, ini, colour), text(X + 42, y + 4, name, 13, 600, TEXT),
              text(X + 46 + len(name) * 7.4, y + 5, at, 12, 400, MUTED),
              text(X + 42, y + 24, body, 15, 400, TEXT, CW - 50)]
        y += 72
    s += [rect(0, 744, MW, 1, LINE, name="Separator"),
          *field(X, 758, CW - 60, "Message", muted=True, h=48),
          *round_button(MW - X - 24, 782, 48, "send", ACCENT, TEXT, 16, "Send")]
    add("M32 Chat", screen(call() + s))

    def people_sheet():
        s = sheet(44, "People") + [head(100, "Invite"),
                                   *group(122, [("Copy invite link", None, "chev"),
                                                ("QR code", None, "chev")]),
                                   *group(232, [("Lobby", None, "on")]),
                                   head(300, "Waiting"),
                                   rect(X, 322, CW, 104, TILE, 12, name="Lobby"),
                                   *avatar(X + 34, 356, 40, "PS", "#2F7FC1"),
                                   text(X + 66, 338, "Priya Shah", 15, 600, TEXT),
                                   text(X + 66, 360, "Waiting · 0:22", 13, 400, WARN),
                                   *pill(X + 16, 382, (CW - 44) / 2, 34, "Admit", ACCENT, size=14),
                                   *pill(X + 28 + (CW - 44) / 2, 382, (CW - 44) / 2, 34,
                                         "Decline", RAISED, size=14),
                                   head(446, "In this call · 5")]
        y = 470
        for ini, name, colour, muted in PEOPLE:
            s += [*avatar(X + 20, y + 20, 36, ini, colour), text(X + 50, y + 10, name, 15, 400, TEXT),
                  icon(X + CW - 26, y + 13, "micoff" if muted else "mic", 14,
                       DANGER if muted else MUTED)]
            y += 52
        return s

    add("M33 People", screen(call() + people_sheet()))
    status = [rect(X, 100, CW, 64, TILE, 12, name="Status"), icon(X + 18, 118, "shield", 22, SPEAK),
              text(X + 54, 110, "Encrypted", 15, 600, SPEAK),
              text(X + 54, 132, "Only people in this call can see it.", 13, 400, MUTED)]
    s = sheet(44, "Security") + status + [head(186, "Verify people · 0 of 4")]
    y = 210
    for ini, name, colour, _ in PEOPLE[1:]:
        open_row = ini == "AO"
        h = 140 if open_row else 52
        s += [rect(X, y, CW, h, TILE if open_row else SURFACE, 12, name=f"Row {ini}"),
              *avatar(X + 28, y + 26, 32, ini, colour), text(X + 54, y + 16, name, 15, 400, TEXT),
              text(X + CW - 130, y + 17, "Not verified", 13, 400, MUTED, 100, "right"),
              icon(X + CW - 22, y + 21, "down", 10, MUTED)]
        if open_row:
            s += [*pill(X + 12, y + 56, CW - 24, 36, "Copy my code", RAISED, size=13, glyph="copy"),
                  *field(X + 12, y + 98, CW - 24, "Paste Amara's code", muted=True, h=34)]
        y += h + 8
    s += [centre(y + 10, "Check everyone at once", 15, 400, LINK),
          *primary("Compare codes by hand", RAISED)]
    add("M34 Security", screen(call() + s))
    s = sheet(44, "Security") + status + [
        head(186, "Check everyone at once"),
        *pill(X, 210, CW, 40, "1  Copy my group message", RAISED, size=14, glyph="copy"),
        text(X + 4, 258, "Post it in a group chat you all trust.", 13, 400, MUTED),
        rect(X, 288, CW, 96, RAISED, 12, name="Pasted"),
        text(X + 14, 298, "2  Paste what everyone posted", 13, 400, MUTED),
        text(X + 14, 322, "Amara: veil-group 4821 9930…\nKenji: veil-group 7730 1184…", 13, 400,
             TEXT, CW - 28),
        head(406, "People · 2 of 4 verified")]
    for i, ((ini, name, colour, _), done) in enumerate(zip(PEOPLE[1:], [1, 1, 0, 0])):
        y = 430 + i * 48
        s += [*avatar(X + 18, y + 20, 32, ini, colour), text(X + 46, y + 10, name, 15, 400, TEXT),
              text(X + CW - 116, y + 11, "Verified" if done else "Not yet", 14, 400,
                   SPEAK if done else MUTED, 96, "right")]
    add("M35 Security · everyone", screen(call() + s + primary("Check codes")))

    s = sheet(300, "Effects") + [head(350, "Background")]
    tw = (CW - 16) / 3
    for i, (label, tint) in enumerate([("None", None), ("Blur", "#3B3A48"), ("Strong", "#4A4958"),
                                       ("Office", "#3E4A5A"), ("Studio", "#4A3E52"),
                                       ("Add", None)]):
        x, y = X + (i % 3) * (tw + 8), 372 + (i // 3) * 90
        on = label == "Blur"
        s.append(rect(x, y, tw, 62, tint or TILE, 10, ACCENT if on else None, f"Bg {label}"))
        if on:
            s[-1]["props"]["strokeWeight"] = 2
        if label in ("None", "Add"):
            s.append(icon(x, y + 22, "close" if label == "None" else "plus", 16, MUTED, tw))
        s.append(text(x, y + 66, label, 12, 600 if on else 400, TEXT if on else MUTED, tw,
                      "center"))
    s.append(head(560, "Look"))
    lw = (CW - 24) / 4
    for i, (label, tint) in enumerate([("Natural", "#5A5560"), ("Warm", "#6A5040"),
                                       ("Cool", "#3E5266"), ("Mono", "#555555")]):
        x = X + i * (lw + 8)
        s += [rect(x, 582, lw, 56, tint, 10, ACCENT if i == 0 else None, f"Look {label}"),
              text(x, 642, label, 12, 600 if i == 0 else 400, TEXT if i == 0 else MUTED, lw,
                   "center")]
    s += group(670, [("Mirror my video", None, "on")]) + primary("Import a look", RAISED,
                                                                 glyph="plus")
    add("M36 Effects", screen(call() + s))
    add("M37 More", screen(call() + sheet(420, "More") + [
        head(470, "Data use"), *seg(492, ["Auto", "Saver", "Audio"], 0),
        *group(552, [("Layout", "Gallery", "chev"), ("Invite someone", None, "chev"),
                     ("Connection report", None, "chev"), ("Settings", None, "chev")])]))
    add("M38 Audio", screen(call() + sheet(250, "Audio") + [
        head(300, "Microphone"), *ticks(322, [("Headset microphone", True), ("Phone", False)]),
        *slider(442, 0.7), head(472, "Speaker"),
        *ticks(494, [("Headset", True), ("Phone speaker", False)]), *slider(614, 0.55),
        *group(644, [("Noise suppression", None, "on"), ("Remove others' noise", None, "off")])]))
    add("M39 Video", screen(call() + sheet(360, "Video") + [
        head(410, "Camera"), *ticks(432, [("Front", True), ("Back", False)]),
        head(550, "Data use"), *seg(572, ["Auto", "Saver", "Audio"], 0),
        *group(634, [("Mirror my video", None, "on"), ("Effects", "Blur", "chev")])]))
    add("M40 Person menu", screen(call() + sheet(396, "Kenji Watanabe") + [
        *slider(468, 0.8), *group(500, [("Mute for me", None, "off"), ("Moderator", None, "off")]),
        rect(X, 614, CW, 96, TILE, 12, name="Moderator actions"),
        text(X + 16, 628, "Mute for everyone", 15, 400, DANGER),
        rect(X + 16, 662, CW - 16, 1, LINE, name="Separator"),
        text(X + 16, 676, "Remove from call", 15, 400, DANGER)]))
    add("M41 Someone waiting", screen(call(toast(100, "Priya Shah is waiting", "Admit"))))
    add("M42 Turn off the lobby", screen(call() + people_sheet() + sheet(560, "Turn off the lobby?",
                                                                         None) + [
        centre(616, "Guests with a valid link join straight away, without you admitting them.",
               14), *pair("Cancel", "Turn off")]))

    # Sharing.
    add("M43 Share", screen(call() + sheet(470, "Share your screen", "Cancel") + [
        icon(0, 528, "share", 30, ACCENT, MW),
        centre(576, "Android asks next: the whole screen or one app. Some apps block capture.", 14),
        *group(646, [("Include phone sound", None, "off")]), *primary("Start sharing")]))
    watch = call_header() + slide(X, 92, CW, 224) + [
        rect(X + 8, 280, 128, 26, "#000000", 13, name="Label", opacity=0.55),
        text(X + 18, 284, "Amara's screen", 12, 400, TEXT),
        rect(X + CW - 120, 102, 110, 30, "#000000", 15, name="Sound chip", opacity=0.6),
        icon(X + CW - 110, 110, "volume", 13, TEXT),
        rect(X + CW - 88, 116, 66, 4, LINE, 2, name="Track"),
        rect(X + CW - 88, 116, 44, 4, ACCENT, 2, name="Level")]
    watch += grid(PEOPLE[:4], 332, 736) + call_bar()
    add("M44 Watching a share", screen(watch))
    mine = call_header() + grid(bottom=672) + [
        rect(X, 684, CW, 52, SURFACE, 14, LINE, "Sharing strip"),
        circle(X + 16, 704, 10, DANGER, "Live dot"), text(X + 34, 698, "Sharing screen", 14, 600, TEXT),
        icon(X + 178, 703, "volume", 14, MUTED), *switch(X + 202, 697, True),
        *pill(X + CW - 76, 692, 64, 36, "Stop", DANGER, size=13)] + call_bar()
    add("M45 Sharing your screen", screen(mine))

    s = sheet(420, "Call stats")
    cols = [0, 92, 178, 250]
    for c, label in zip(cols, ["", "Path", "Round trip", "Loss"]):
        s.append(text(X + 8 + c, 472, label, 12, 600, MUTED))
    for r, row in enumerate([("Amara", "Direct", "38 ms", "0.2 %"), ("Kenji", "Relayed", "64 ms",
                                                                      "1.1 %"),
                             ("Lucía", "Direct", "41 ms", "0.0 %"), ("Sam", "Punched", "52 ms",
                                                                    "0.4 %")]):
        for c, value in zip(cols, row):
            s.append(text(X + 8 + c, 500 + r * 36, value, 14, 600 if not c else 400, TEXT))
    s += [centre(660, "You send 1.4 Mb/s · 720p 30", 13)]
    add("M46 Stats", screen(call() + s))
    add("M47 Reconnecting", screen(call([rect(0, 88, MW, 652, PAGE, name="Dim", opacity=0.45),
                                         rect(70, 100, 250, 40, RAISED, 20, LINE, "Status chip"),
                                         *spinner(96, 120, 18),
                                         text(114, 110, "Reconnecting to the host…", 14, 400,
                                              TEXT)])))

    s = sheet(380, "Leave the call", "Cancel") + [centre(426, "Pick who hosts next, so the call "
                                                          "goes on.", 14)]
    for i, (label, bars) in enumerate([("Automatic (best connection)", None), ("Amara Okafor", 3),
                                       ("Kenji Watanabe", 2), ("Lucía Fernández", 1)]):
        ry = 462 + i * 52
        on = i == 0
        s += [rect(X, ry, CW, 46, TILE if on else SURFACE, 12, name=f"Choice {i}"),
              circle(X + 16, ry + 14, 18, SURFACE, "Radio", ACCENT if on else LINE),
              text(X + 46, ry + 12, label, 15, 400, TEXT)]
        if on:
            s.append(circle(X + 21, ry + 19, 8, ACCENT, "Radio dot"))
        if bars:
            s += [rect(X + CW - 40 + b * 9, ry + 28 - b * 5, 6, 8 + b * 5,
                       [DANGER, WARN, SPEAK][bars - 1] if b < bars else LINE, 2, name="Bar")
                  for b in range(3)]
    s += [*primary("Hand over and leave", y=690), centre(762, "End call for everyone", 15, 400,
                                                         DANGER)]
    add("M48 Hand over hosting", screen(call() + s))
    add("M49 Relay changes", screen(call() + sheet(520, "Your relay changes", None) + [
        icon(0, 576, "shield", 28, WARN, MW),
        centre(620, "Amara hosts now. Calls go through Amara's relay, which can see your IP "
               "address.", 14), *pair("Leave", "Stay")]))

    add("M50 Call ended", ended(None, None, "Call ended", "Weekly sync · 24:10",
                                ["Rejoin", "Done"], report=True, logo=True), (147, 230, 96))
    add("M51 Removed", ended("block", MUTED, "You were removed",
                             "Alex Morgan removed you from Weekly sync.", ["Back to home"]))
    add("M52 Not let in", ended("people", MUTED, "The host didn't let you in",
                                "You can ask again with the same link.",
                                ["Ask again", "Back to home"]))
    add("M53 Couldn't reach the host", ended("wifi", WARN, "Couldn't reach the host",
                                             "The link may have expired, or the host has left.",
                                             ["Try again", "Back to home"], report=True))
