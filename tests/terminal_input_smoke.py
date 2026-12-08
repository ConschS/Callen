"""Exercise Vim text editing and event color choice through a real Unix PTY.

Run after cargo build: python tests/terminal_input_smoke.py
"""

from pathlib import Path
import re
import tempfile

from terminal_smoke import Terminal


def assert_cursor(terminal, expected):
    # DECSCUSR is emitted by the executable; buffer tests cannot test its shape.
    shapes = re.findall(rb"\x1b\[([0-6]) q", terminal.output)
    assert shapes and shapes[-1] == str(expected).encode(), f"Wrong cursor shape: {shapes[-5:]}"


def main():
    binary = (Path(__file__).resolve().parents[1] / "target/debug/callen").resolve()
    with tempfile.TemporaryDirectory(prefix="callen-input-") as temporary:
        root = Path(temporary)
        terminal = Terminal(binary, root)
        try:
            # An empty field must have the same mode-shaped cursor as text.
            terminal.send(b"aa")
            assert_cursor(terminal, 6)  # Insert: beam.
            terminal.send(b"\x1b")
            assert_cursor(terminal, 2)  # Normal: block, with no text to reverse.
            terminal.send(b"r")
            assert_cursor(terminal, 4)  # Replace: underline.
            terminal.send(b"\x1b")
            assert_cursor(terminal, 2)
            terminal.send(b"iabc")
            assert_cursor(terminal, 6)
            terminal.send(b"\x1b")
            terminal.send(b"dd")
            assert_cursor(terminal, 2)  # Deleting the last text keeps the block.
            terminal.send(b"\t" * 4)  # The screenshot's empty Description field.
            terminal.resize(44, 20)
            assert_cursor(terminal, 2)
            terminal.send(b"i")
            assert_cursor(terminal, 6)
            terminal.send(b"\x1b")
            assert_cursor(terminal, 2)
            terminal.send(b"\x1b")
            assert_cursor(terminal, 0)  # Restore the user's default outside input.
            terminal.resize(120, 28)

            # Build backwards from the selected cell, before opening details.
            terminal.send(b"ahhaRoutine event")
            terminal.send(b"\x1b")  # Insert -> Normal, not cancellation.
            terminal.send(b"0diwiSpecial")
            terminal.send(b"\x1b")
            terminal.send(b"A!")
            terminal.send(b"\x1b")
            terminal.send(b"\t" * 4)  # Description, still Normal.
            terminal.send(b"iNotes (draft)")
            terminal.send(b"\x1b")
            terminal.send(b"0ci(confirmed")
            terminal.send(b"\x1b")
            terminal.send(b"\t" * 3)  # Color field.
            terminal.resize(44, 20)
            terminal.send(b"cc10\r")
            terminal.wait_for(lambda: b"Color must be" in terminal.output, "invalid color stays editable")
            assert not list((root / "events").glob("*.md"))
            terminal.send(b"\x152\r")  # Ctrl-U, 2, Enter.
            assert not list((root / "events").glob("*.md")), "Enter saved before :w"
            terminal.send(b":w\r")
            event = root / "events/Special event!.md"
            terminal.wait_for(event.exists, "modal event title and color save")
            assert "color: 2" in event.read_text()
            assert "06:30" in event.read_text() and "07:15" in event.read_text()
            assert "Notes (confirmed)" in event.read_text()
            original = event.read_bytes()

            terminal.resize(120, 28)
            terminal.send(b"taDraft task")
            terminal.send(b"\x1b")
            terminal.send(b"0ciwFinal")
            terminal.send(b"\x1b")
            terminal.send(b"A!\r:w\r")
            task = root / "tasks/Final task!.md"
            terminal.wait_for(task.exists, "modal task editing")
            terminal.send(b"t:set editor nvmi")
            terminal.send(b"\x1b")
            terminal.send(b"bciwnvim\r:w\r")
            terminal.wait_for(lambda: "editor: nvim" in (root / "config.yaml").read_text(), "modal command editing")
            terminal.send(b"/Specail")
            terminal.send(b"\x1b")
            terminal.send(b"0ciwSpecial\r")
            assert event.read_bytes() == original

            # Cancelling a text prompt must not submit or alter the event.
            terminal.send(b"aaDiscard me")
            terminal.send(b"\x1b")
            terminal.send(b"\x1b")
            terminal.quit(b"ZZ")
            assert_cursor(terminal, 0)
            assert event.read_bytes() == original
            assert len(list((root / "events").glob("*.md"))) == 1
        finally:
            terminal.close()

        terminal = Terminal(binary, root)
        try:
            terminal.send(b"/")
            assert_cursor(terminal, 6)
            terminal.send(b"\x1b")
            assert_cursor(terminal, 2)
            terminal.quit(b"\x03")  # Quit directly from an empty Normal prompt.
            assert_cursor(terminal, 0)
        finally:
            terminal.close()
    print("PTY input passed: Vim objects in event/task/command/search editing, diw/ciw/ci(, Escape modes, empty-field cursor shapes/restoration, color validation/swatches/save, resize, discard")


if __name__ == "__main__":
    main()
