"""Exercise month/week transitions and shifted keys through the real Unix PTY."""

from pathlib import Path
import tempfile

from terminal_smoke import Terminal


def main():
    binary = (Path(__file__).resolve().parents[1] / "target/debug/callen").resolve()
    with tempfile.TemporaryDirectory(prefix="callen-month-") as temporary:
        root = Path(temporary)
        terminal = Terminal(binary, root)
        try:
            # May 31 -> June 30 (clamped) -> July 7 -> June 30 -> May 30 -> May 31.
            terminal.send(b"g2026-05-31\rM]JK[l")
            terminal.resize(44, 20)
            terminal.resize(140, 45)
            terminal.send(b"aaMonth block\r")
            assert not list((root / "events").glob("*.md")), "month creation wrote before save"
            terminal.send(b":w\r")
            event = root / "events/Month block.md"
            terminal.wait_for(event.exists, "month drill-down creation")
            assert "date: 2026-05-31" in event.read_text()
            original = event.read_bytes()

            # Month selects dates, so destructive event keys must not target a
            # hidden time cursor. O restores the detailed week for editing.
            terminal.send(b"Mdq :w\r")
            assert event.read_bytes() == original
            terminal.send(b"OmJm:w\r")
            terminal.wait_for(lambda: "date: 2026-06-07" in event.read_text(), "shift-J move preview")
            terminal.send(b"u:w\r")
            terminal.wait_for(lambda: event.read_bytes() == original, "exact week-move undo")

            terminal.send(b"Mg2026-05-31\rtaMonth task\t\t\x151h\rA]")
            terminal.send(b"\r:w\r")
            linked = root / "events/Month task.md"
            terminal.wait_for(linked.exists, "task preview opens week from month")
            assert "date: 2026-06-07" in linked.read_text()
            assert "task: ../tasks/Month task.md" in linked.read_text()
            assert (root / "tasks/Month task.md").exists()
            terminal.send(b"M?jj")
            terminal.send(b"\x1b")
            terminal.send(b"W")
            terminal.quit(b"ZZ")
        finally:
            terminal.close()

        saved = {path: path.read_bytes() for path in root.rglob("*.md")}
        terminal = Terminal(binary, root)
        try:
            terminal.send(b"MJKaaDiscard month\r")
            terminal.quit(b"ZQ")
        finally:
            terminal.close()
        assert saved == {path: path.read_bytes() for path in root.rglob("*.md")}
    print("PTY month passed: paging/clamping, J/K, drill-down, safe date selection, move/undo, carrying, resize, save/discard")


if __name__ == "__main__":
    main()
