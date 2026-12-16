"""Run Board regressions in scratch homes. Tested on X11 via GNOME XWayland."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def run_script(case, home, out, receiver=None):
    args = ["timeout", "60", "target/debug/quickt", "--script",
            f"tests/scripts/{case}.qts", "--out", str(out)]
    with subprocess.Popen(args, env={**os.environ, "QUICKT_HOME": str(home)},
                          text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as app:
        read_while_open = False
        success = False
        for line in app.stdout:
            print(line, end="", flush=True)
            if receiver and line.strip() == "# clipboard-ready":
                subprocess.run(receiver, check=True)
                assert app.poll() is None, "source closed before the first clipboard read"
                read_while_open = True
            if line.strip() == "RESULT 0 failure(s)":
                success = True
        assert app.wait() == 0 and success, case
    if receiver:
        assert read_while_open, "clipboard-ready marker not found"
        subprocess.run(receiver, check=True)


def main():
    root = Path(tempfile.mkdtemp(prefix="quickt-board-library-"))
    print(f"Board verification artifacts: {root}", flush=True)
    fixture = Path("tests/fixtures/board-library")

    def seed(home):
        refs = home / "data/refs"
        refs.mkdir(parents=True)
        (home / "config").mkdir()
        (home / "config/config.toml").write_text("[knowledge]\nupdate_interval_days = 0\n")
        for filename in ("board.json", "prompt.json"):
            shutil.copyfile(fixture / filename, home / "data" / filename)
        shutil.copyfile(fixture / "legacy.png", refs / "legacy.png")

    copy_home = root / "copy-home"
    seed(copy_home)
    run_script("board-library-copy", copy_home, root / "copy", [
        "target/debug/examples/board_clipboard", str(fixture / "legacy.png")])

    paste_home = root / "paste-home"
    (paste_home / "data").mkdir(parents=True)
    (paste_home / "config").mkdir()
    (paste_home / "config/config.toml").write_text("[knowledge]\nupdate_interval_days = 0\n")
    run_script("board-library-copy-pasted", paste_home, root / "paste", [
        "target/debug/examples/board_clipboard", str(Path("tests/fixtures/ref.png"))])

    canvas_home = root / "canvas-home"
    seed(canvas_home)
    run_script("board-library-canvas", canvas_home, root / "canvas")

    home = root / "home"
    seed(home)
    run_script("board-library", home, root / "organization")
    run_script("board-library-restart", home, root / "restart")

    old = json.loads((fixture / "board.json").read_text())
    new = json.loads((home / "data/board.json").read_text())
    assert new["camera"] == old["camera"] and new["v"] == old["v"]
    assert new["next_id"] == 74
    legacy = next(item for item in new["items"] if item["id"] == 42)
    for key, value in old["items"][0].items():
        if key != "title":
            assert legacy[key] == value, key
    assert legacy["title"] == "Zeta Button" and legacy["pinned"]
    assert legacy["tags"] == ["controller", "primary"]
    assert legacy["folder_id"] == 2
    assert new["folders"] == [{"id": 1, "name": "Games", "parent": None},
                              {"id": 2, "name": "UI", "parent": 1}]
    assert new["sort"] == "Name" and new["view"] == "Carousel"
    assert new["recent"] == [42, 73]
    prompt = json.loads((home / "data/prompt.json").read_text())
    assert prompt["current"] == 7 and prompt["drafts"][0]["refs"] == [42, 73]
    sha = hashlib.sha256((fixture / "legacy.png").read_bytes()).hexdigest()
    assert hashlib.sha256((home / "data/refs/legacy.png").read_bytes()).hexdigest() == sha
    print(f"Legacy metadata and attachment preserved; image SHA-256: {sha}")


if __name__ == "__main__":
    main()
