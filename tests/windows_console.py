"""Exercise the installed Windows console executable through both supported shells."""

import os
import re
import select
import tempfile
import time
from pathlib import Path

from winpty import PtyProcess


def expect(process, marker):
    output = ""
    end = time.monotonic() + 15
    while time.monotonic() < end:
        if select.select([process], [], [], 0.1)[0]:
            output += process.read(65536)
            if marker in re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", output):
                return
    raise AssertionError(f"Missing {marker!r} in terminal output: {output[-1500:]!r}")


def smoke(shell):
    with tempfile.TemporaryDirectory(prefix="squ windows ") as folder:
        home = Path(folder)
        skill = home / ".codex" / "skills" / ".system" / "smoke"
        skill.mkdir(parents=True)
        (skill / "SKILL.md").write_text("smoke", encoding="utf-8")
        process = PtyProcess.spawn(
            shell, cwd=folder, env={**os.environ, "SQUIRREL_HOME": folder}, dimensions=(30, 120)
        )
        try:
            expect(process, "Q Quit")
            process.write("1\r")
            expect(process, "installation directory")
            process.write("2\r")
            expect(process, "System skill")
            process.write("\r")
            expect(process, "Provided by Codex")
            for marker in ("System skill", "installation directory", "Q Quit"):
                process.write("\x1b")
                expect(process, marker)
            process.write("q")
            end = time.monotonic() + 10
            while process.isalive() and time.monotonic() < end:
                time.sleep(0.05)
            assert not process.isalive() and process.exitstatus == 0
        finally:
            process.close(force=True)


if __name__ == "__main__":
    smoke(["powershell.exe", "-NoLogo", "-NoProfile", "-Command", "squ"])
    smoke(["pwsh.exe", "-NoLogo", "-NoProfile", "-Command", "squ"])
    smoke(["cmd.exe", "/d", "/c", "squ"])
