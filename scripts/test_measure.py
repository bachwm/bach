import json
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import compare
import measure

CARD = "0000:00:02.0"


def client(at=0, **values):
    return {f"drm-{key.replace('_', '-')}": value for key, value in values.items()} | {"at": at}


def busy(before, after, seconds=1):
    after = {key: info | {"at": info["at"] or seconds} for key, info in after.items()}
    return measure.card_busy(before, after, seconds)


class Clock:
    def __init__(self, late=0):
        self.now, self.late = 100.0, late

    def monotonic(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds + self.late


class Battery(unittest.TestCase):
    def watts(self, **files):
        with tempfile.TemporaryDirectory() as folder:
            one = pathlib.Path(folder) / "BAT0"
            one.mkdir()
            for name, text in files.items():
                (one / name).write_text(f"{text}\n")
            return measure.battery(folder)

    def test_a_current_of_either_sign_is_what_the_laptop_uses(self):
        for sign in (1, -1):
            told = self.watts(status="Discharging", current_now=sign * 1_000_000, voltage_now=12_000_000)
            self.assertEqual(told, 12)
            self.assertEqual(self.watts(status="Discharging", power_now=sign * 9_000_000), 9)

    def test_a_laptop_on_the_charger_tells_nothing(self):
        self.assertIsNone(self.watts(status="Charging", power_now=9_000_000))
        self.assertIsNone(self.watts(status="Discharging"))


class Card(unittest.TestCase):
    def test_a_client_that_went_takes_none_of_the_others_work_with_it(self):
        before = {(CARD, "1"): client(engine_render="9000000000 ns"), (CARD, "2"): client(engine_render="100000000 ns")}
        after = {(CARD, "2"): client(engine_render="600000000 ns")}
        self.assertEqual(busy(before, after)[0], {f"{CARD} render": 50})
        self.assertEqual(measure.gone(before, after), [(CARD, "1")])

    def test_cycles_are_counted_against_the_clock_of_their_own_card(self):
        before = {
            ("a", "1"): client(cycles_rcs="100", total_cycles_rcs="1000"),
            ("b", "1"): client(cycles_rcs="100", total_cycles_rcs="50000"),
        }
        after = {
            ("a", "1"): client(cycles_rcs="350", total_cycles_rcs="2000"),
            ("a", "2"): client(cycles_rcs="250", total_cycles_rcs="2000"),
            ("b", "1"): client(cycles_rcs="100", total_cycles_rcs="90000"),
        }
        self.assertEqual(busy(before, after)[0], {"a rcs": 50, "b rcs": 0})

    def test_a_counter_that_went_back_is_no_negative_work(self):
        for key, clock in (("engine_render", {}), ("cycles_render", {"total_cycles_render": "9"})):
            before = {(CARD, "1"): client(**{key: "100000000"}, **clock)}
            clock = {name: "19" for name in clock}
            after = {(CARD, "1"): client(**{key: "99000000"}, **clock)}
            self.assertEqual(busy(before, after)[0], {f"{CARD} render": 0})

    def test_time_and_cycles_of_one_engine_count_once(self):
        before = {(CARD, "1"): client(engine_rcs="0 ns", cycles_rcs="0", total_cycles_rcs="1")}
        after = {
            (CARD, "1"): client(engine_rcs="500000000 ns", cycles_rcs="50", total_cycles_rcs="101")
        }
        self.assertEqual(busy(before, after)[0], {f"{CARD} rcs": 50})

    def test_a_connection_two_programs_share_counts_once(self):
        def seen(spent, at):
            one = {(CARD, "1"): client(at, engine_render=spent, resident_system0="8192 KiB")}
            return {(pid, "1"): {"card": dict(one)} for pid in (7, 8)}

        told, missing = measure.on_the_card(seen("0 ns", 0), seen("500000000 ns", 1), 1)
        self.assertEqual(told, {"percent": {f"{CARD} render": 50}, "memory_mb": {"system0": 8.4}})
        self.assertEqual(missing, [])

    def test_a_connection_that_tells_too_little_is_said(self):
        whole = "drm-driver: i915\ndrm-client-id: 4\ndrm-engine-render: 5 ns\ndrm-resident-system0: 1000 KiB\n"
        clients = measure.clients_in({"7 1": (whole, 5), "7 2": (whole, 5), "7 3": ("drm-driver: other\n", 5), "7 4": ("pos: 0\n", 5)})
        self.assertEqual(len(clients), 2)
        earlier = {key: info | {"at": 3} for key, info in clients.items()}
        self.assertEqual(measure.card_busy(earlier, clients, 2), ({"? render": 0}, 1))
        self.assertEqual(measure.without_memory(clients), 1)
        self.assertEqual(measure.card_memory(clients), {"system0": 1.0})
        nameless = measure.clients_in({"7 3": ("drm-driver: other\n", 0)})
        self.assertEqual(busy(nameless, nameless), (None, 1))
        self.assertEqual(measure.clients_in({"7 4": ("pos: 0\n", 5)}), {})

    def test_a_counter_without_a_beginning_is_said_and_not_guessed(self):
        flat = client(engine_render="5 ns")
        before = {(CARD, "1"): flat, (CARD, "2"): client(resident_system0="0")}
        after = {
            (CARD, "1"): flat,
            (CARD, "2"): client(engine_render="10000000000 ns", resident_system0="0"),
            ("other", "3"): client(cycles_rcs="50", total_cycles_rcs="100"),
        }
        self.assertEqual(busy(before, after), ({f"{CARD} render": 0}, 2))
        new = {(CARD, "1"): flat, (CARD, "4"): client(engine_render="250000000 ns")}
        self.assertEqual(busy(before, new), ({f"{CARD} render": 25}, 0))

    def test_an_engine_that_is_told_no_more_is_said(self):
        before = {(CARD, "1"): client(engine_render="5 ns", engine_copy="5 ns")}
        after = {(CARD, "1"): client(engine_render="5 ns")}
        self.assertEqual(busy(before, after), ({f"{CARD} render": 0}, 1))

    def scans(self, *scans):
        clock, seen = Clock(), []
        for start, texts, takes in scans:
            clock.now = start

            def read(path):
                clock.now += takes.get(path[-1], 0)
                return texts.get(path[-1])

            with (
                mock.patch.object(measure, "time", clock),
                mock.patch.object(measure, "read", read),
                mock.patch.object(measure.os, "listdir", lambda _: ["3", "4"]),
            ):
                seen.append(measure.card_clients(7))
        return seen

    def test_a_connection_that_could_not_be_read_at_first_is_not_taken_for_new(self):
        used = f"drm-pdev: {CARD}\ndrm-client-id: 1\ndrm-engine-render: 10000000000 ns\n"
        before, after = self.scans((100, {"4": "pos: 0\n"}, {}), (102, {"3": used, "4": "pos: 0\n"}, {}))
        self.assertEqual(measure.card_busy(before, after, 2), (None, 1))
        [other] = self.scans((100, {"3": "pos: 0\n", "4": "pos: 0\n"}, {}))
        start = {(7, "1"): {"card": None}, (8, "1"): {"card": other}}
        told, missing = measure.on_the_card(start, {(7, "1"): {"card": after}}, 2)
        self.assertIsNone(told["percent"])
        self.assertEqual(len(missing), 3)

    def test_a_file_that_was_closed_during_the_scan_leaves_the_card_unknown(self):
        nothing = {"3": "pos: 0\n", "4": "pos: 0\n"}
        before, after = self.scans((100, nothing, {}), (102, {"3": "pos: 0\n"}, {}))
        told, missing = measure.on_the_card({(7, "1"): {"card": before}}, {(7, "1"): {"card": after}}, 2)
        self.assertEqual(told, {"percent": None, "memory_mb": None})
        self.assertEqual(missing, ["some open files could not be read; whether they lead to the card is not known"])

    def test_a_program_whose_open_files_cannot_be_listed_at_the_end_closed_nothing_that_is_known(self):
        used = f"drm-pdev: {CARD}\ndrm-client-id: 1\ndrm-engine-render: 5 ns\ndrm-resident-system0: 9 KiB\n"
        [before] = self.scans((100, {"3": used, "4": "pos: 0\n"}, {}))
        told, missing = measure.on_the_card({(7, "1"): {"card": before}}, {(7, "1"): {"card": None}}, 2)
        self.assertEqual(told, {"percent": None, "memory_mb": None})
        self.assertEqual(missing, ["some open files could not be read; whether they lead to the card is not known"])

    def test_a_connection_that_cannot_be_read_at_the_end_leaves_the_card_unknown_and_is_not_said_to_be_closed(self):
        used = f"drm-pdev: {CARD}\ndrm-client-id: 1\ndrm-engine-render: 5 ns\ndrm-resident-system0: 9 KiB\n"
        before, after = self.scans((100, {"3": used, "4": "pos: 0\n"}, {}), (102, {"4": "pos: 0\n"}, {}))
        told, missing = measure.on_the_card({(7, "1"): {"card": before}}, {(7, "1"): {"card": after}}, 2)
        self.assertEqual(told, {"percent": None, "memory_mb": None})
        self.assertEqual(missing, ["some open files could not be read; whether they lead to the card is not known"])
        own = {"memory": {"own_mb": 1}, "cpu_percent_of_one_core": 1, "waits_per_second": 1}
        own |= {"main_thread_waits_for_a_cpu_percent": 1}
        machine = {"card_asleep_percent": {}, "battery_watts": None, "cpu_percent_of_all_cores": 1}
        seen = {"processes": [own], "card": told, "card_percent_of_all_programs": None}
        shown = compare.summed(seen | {"machine": machine, "seconds": 2})
        self.assertIsNone(shown["graphics card, % (all engines)"])
        self.assertIsNone(shown["picture memory, MB"])

    def test_a_connection_that_is_not_there_at_the_end_was_closed(self):
        used = f"drm-pdev: {CARD}\ndrm-client-id: 1\ndrm-engine-render: 5 ns\ndrm-resident-system0: 9 KiB\n"
        nothing = {"3": "pos: 0\n", "4": "pos: 0\n"}
        before, after = self.scans((100, {"3": used, "4": "pos: 0\n"}, {}), (102, nothing, {}))
        told, missing = measure.on_the_card({(7, "1"): {"card": before}}, {(7, "1"): {"card": after}}, 2)
        self.assertEqual(told, {"percent": {}, "memory_mb": {}})
        self.assertEqual(missing, ["a connection to the card was closed meanwhile"])

    def test_each_connection_has_the_time_of_its_own_read(self):
        def told(seconds):
            used = f"drm-pdev: {CARD}\ndrm-client-id: 1\ndrm-engine-render: {seconds}000000000 ns\n"
            return {"3": used, "4": "pos: 0\n"}

        before, after = self.scans((100, told(1), {"4": 0.1}), (102, told(3), {}))
        self.assertEqual(measure.card_busy(before, after, 2), ({f"{CARD} render": 100}, 0))

    def test_work_is_counted_over_the_time_between_its_own_two_looks(self):
        before = {(CARD, "1"): client(100.1, engine_render="0 ns")}
        after = {(CARD, "1"): client(102.0, engine_render="1900000000 ns")}
        self.assertEqual(measure.card_busy(before, after, 2.1), ({f"{CARD} render": 100}, 0))

    def test_the_sleep_of_the_card_is_counted_by_its_own_clock(self):
        told = measure.slept({"gt0": (10.0, 500), "gt1": (10.0, None)}, {"gt0": (11.2, 1700), "gt1": (11.2, 5)})
        self.assertEqual(told, {"gt0": 100})

    def test_a_file_that_closed_meanwhile_hides_no_card_work_of_all_programs(self):
        client = {"drm-client-id": "1", "at": 1.0}
        clients = {("?", "7 3"): {"at": 1.0, "unread": True}, ("0000", "1"): client}
        with mock.patch.object(measure, "card_clients", lambda _: clients):
            seen = measure.everyone()
        self.assertTrue(seen)
        self.assertFalse(measure.incomplete(measure.together(seen)))

    def test_what_cannot_be_read_is_not_zero(self):
        flat = {(CARD, "1"): client(engine_render="5 ns", resident_system0="0")}
        bare = {(CARD, "1"): client()}
        self.assertEqual(busy(flat, flat), ({f"{CARD} render": 0}, 0))
        self.assertEqual(busy({}, {}), ({}, 0))
        self.assertEqual(busy(bare, bare), (None, 1))
        self.assertEqual(measure.card_busy(None, None, 1), (None, 0))
        self.assertEqual(measure.card_memory(flat), {"system0": 0})
        self.assertEqual(measure.card_memory({}), {})
        self.assertIsNone(measure.card_memory(bare))
        self.assertIsNone(measure.card_memory(None))

    def test_each_kind_of_memory_is_told_by_itself(self):
        held = {(CARD, "1"): client(resident_system="16000 KiB", resident_vram0="2000 KiB")}
        self.assertEqual(measure.card_memory(held), {"system": 16.4, "vram0": 2.0})

    def test_each_part_of_the_card_has_a_name(self):
        for path, name in {
            "/sys/class/drm/card1/gt/gt0/rc6_residency_ms": "card1 gt0",
            "/sys/class/drm/card0/device/tile0/gt1/gtidle/idle_residency_ms": "card0 tile0 gt1",
        }.items():
            self.assertEqual(measure.part_of_the_card(path), name)


class Processes(unittest.TestCase):
    def one(self, **changed):
        return {"name": "bach-wm", "at": 0.0, "cpu": 0, "waited": 0, "threads": {}, "card": {}} | changed

    def test_a_thread_that_ended_takes_nothing_from_the_others(self):
        before = {(1, "5"): 1000, (2, "6"): 10}
        after = {(2, "6"): 30, (3, "9"): 7}
        self.assertEqual(measure.switched(before, after), 27)

    def test_a_program_that_was_replaced_is_said(self):
        old, new = self.one(), self.one(at=1.0)
        told, missing = measure.compared({(7, "1"): old}, {}, {8: "bach-wm"})
        self.assertEqual(told, [])
        self.assertEqual(missing, ["bach-wm ended meanwhile", "bach-wm was started meanwhile"])
        self.assertEqual(measure.compared({}, {}, {})[1], ["none of the programs ran"])
        told, missing = measure.compared({(7, "1"): old}, {(7, "1"): new}, {7: "bach-wm"})
        self.assertEqual((len(told), missing), (1, []))

    def test_the_time_a_program_waited_for_a_processor_is_a_share_of_the_sample(self):
        for before, after, wanted in ((1_000_000_000, 1_500_000_000, 25.0), (None, 5, None)):
            old, new = self.one(waited=before), self.one(at=2.0, waited=after)
            told, _ = measure.compared({(7, "1"): old}, {(7, "1"): new}, {7: "bach-wm"})
            self.assertEqual(told[0]["main_thread_waits_for_a_cpu_percent"], wanted)

    def test_only_the_sample_lies_between_the_edges(self):
        steps = []

        def find():
            steps.append("find")
            return {}

        still = {"all": 0, "idle": 0, "asleep": {}}
        for late, took in ((0, 2.5), (0.065, 2.6)):
            steps.clear()
            with (
                mock.patch.object(measure, "time", Clock(late)),
                mock.patch.object(measure, "machine", lambda: still),
                mock.patch.object(measure, "battery", lambda: None),
            ):
                seen = measure.measure(find, 2.5, lambda: steps.append("turn"), steps.append)
            self.assertEqual(steps, ["find", "start", "turn", "turn", "turn", "stop", "find"])
            self.assertEqual(seen["seconds"], took)
            self.assertIsNone(compare.summed(seen)["graphics card, % (all engines)"])

    def test_memory_that_cannot_be_read_is_not_zero(self):
        told = measure.memory(None, "VmRSS:\t100000 kB\n")
        self.assertEqual(told, {"own_mb": None, "with_its_share_mb": None, "resident_mb": 102.4})
        told = measure.memory("Pss: 10 kB\nPrivate_Clean: 500 kB\nPrivate_Dirty: 500 kB\n", None)
        self.assertEqual(told["own_mb"], 1.0)


class Compared(unittest.TestCase):
    def seen(self, busy=None, held=None, **changed):
        one = {"cpu_percent_of_one_core": 1.0, "waits_per_second": 2.0, "main_thread_waits_for_a_cpu_percent": 4.0, "memory": {"own_mb": 3.0}}
        card = {"percent": busy, "memory_mb": held}
        machine = {"card_asleep_percent": {"card1 gt0": 1, "card1 gt1": 99}, "battery_watts": None, "cpu_percent_of_all_cores": 5.0}
        return {"seconds": 10.0, "missing": [], "processes": [one, one | changed], "card": card, "card_percent_of_all_programs": busy, "machine": machine}

    def test_one_unknown_part_makes_the_sum_unknown(self):
        self.assertEqual(compare.summed(self.seen())["own memory, MB"], 6)
        told = compare.summed(self.seen(memory={"own_mb": None}))
        self.assertIsNone(told["own memory, MB"])
        self.assertIsNone(told["graphics card, % (all engines)"])
        self.assertIsNone(told["picture memory, MB"])
        told_all = compare.summed(self.seen(busy={"a": 1, "b": 2}, held={"vram0": 4}))
        self.assertEqual(told_all["graphics card, % (all engines)"], 3)
        self.assertEqual(told_all["picture memory in vram0, MB"], 4)
        self.assertEqual((told["card1 gt0 asleep, %"], told["card1 gt1 asleep, %"]), (1, 99))

    def test_an_app_that_ends_by_itself_fails_the_situation(self):
        app = compare.App("the terminal", sys.executable, "-c", "import sys; sys.exit('no screen')")
        app.child.wait()
        with self.assertRaisesRegex(compare.Failed, "the terminal ended by itself .1.: no screen"):
            app.runs()
        app.ends()
        self.assertEqual(compare.summed({"failed": "x"}), {"measured for, s": "failed"})

    def test_an_app_that_tells_nothing_or_cannot_start_fails_the_situation(self):
        names = ("seconds", "asked", "usual_wait_ms", "longest_wait_ms", "late_waits", "size")
        words = f"import json; print(json.dumps(dict.fromkeys({names}, 'n/a')))"
        bytes_ = "import sys; sys.stdout.buffer.write(bytes([255, 254]))"
        for said in ("", "print('[]')", "print('{}')", words, bytes_):
            app = compare.App(compare.MOVING, sys.executable, "-c", said)
            with self.assertRaisesRegex(compare.Failed, "did not say how it was asked"):
                app.paces()
            app.ends()
        with tempfile.NamedTemporaryFile() as file:
            with self.assertRaisesRegex(compare.Failed, "a window cannot be started"):
                compare.App("a window", file.name)

    def test_a_situation_that_fails_does_not_stop_the_next(self):
        def lost():
            return compare.App("a window", "/nowhere/at/all")

        def waits():
            return compare.App("a window", sys.executable, "-c", "input()")

        with (
            mock.patch.dict(compare.SITUATIONS, {"at rest": ([waits, lost], None), "a small part moves": ([waits], None)}),
            mock.patch.object(compare, "SETTLES", 0),
            mock.patch.object(measure, "measure", lambda *_: {"seconds": 2}),
        ):
            self.assertIn("cannot be started", compare.plays("at rest", 1, 2)["failed"])
            self.assertEqual(compare.plays("a small part moves", 1, 2), {"seconds": 2})

    def test_what_bach_counts_is_read_from_its_status(self):
        status = (
            "  connector 77 on CRTC 40: 3840x2160, place 2, 12 frames, 3 app pictures\n"
            "smoothness:\n"
            "  place 2: 7 of 600 refreshes without a new picture\n"
            "  place 2: 12 frames drawn, as much as 1.00 whole ones, 9 % of the screen in each on average\n"
            "  work of 8 ms or longer: while showing a frame 3 times, 21 ms at the longest; "
            "while serving Wayland clients 1 times, 9 ms at the longest\n"
        )
        wanted = {
            "screen 2 (3840x2160), refreshes": 600,
            "screen 2 (3840x2160), missed": 7,
            "8 ms or longer while showing a frame": 3,
            "8 ms or longer while serving Wayland clients": 1,
        }
        self.assertEqual(compare.counted(status), wanted)
        self.assertEqual(compare.counted("work of 8 ms or longer: none"), {})

    def test_what_the_test_app_says_must_be_numbers(self):
        said = {"seconds": 2.0, "asked": 0, "usual_wait_ms": None, "longest_wait_ms": 2000.0, "late_waits": None, "size": "8x6"}
        self.assertTrue(compare.are_paces(said))
        for name, wrong in (("seconds", 0), ("asked", None), ("asked", True), ("seconds", float("nan")), ("size", 7)):
            self.assertFalse(compare.are_paces(said | {name: wrong}))

    def test_a_file_of_an_older_form_is_refused(self):
        with tempfile.NamedTemporaryFile("w") as file:
            json.dump({"format": compare.FORMAT - 1, "situations": {}}, file)
            file.flush()
            with self.assertRaisesRegex(SystemExit, "another version"):
                compare.show([file.name])

    def test_a_silly_duration_is_refused(self):
        self.assertEqual(measure.duration("60"), 60)
        for wrong in ("0", "-1", "inf", "nan", "3601"):
            with self.assertRaises(measure.argparse.ArgumentTypeError):
                measure.duration(wrong)
        with self.assertRaises(measure.argparse.ArgumentTypeError):
            compare.duration("1")


if __name__ == "__main__":
    unittest.main()
