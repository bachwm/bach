#!/usr/bin/env python3
"""A small settings program for Bach's monitors.

It uses only what docs/interfaces.md says about bach-control.

    bach-monitors.py list
    bach-monitors.py watch
    bach-monitors.py set ID SETTING VALUE [--keep]

For example: bach-monitors.py set 3@5f2c scale 1.5
Take the ID as list shows it. The part after the @ says which start of Bach
it is from, so an old ID never means another monitor.
Without --keep it asks whether to keep the change. Bach puts it back
after 15 seconds when nobody answers. With --keep nothing else may be
on trial, because you would keep that too without having seen it.

Copyright (c) 2026 Konstantin Rybakov
SPDX-License-Identifier: MIT
"""

import json
import os
import select
import socket
import sys


class Refused(Exception):
    def __init__(self, told):
        super().__init__(told["text"])
        self.code = told["code"]


class Bach:
    def __init__(self, run=None):
        path = os.environ.get("BACH_SOCKET")
        if not path:
            sys.exit("BACH_SOCKET is not set: this is no session of Bach")
        self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.socket.connect(path)
        self.lines = self.socket.makefile("rb")
        first = "bach-control 1" if run is None else f"bach-control 1 {run}"
        self.run = self.asks(first)["run"]

    def tells(self, *lines):
        self.socket.sendall("".join(f"{line}\n" for line in lines).encode())

    def hears(self):
        line = self.lines.readline()
        if not line.endswith(b"\n"):
            sys.exit("Bach closed the connection")
        try:
            told = json.loads(line)
        except ValueError:
            sys.exit("this Bach is too old for this program")
        if "refused" in told:
            raise Refused(told["refused"])
        return told

    def asks(self, *lines):
        self.tells(*lines)
        return self.hears()


def parted(shown):
    number, at, run = shown.partition("@")
    if not (number and at and run):
        sys.exit(f"{shown} is no ID; take it as list shows it, such as 3@5f2c")
    return number, run


def shown(monitor, run):
    now = monitor["shows"]
    if now is None:
        return monitor["standing"]
    if now["mirrors"] is not None:
        return f"mirrors {now['mirrors']}@{run}"
    mode = now["mode"]
    return (
        f"{mode['width']}x{mode['height']}, scale {now['scale_percent'] / 100:g}, "
        f"{now['turned']}, flipped {'yes' if now['flipped'] else 'no'}, "
        f"at {now['x']},{now['y']}"
    )


def prints(state, run):
    for monitor in state["monitors"]:
        name = json.dumps(monitor["given"] or monitor["name"], ensure_ascii=True)
        number = f"{monitor['id']}@{run}" if monitor["id"] else "-"
        print(f"monitor {number} {name}: {shown(monitor, run)}")
        for setting in monitor["settings"]:
            value = json.dumps(setting["value"], ensure_ascii=True)
            print(f"  {setting['setting']} {value} ({setting['from']})")
    if state["more_monitors"]:
        print(f"{state['more_monitors']} more monitors")
    print(f"locked: {'yes' if state['session']['locked'] else 'no'}")
    print(f"on trial: {'yes' if state['trial'] else 'no'}", flush=True)


ANSWERS = {b"y": "keep", b"n": "revert"}


def number_of(state):
    return state["trial"]["number"] if state["trial"] else None


def watch():
    bach = Bach()
    state = bach.asks("watch")["state"]
    while True:
        prints(state, bach.run)
        print(flush=True)
        state = bach.asks("next")["state"]


def time_left(trial):
    if trial["stands"]:
        return "They stay while nobody can see the screens"
    return f"They go back in {trial['left_ms'] // 1000} s"


def keeps(watching):
    run = watching.run
    state = watching.asks("watch")["state"]
    while True:
        number = number_of(state)
        if number is None:
            print("nothing is on trial any more")
            return
        prints(state, run)
        print(f"Keep these settings? [y/n] {time_left(state['trial'])}: ", end="", flush=True)
        watching.tells("next")
        while True:
            ready, _, _ = select.select([0, watching.socket], [], [])
            if 0 not in ready:
                break
            typed = os.read(0, 4096)
            if not typed:
                print("\nnobody answers; Bach puts them back in time")
                return
            answer = ANSWERS.get(typed.strip())
            if answer:
                Bach(run).asks(f"{answer} {number}")
                return
            print("Please answer y or n: ", end="", flush=True)
        print()
        state = watching.hears()["state"]


def change(shown, setting, keep):
    monitor, run = parted(shown)
    if setting[0] == "mirror" and setting[1] != "none":
        copied, its_run = parted(setting[1])
        if its_run != run:
            sys.exit(f"{shown} and {setting[1]} are not from the same list")
        setting = ["mirror", copied, *setting[2:]]
    bach = Bach(run)
    saw = None if keep else number_of(bach.asks("state")["state"])
    trial = bach.asks(
        f"change {'none' if saw is None else saw}",
        f"monitor {monitor} {' '.join(setting)}",
        "apply",
    )["done"]["trial"]
    if trial is None:
        print("that is how it was before; nothing is on trial")
    elif keep:
        bach.asks(f"keep {trial}")
        print("kept")
    else:
        keeps(bach)


def main(words):
    keep = "--keep" in words
    words = [word for word in words if word != "--keep"]
    try:
        if words == ["list"]:
            bach = Bach()
            prints(bach.asks("state")["state"], bach.run)
        elif words == ["watch"]:
            watch()
        elif len(words) >= 4 and words[0] == "set":
            change(words[1], words[2:], keep)
        else:
            sys.exit(__doc__.strip())
    except Refused as refused:
        sys.exit(f"Bach refused ({refused.code}): {refused}")
    except (BrokenPipeError, KeyboardInterrupt):
        sys.exit(1)


if __name__ == "__main__":
    main(sys.argv[1:])
