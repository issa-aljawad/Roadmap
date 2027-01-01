"""What a screen reader is told about the app, for try.sh. Stops with an error when it's
told of too little."""
import sys

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

desktop = Atspi.get_desktop(0)
apps = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
apps = [a for a in apps if a and "oadmap" in (a.get_name() or "")]
if not apps:
    sys.exit("The app isn't there")
said = []


def read(n, deep):
    states = n.get_state_set()
    on = " <- the keys are here" if states.contains(Atspi.StateType.FOCUSED) else ""
    said.append(f"{n.get_role_name()}: {n.get_name()}{on}")
    print("  " * deep + said[-1])
    for i in range(n.get_child_count()):
        read(n.get_child_at_index(i), deep + 1)


read(apps[0], 0)
all = "\n".join(said)
for s in ["Add a card", "Plan a trip", "Theme", "Close", "<- the keys"]:
    if s not in all:
        sys.exit(f"Nothing was said of: {s}")
