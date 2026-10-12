"""Exercise moving and series workflows in the actual Unix terminal executable."""

import datetime
from pathlib import Path
import subprocess
import sys
import tempfile

from terminal_smoke import Terminal


def main():
    binary = (Path(__file__).resolve().parents[1] / "target/debug/callen").resolve()
    with tempfile.TemporaryDirectory(prefix="callen-recurrence-") as temporary:
        root = Path(temporary)
        (root / "config.yaml").write_text("timezone: UTC\n")
        terminal = Terminal(binary, root)
        try:
            terminal.send(b"aaRoutine\t\t\t\t\tweekly\t3 times\r")
            assert not list((root / "events").glob("*.md")), "creation wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: len(list((root / "events").glob("*.md"))) == 1, "series creation")
            event = next((root / "events").glob("*.md"))
            assert event.name == "Routine.md", "series filename did not use its title"
            original = event.read_bytes()
            assert "rrule: FREQ=WEEKLY;INTERVAL=1;COUNT=3" in original.decode()
            assert "timezone: UTC" in original.decode()
            first = datetime.date.fromisoformat(next(line[6:] for line in original.decode().splitlines() if line.startswith("date: ")))
            terminal.send(b"]mljm")
            assert event.read_bytes() == original, "move wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: event.read_bytes() != original, "m confirms movement")
            moved = event.read_bytes()
            assert f"date: {first + datetime.timedelta(days=1)}" in moved.decode()
            assert "07:15" in moved.decode() and "07:30" in moved.decode()
            assert len(list((root / "events").glob("*.md"))) == 1, "move created an instance file"
            terminal.send(b"d")
            assert event.read_bytes() == moved, "skip wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: "skips:" in event.read_text(), "single occurrence deletion")
            assert str(first + datetime.timedelta(days=8)) in event.read_text()
            assert len(list((root / "events").glob("*.md"))) == 1, "skip deleted or multiplied the series"
            terminal.send(b"u:w\r")
            terminal.wait_for(lambda: event.read_bytes() == moved, "exact skip undo")
            terminal.send(b" l ")
            assert event.read_bytes() == moved, "stretch wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: "07:45" in event.read_text(), "Space confirms series stretching")
            terminal.send(b"u:w\r")
            terminal.wait_for(lambda: event.read_bytes() == moved, "exact series stretch undo")
            terminal.send(b"hmh\r:w\r")
            terminal.wait_for(lambda: event.read_bytes() != moved, "Enter confirms movement")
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
    print("PTY recurrence passed: friendly creation, m/Enter movement, occurrence skips, series stretching, exact undo, restart, resize, :w, ZZ, ZQ")


if __name__ == "__main__":
    main()
