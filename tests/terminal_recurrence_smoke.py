"""Exercise moving and series workflows in the actual Unix terminal executable."""

import datetime
from pathlib import Path
import subprocess
import sys
import tempfile

from terminal_smoke import Terminal


def root_schedule(raw):
    fields = ("date: ", "start: ", "end: ", "repeat: ", "repeat_end: ", "rrule: ")
    return tuple(line for line in raw.decode().splitlines() if line.startswith(fields))


def main():
    binary = (Path(__file__).resolve().parents[1] / "target/debug/callen").resolve()
    with tempfile.TemporaryDirectory(prefix="callen-recurrence-") as temporary:
        root = Path(temporary)
        terminal = Terminal(binary, root)
        try:
            terminal.send(b"aaRoutine\t\t\t\t\tweekly\t3 times\r")
            assert not list((root / "events").glob("*.md")), "creation wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: len(list((root / "events").glob("*.md"))) == 1, "series creation")
            event = next((root / "events").glob("*.md"))
            assert event.name == "Routine.md", "series filename did not use its title"
            original = event.read_bytes()
            assert "repeat: weekly" in original.decode()
            assert "repeat_end: 3 times" in original.decode()
            assert "FREQ=" not in original.decode()
            assert "timezone:" not in original.decode()
            first = datetime.date.fromisoformat(next(line[6:] for line in original.decode().splitlines() if line.startswith("date: ")))
            terminal.send(b"]mljm")
            assert event.read_bytes() == original, "move wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: event.read_bytes() != original, "m confirms movement")
            moved = event.read_bytes()
            assert root_schedule(moved) == root_schedule(original), "movement changed the root schedule"
            assert "overrides:" in moved.decode()
            assert str(first + datetime.timedelta(days=7)) in moved.decode()
            assert f"date: {first + datetime.timedelta(days=8)}" in moved.decode()
            assert "07:15" in moved.decode() and "07:30" in moved.decode()
            assert len(list((root / "events").glob("*.md"))) == 1, "move created an instance file"
            terminal.send(b"d")
            assert event.read_bytes() == moved, "skip wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: "skips:" in event.read_text(), "single occurrence deletion")
            assert str(first + datetime.timedelta(days=7)) in event.read_text()
            assert "overrides:" not in event.read_text(), "deleting an exception retained its replacement"
            assert root_schedule(event.read_bytes()) == root_schedule(original)
            assert len(list((root / "events").glob("*.md"))) == 1, "skip deleted or multiplied the series"
            terminal.send(b"u:w\r")
            terminal.wait_for(lambda: event.read_bytes() == moved, "exact skip undo")
            terminal.send(b" l ")
            assert event.read_bytes() == moved, "stretch wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: "07:45" in event.read_text(), "Space confirms occurrence stretching")
            assert root_schedule(event.read_bytes()) == root_schedule(original), "stretch changed the root schedule"
            terminal.send(b"u:w\r")
            terminal.wait_for(lambda: event.read_bytes() == moved, "exact occurrence stretch undo")
            terminal.send(b"hmh\r:w\r")
            terminal.wait_for(lambda: event.read_bytes() != moved, "Enter confirms movement")
            assert root_schedule(event.read_bytes()) == root_schedule(original)
            terminal.send(b"u:w\r")
            terminal.wait_for(lambda: event.read_bytes() == moved, "exact move undo")
            terminal.resize(44, 20)
            terminal.resize(140, 45)
            terminal.quit(b"ZZ")
        finally:
            terminal.close()

        check = subprocess.run([binary, "--data-dir", root, "--check"], check=True, capture_output=True, text=True)
        assert "1 events, 0 tasks" in check.stdout
        terminal = Terminal(binary, root)
        try:
            terminal.send(b"wd")
            terminal.quit(b"ZQ")
        finally:
            terminal.close()
        assert event.read_bytes() == moved, "ZQ persisted a skip"
        terminal = Terminal(binary, root)
        try:
            terminal.send(b"wd")
            terminal.quit(b"ZZ")
        finally:
            terminal.close()
        assert "skips:" in event.read_text(), "ZZ did not persist a skip"
        assert root_schedule(event.read_bytes()) == root_schedule(original)
    print("PTY recurrence passed: friendly creation, occurrence m/Enter movement, skips, stretching, unchanged root schedule, exact undo, restart, resize, :w, ZZ, ZQ")


if __name__ == "__main__":
    main()
