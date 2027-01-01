#!/usr/bin/env python3
import argparse
import glob
import json
import math
import os
import time

NAMES = [
    "bach",
    "bach-wm",
    "bach-wm-autoname",
    "bach-power",
    "bach-xwayland-satellite",
    "xwayland-satellite",
    "Hyprland",
    "Xwayland",
]
TICKS = os.sysconf("SC_CLK_TCK")
LONGEST = 3600


def read(path):
    try:
        with open(path, errors="replace") as file:
            return file.read()
    except OSError:
        return None


def number(path):
    text = read(path)
    try:
        return int(text)
    except (TypeError, ValueError):
        return None


def fields(text):
    pairs = (line.split(":", 1) for line in (text or "").splitlines() if ":" in line)
    return {key.strip(): value.strip() for key, value in pairs}


def first_number(value):
    try:
        return int(value.split()[0])
    except (AttributeError, IndexError, ValueError):
        return None


def scaled(value):
    units = {"KiB": 1 << 10, "MiB": 1 << 20, "GiB": 1 << 30}
    words = value.split()
    return (first_number(value) or 0) * (units.get(words[1], 1) if len(words) > 1 else 1)


def after_the_name(stat):
    return stat.rsplit(")", 1)[1].split() if stat and ")" in stat else None


def processes(names):
    short = {name[:15] for name in names}
    found = {}
    for folder in glob.glob("/proc/[0-9]*"):
        name = (read(f"{folder}/comm") or "").strip()
        if name.isdigit():
            called = (read(f"{folder}/cmdline") or "").split("\0")[0]
            name = os.path.basename(called)[:15]
        if name in short:
            found[int(folder.rsplit("/", 1)[1])] = name
    return found


def family(pid):
    parents = {}
    for folder in glob.glob("/proc/[0-9]*"):
        stat = after_the_name(read(f"{folder}/stat"))
        if stat is not None:
            parents[int(folder.rsplit("/", 1)[1])] = int(stat[1])

    def within(one):
        seen = set()
        while one != pid and one in parents and one not in seen:
            seen.add(one)
            one = parents[one]
        return one == pid

    found = {one: name for one, name in processes(NAMES).items() if within(one)}
    own = read(f"/proc/{pid}/comm")
    return found if own is None else found | {pid: own.strip()}


def threads(pid):
    found = {}
    for folder in glob.glob(f"/proc/{pid}/task/*"):
        stat = after_the_name(read(f"{folder}/stat"))
        switched = first_number(fields(read(f"{folder}/status")).get("voluntary_ctxt_switches"))
        if stat is not None and switched is not None:
            found[(int(folder.rsplit("/", 1)[1]), stat[19])] = switched
    return found


def waited(pid):
    words = (read(f"/proc/{pid}/schedstat") or "").split()
    return int(words[1]) if len(words) == 3 and words[1].isdigit() else None


def everyone():
    seen = {}
    for folder in glob.glob("/proc/[0-9]*"):
        pid = int(folder.rsplit("/", 1)[1])
        if (clients := card_clients(pid)) is not None:
            seen[pid] = {"card": known(clients)}
    return seen


def card_clients(pid):
    try:
        listed = os.listdir(f"/proc/{pid}/fdinfo")
    except OSError:
        return None
    return clients_in(
        {f"{pid} {name}": (read(f"/proc/{pid}/fdinfo/{name}"), time.monotonic()) for name in listed}
    )


def clients_in(described):
    clients = {}
    for name, (text, at) in described.items():
        info = {key: value for key, value in fields(text).items() if key.startswith("drm-")}
        if "drm-client-id" in info:
            clients[(info.get("drm-pdev", "?"), info["drm-client-id"])] = info | {"at": at}
        elif info:
            clients[(info.get("drm-pdev", "?"), name)] = {"at": at}
        elif text is None:
            clients[("?", name)] = {"at": at, "unread": True}
    return clients


def together(seen):
    readable = [one["card"] for one in seen.values() if one["card"] is not None]
    if seen and not readable:
        return None
    joined = {key: info for clients in readable for key, info in clients.items()}
    if len(readable) < len(seen):
        joined[("?", "a whole program")] = {"unread": True}
    return joined


def known(clients):
    return {key: info for key, info in (clients or {}).items() if "unread" not in info}


def incomplete(clients):
    return clients is None or len(known(clients)) < len(clients)


def gone(before, after):
    return sorted(set(before) - set(after))


def switched(before, after):
    return sum(count - before.get(thread, 0) for thread, count in after.items())


def named(info, prefix):
    return {
        key.removeprefix(prefix): first_number(value) or 0
        for key, value in info.items()
        if key.startswith(prefix) and not key.startswith("drm-engine-capacity-")
    }


def shares(info, old, clocks, seconds):
    if old is None:
        cycles_before, clocks_before, spent_before = {}, clocks, {}
    else:
        seconds = info["at"] - old["at"]
        cycles_before = named(old, "drm-cycles-")
        clocks_before = named(old, "drm-total-cycles-")
        spent_before = named(old, "drm-engine-")
    told, clock = {}, named(info, "drm-total-cycles-")
    cycles_now, spent_now = named(info, "drm-cycles-"), named(info, "drm-engine-")
    for name, cycles in cycles_now.items():
        passed = clock.get(name, 0) - clocks_before.get(name, clock.get(name, 0))
        if passed > 0 and (old is None or name in cycles_before):
            told[name] = max(0, cycles - cycles_before.get(name, 0)) / passed
    for name, spent in spent_now.items():
        if seconds > 0 and (old is None or name in spent_before):
            told[name] = max(0, spent - spent_before.get(name, 0)) / (seconds * 1e9)
    engines = set(cycles_now) | set(spent_now) | set(cycles_before) | set(spent_before)
    return told, not engines or bool(engines - set(told))


def card_busy(before, after, seconds):
    if before is None or after is None:
        return None, 0
    clocks = {}
    for (card, _), info in before.items():
        for name, clock in named(info, "drm-total-cycles-").items():
            latest = clocks.setdefault(card, {})
            latest[name] = max(latest.get(name, 0), clock)
    busy, silent = {}, 0
    hidden, unread = incomplete(before), incomplete(after)
    before, after = known(before), known(after)
    for (card, client), info in after.items():
        old = before.get((card, client))
        if old is None and hidden:
            silent += 1
            continue
        told, unsure = shares(info, old, clocks.get(card, {}), seconds)
        silent += unsure
        for name, share in told.items():
            busy[f"{card} {name}"] = busy.get(f"{card} {name}", 0) + 100 * share
    if (after or unread) and not busy:
        return None, silent
    return {name: round(share, 2) for name, share in busy.items()}, silent


def card_memory(clients):
    if clients is None:
        return None
    held = {}
    for info in known(clients).values():
        for key, value in info.items():
            if key.startswith("drm-resident-"):
                region = key.removeprefix("drm-resident-")
                held[region] = held.get(region, 0) + scaled(value) / 1e6
    if clients and not held:
        return None
    return {region: round(size, 1) for region, size in held.items()}


def without_memory(clients):
    return sum(
        not any(key.startswith("drm-resident-") for key in info) for info in known(clients).values()
    )


def megabytes(kibibytes):
    return None if kibibytes is None else round(kibibytes * 1024 / 1e6, 1)


def memory(rolled, status):
    rolled, status = fields(rolled), fields(status)
    parts = [first_number(rolled.get(key)) for key in ("Private_Clean", "Private_Dirty")]
    return {
        "own_mb": None if None in parts else megabytes(sum(parts)),
        "with_its_share_mb": megabytes(first_number(rolled.get("Pss"))),
        "resident_mb": megabytes(first_number(status.get("VmRSS"))),
    }


def machine():
    asleep = {}
    for pattern in (
        "/sys/class/drm/card*/gt/gt*/rc6_residency_ms",
        "/sys/class/drm/card*/device/tile*/gt*/gtidle/idle_residency_ms",
    ):
        for path in glob.glob(pattern):
            asleep[part_of_the_card(path)] = (time.monotonic(), number(path))
    busy = [int(word) for word in read("/proc/stat").splitlines()[0].split()[1:9]]
    return {"all": sum(busy), "idle": busy[3] + busy[4], "asleep": asleep}


def slept(before, after):
    told = {}
    for part, (began, first) in before.items():
        ended, last = after.get(part, (began, None))
        if first is not None and last is not None and ended > began:
            told[part] = round(100 * (last - first) / ((ended - began) * 1000), 1)
    return told


def part_of_the_card(path):
    words = path.split("/")
    return " ".join(word for word in words if word.startswith(("card", "tile", "gt")) and word[-1].isdigit())


def battery(folder="/sys/class/power_supply"):
    watts = 0.0
    seen = False
    for one in glob.glob(f"{folder}/BAT*"):
        if (read(f"{one}/status") or "").strip() != "Discharging":
            continue
        power = number(f"{one}/power_now")
        if power is None:
            current = number(f"{one}/current_now")
            volts = number(f"{one}/voltage_now")
            if current is None or volts is None:
                continue
            power = current * volts / 1_000_000
        watts += abs(power) / 1_000_000
        seen = True
    return watts if seen else None


def look(found):
    seen = {}
    for pid, name in found.items():
        stat = after_the_name(read(f"/proc/{pid}/stat"))
        if stat is not None:
            seen[(pid, stat[19])] = {
                "name": name,
                "at": time.monotonic(),
                "cpu": int(stat[11]) + int(stat[12]),
                "waited": waited(pid),
                "threads": threads(pid),
                "card": card_clients(pid),
            }
    return seen


def compared(before, after, found):
    told, missing = [], []
    for one in gone(before, after):
        missing.append(f"{before[one]['name']} ended meanwhile")
    known = {pid for pid, _ in before}
    for pid in sorted(set(found) - known):
        missing.append(f"{found[pid]} was started meanwhile")
    if not before:
        missing.append("none of the programs ran")
    for (pid, begun), end in sorted(after.items(), key=lambda item: (item[1]["name"], item[0])):
        start = before.get((pid, begun))
        if start is None:
            missing.append(f"{end['name']} was started meanwhile")
            continue
        lasted = end["at"] - start["at"]
        if gone(start["threads"], end["threads"]):
            missing.append(f"a thread of {end['name']} ended meanwhile")
        if start["card"] is None or end["card"] is None:
            missing.append(f"what {end['name']} does with the card cannot be read")
        unknown = None in (start["waited"], end["waited"])
        told.append(
            {
                "name": end["name"],
                "pid": pid,
                "cpu_percent_of_one_core": round(
                    100 * (end["cpu"] - start["cpu"]) / TICKS / lasted, 2
                ),
                "main_thread_waits_for_a_cpu_percent": None
                if unknown
                else round((end["waited"] - start["waited"]) / 1e7 / lasted, 2),
                "waits_per_second": round(switched(start["threads"], end["threads"]) / lasted, 1),
            }
        )
    return told, missing


def on_the_card(before, after, seconds):
    start, end = together(before), together(after)
    busy, silent = card_busy(start, end, seconds)
    missing = []
    if silent:
        missing.append(f"{silent} connections to the card do not tell all they had it do")
    if silent := without_memory(end):
        missing.append(f"{silent} connections to the card do not tell how much memory they hold")
    if not incomplete(end) and gone(known(start), end or {}):
        missing.append("a connection to the card was closed meanwhile")
    if incomplete(start) or incomplete(end):
        missing.append("some open files could not be read; whether they lead to the card is not known")
    return {"percent": busy, "memory_mb": card_memory(end)}, missing


def measure(find, seconds, turn=None, edge=None):
    found = find()
    if edge is not None:
        edge("start")
    started = time.monotonic()
    start_machine, start = machine(), look(found)
    start_all, asked_all = everyone(), time.monotonic()
    watts, turns = [], 0
    while (passed := time.monotonic() - started) < seconds:
        if turn is not None and passed >= turns:
            turn()
            turns += 1
        if (now := battery()) is not None:
            watts.append(now)
        due = min(seconds, turns if turn is not None else passed + 1)
        time.sleep(max(0, started + due - time.monotonic()))
    end, end_machine = look(found), machine()
    took_all = time.monotonic() - asked_all
    took = time.monotonic() - started
    end_all = everyone()
    if edge is not None:
        edge("stop")
    told, missing = compared(start, end, find())
    card, unread = on_the_card(start, end, took)
    all_cards, untold = on_the_card(start_all, end_all, took_all)
    for one in told:
        rolled, status = (read(f"/proc/{one['pid']}/{name}") for name in ("smaps_rollup", "status"))
        one["memory"] = memory(rolled, status)
    whole = end_machine["all"] - start_machine["all"]
    idle = end_machine["idle"] - start_machine["idle"]
    return {
        "seconds": round(took, 1),
        "missing": missing + unread + [f"of all programs, {one}" for one in untold],
        "processes": told,
        "card": card,
        "card_percent_of_all_programs": all_cards["percent"],
        "machine": {
            "cpu_percent_of_all_cores": round(100 * (whole - idle) / max(whole, 1), 2),
            "card_asleep_percent": slept(start_machine["asleep"], end_machine["asleep"]),
            "battery_watts": round(sum(watts) / len(watts), 2) if watts else None,
        },
    }


def duration(text):
    seconds = float(text)
    if not math.isfinite(seconds) or not 1 <= seconds <= LONGEST:
        raise argparse.ArgumentTypeError(f"say 1 to {LONGEST} seconds, not {text}")
    return seconds


def main():
    parser = argparse.ArgumentParser(
        description="Reads how much processor, graphics card and memory a compositor uses. It changes nothing."
    )
    parser.add_argument("names", nargs="*", default=NAMES)
    parser.add_argument("--seconds", type=duration, default=30)
    parser.add_argument("--situation", default="")
    asked = parser.parse_args()
    names = asked.names or NAMES
    result = {"situation": asked.situation, **measure(lambda: processes(names), asked.seconds)}
    print(json.dumps(result, indent=1))


if __name__ == "__main__":
    main()
