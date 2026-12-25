#!/usr/bin/env python3
"""Record a program on a slow ssh link for the typing echo's test
(crates/rift-echo/tests/fixtures, `real_sessions_…`).

Usage: python3 scripts/typing-echo-record.py SCENARIO DELAY OUT_DIR SSH_CONFIG HOST

HOST is a host of SSH_CONFIG whose ProxyCommand is scripts/ssh-delay.py with
DELAY (ms, there and back). Use a disposable container, never a real account:
the recordings are committed. Made with packaging/sshd-fixture.Dockerfile plus
vim-nox, nano, postgresql, sudo (user rift, password `secretpw`), python3, less
and tmux, on Debian trixie.

Writes OUT_DIR/SCENARIO-DELAY.jsonl: [ms, "key"|"out", text], the output's
bytes as latin-1.
"""
import fcntl
import json
import os
import pty
import random
import select
import struct
import sys
import termios
import time

LEFT, RIGHT, UP, BACK, ENTER = "\x1b[D", "\x1b[C", "\x1b[A", "\x7f", "\r"


def t(text):
    return list(text)


def pause(seconds):
    return ("wait", seconds)


# what runs, and the keys
SCENARIOS = {
    "bash": ("bash", [
        *t("echo hello all"), ENTER, *t("ls -la /etc/hosts"), ENTER, *t("cd proj"), *t(" && gti"),
        BACK, BACK, BACK, *t("git log"), ENTER, pause(1), UP, *t(" --oneline"), LEFT, LEFT, LEFT,
        LEFT, *t("xx"), BACK, BACK, RIGHT, RIGHT, *t("yy"), BACK, BACK, ENTER, *t("ls src/ma"),
        "\t", *t(" | wc"), ENTER, *t("echo "),
        *t("a long line that goes past the last column of this terminal window and then some more words"),
        ENTER, "\x12", *t("hello"), "\x03", *t("exit"), ENTER,
    ]),
    "zsh": ("zsh", [
        *t("echo hello all"), ENTER, *t("mycmd de"), "\t", "\t", " ", ENTER, *t("ls proj"), LEFT,
        LEFT, *t("abc"), BACK, BACK, BACK, ENTER, UP, *t("/src"), ENTER, *t("exit"), ENTER,
    ]),
    "fish": ("fish", [
        *t("echo hello all"), ENTER, *t("echo he"), pause(.6), RIGHT, ENTER,
        *t("echo hello again"), ENTER, *t("echo hel"), BACK, BACK, *t("ello"), ENTER,
        *t("cd pro"), "\t", ENTER, *t("exit"), ENTER,
    ]),
    "vim": ("vim notes.txt", [
        pause(.5), "i", *t("hello world this is text"), ENTER, *t("second line here"), "\x1b",
        pause(1.2), *t("hhhlllkjxx"), "0", *t("lllllxiabc"), "\x1b", pause(1.2), *t("ddux"), "A",
        *t(" more"), BACK, BACK, *t("abc"), "\x1b", pause(1.2), *t(":set nu"), ENTER, *t("/lo"),
        ENTER, *t(":wq"), ENTER,
    ]),
    "nano": ("nano n.txt", [
        pause(.5), *t("hello from nano"), ENTER, *t("two"), LEFT, LEFT, *t("xx"), BACK, "\x18",
        "n",
    ]),
    "psql": ("psql", [
        pause(.5), *t("select 1 + 1;"), ENTER, *t("select 'hello' as wrod"), BACK, BACK, BACK,
        *t("ord;"), ENTER, *t("create table t (id int, name text);"), ENTER, *t("\\d t"), ENTER,
        *t("select (1+2)*3;"), ENTER, *t("drop table t;"), ENTER, *t("\\q"), ENTER,
    ]),
    "sudo": ("bash", [
        *t("sudo id"), ENTER, pause(.8), *t("secretpw"), ENTER, pause(1), *t("echo done"), ENTER,
        *t("sudo id"), ENTER, *t("secretpw"), ENTER, pause(1), *t("read -s -p 'Password: ' x"),
        ENTER, *t("hunter2"), ENTER, *t("passwd"), ENTER, *t("sekret99"), ENTER, "\x03",
        *t("exit"), ENTER,
    ]),
    "python": ("python3", [
        pause(.5), *t("print('hello')"), ENTER, *t("import getpass"), ENTER,
        *t("getpass.getpass()"), ENTER, *t("hunter2"), ENTER, *t("for i in range(3): i"), ENTER,
        ENTER, *t("x = [1, 2"), *t("]"), LEFT, *t(", 3"), ENTER, *t("exit()"), ENTER,
    ]),
    "less": ("less /etc/services", [
        pause(.5), *t("jjjkk"), " ", "b", "/", *t("http"), ENTER, *t("nnq"),
    ]),
    "tmux": ("tmux new", [
        pause(1), *t("echo hello all"), ENTER, *t("ls -la proj"), BACK, BACK, ENTER, *t("exit"),
        ENTER,
    ]),
}


def main():
    name, delay, out_dir, config, host = sys.argv[1:6]
    command, keys = SCENARIOS[name]
    random.seed(name + delay)
    ms = int(delay)
    pid, fd = pty.fork()
    if pid == 0:
        os.environ["TERM"] = "xterm-256color"
        os.environ.pop("LC_TERMINAL", None)
        os.execvp("ssh", ["ssh", "-t", "-F", config, host, command])
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
    start = time.monotonic()
    events = []
    cursor_keys = False  # DECCKM: arrows are sent as ESC O

    def now():
        return int((time.monotonic() - start) * 1000)

    def drain(seconds):
        nonlocal cursor_keys
        end = time.monotonic() + seconds
        while (left := end - time.monotonic()) > 0:
            if not select.select([fd], [], [], left)[0]:
                continue
            try:
                data = os.read(fd, 65536)
            except OSError:
                return False
            if not data:
                return False
            events.append([now(), "out", data.decode("latin1")])
            on, off = data.rfind(b"\x1b[?1h"), data.rfind(b"\x1b[?1l")
            if on != off:
                cursor_keys = on > off
        return True

    drain(2.0 + ms / 200)
    for key in keys:
        if isinstance(key, tuple):
            if not drain(key[1] + ms / 1000):
                break
            continue
        if cursor_keys and key in (LEFT, RIGHT, UP):
            key = key.replace("[", "O")
        events.append([now(), "key", key])
        try:
            os.write(fd, key.encode())
        except OSError:
            break
        fast = random.random() < 0.9
        if not drain(random.uniform(0.03, 0.17) if fast else random.uniform(0.2, 0.6)):
            break
    drain(1.5 + ms / 300)
    path = os.path.join(out_dir, f"{name}-{delay}.jsonl")
    with open(path, "w") as f:
        for event in events:
            f.write(json.dumps(event) + "\n")
    print(path, len(events), "events")


if __name__ == "__main__":
    main()
