"""Desktop frames for four requests (06/12/2026): asking someone to verify, the stage when
someone joins on a phone held upright, single-use invite links, and the Default setup that
can never be removed or overwritten.

Usage: python build.py features_ui.py features
Each frame names the veil-app file it matches. Verifying still compares the whole safety
number (veil_security::safety): Accept only opens the comparison, and nobody is marked
verified until the person who taps says the number they heard matches the one they see.
"""
import sys

from kit import (ACCENT, DANGER, LINE, LINK, MUTED, PAGE, RAISED, SPEAK, SURFACE, TEXT, TILE,
                 Board, avatar, field, icon, pill, rect, switch, text)
from justify import justified
from parts import IW, PH, PX, PY, X0, dialog, menu, pair, shell, toast
from screens import H, LOGO_Y, PEOPLE, W, call_view, home

board = Board(W, H, 1400)
HOME_LOGO = (592, LOGO_Y, 96)
# One safety number, as screens show it: twelve groups of five digits.
NUMBER = ["37029", "81544", "60217", "93358", "10462", "75819",
          "44203", "68915", "27740", "59186", "31627", "08453"]


def security(states, toast_text=None):
    """The Security panel (security_panel.rs). `states` maps initials to open, asked or ok."""
    done = sum(1 for s in states.values() if s == "ok")
    kids = shell("Security") + [
        rect(X0, PY + 76, IW, 72, TILE, 12, name="Status"),
        icon(X0 + 18, PY + 96, "shield", 24, SPEAK),
        text(X0 + 56, PY + 90, "Encrypted", 16, 600, SPEAK),
        text(X0 + 56, PY + 114, "Only people in this call can see or hear it.", 13, 400, MUTED,
             IW - 72),
        text(PX + 24, PY + 172, f"VERIFY PEOPLE · {done} OF 4", 12, 600, MUTED)]
    y = PY + 200
    for ini, name, colour, _ in PEOPLE[1:]:
        state = states.get(ini)
        h = 132 if state == "open" else 56
        kids += [rect(X0, y, IW, h, TILE if state == "open" else SURFACE, 12, name=f"Row {ini}"),
                 *avatar(X0 + 28, y + 28, 32, ini, colour),
                 text(X0 + 54, y + 18, name, 15, 400, TEXT)]
        if state == "ok":
            kids += [icon(X0 + IW - 106, y + 21, "check", 12, SPEAK),
                     text(X0 + IW - 88, y + 19, "Verified", 13, 600, SPEAK)]
        elif state == "asked":
            kids.append(text(X0 + IW - 132, y + 19, "Asked…", 13, 400, MUTED, 116, "right"))
        else:
            kids += [text(X0 + IW - 112, y + 19, "Not verified", 13, 400, MUTED, 84, "right"),
                     icon(X0 + IW - 22, y + 22, "down", 10, MUTED)]
        if state == "open":
            first = name.split()[0]
            kids += [*pill(X0 + 12, y + 56, IW - 24, 38, f"Ask {first} to verify", ACCENT, size=13,
                           glyph="shield"),
                     text(X0, y + 104, "Swap codes in another app instead", 13, 400, LINK, IW,
                          "center")]
        y += h + 8
    return kids + (toast(PY + 24, toast_text, cx=450) if toast_text else [])


def number(x, y, w, colour=TEXT):
    """The safety number in three rows of four groups, centred in a tile."""
    out = [rect(x, y, w, 128, PAGE, 12, LINE, "Safety number")]
    for r in range(3):
        row = "   ".join(NUMBER[r * 4:r * 4 + 4])
        out.append(text(x, y + 18 + r * 34, row, 20, 600, colour, w, "center"))
    return out


# 1. Asking (security_panel.rs, verify_ask.rs): one button on the person's row sends the ask.
board.add("01 Verify · ask", security({"KW": "open"}))

# 2. Asked (verify_ask.rs): a notice at the top, not a dialog; the call goes on underneath.
cx, cw = 640, 440
note = [rect(cx - cw / 2, 72, cw, 150, SURFACE, 16, LINE, "Verify ask"),
        *avatar(cx - cw / 2 + 40, 112, 40, "KW", "#A83E6C"),
        text(cx - cw / 2 + 72, 92, "Kenji wants to verify you", 16, 600, TEXT),
        text(cx - cw / 2 + 72, 116, "You'll read one number aloud to each other.", 13, 400,
             MUTED),
        *pair(cx - cw / 2 + 20, 158, cw - 40, "Not now", "Accept")]
board.add("02 Verify · request", call_view() + note)

# 3. Comparing (verify_ask.rs): both see the number; each taps for themself.
d, x, y = dialog("Verify Kenji", 520, 452, 170)
board.add("03 Verify · compare", call_view() + d + [
    text(x + 48, y + 72, "Read it aloud to each other, slowly. If nobody is in the middle, "
         "Kenji sees exactly this.", 14, 400, MUTED, 424, "center"),
    *number(x + 40, y + 128, 440),
    icon(x + 128, y + 278, "check", 12, SPEAK),
    text(x + 148, y + 275, "Kenji's Veil shows the same number", 13, 400, MUTED),
    text(x + 40, y + 310, "Only tap Same number once you have heard every group.", 13, 400,
         MUTED, 440, "center"),
    *pair(x + 28, y + 452 - 72, 464, "Not the same", "Same number")])

# 4. Verified: the row turns green, and a short notice says so.
board.add("04 Verify · verified", security({"KW": "ok"}, "Kenji is verified"))

# 5. The devices disagree: said plainly, nothing marked, nothing to tap but Close.
d, x, y = dialog("Verify Kenji", 480, 340, 230)
board.add("05 Verify · numbers differ", call_view() + d + [
    icon(x, y + 76, "warn", 32, DANGER, 480),
    text(x, y + 124, "These numbers don't match", 20, 600, TEXT, 480, "center"),
    text(x + 40, y + 160, "Kenji's Veil shows a different number, so someone may be in the "
         "middle. Nobody was marked verified.", 14, 400, MUTED, 400, "center"),
    *pair(x + 28, y + 340 - 72, 424, "Leave call", "Close")])


def stage_card(x, y, w, h, person, speaking=False):
    ini, name, colour, muted = person
    t = rect(x, y, w, h, TILE, 18, SPEAK if speaking else None, f"Tile {ini}")
    if speaking:
        t["props"]["strokeWeight"] = 2
    label = name.replace(" (You)", "")
    lw = len(label) * 7.2 + (36 if muted else 16)
    out = [t, *avatar(x + w / 2, y + h / 2 - 6, min(84, w * 0.42), ini, colour),
           rect(x + 12, y + h - 36, lw, 26, "#000000", 13, name="Label", opacity=0.45)]
    if muted:
        out.append(icon(x + 20, y + h - 30, "micoff", 11, DANGER))
    return out + [text(x + (40 if muted else 20), y + h - 32, label, 13, 400, TEXT)]


# 6. Someone on a phone held upright (bento.rs, layout::justified): every card keeps the
# shape of its picture, so Kenji's tall picture is a tall card, never a cropped strip.
SHAPES = {"AM": 16 / 9, "AO": 16 / 9, "KW": 9 / 16, "LF": 16 / 9, "SP": 4 / 3}
cells = justified([SHAPES[p[0]] for p in PEOPLE], 28, 72, W - 56, 628)
kids = call_view(people=[])
for (cx_, cy_, cw_, ch_), p in zip(cells, PEOPLE):
    kids += stage_card(cx_, cy_, cw_, ch_, p, p[0] == "AO")
board.add("06 Bento · phone upright", kids)

# 7. The host's invite (invite.rs): one person per link, said where the link is.
ix, iy, iw = 400, 112, 480
host = call_view(people=[], dots=False) + [
    rect(ix, iy, iw, 440, SURFACE, 16, LINE, "Invite card"),
    text(ix, iy + 32, "Waiting for others to join", 20, 600, TEXT, iw, "center"),
    text(ix + 40, iy + 68, "Each link lets one person in. Copy a fresh one for each guest.",
         14, 400, MUTED, iw - 80, "center"),
    *field(ix + 32, iy + 130, iw - 64, "veil:7Hq2k4Fz91Ld…", h=48),
    *pill(ix + 32, iy + 194, iw - 64, 48, "Copy invite link", ACCENT, glyph="copy"),
    icon(ix + 128, iy + 262, "people", 13, MUTED),
    text(ix + 150, iy + 259, "One person · expires in 60 min", 14, 400, MUTED),
    text(ix, iy + 296, "QR code     ·     Full link", 14, 400, LINK, iw, "center"),
    rect(ix + 32, iy + 338, iw - 64, 1, LINE, name="Separator"),
    text(ix + 32, iy + 362, "Until the call ends", 15, 400, TEXT),
    text(ix + 32, iy + 386, "Still one person per link", 13, 400, MUTED),
    *switch(ix + iw - 76, iy + 364, False),
    rect(1040, 520, 212, 160, TILE, 16, name="Own tile"),
    *avatar(1146, 594, 64, "SP", "#5E8A2E")]
board.add("07 Invite · one person per link", host)

# 8. The link was used (engine/host.rs makes a fresh one after each knock): the host is told,
# and the next copy is the new link.
board.add("08 Invite · link used", call_view() + toast(
    84, "Priya used your link. The next copy is a new one.", "Copy"))

# 9. A guest pastes a link someone already used (engine/guest.rs, TokenUsed).
k = home(meeting=[])
for node in k:
    if node["name"].startswith("Paste an invite link"):
        node.update(text="veil:7Hq2k4Fz91Ld…")
        node["props"]["fill"] = TEXT
    if node["name"] == "Field":
        node["props"].update(stroke=DANGER, strokeWeight=1, strokeAlign="inside")
    if node["name"] in ("Icon wifi", "Find nearby calls"):
        node["y"] += 40
k.append(text(440, 494, "This link was already used. Each link lets one person in, so ask the "
              "host for your own.", 13, 400, DANGER, 400, "center"))
board.add("09 Invite · already used", k, HOME_LOGO, 3)


def connection(kids_after):
    """Connection with Default loaded (connection/setups.rs): Veil's own values, locked."""
    cx, cw = 340, 600
    kids = [icon(28, 30, "", 14, MUTED), text(48, 26, "Home", 14, 400, MUTED),
            text(cx, 64, "Connection", 30, 600, TEXT),
            text(cx, 108, "Changes apply to your next call.", 14, 400, MUTED),
            rect(cx, 152, cw, 52, SURFACE, 16, name="Setup row"),
            text(cx + 20, 167, "Setup", 15, 400, TEXT),
            icon(cx + cw - 172, 170, "lock", 13, MUTED),
            text(cx + cw - 152, 167, "Default", 15, 400, MUTED, 112, "right"),
            icon(cx + cw - 32, 171, "down", 12, MUTED),
            text(cx + 4, 214, "Default is Veil's own settings. It is always here and never "
                 "changes.", 13, 400, MUTED),
            text(cx + 4, 256, "SERVERS", 12, 600, MUTED),
            rect(cx, 280, cw, 208, SURFACE, 16, name="Servers group")]
    for i, (label, value) in enumerate([("Rendezvous and relay", "Veil's own"),
                                        ("Forwarder", "None"), ("Public addresses", "Automatic"),
                                        ("Call port", "Any")]):
        ry = 280 + i * 52
        if i:
            kids.append(rect(cx + 20, ry, cw - 20, 1, LINE, name="Separator"))
        kids += [text(cx + 20, ry + 15, label, 15, 400, MUTED),
                 text(cx + cw - 180, ry + 15, value, 15, 400, MUTED, 160, "right")]
    return kids + kids_after


# 10. Default is read-only: to change anything, start a new setup from it.
board.add("10 Connection · Default", connection([
    *pill(480, 528, 320, 48, "New setup from Default", ACCENT, glyph="plus"),
    text(0, 592, "Your changes go into the new setup. Default stays as it is.", 13, 400, MUTED,
         W, "center")]))

# 11. The setup menu: Default has no Remove, and the others do.
m, mh = menu(470, 720 - 12 - 245, 340, [
    ("head", "Setup"), ("tick", "Default · always here", True),
    ("tick", "Home · Local only", False), ("tick", "Office · Own servers", False), ("sep",),
    ("row", "Manage connections", None), ("row", "Test connection", None)], "Setup menu")
lock = icon(470 + 340 - 40, 720 - 12 - 245 + 8 + 30 + 12, "lock", 12, MUTED)
board.add("11 Setups · Default locked", home() + m + [lock], HOME_LOGO, 3)

board.save(sys.argv[1])
