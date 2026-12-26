#!/usr/bin/env bash
set -u

usage() {
    echo "usage: scripts/hotplug.sh [--minutes N] [--no-build] [--behind-hub WxH]... (ignored: every monitor has 6 s now)   (run on a text console)"
}

minutes=15
build=1
hub=""
while [ $# -gt 0 ]; do
    case "$1" in
        --minutes) [ $# -ge 2 ] || { usage; exit 2; }; minutes="$2"; shift 2 ;;
        --no-build) build=0; shift ;;
        --behind-hub) case "${2:-}" in [0-9]*x[0-9]*) hub="$hub ${2}"; shift 2 ;; *) usage; exit 2 ;; esac ;;
        -h|--help) usage; exit 0 ;;
        *) usage; exit 2 ;;
    esac
done
case "$minutes" in ''|*[!0-9]*) usage; exit 2 ;; esac
[ "${#minutes}" -le 3 ] || { echo "--minutes takes 1 to 60"; exit 2; }
minutes=$((10#$minutes))
if [ "$minutes" -lt 1 ] || [ "$minutes" -gt 60 ]; then echo "--minutes takes 1 to 60"; exit 2; fi

cd "$(dirname "$0")/.." || exit 2
case "$(tty)" in /dev/tty[0-9]*) ;; *) echo "run this from a text console (Ctrl+Alt+F3), not from a terminal window"; exit 2 ;; esac
if [ -z "${XDG_RUNTIME_DIR:-}" ] || [ ! -d "$XDG_RUNTIME_DIR" ]; then echo "XDG_RUNTIME_DIR is not set; log in on the console normally"; exit 2; fi
command -v python3 >/dev/null || { echo "python3 is needed for the verdict"; exit 2; }

if [ "$build" = 1 ]; then
    cargo build --release -p bach-core -p bachctl || exit 1
fi
bach=target/release/bach
ctl=target/release/bachctl
[ -x "$bach" ] && [ -x "$ctl" ] || { echo "no release build of bach and bachctl"; exit 1; }

out="$HOME/bach-m2-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$out" || exit 1
git rev-parse HEAD > "$out/commit" 2>/dev/null
uname -r > "$out/kernel"
marker="$out/.started"

cat <<TEXT

Bach will take the screens for $minutes minutes. You will not see this console until it ends.
Do these, about 20 seconds apart, in any order you like. You need not note any times.

  a. Pull one external monitor's cable for about 1 second, put it back.
  b. Pull the same cable for 10 seconds, put it back.
  c. Unplug the dock cable from the laptop for about 1 second, plug it back.
  d. Unplug the dock cable for 10 seconds, plug it back.
  e. Turn one monitor off with its button for 10 seconds, turn it on.
  f. If the KVM is wired: switch it to the other input and back.
  g. Ctrl+Alt+F4, wait 5 seconds, Ctrl+Alt+F3.

Expected: a screen that is back within about 6 seconds shows the same number as before;
one that was away longer gets a new number. Every screen lights again, the others keep counting.
Ctrl+Alt+Backspace ends Bach early. The results go to $out

Press Enter to start (Ctrl+C to give up).
TEXT
read -r _

pids=()
cleanup() { for p in "${pids[@]}"; do kill "$p" 2>/dev/null; done; wait 2>/dev/null; }
trap cleanup EXIT

if command -v udevadm >/dev/null; then
    ( stdbuf -oL udevadm monitor --kernel --subsystem-match=drm --property 2>&1 \
        | while IFS= read -r line; do printf '%s %s\n' "$(date +%s.%N)" "$line"; done ) > "$out/udev.log" &
    pids+=($!)
fi

touch "$marker"
(
    socket=""
    while :; do
        if [ -z "$socket" ]; then
            socket="$(find "$XDG_RUNTIME_DIR" -maxdepth 1 -name 'bach-*.sock' -newer "$marker" 2>/dev/null | head -n 1)"
            [ -z "$socket" ] && { sleep 0.5; continue; }
            echo "### socket $socket"
        fi
        echo "=== $(date +%s.%N)"
        "$ctl" status --socket "$socket" 2>&1
        sleep 1
    done
) > "$out/status.log" &
pids+=($!)

date +%s.%N > "$out/start"
"$bach" --tty --safe-mode --for $((minutes * 60)) > "$out/bach.log" 2>&1
echo "$?" > "$out/exit"
date +%s.%N > "$out/end"
cleanup
pids=()

box="${XDG_STATE_HOME:-$HOME/.local/state}/bach"
for f in blackbox blackbox.old; do [ -f "$box/$f" ] && cp "$box/$f" "$out/"; done

python3 -I - "$out" "$hub" > "$out/verdict.txt" <<'PY'
import os, re, sys

out = sys.argv[1]
hub_sizes = set(sys.argv[2].split()) if len(sys.argv) > 2 else set()
def read(name):
    try:
        with open(os.path.join(out, name), errors="replace") as f:
            return f.read()
    except OSError:
        return ""

start = float(read("start").strip() or 0)
def at(t):
    return f"{t - start:7.1f}s"

snaps = []
cur = None
for line in read("status.log").splitlines():
    if line.startswith("=== "):
        cur = {"t": float(line[4:]), "lines": []}
        snaps.append(cur)
    elif cur is not None:
        cur["lines"].append(line)

screen_re = re.compile(r"^  connector (\d+) on CRTC (\d+): (\d+)x(\d+), place (\S+), (\d+) frames(?:, .*)?$")
monitor_re = re.compile(r"^  connector (\d+): (.*)$")
for s in snaps:
    s["answered"] = any(l.startswith("end of status") for l in s["lines"]) or any(l.startswith("session:") for l in s["lines"])
    s["session"] = next((l.split(": ", 1)[1] for l in s["lines"] if l.startswith("session: ")), None)
    s["off"] = any(l.startswith("screens: ") and "off" in l for l in s["lines"])
    s["errors"] = next((int(l.split(": ", 1)[1]) for l in s["lines"] if l.startswith("display errors: ") and l.split(": ", 1)[1].isdigit()), None)
    s["screens"] = {}
    s["monitors"] = []
    section = None
    for l in s["lines"]:
        if l.startswith("monitors: "):
            section = "m"
        elif l.startswith("screens lit: "):
            section = "s"
        elif not l.startswith("  "):
            section = None
        elif section == "s":
            m = screen_re.match(l)
            if m:
                s["screens"][m.group(5)] = {"conn": m.group(1), "size": f"{m.group(3)}x{m.group(4)}", "frames": int(m.group(6))}
        elif section == "m":
            m = monitor_re.match(l)
            if m:
                s["monitors"].append((m.group(1), m.group(2)))

faults, notes, timeline = [], [], []

answered = [s for s in snaps if s["answered"]]
if not answered:
    faults.append("bachctl status never answered")
missed = len(snaps) - len(answered)
if missed > 2:
    notes.append(f"bachctl status did not answer {missed} of {len(snaps)} times")
for s in snaps:
    if not s["answered"] and s["lines"]:
        notes.append(f"{at(s['t'])} status: {s['lines'][-1][:150]}")
        break

active = [s for s in answered if s["session"] == "active" and not s["off"]]
first = next((s for s in active if s["monitors"] and all(t.startswith("lit at") for _, t in s["monitors"])), None)
if first:
    timeline.append(f"{at(first['t'])} all lit at start: " + ", ".join(f"place {p} {v['size']}" for p, v in sorted(first["screens"].items())))
else:
    faults.append("never saw every monitor lit")

prev = None
gone = []
unsettled_since = None
frozen = False
stall = {}
degraded = set()
for s in answered:
    if s["session"] != "active" or s["off"]:
        frozen = True
        stall.clear()
        if prev is not None and (not timeline or "session" not in timeline[-1]):
            timeline.append(f"{at(s['t'])} session {s['session']}{' (screens off)' if s['off'] else ''}")
        continue
    for conn, text in s["monitors"]:
        if "degraded" in text and text not in degraded:
            degraded.add(text)
            notes.append(f"{at(s['t'])} connector {conn}: {text}")
    settled = all(t.startswith("lit at") for _, t in s["monitors"]) and len(s["screens"]) == len(s["monitors"])
    resumed = frozen
    if not settled and unsettled_since is None:
        unsettled_since = s["t"]
    if settled and unsettled_since is not None:
        took = s["t"] - unsettled_since
        timeline.append(f"{at(s['t'])} every monitor lit again ({len(s['monitors'])} monitors) after {took:.1f}s")
        if took > 20:
            faults.append(f"at {at(unsettled_since)} the monitors took {took:.0f}s to be lit again")
        unsettled_since = None
    if settled:
        frozen = False
    if prev is not None:
        dt = s["t"] - prev["t"]
        for place, v in prev["screens"].items():
            if place not in s["screens"]:
                if place in stall:
                    lasted = prev["t"] - stall.pop(place)
                    if lasted >= 2:
                        faults.append(f"place {place} stopped counting for {lasted:.0f}s at {at(prev['t'] - lasted)} before it went dark")
                gone.append({"t": prev["t"], "place": place, "size": v["size"], "conn": v["conn"], "back": False, "frozen": frozen or resumed})
                timeline.append(f"{at(s['t'])} place {place} ({v['size']}) went dark")
        for place, v in s["screens"].items():
            if place in prev["screens"]:
                if frozen or resumed:
                    continue
                if v["frames"] <= prev["screens"][place]["frames"] and dt > 0.5:
                    stall.setdefault(place, s["t"] - dt)
                elif place in stall:
                    since = stall.pop(place)
                    lasted = prev["t"] - since
                    if lasted >= 2:
                        faults.append(f"place {place} stopped counting for {lasted:.0f}s at {at(since)}")
                continue
            open_gone = [g for g in reversed(gone) if not g["back"] and g["size"] == v["size"]]
            match = next((g for g in open_gone if g["conn"] == v["conn"]), None) or next(iter(open_gone), None)
            if match is None:
                timeline.append(f"{at(s['t'])} place {place} ({v['size']}) lit, new")
                continue
            match["back"] = True
            away = s["t"] - match["t"]
            same = match["place"] == place
            timeline.append(f"{at(s['t'])} place {place} ({v['size']}) lit, was place {match['place']}, dark about {away:.0f}s")
            if match["frozen"]:
                if not same:
                    faults.append(f"a {v['size']} screen came back from a console switch as place {place}, not its old place {match['place']}")
            else:
                grace = 6
                if same and away > grace + 3:
                    faults.append(f"place {place} came back after about {away:.0f}s with its old number; past the {grace} s grace it should be new")
                elif not same and away < grace:
                    faults.append(f"a {v['size']} screen came back after about {away:.0f}s as place {place}, not its old place {match['place']}; its grace is {grace} s")
    prev = s
for place, since in stall.items():
    faults.append(f"place {place} stopped counting at {at(since)} and never resumed")
if unsettled_since is not None:
    faults.append(f"from {at(unsettled_since)} to the end not every monitor was lit")
end = float(read("end").strip() or 0)
if answered and (answered[-1]["session"] != "active" or answered[-1]["off"]):
    faults.append(f"the run ended while the session was {answered[-1]['session']}{' with the screens off' if answered[-1]['off'] else ''}, so the screens after the last console switch were never seen")
if answered and end and end - answered[-1]["t"] > 5:
    faults.append(f"bachctl status stopped answering at {at(answered[-1]['t'])}, {end - answered[-1]['t']:.0f}s before Bach ended")
final = next((s for s in reversed(answered) if s["session"] == "active" and not s["off"]), None)
if first and final and len(final["monitors"]) < len(first["monitors"]):
    faults.append(f"{len(first['monitors'])} monitors at the start, only {len(final['monitors'])} at the end: one never came back")
sizes = [v["size"] for v in (first or {"screens": {}})["screens"].values()]
if len(sizes) != len(set(sizes)):
    notes.append("two screens have the same size, so matching a returning screen to its old place is a guess")

events = []
for line in read("udev.log").splitlines():
    parts = line.split(" ", 1)
    if len(parts) == 2 and parts[1].startswith("KERNEL[") and " change " in parts[1]:
        try:
            events.append(float(parts[0]))
        except ValueError:
            pass
bursts = []
for t in events:
    if bursts and t - bursts[-1][1] < 2:
        bursts[-1][1] = t
    else:
        bursts.append([t, t])
for b in bursts:
    timeline.append(f"{at(b[0])} kernel: display hotplug event{'s until ' + at(b[1]).strip() if b[1] > b[0] else ''}")

bach = [l for l in read("bach.log").splitlines() if l.strip()]
ending = next((l for l in reversed(bach) if "stopped cleanly" in l), None)
if ending is None:
    faults.append("Bach did not stop cleanly; its last line: " + (bach[-1] if bach else "(nothing)"))
else:
    m = re.search(r"stalled screens: (\d+)", ending)
    if m and m.group(1) != "0":
        faults.append(f"Bach counted {m.group(1)} stalled screens")
    m = re.search(r"display errors: (\d+)", ending)
    if m and m.group(1) != "0":
        faults.append(f"Bach counted {m.group(1)} display errors")
if read("exit").strip() not in ("0", ""):
    faults.append(f"bach exit code {read('exit').strip()}")

last = answered[-1] if answered else None
if last:
    loop = next((l for l in last["lines"] if l.startswith("main loop: ")), None)
    if loop and loop != "main loop: watched":
        notes.append(loop)

def when(line):
    try:
        return float(line.split("s", 1)[0])
    except ValueError:
        return 0.0
timeline.sort(key=when)
print("VERDICT:", "PASS" if not faults else "FAIL")
for f in faults:
    print("  fault:", f)
for n in notes:
    print("  note:", n)
print()
print("commit", read("commit").strip(), "kernel", read("kernel").strip())
if ending:
    print("bach:", ending)
print()
print("timeline (seconds from start):")
for l in timeline:
    print(" ", l)
PY

tarball="$out.tar.gz"
tar -czf "$tarball" -C "$(dirname "$out")" "$(basename "$out")"
echo
cat "$out/verdict.txt"
echo
echo "Everything is in $tarball - send me that file."
