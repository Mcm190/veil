# Veil profile

Core: the shared UI guidelines, kept in `brand-identity/ui-guidelines/` in the private `UCSLabs/keystone-business` repository (ask a maintainer for access). This file adds to
them; it never overrides.
Drawings: [`../ui-concept/`](../ui-concept/) and its [slide show](../ui-concept/slideshow/index.html).

## Values set

- `accent`: core value.
- Logo: the real asset from `tools/make-icons.py`, one colour, drawn in `text` (white in dark, near black in light, COL-07).
- Theme code: `crates/veil-app/src/theme.rs` maps core tokens as below.

| Core token | `theme.rs` name |
|---|---|
| `page`, `surface`, `raised`, `raised-hover`, `line` | `PAGE`, `SURFACE`, `RAISED`, `RAISED_HOVER`, `LINE` |
| `inset` | `TILE` |
| `text`, `muted` | `TEXT`, `MUTED` |
| `link` | `ACCENT_HOVER` today (no separate `LINK` yet) |
| `accent-hover` | none yet: `ACCENT_HOVER` is lighter, the core's is darker |
| `accent`, `danger`, `danger-hover`, `warn` | `ACCENT`, `DANGER`, `DANGER_HOVER`, `WARN` |
| `success` | `SPEAKING` |

## Screens

| Screen | Pattern | Primary action |
|---|---|---|
| Home | Start (LAY-01) | New call |
| Pre-join | Start, with the preview as the content | Join now |
| Call | Workspace (LAY-03) | none: Leave is the danger action |
| Calendar | Workspace (LAY-03) | New meeting |
| People, Chat, Security | Side panel (LAY-04) | Admit, Send, none |
| Effects, audio, video, More | Menus (MEN-01) | none |
| Settings, Connection, Connection check | Page (LAY-02) | none |
| Leave the call, Update, Nearby code | Dialog (LAY-05) | Hand over and leave, Update, Join |
| Call ended, Removed, Not let in | Start, two choices (STA-02) | Rejoin or Home |

Home's list is today's meetings (at most 3, including the due-meeting capsule; the capsule's
Start or Join stays secondary so Home keeps one accent button, PRI-02). Its status chip is the
connection setup.

## Action bar (the control bar)

Groups, left to right: **media** (microphone, camera, share screen, reactions) · divider ·
**conversation** (chat, people, more) · **Leave** apart, as the danger button with its label.

| ID | Rule |
|---|---|
| VEIL-01 | Microphone off: `danger-tint` fill with the crossed microphone in `danger-text`. |
| VEIL-02 | Chat unread: `link` dot. Someone in the lobby: `warn` dot on People. |
| VEIL-03 | Effects and data use live in the camera and More menus, not on the bar. |

## Call view

| ID | Rule |
|---|---|
| VEIL-04 | Header: call title, lock (`success` when encrypted, opens Security), timer, the Demo chip in demo calls, and a quiet, dismissible due-meeting reminder chip when a scheduled call is within five minutes of starting (or late grace) and there is room. Nothing else. |
| VEIL-05 | Each person is a media card: avatar when the camera is off, name label with the crossed microphone when muted, named "Muted" for screen readers. "(You)" after your own name. |
| VEIL-06 | Whoever is speaking gets the 2 px `success` ring. Never more than the active speakers. |
| VEIL-07 | Tiles are never taller than 4:3. |
| VEIL-08 | Demo calls always show the Demo chip (`warn-tint`, "Demo"). Never a banner. |

## Extra parts

- **Lobby card** (People panel): the waiting person, "Waiting · 0:22" in `warn`, Decline
  (secondary) then Admit (on the right, BTN-01). Lobby cards come first in the panel, longest
  wait at the top. Only that top card's Admit is primary; every other Admit is secondary, so the
  screen keeps one accent button (PRI-02, COL-03).
- **Verify row** (Security): person, state on the right ("Not verified"), expands to code
  swapping. One person expands at a time.
- **Signal bars**: three bars in `success`, `warn` or `danger` for connection quality, always
  with the person's name.

## Extra glyphs

| Meaning | Glyph |
|---|---|
| Microphone / off | mic / mic crossed |
| Camera | video camera |
| Share screen | monitor |
| Reactions | smile |
| Leave | handset |
| Nearby calls | wifi |
| Raised hand | hand |

## Words

| Say | Not |
|---|---|
| call | meeting room, session |
| invite link | token, URL, key |
| host, guest | server, client, peer |
| lobby, admit, decline | queue, accept, reject |
| verify, code | fingerprint, safety number |
| relay | TURN server |
| Leave, End call for everyone | Hang up, Terminate |

## Gaps

Where `veil-app` does not yet match the core and this profile:

- `theme.rs` has one `RADIUS` of 8. The core uses 6, 10, 12, 14 and 16 by shape.
- No `LINK`, `danger-text`, `danger-tint`, `warn-tint`, `switch-off`, `person-*`, `scrim` or `overlay-label` tokens in
  `theme.rs` yet; `ACCENT`, `ACCENT_HOVER`, `DANGER` and `DANGER_HOVER` still hold the older
  values that fail contrast;
  the new ones live only in the core.
- Focus ring, pressed colours and motion timings are new in the core; the app does not match yet
  (egui's active fill uses `LINE`).
- Type and sizes: `TextStyle::Body` is 14 and `TextStyle::Small` 12 (core: 15 and 13);
  `interact_size.y` is 34 (core: inputs 44 to 52, rows 52); `FORM_WIDTH` is 512 (core start
  column: 320).
- Avatars: `avatar_colour` in `theme.rs` hashes the display name into eight colours of its own.
  The core hashes the person's ID into `person-1` to `person-5`.
- The phone UI has a private palette in `mobile/widgets.rs` (`PRIMARY`, `SELECTED`,
  `ON_SELECTED`, `LINK`) that maps to no core token and bypasses `theme.rs`.
- Demo calls draw a full-width banner (`screens/call.rs`), not the Demo chip (VEIL-08).
- The call header also holds the connection report, the group and focus switch, stats, Invite
  and People (`screens/call_top.rs`). VEIL-04 and LAY-03 allow only title, lock, timer, the
  Demo chip, and a due-meeting reminder chip.
- Dark only. `theme.rs` has no light values, no `on-fill` token, and no System · Light · Dark
  setting (COL-06). The logo is fixed white (`LOGO`), so it would vanish in light (COL-07).
- The concept drawings in `ui-concept/` are dark only. Draw light versions of the key screens
  before building the light theme.
