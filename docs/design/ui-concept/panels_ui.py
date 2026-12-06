"""In-call side panels on the whole-UI concept: one shell for Chat, People, Security, Effects.

Usage: python panels_ui.py <out.json>
Then: figcraft-cli run out.json --out panels/panels-ui.figcraft
Every panel shares the shell: 344 wide, 16 px from the edges, large title and close on top,
its one action at the bottom in thumb reach. Security moves from a sheet into this shell, so
everything about the call opens in the same place and never covers the people in it.
"""
import json
import sys

from kit import (ACCENT, DANGER, LINE, LINK, MUTED, RAISED, SPEAK, SURFACE, TEXT, TILE, WARN,
                 avatar, field, frame, icon, pill, rect, round_button, switch, text)
from screens import H, PEOPLE, W, call_view

OUT = sys.argv[1]
STEP = 1400
steps = []
PX, PY, PW, PH = 920, 72, 344, 628  # the shell
X0, IW = PX + 16, PW - 32  # content left and width


def shell(title, action=None, sub=None):
    """The call with the grid shrunk beside one panel; `action` is (label, fill, glyph)."""
    kids = call_view(900, panel=True) + [
        rect(PX, PY, PW, PH, SURFACE, 16, LINE, f"Panel {title}"),
        text(PX + 24, PY + 22, title, 22, 600, TEXT),
        *round_button(PX + PW - 38, PY + 38, 34, "close", RAISED, MUTED, 12, "Close")]
    if sub:
        kids.append(text(PX + 24, PY + 54, sub, 13, 400, MUTED))
    if action:
        label, fill, glyph = action
        kids += pill(X0, PY + PH - 64, IW, 48, label, fill, glyph=glyph)
    return kids


def section(y, label):
    return text(PX + 24, y, label.upper(), 12, 600, MUTED)


# 1. Chat: messages read top to bottom; the composer is the bottom of the panel.
kids = shell("Chat", sub="Only people in this call. Not kept after it ends.")
msgs = [("AO", "Amara Okafor", "#A83E6C", "10:31", "Can everyone see the slides?", False),
        ("KW", "Kenji Watanabe", "#A83E6C", "10:31", "Yes, all good here.", False),
        (None, "You", None, "10:32", "Great. I'll start with the calendar concept.", True),
        ("LF", "Lucía Fernández", "#5B5BD6", "10:33", "Sharing the notes link after.", False)]
y = PY + 92
for ini, name, colour, at, body, mine in msgs:
    if mine:
        bw = 236
        kids += [text(PX + PW - 24 - bw, y, at, 12, 400, MUTED, bw, "right"),
                 rect(PX + PW - 16 - bw, y + 20, bw, 54, "#2B2A45", 12, name="My message"),
                 text(PX + PW - 4 - bw, y + 28, body, 14, 400, TEXT, bw - 24)]
        y += 88
        continue
    kids += [*avatar(X0 + 14, y + 14, 28, ini, colour),
             text(X0 + 38, y + 4, name, 13, 600, TEXT),
             text(X0 + 38 + len(name) * 7.4 + 8, y + 5, at, 12, 400, MUTED),
             text(X0 + 38, y + 24, body, 14, 400, TEXT, IW - 40)]
    y += 66
kids += [rect(PX, PY + PH - 80, PW, 1, LINE, name="Separator"),
         *field(X0, PY + PH - 64, IW - 56, "Message", muted=True, h=48),
         icon(X0 + IW - 104, PY + PH - 48, "smile", 15, MUTED),
         *round_button(X0 + IW - 24, PY + PH - 40, 48, "", ACCENT, TEXT, 16, "Send")]
frame(steps, "1 Chat", 0, kids, W, H)

# 2. People: lobby first, then the call; invite at the bottom.
kids = shell("People", ("Copy invite link", RAISED, "copy")) + [
    rect(X0, PY + 76, IW, 116, TILE, 12, name="Lobby"),
    *avatar(X0 + 36, PY + 110, 40, "PS", "#2F7FC1"),
    text(X0 + 68, PY + 92, "Priya Shah", 15, 600, TEXT),
    text(X0 + 68, PY + 114, "Waiting · 0:22", 13, 400, WARN),
    *pill(X0 + 16, PY + 142, 140, 36, "Admit", ACCENT, size=14),
    *pill(X0 + 164, PY + 142, 132, 36, "Decline", RAISED, size=14),
    section(PY + 214, "In this call · 5")]
y = PY + 242
for ini, name, colour, muted in PEOPLE:
    kids += [*avatar(X0 + 28, y + 18, 36, ini, colour),
             text(X0 + 58, y + 8, name, 15, 400, TEXT),
             icon(X0 + IW - 30, y + 11, "micoff" if muted else "mic", 14, DANGER if muted else MUTED)]
    y += 52
frame(steps, "2 People", STEP, kids, W, H)

# 3. Security: now a panel, like the rest. Status on top, one row per person.
kids = shell("Security", ("Compare codes by hand", RAISED, None)) + [
    rect(X0, PY + 76, IW, 72, TILE, 12, name="Status"),
    icon(X0 + 18, PY + 96, "shield", 24, SPEAK),
    text(X0 + 56, PY + 90, "Encrypted", 16, 600, SPEAK),
    text(X0 + 56, PY + 114, "Only people in this call can see or hear it.", 13, 400, MUTED,
         IW - 72),
    section(PY + 172, "Verify people · 0 of 4")]
y = PY + 200
for ini, name, colour, _ in PEOPLE[1:]:
    open_row = ini == "AO"
    h = 146 if open_row else 56
    kids += [rect(X0, y, IW, h, TILE if open_row else SURFACE, 12, name=f"Row {ini}"),
             *avatar(X0 + 28, y + 28, 32, ini, colour),
             text(X0 + 54, y + 18, name, 15, 400, TEXT),
             text(X0 + IW - 112, y + 19, "Not verified", 13, 400, MUTED, 84, "right"),
             icon(X0 + IW - 22, y + 22, "down", 10, MUTED)]
    if open_row:
        kids += [*pill(X0 + 12, y + 58, IW - 24, 36, "Copy my code", RAISED, size=13, glyph="copy"),
                 *field(X0 + 12, y + 100, IW - 24, "Paste Amara's code", muted=True, h=36)]
    y += h + 8
frame(steps, "3 Security", 2 * STEP, kids, W, H)

# 4. Effects: what others see of your camera. Thumbnails, not settings.
kids = shell("Effects", ("Import a look", RAISED, "plus")) + [section(PY + 78, "Background")]
tw, th, gap = (IW - 16) / 3, 72, 8
bgs = [("None", None), ("Blur", "#3B3A48"), ("Strong", "#4A4958"),
       ("Office", "#3E4A5A"), ("Studio", "#4A3E52"), ("Add", None)]
for i, (label, tint) in enumerate(bgs):
    x, y = X0 + (i % 3) * (tw + gap), PY + 102 + (i // 3) * (th + 30)
    on = label == "Blur"
    kids.append(rect(x, y, tw, th, tint or TILE, 10, ACCENT if on else None, f"Bg {label}"))
    if on:
        kids[-1]["props"]["strokeWeight"] = 2
    if label in ("None", "Add"):
        kids.append(icon(x, y + 26, "close" if label == "None" else "plus", 16, MUTED, tw))
    kids.append(text(x, y + th + 6, label, 12, 600 if on else 400, TEXT if on else MUTED, tw,
                     "center"))
kids.append(section(PY + 320, "Look"))
looks = [("Natural", "#5A5560"), ("Warm", "#6A5040"), ("Cool", "#3E5266"), ("Mono", "#555555")]
lw = (IW - 24) / 4
for i, (label, tint) in enumerate(looks):
    x = X0 + i * (lw + 8)
    on = label == "Natural"
    kids.append(rect(x, PY + 344, lw, lw, tint, 10, ACCENT if on else None, f"Look {label}"))
    if on:
        kids[-1]["props"]["strokeWeight"] = 2
    kids.append(text(x, PY + 350 + lw, label, 12, 600 if on else 400, TEXT if on else MUTED, lw,
                     "center"))
kids += [rect(X0, PY + 452, IW, 52, TILE, 12, name="Mirror row"),
         text(X0 + 16, PY + 467, "Mirror my video", 15, 400, TEXT),
         *switch(X0 + IW - 60, PY + 465, True)]
frame(steps, "4 Effects", 3 * STEP, kids, W, H)

# 5. More: a short menu above its button, not a panel. Data use is segmented, not a list.
mx, mw, mh = 748 - 140, 280, 288  # centred over More (x 748 in screens.call_view)
my = 716 - 12 - mh
kids = call_view() + [rect(mx, my, mw, mh, SURFACE, 16, LINE, "More menu"),
                      text(mx + 16, my + 16, "DATA USE", 12, 600, MUTED),
                      rect(mx + 12, my + 38, mw - 24, 36, TILE, 10, name="Data use")]
seg = (mw - 32) / 3
for i, label in enumerate(["Auto", "Saver", "Audio"]):
    if label == "Auto":
        kids.append(rect(mx + 16 + i * seg, my + 42, seg, 28, RAISED, 8, name="Selected"))
    kids.append(text(mx + 16 + i * seg, my + 47, label, 13, 600 if i == 0 else 400,
                     TEXT if i == 0 else MUTED, seg, "center"))
kids.append(rect(mx + 12, my + 90, mw - 24, 1, LINE, name="Separator"))
items = [("Layout", "Gallery"), ("Full screen", None), ("Connection report", None),
         ("Settings", None)]
for i, (label, value) in enumerate(items):
    y = my + 102 + i * 46
    kids.append(text(mx + 20, y + 12, label, 15, 400, TEXT))
    if value:
        kids.append(text(mx + mw - 136, y + 12, value, 14, 400, MUTED, 96, "right"))
    kids.append(icon(mx + mw - 32, y + 16, "chev", 10, MUTED))
frame(steps, "5 More menu", 4 * STEP, kids, W, H)

# 0. Notes.
notes = [("One shell", "Chat, People, Security and Effects all open in the same 344 px panel on "
          "the right, with the same header and margins. Opening one closes the other."),
         ("Security moved", "Security is now a panel, not a sheet. A sheet covered the people in "
          "the call; a panel keeps them visible while you verify, and matches the rest."),
         ("Chat", "Others on the left with name and time, yours on the right in a tinted block. "
          "The composer is the bottom of the panel; Send is the one accent."),
         ("Effects", "Thumbnails instead of settings: Background and Look. Mirror is a switch. "
          "Import a look sits at the bottom."),
         ("More", "A short menu above its button. Data use becomes a segmented control at the "
          "top; the rest are plain rows."),
         ("Corners", "Restrained: 16 on panels, 12 on rows and tiles, 10 on buttons and fields. "
          "Only chips and switches stay round.")]
kids = [text(48, 40, "In-call panels", 30, 600, TEXT)]
y = 104
for head, body in notes:
    kids += [rect(48, y, 1184, 92, SURFACE, 16, LINE, head),
             text(72, y + 18, head, 16, 600, TEXT),
             text(260, y + 18, body, 14, 400, MUTED, 950)]
    y += 102
frame(steps, "0 Notes", -STEP, kids, W, H)

with open(OUT, "w", encoding="utf-8") as f:
    json.dump(steps, f, ensure_ascii=False, indent=1)
