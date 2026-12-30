#!/usr/bin/env python3
import argparse
import json
import math
import os
import pathlib
import re
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True

import measure

ROOT = pathlib.Path(__file__).resolve().parent.parent
MOVER = ROOT / "target/release/xtask"
FORMAT = 4
SETTLES = 5
SAID_AT_MOST = 500
FEWEST_SECONDS = 2
COUNTS = ("seconds", "asked", "longest_wait_ms")
COUNTS_IF_ASKED_TWICE = ("usual_wait_ms", "late_waits")
MOVING = "the moving window"
COMPOSITORS = ["Hyprland", "bach"]
LINES = "import time\nfor n in range(10**9):\n print(n, 'the quick brown fox jumps over the lazy dog ' * 2, flush=True)\n time.sleep(1 / 60)"


class Failed(Exception):
    pass


def compositor():
    name = os.environ.get("WAYLAND_DISPLAY")
    folder = os.environ.get("XDG_RUNTIME_DIR")
    if not name or not folder:
        sys.exit("run this in a terminal inside the compositor")
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
        client.connect(os.path.join(folder, name))
        told = client.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize("3i"))
    pid = struct.unpack("3i", told)[0]
    return pid, (measure.read(f"/proc/{pid}/comm") or "?").strip()


def is_count(value):
    known = isinstance(value, (int, float)) and not isinstance(value, bool)
    return known and math.isfinite(value) and value >= 0


def are_paces(told):
    return (
        isinstance(told, dict)
        and all(is_count(told.get(name)) for name in COUNTS)
        and all(is_count(told.get(name, "")) or told.get(name, "") is None for name in COUNTS_IF_ASKED_TWICE)
        and told["seconds"] > 0
        and isinstance(told.get("size"), str)
    )


class App:
    def __init__(self, name, *words):
        self.name = name
        self.said = tempfile.TemporaryFile()
        try:
            self.child = subprocess.Popen(
                words,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE if name == MOVING else subprocess.DEVNULL,
                stderr=self.said,
                text=True,
                errors="replace",
            )
        except OSError as error:
            self.said.close()
            raise Failed(f"{name} cannot be started: {error}") from error

    def last_words(self):
        end = self.said.seek(0, os.SEEK_END)
        self.said.seek(max(0, end - SAID_AT_MOST))
        return self.said.read().decode(errors="replace").strip() or "it said nothing"

    def runs(self):
        if self.child.poll() is not None:
            raise Failed(f"{self.name} ended by itself ({self.child.returncode}): {self.last_words()}")

    def told(self, word):
        self.runs()
        try:
            self.child.stdin.write(f"{word}\n")
            self.child.stdin.flush()
        except OSError as error:
            raise Failed(f"{self.name} hears nothing: {error}") from error

    def paces(self):
        try:
            out, _ = self.child.communicate(timeout=10)
        except subprocess.TimeoutExpired as error:
            raise Failed(f"{self.name} did not stop when it was told to") from error
        if self.child.returncode != 0:
            raise Failed(f"{self.name} failed: {self.last_words()}")
        try:
            told = json.loads(out)
        except ValueError:
            told = None
        if not are_paces(told):
            raise Failed(f"{self.name} did not say how it was asked: {out[:SAID_AT_MOST]!r}")
        return told

    def ends(self):
        if self.child.poll() is None:
            self.child.send_signal(signal.SIGTERM)
        try:
            self.child.wait(5)
        except subprocess.TimeoutExpired:
            self.child.kill()
            self.child.wait()
        for pipe in (self.child.stdin, self.child.stdout, self.said):
            if pipe is not None:
                pipe.close()


def busy():
    return App("a busy program", sys.executable, "-c", "while True: pass")


def still():
    return App("a still window", MOVER, "wayland-mover", "--still", "--awake")


def mover(how):
    return App(MOVING, MOVER, "wayland-mover", how, "--told")


def scrolling():
    kitty = shutil.which("kitty")
    if kitty is None:
        raise Failed("kitty is not installed")
    return App("the terminal", kitty, "--config", "NONE", sys.executable, "-c", LINES)


def opens_and_closes(apps):
    if len(apps) > 1:
        apps[-1].runs()
        apps.pop().ends()
    else:
        apps.append(still())


SITUATIONS = {
    "at rest": ([still, still], None),
    "a small part moves": ([lambda: mover("--part"), still], None),
    "a whole window changes": ([lambda: mover("--whole"), still], None),
    "a terminal scrolls": ([scrolling], None),
    "a whole window changes, processor busy": (
        [lambda: mover("--whole"), still] + [busy] * (os.cpu_count() or 1),
        None,
    ),
    "windows open and close": ([lambda: mover("--part")], opens_and_closes),
}


def counted(status):
    sizes = {place: size for size, place in re.findall(r": (\d+x\d+), place (\d+),", status)}
    counts = {}
    for place, missed, every in re.findall(r"^  place (\d+): (\d+) of (\d+) refreshes", status, re.M):
        screen = f"screen {place} ({sizes.get(place, '?')})"
        counts[f"{screen}, refreshes"] = int(every)
        counts[f"{screen}, missed"] = int(missed)
    for line in re.findall(r"^  work of 8 ms or longer: (.*)$", status, re.M):
        for doing, times in re.findall(r"([A-Za-z' ]+) (\d+) times", line):
            counts[f"8 ms or longer {doing.strip()}"] = int(times)
    return counts


def bach_says():
    try:
        told = subprocess.run(["bachctl", "status"], capture_output=True, text=True, timeout=5)
    except (OSError, subprocess.TimeoutExpired):
        return {}
    return counted(told.stdout)


def plays(title, pid, seconds, asks=dict):
    starts, turn = SITUATIONS[title]
    apps = []
    try:
        for start in starts:
            apps.append(start())
        first = apps[0]
        time.sleep(SETTLES)
        moves = first.name == MOVING
        said = {}

        def edge(word):
            for one in apps:
                one.runs()
            said[word] = asks()
            if moves:
                first.told(word)

        seen = measure.measure(
            lambda: measure.family(pid), seconds, turn and (lambda: turn(apps)), edge
        )
        if said.get("start") and said.get("stop"):
            before = said["start"]
            seen["bach"] = {name: count - before.get(name, 0) for name, count in said["stop"].items()}
        elif asks is bach_says:
            seen["missing"] = [*seen["missing"], "bachctl status did not tell what Bach counts"]
        if moves:
            seen["app"] = first.paces()
        return seen
    except Failed as error:
        return {"failed": str(error)}
    finally:
        for one in apps:
            one.ends()


def run(seconds, wanted, into):
    if not MOVER.exists():
        sys.exit("build the test app first: cargo build --release -p xtask")
    for ends in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(ends, lambda *_: sys.exit(1))
    pid, name = compositor()
    others = sorted(set(measure.processes(COMPOSITORS)) - set(measure.family(pid)))
    if others:
        print(f"{len(others)} other compositor processes run too; log them out for a fair result")
    minutes = len(wanted) * (seconds + 2 * SETTLES) / 60
    print(f"this takes about {minutes:.0f} minutes; until then use nothing and stay on this workspace")
    result = {
        "format": FORMAT,
        "compositor": name,
        "at": time.strftime("%Y-%m-%d %H:%M"),
        "others": len(others),
        "situations": {},
    }
    for title in wanted:
        time.sleep(SETTLES)
        result["situations"][title] = plays(
            title, pid, seconds, bach_says if name == "bach" else dict
        )
    with open(into, "x") as file:
        json.dump(result, file, indent=1)
    print(f"{name}: written to {into}")
    show([into])


def total(values):
    values = list(values)
    return sum(values) if values and None not in values else None


def summed(seen):
    if "failed" in seen:
        return {"measured for, s": "failed"}
    own = seen["processes"]
    busy, held = seen["card"]["percent"], seen["card"]["memory_mb"]
    memory = [one["memory"] for one in own]
    told = {
        "measured for, s": seen["seconds"],
        "processor, % of a core": total(one["cpu_percent_of_one_core"] for one in own),
        "main threads wait for a CPU, %": total(
            one["main_thread_waits_for_a_cpu_percent"] for one in own
        ),
        "whole laptop's processor, %": seen["machine"]["cpu_percent_of_all_cores"],
        "waits a second": total(one["waits_per_second"] for one in own),
        "graphics card, % (all engines)": None if busy is None or not own else sum(busy.values()),
        "card, all programs, %": None
        if seen["card_percent_of_all_programs"] is None
        else sum(seen["card_percent_of_all_programs"].values()),
        "own memory, MB": total(one["own_mb"] for one in memory),
    }
    if held is None:
        told["picture memory, MB"] = None
    else:
        told |= {f"picture memory in {region}, MB": size for region, size in sorted(held.items())}
    for part, share in sorted(seen["machine"]["card_asleep_percent"].items()):
        told[f"{part} asleep, %"] = share
    told["whole laptop, watts"] = seen["machine"]["battery_watts"]
    told |= seen.get("bach", {})
    if "app" in seen:
        paces = seen["app"]
        told["test app, asked a second"] = paces["asked"] / paces["seconds"]
        told["test app, usual wait, ms"] = paces["usual_wait_ms"]
        told["test app, longest wait, ms"] = paces["longest_wait_ms"]
        told["test app, late waits"] = paces["late_waits"]
        told["test app, size"] = paces["size"]
    return told


def cell(value):
    if value is None:
        return "not known"
    return value if isinstance(value, str) else f"{value:.1f}"


def remarks(result, title):
    seen = result["situations"].get(title, {})
    told = [seen["failed"]] if "failed" in seen else seen.get("missing", [])
    return [f"{result['compositor']}: {one}" for one in dict.fromkeys(told)]


def show(files):
    results = []
    for path in files:
        with open(path) as file:
            results.append(json.load(file))
        if results[-1].get("format") != FORMAT:
            sys.exit(f"{path} was written by another version of this script; measure again")
    titles = [title for title in SITUATIONS if any(title in one["situations"] for one in results)]
    for title in titles:
        print(f"\n{title}")
        columns = [
            summed(one["situations"][title]) if title in one["situations"] else {}
            for one in results
        ]
        print(f"  {'':44}" + "".join(f"{one['compositor'][:14]:>16}" for one in results))
        for row in dict.fromkeys(row for column in columns for row in column):
            told = (cell(column[row]) if row in column else "-" for column in columns)
            print(f"  {row:44}" + "".join(f"{value:>16}" for value in told))
        for remark in (remark for one in results for remark in remarks(one, title)):
            print(f"  not whole: {remark}")


def duration(text):
    seconds = measure.duration(text)
    if seconds < FEWEST_SECONDS:
        raise argparse.ArgumentTypeError(
            f"say at least {FEWEST_SECONDS} seconds, so that a window opens and closes in them"
        )
    return seconds


def main():
    parser = argparse.ArgumentParser(
        description="Plays the same situations in the compositor it runs in and reads what that costs."
    )
    parser.add_argument("--seconds", type=duration, default=60)
    parser.add_argument("--only", action="append", choices=SITUATIONS)
    parser.add_argument("--into", help="the file for the result; it must not exist yet")
    parser.add_argument("--show", nargs="+", metavar="FILE", help="put results side by side")
    asked = parser.parse_args()
    if asked.show:
        show(asked.show)
    elif asked.into:
        run(asked.seconds, asked.only or list(SITUATIONS), asked.into)
    else:
        parser.error("say --into FILE to measure, or --show FILES")


if __name__ == "__main__":
    main()
