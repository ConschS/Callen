"""Exercise nested task creation, scheduling, completion and persistence in a PTY."""

from pathlib import Path
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
from terminal_smoke import Terminal


def main():
    binary = (Path(__file__).resolve().parents[1] / "target/debug/callen").resolve()
    assert binary.is_file(), "Run cargo build first"
    with tempfile.TemporaryDirectory(prefix="callen-subtasks-") as temporary:
        root = Path(temporary)
        group = root / "tasks/Launch.md"
        task = root / "tasks/Write.md"
        event = root / "events/Write.md"
        terminal = Terminal(binary, root)
        try:
            terminal.send(b"taLaunch\t\t\t\t\x15group\r")
            terminal.send(b"sWrite\t\t\x152h\r")
            assert not group.exists() and not task.exists(), "creation saved before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: task.exists(), "saving group and subtask")
            assert "kind: group" in group.read_text()
            assert "minutes:" not in group.read_text(), "group stored a duplicate estimate"
            assert "parent: ./Launch.md" in task.read_text()
            assert "deadline:" not in task.read_text(), "child did not inherit its deadline"
            assert "minutes: 120" in task.read_text()
            original_task = task.read_bytes()
            terminal.send(b"A\r:w\r")
            terminal.wait_for(lambda: event.exists(), "scheduling selected subtask")
            assert "task: ../tasks/Write.md" in event.read_text()
            original_event = event.read_bytes()
            terminal.send(b"tx")
            assert task.read_bytes() == original_task, "completion saved before :w"
            terminal.send(b":w\r")
            terminal.wait_for(lambda: "completed: true" in task.read_text(), "saving completion")
            completed_task = task.read_bytes()
            assert event.read_bytes() == original_event, "completion changed scheduled blocks"
            terminal.send(b":set show-completed true\rGx:w\r")
            terminal.wait_for(lambda: "completed:" not in task.read_text(), "reopening completed subtask")
            terminal.send(b"u:w\r")
            terminal.wait_for(lambda: task.read_bytes() == completed_task, "exact completion undo")
            terminal.resize(44, 20)
            terminal.send(b"gghll")
            terminal.resize(140, 45)
            terminal.quit()
        finally:
            terminal.close()

        check = subprocess.run([binary, "--data-dir", root, "--check"], capture_output=True, text=True, check=True)
        assert "1 events, 2 tasks" in check.stdout
        saved = {path: path.read_bytes() for path in [group, task, event, root / "config.yaml"]}
        terminal = Terminal(binary, root)
        try:
            terminal.send(b"tlGx:set show-completed false\r")
            terminal.quit(b"ZQ")
        finally:
            terminal.close()
        assert all(path.read_bytes() == content for path, content in saved.items()), "ZQ saved pending task changes"
        terminal = Terminal(binary, root)
        try:
            terminal.send(b"tlGx")
            terminal.quit()
        finally:
            terminal.close()
        assert "completed:" not in task.read_text(), "ZZ did not save reopening"
        assert event.read_bytes() == original_event
        original_group = group.read_bytes()
        original_task = task.read_bytes()
        terminal = Terminal(binary, root)
        try:
            # Startup is collapsed: a single D removes the whole project.
            terminal.send(b"tD:w\r")
            terminal.wait_for(lambda: not group.exists() and not task.exists(), "recursive project deletion")
            assert event.read_bytes() == original_event
            terminal.send(b"u:w\r")
            terminal.wait_for(lambda: group.exists() and task.exists(), "single subtree undo")
            assert group.read_bytes() == original_group
            assert task.read_bytes() == original_task
            terminal.quit()
        finally:
            terminal.close()
    print("PTY subtasks passed: group/child creation, inherited deadline, direct scheduling, completion/reopen, exact undo, save/discard, restart, tree navigation, resize, terminal restoration")


if __name__ == "__main__":
    main()
