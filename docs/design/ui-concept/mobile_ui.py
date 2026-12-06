"""The phone set of the whole-UI concept: every screen of the desktop set at 390x844.

Usage: python build.py mobile_ui.py mobile   (or: python mobile_ui.py <steps.json>)
Screens before a call are in mobile_start.py, from joining to the end in mobile_call.py;
the phone parts (status bar, bottom sheets, the call bar) are in mkit.py. Same palette and
corner rule as the desktop; the main action sits at the bottom, panels are bottom sheets.
The Windows firewall row has no phone equivalent and is left out.
"""
import sys

import mobile_call
import mobile_start
from kit import Board
from mkit import MH, MW

board = Board(MW, MH, 480)
mobile_start.build(board)
mobile_call.build(board)
board.save(sys.argv[1])
