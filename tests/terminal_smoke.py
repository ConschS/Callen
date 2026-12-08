"""Exercise the compiled app in a real Unix PTY, using only Python's stdlib.

Run after cargo build: python tests/terminal_smoke.py
"""

import errno
import fcntl
import os
from pathlib import Path
import pty
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time


class Terminal:
    def __init__(self, binary, root):
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.environ["TERM"] = "xterm-256color"
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", 28, 120, 0, 0))
            os.execv(binary, [str(binary), "--data-dir", str(root)])
        self.output = bytearray()
        self.exited = False
        self.wait_for(lambda: b"\x1b[?1049h" in self.output, "alternate screen startup")

    def read(self, timeout=0.05):
        if select.select([self.fd], [], [], timeout)[0]:
            try:
                self.output.extend(os.read(self.fd, 65536))
            except OSError as error:
                if error.errno != errno.EIO:
                    raise

    def wait_for(self, predicate, label):
        deadline = time.monotonic() + 5
        while not predicate():
            assert time.monotonic() < deadline, f"Timed out: {label}\n{self.output[-3000:].decode(errors='replace')}"
            self.read()
            child, status = os.waitpid(self.pid, os.WNOHANG)
            if child:
                self.exited = True
                raise AssertionError(f"App exited during {label}: {status}")

    def send(self, keys):
        os.write(self.fd, keys)
        # Drain terminal output so the child never blocks on a full PTY buffer.
        deadline = time.monotonic() + 0.15
        while time.monotonic() < deadline:
            self.read(0.02)

    def resize(self, width, height):
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
        os.kill(self.pid, signal.SIGWINCH)
        # A single read may return old output immediately, leaving the resize
        # redraw in flight when the next resize or key sequence is sent.
        # Drain it just as send() drains ordinary interactive redraws.
        self.send(b"")

    def quit(self, keys=b"ZZ"):
        self.send(keys)
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            child, status = os.waitpid(self.pid, os.WNOHANG)
            if child:
                self.exited = True
                assert os.waitstatus_to_exitcode(status) == 0, self.output.decode(errors="replace")
                assert b"\x1b[?1049l" in self.output, "alternate screen was not restored"
                assert termios.tcgetattr(self.fd)[3] & termios.ICANON, "raw mode was not restored"
                return
            self.read()
        raise AssertionError("App did not quit")

    def close(self):
        if not self.exited:
            os.kill(self.pid, signal.SIGTERM)
            os.waitpid(self.pid, 0)
        os.close(self.fd)


def main():
    binary = (Path(__file__).resolve().parents[1] / "target/debug/callen").resolve()
    assert binary.is_file(), "Run cargo build first"
    with tempfile.TemporaryDirectory(prefix="callen-terminal-") as temporary:
        root = Path(temporary)
        editor = root / "editor.py"
        editor.write_text(
            "import pathlib, sys\n"
            "sys.stdout.write('\\x1b[6 q'); sys.stdout.flush()\n"
            "path = pathlib.Path(sys.argv[1])\n"
            "text = path.read_text()\n"
            "assert 'task: Terminal task' in text\n"
            "assert '../tasks/' not in text\n"
            "path.write_text(text.replace('title: Terminal task', 'title: Edited task'))\n"
            "pathlib.Path(sys.argv[0]).with_suffix('.done').write_text('finished')\n"
        )
        terminal = Terminal(binary, root)
        try:
            terminal.send(b"taTerminal task\t\t\x151h 30m\r")
            assert not list((root / "tasks").glob("*.md")), "task saved before :w"
            terminal.send(b"A hha\r")
            assert not list((root / "events").glob("*.md")), "event saved before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: len(list((root / "tasks").glob("*.md"))) == 1, "task save")
            task = next((root / "tasks").glob("*.md"))
            assert task.name == "Terminal task.md", "task filename did not use its title"
            assert "minutes: 90" in task.read_text()
            terminal.wait_for(lambda: len(list((root / "events").glob("*.md"))) == 1, "linked event creation")
            event = next((root / "events").glob("*.md"))
            assert event.name == "Terminal task.md", "event filename did not use its title"
            original = event.read_bytes()
            assert f"task: ../tasks/{task.name}" in original.decode()
            assert "start: 07:00" in original.decode() or "start: '07:00'" in original.decode()
            assert "end: 08:00" in original.decode() or "end: '08:00'" in original.decode()
            terminal.send(b"e l ")
            assert event.read_bytes() == original, "end jump/stretch wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: "08:15" in event.read_text(), "e selects the end for stretching")
            terminal.send(b"u:w\r")
            terminal.wait_for(lambda: event.read_bytes() == original, "exact end stretch undo")
            terminal.send(b"b")
            terminal.send(b"eb h")
            assert event.read_bytes() == original, "stretch wrote before :w"
            terminal.send(b"\x1b")
            terminal.send(b":w\r")
            terminal.wait_for(lambda: event.read_bytes() != original, "stretch save")
            assert "06:45" in event.read_text()
            terminal.send(b"u")
            assert event.read_bytes() != original, "undo wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: event.read_bytes() == original, "byte-exact stretch undo")
            terminal.send(f":set editor {sys.executable} {editor}\r".encode())
            assert not (root / "config.yaml").exists(), "editor setting saved before :w"
            before_editor = len(terminal.output)
            terminal.send(b"lo")
            terminal.wait_for(lambda: editor.with_suffix('.done').exists(), "external editor completion")
            terminal.wait_for(
                lambda: terminal.output[before_editor:].rfind(b"\x1b[0 q")
                > terminal.output[before_editor:].rfind(b"\x1b[6 q") >= 0,
                "cursor shape restored after external editor",
            )
            assert event.read_bytes() == original, "editor wrote the real record before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: (root / "config.yaml").is_file(), "saved editor command")
            terminal.wait_for(lambda: "Edited task" in event.read_text(), "external editor")
            assert f"task: ../tasks/{task.name}" in event.read_text(), "editor lost the stable task link"
            terminal.send(b"u")
            terminal.send(b":w\r")
            terminal.wait_for(lambda: event.read_bytes() == original, "editor undo after terminal resume")
            terminal.resize(44, 20)
            terminal.send(b"/Terminal\r")
            terminal.resize(30, 12)
            terminal.send(b"\x1b")
            terminal.resize(140, 45)
            terminal.send(b"d")
            assert event.exists(), "deletion wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: not event.exists(), "event deletion")
            terminal.send(b"u")
            assert not event.exists(), "deletion undo wrote before :w or ZZ"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: event.exists(), "saved deletion undo")
            terminal.send(b"\x12")
            assert event.exists(), "redo wrote before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: not event.exists(), "Ctrl-R redoes deletion across save")
            terminal.send(b"u")
            terminal.quit()
            assert event.exists() and event.read_bytes() == original, "ZZ did not save deletion undo"
        finally:
            terminal.close()

        check = subprocess.run([binary, "--data-dir", root, "--check"], capture_output=True, text=True, check=True)
        assert "1 events, 1 tasks" in check.stdout
        saved = {path: path.read_bytes() for path in [event, task, root / "config.yaml"]}
        for quit_keys in [b"ZQ", b"QQ"]:
            terminal = Terminal(binary, root)
            try:
                terminal.send(b"dtaUnsaved task\rtaaUnsaved event\r:set editor vi\r")
                terminal.quit(quit_keys)
            finally:
                terminal.close()
            assert all(path.read_bytes() == content for path, content in saved.items()), f"{quit_keys!r} changed saved files"
            assert len(list((root / "events").glob("*.md"))) == 1, f"{quit_keys!r} saved a new event"
            assert len(list((root / "tasks").glob("*.md"))) == 1, f"{quit_keys!r} saved a new task"
        terminal = Terminal(binary, root)
        try:
            terminal.send(b"aaInterrupted event\r?a")
            terminal.quit(b"\x03")
        finally:
            terminal.close()
        assert all(path.read_bytes() == content for path, content in saved.items())
        assert len(list((root / "events").glob("*.md"))) == 1, "Ctrl-C saved a pending event"
    print("PTY smoke passed: :w, ZZ, ZQ, QQ, pending edits, carry, b/e block edges, stretch, undo/redo, editor, resize, search, persistence, terminal restoration")


if __name__ == "__main__":
    main()
