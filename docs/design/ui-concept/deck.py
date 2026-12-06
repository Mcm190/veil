"""Build the slide show of the whole Veil redesign: every screen, desktop beside phone.

Usage: python deck.py   (after the build scripts have exported their PNGs)
Copies each screen's PNGs into slideshow/d and slideshow/m under short ASCII names and writes
slideshow/index.html: one self-contained page, one screen per slide, grouped by flow. Arrow
keys, Page Up and Down, Home and End move between slides; #s-<n> links to a slide.
"""
import json
import pathlib
import shutil

HERE = pathlib.Path(__file__).resolve().parent
OUT = HERE / "slideshow"

# (flow, title, note, desktop PNG relative to HERE or None, phone PNG: a name in mobile/, a
# path relative to HERE, or None)
FLOWS = [
    ("Start", [
        ("First run", "A name is all Veil needs: no account, no sign-in. The device makes its keys.",
         "start/01 First run", "M01 First run"),
        ("Home", "One column, one primary action. Today's meetings sit under it as quiet rows.",
         "1 Home", "M02 Home"),
        ("Home · starting soon", "Under 5 minutes, the first meeting becomes a capsule with Start.",
         "calendar/2 Home · starting soon", "M03 Home · starting soon"),
        ("Home · bad invite", "A bad link is checked before any device starts and named where it "
         "was pasted.", "start/02 Home · invite error", "M04 Home · invite error"),
        ("Home · update out", "A quiet chip by Settings, never a banner across Home.",
         "start/03 Home · update", "M05 Home · update"),
        ("Update", "What is new and why it matters; the release key is checked before it installs.",
         "start/04 Update", "M06 Update"),
        ("Setups", "The status chip opens the saved setups. One is active; tests are on request.",
         "start/05 Home · setups", "M07 Home · setups"),
    ]),
    ("Settings", [
        ("Settings", "Devices, sound, calls and this device's tools. Switches, not checkboxes.",
         "start/06 Settings", "M08 Settings"),
        ("Connection", "Values instead of placeholders, no Save button: changes apply to the next "
         "call.", "6 Connection", "M09 Connection"),
        ("Connection check", "One row per step, the result in words. Only this touches the "
         "network.", "start/07 Connection check", "M10 Connection check"),
        ("Connection report", "A snapshot to copy. Addresses and keys stay out unless switched on.",
         "start/08 Connection report", "M11 Connection report"),
        ("Default setup", "Veil's own settings, always there. It cannot be removed or changed; "
         "changes start a new setup from it.", "features/10 Connection · Default",
         "features-m/F11 Connection · Default"),
        ("Setups · Default locked", "Default carries a lock and has no Remove. Other setups can "
         "be removed.", "features/11 Setups · Default locked",
         "features-m/F12 Setups · Default locked"),
    ]),
    ("Nearby calls", [
        ("Searching", "Only when asked; stops on Cancel, on leaving Home or after 20 seconds.",
         "start/09 Nearby · searching", "M12 Nearby · searching"),
        ("Found", "Calls on this Wi-Fi take Home's lower slot, in place of today's meetings.",
         "start/10 Nearby · found", "M13 Nearby · found"),
        ("Host's code", "The host shows a code; without it the host sends nothing.",
         "start/11 Nearby · code", "M14 Nearby · code"),
        ("Not verified", "Anyone on a network can announce a call, so Veil says so once, plainly.",
         "start/12 Nearby · not verified", "M15 Nearby · not verified"),
    ]),
    ("Calendar", [
        ("Calendar · day", "The month to pick a day, then the day by the hour. A free hour books.",
         "calendar/3 Calendar · day", "M16 Calendar · day"),
        ("Calendar · week", "Seven columns on desktop; on the phone the week reads as an agenda.",
         "calendar/3b Calendar · week", "M17 Calendar · week"),
        ("New meeting", "Five fields with defaults; notes folded away; Save at the bottom.",
         "calendar/4 New meeting", "M18 New meeting"),
        ("Meeting details", "Start call is the one primary action. Delete is quiet red text.",
         "calendar/5 Meeting details", "M19 Meeting details"),
        ("Pre-join from a meeting", "The usual pre-join, named after the meeting.",
         "calendar/6 Pre-join from a meeting", "M21 Pre-join from a meeting"),
    ]),
    ("Pre-join", [
        ("Pre-join", "The preview is the screen; mic and camera sit on it; one Join button.",
         "2 Pre-join", "M20 Pre-join"),
        ("No camera or microphone", "Says what is wrong and the fix, and still lets you join "
         "with both off.", "start/13 Pre-join · no access", "M22 Pre-join · no access"),
        ("Options", "Data use, keeping the call going, effects and speaker: out of the way until "
         "asked.", "start/14 Pre-join · options", "M23 Pre-join · options"),
        ("Firewall", "Windows only: one row and one quiet fix when guests would be blocked. "
         "Phones have no equivalent.", "start/15 Pre-join · firewall", None),
        ("Router port", "Asked once before the first hosted call. Change it any time in "
         "Connection.", "start/16 Pre-join · router", "M24 Pre-join · router"),
    ]),
    ("Joining", [
        ("Connecting", "Your own picture and one line of status; the bar is ready.",
         "start/17 Connecting", "M25 Connecting"),
        ("In the lobby", "Waiting, and who decides. Leave is always one tap away.",
         "start/18 Lobby · waiting", "M26 Lobby · waiting"),
        ("Waiting for others", "For the host the invite is the stage until someone joins.",
         "start/19 Host · waiting for others", "M27 Host · waiting for others"),
        ("Invite QR", "The whole signed invite, made on the device; nothing is fetched.",
         "start/20 Invite QR", "M28 Invite"),
    ]),
    ("Invite links", [
        ("One person per link", "Said where the link is: each link lets one person in, so a "
         "forwarded link is no use to a second guest.", "features/07 Invite · one person per link",
         "features-m/F08 Invite · one person per link"),
        ("Link used", "After each knock the host's link is replaced. The host is told, and the "
         "next copy is the new link.", "features/08 Invite · link used",
         "features-m/F09 Invite · link used"),
        ("Already used", "A guest with a used link is told why and to ask for their own.",
         "features/09 Invite · already used", "features-m/F10 Invite · already used"),
    ]),
    ("The call", [
        ("Call", "A quiet header, rounded tiles, one floating bar sized by its buttons.",
         "3 Call", "M29 Call"),
        ("Phone held upright", "Every card keeps its picture's shape, so an upright phone is a "
         "tall card. No split may crush the others into a strip.",
         "features/06 Bento · phone upright", "features-m/F06 Bento · phone upright"),
        ("Focus", "Desktop: the speaker on stage, the rest in a column. Phone, as FaceTime: the "
         "speaker edge to edge, you in the corner, the rest small along the bottom.",
         "incall/10 Focus", "features-m/F07 Focus · phone"),
        ("Next meeting", "A meeting coming up is a small chip, never a banner over the call.",
         "calendar/7 In a call · next meeting", "M31 In a call · next meeting"),
        ("Someone waiting", "A short notice with Admit; the system notifies too.",
         "incall/04 Someone waiting", "M41 Someone waiting"),
        ("Reconnecting", "The call stays on screen; one quiet line says what is happening.",
         "incall/12 Reconnecting", "M47 Reconnecting"),
        ("Stats", "Off by default (Ctrl+Shift+D). Path, round trip, loss and rates per person.",
         "incall/11 Stats", "M46 Stats"),
    ]),
    ("Panels", [
        ("Chat", "Others on the left, yours on the right; the composer is the bottom of the panel.",
         "panels/1 Chat", "M32 Chat"),
        ("People", "Lobby first with Admit as the one accent; invite at the bottom, in thumb "
         "reach.", "panels/2 People", "M33 People"),
        ("Turn off the lobby", "Turning it off asks first; turning it on does not.",
         "incall/05 Turn off the lobby", "M42 Turn off the lobby"),
        ("Security", "Status on top, one row per person; code swapping opens per person.",
         "panels/3 Security", "M34 Security"),
        ("Security · everyone", "One group message each, posted in a chat you trust, checks "
         "everyone at once.", "incall/06 Security · everyone", "M35 Security · everyone"),
        ("Ask to verify", "One button on the person's row sends the ask.",
         "features/01 Verify · ask", "features-m/F01 Verify · ask"),
        ("Asked to verify", "A notice, not a dialog; the call goes on. Accept opens the number.",
         "features/02 Verify · request", "features-m/F02 Verify · request"),
        ("Compare the number", "Both read the whole number aloud. Each taps for themself; the "
         "devices also check they agree.", "features/03 Verify · compare",
         "features-m/F03 Verify · compare"),
        ("Verified", "The row turns green. Nobody is verified on a tap alone.",
         "features/04 Verify · verified", "features-m/F04 Verify · verified"),
        ("Numbers differ", "Said plainly, nothing marked. Leave is one tap away.",
         "features/05 Verify · numbers differ", "features-m/F05 Verify · numbers differ"),
        ("Security · old sheet", "Superseded: frame 5 of ui_concept.py still draws Security as a "
         "sheet. The panel replaces it.", "5 Security", None),
        ("Effects", "Thumbnails, not settings: background and look. Mirror is a switch.",
         "panels/4 Effects", "M36 Effects"),
    ]),
    ("Bar menus", [
        ("More", "A short menu above its button; data use is segmented at the top.",
         "panels/5 More menu", "M37 More"),
        ("Audio", "Microphone and speaker as tick lists, their volumes, two sound switches.",
         "incall/01 Audio menu", "M38 Audio"),
        ("Video", "Camera, data use, mirror and the way into Effects.",
         "incall/02 Video menu", "M39 Video"),
        ("Person menu", "Yours first (volume, mute for me), then the host's, then red actions.",
         "incall/03 Person menu", "M40 Person menu"),
    ]),
    ("Sharing", [
        ("Share", "Screen or application with live thumbnails; nothing is sent until Share.",
         "incall/07 Share picker", "M43 Share"),
        ("Watching a share", "Drawn whole, never cropped; its sound has your own volume.",
         "incall/08 Watching a share", "M44 Watching a share"),
        ("Sharing your screen", "A small bar over your other apps, kept out of the capture. Stop "
         "is red.", "incall/09 Sharing your screen", "M45 Sharing your screen"),
    ]),
    ("Leaving", [
        ("Hand over hosting", "The host of a persistent call picks who hosts next; Automatic "
         "first.", "incall/13 Hand over hosting", "M48 Hand over hosting"),
        ("Relay changes", "A new host can mean a new relay that sees your address. You choose.",
         "incall/14 Relay changes", "M49 Relay changes"),
        ("Call ended", "Two choices, nothing else. The report is one link away.",
         "7 Call ended", "M50 Call ended"),
        ("Removed", "Who removed you, from what, and the way home.",
         "incall/15 Removed", "M51 Removed"),
        ("Not let in", "The host declined. You can ask again with the same link.",
         "incall/16 Not let in", "M52 Not let in"),
        ("Couldn't reach the host", "The likely reasons, Try again, and the connection report.",
         "incall/17 Couldn't reach the host", "M53 Couldn't reach the host"),
    ]),
]


def slug(s):
    keep = "".join(c.lower() if c.isalnum() else "-" for c in s)
    return "-".join(p for p in keep.split("-") if p)


def copy(src, folder):
    path = HERE / (src + ".png")
    if not path.exists():
        raise SystemExit(f"missing {path}")
    name = slug(src) + ".png"
    shutil.copyfile(path, OUT / folder / name)
    return f"{folder}/{name}"


def main():
    for folder in ("d", "m"):
        if (OUT / folder).exists():
            shutil.rmtree(OUT / folder)
        (OUT / folder).mkdir(parents=True)
    slides = []
    for flow, items in FLOWS:
        for title, note, desk, phone in items:
            slides.append({"flow": flow, "title": title, "note": note,
                           "d": copy(desk, "d") if desk else None,
                           "m": copy(phone if "/" in phone else "mobile/" + phone, "m")
                           if phone else None})
    page = (HERE / "deck_template.html").read_text(encoding="utf-8")
    data = json.dumps(slides, ensure_ascii=False).replace("</", "<\\/")
    flows = sum(1 for _ in FLOWS)
    page = page.replace("/*SLIDES*/[]", data).replace("{{COUNT}}", str(len(slides)))
    page = page.replace("{{FLOWS}}", str(flows))
    (OUT / "index.html").write_text(page, encoding="utf-8")
    print(f"{len(slides)} slides, {len(list((OUT / 'd').iterdir()))} desktop and "
          f"{len(list((OUT / 'm').iterdir()))} phone PNGs")


if __name__ == "__main__":
    main()
