#!/usr/bin/env python3
"""Scripted checks of Rift on a Windows computer, one run per installed shell.

usage: python scripts/windows-smoke.py [target/release/rift-terminal.exe]

Drives PowerShell, Command Prompt and Git Bash (when installed) through
`--script` in scratch config and data directories and reads the state dumps.
A window shows for some 25 s per shell (headless runs draw no frames on
Windows, and the command line needs them): do not type meanwhile.
"""
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


def shells():
    windows = Path(os.environ["SystemRoot"]) / "System32"
    yield "PowerShell", str(windows / "WindowsPowerShell/v1.0/powershell.exe")
    yield "cmd", str(windows / "cmd.exe")
    git = Path(os.environ.get("ProgramFiles", "C:/Program Files")) / "Git/bin/bash.exe"
    if git.is_file():
        yield "Git Bash", str(git)


def run(binary, name, program):
    # the long name: a runner's %TEMP% can be an 8.3 one
    root = Path(tempfile.mkdtemp(prefix="rift-win-")).resolve()
    work = root / "work"
    (work / "my dir").mkdir(parents=True)
    (root / "cfg/rift").mkdir(parents=True)
    (root / "cfg/rift/config.toml").write_text(
        "default_profile = 'smoke'\n[[profiles]]\nname = 'smoke'\n"
        f"command = '{program}'\ncwd = '{work}'\n",
        encoding="utf-8",
    )
    out = root.as_posix()
    lines, sleep = {
        "PowerShell": ("1..60", "Start-Sleep 30"),
        "cmd": ("for /L %i in (1,1,60) do @echo %i", "ping -n 30 127.0.0.1"),
        "Git Bash": ("seq 60", "sleep 30"),
    }[name]
    fail = "exit 7" if name == "Git Bash" else "cmd /c exit 7"
    if name == "Git Bash":
        fail = f"(${{NOTHING-}}{fail})"
    long = {
        "PowerShell": '1..30 | % { "row $_ " + ("x" * (20 * ($_ % 12))) }',
        "cmd": "for /L %i in (1,1,30) do @echo row %i " + "x" * 110,
        "Git Bash": "for i in $(seq 30); do echo row $i " + "x" * 110 + "; done",
    }[name]
    steps = f"""
wait_prompt
wait 1500
key escape
resize 1400 900
wait 1200
type {long}\\n
wait 1500
type echo aa\\n
wait 900
type echo bb
key shift+enter
type echo cc\\n
wait 1200
resize 700 500
wait 1200
resize 1400 900
wait 1200
resize 900 400
wait 1200
resize 1500 900
wait 1200
type echo dd\\n
wait 900
dump {out}/resized.txt
type cd
wait 700
key tab
wait 500
dump {out}/cd.txt
key escape
key ctrl+u
type {lines}\\n
wait 1500
key ctrl+shift+k
wait 900
type echo after\\n
wait 1200
type {fail}\\n
wait 900
type cd my
wait 2500
key tab
wait 800
key enter
wait 1200
dump {out}/idle.txt
type {sleep}\\n
wait 1500
key ctrl+shift+w
wait 900
dump {out}/close.txt
key escape
quit
"""
    (root / "t.rift").write_text(steps, encoding="utf-8")
    env = dict(
        os.environ,
        XDG_CONFIG_HOME=str(root / "cfg"),
        XDG_DATA_HOME=str(root / "data"),
        RIFT_NO_NOTIFY="1",
    )
    done = subprocess.run(
        [binary, "--script", str(root / "t.rift")], env=env, timeout=120, check=False
    )
    problems = []

    def check(ok, what):
        if not ok:
            problems.append(what)

    def dump(file):
        path = root / file
        return path.read_text(encoding="utf-8", errors="replace") if path.exists() else ""

    resized = re.findall(r'^\s*ListItem "(.*?)" desc=.*? value="(.*)"', dump("resized.txt"), re.M)
    shown = [(c, v.replace("\\n", " ").split()) for c, v in resized if not c.startswith(long[:6])]
    two = [("echo bb", ["bb"]), ("echo cc", ["cc"])]
    if name != "cmd":  # runs each line on its own
        two = [("echo bb\\necho cc", ["bb", "cc"])]
    want = [("echo aa", ["aa"]), *two, ("echo dd", ["dd"])]
    check(shown == want, f"blocks keep their output when the window is resized: {shown}")
    check('size=Some("1500x900")' in dump("resized.txt"), "the window has the size asked for")
    if name != "Git Bash":
        check(re.search(r'editor="cd ?"', dump("cd.txt")), "Tab after `cd` keeps the command")
    idle, close = dump("idle.txt"), dump("close.txt")
    blocks = [l.strip() for l in idle.splitlines() if re.match(r"\s*block \d", l)]
    after = next((b for b in blocks if 'cmd="echo after"' in b), "")
    check(done.returncode == 0, f"exit status {done.returncode}")
    check(after, "the command keeps its first letters")
    check(not any(lines[:12] in b for b in blocks), "clear removes earlier blocks")
    if name != "cmd":
        check(any("exit=Some(7)" in b for b in blocks), "a failure's exit code")
    check(
        re.search(r'cwd=Some\("[^"]*/work/my dir"\)', idle),
        "Tab completes and quotes a folder, and Rift follows `cd`",
    )
    check(re.search(r'tab 0 title="my dir"', idle), "the tab is named after the folder")
    check("confirm=Some((Close" in close, "closing asks while a program runs")
    if problems:
        print(f"{name}: FAILED ({root})")
        for p in problems:
            print(f"  {p}")
    else:
        print(f"{name}: ok")
        shutil.rmtree(root, ignore_errors=True)
    return not problems


def main():
    if sys.platform != "win32":
        raise SystemExit("windows-smoke.py runs on Windows")
    binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else "target/release/rift-terminal.exe").resolve())
    if not all([run(binary, *s) for s in shells()]):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
