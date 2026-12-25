#!/usr/bin/env python3
"""An ssh ProxyCommand that makes a link slow: every byte arrives ms/2 later.

Usage: ssh -o 'ProxyCommand=python3 scripts/ssh-delay.py 127.0.0.1 2222 300' host
"""
import os
import queue
import socket
import sys
import threading
import time


def pump(read, write, end, delay):
    """Copy `read` to `write`, each piece `delay` seconds after it came."""
    waiting = queue.Queue()

    def deliver():
        while True:
            at, data = waiting.get()
            time.sleep(max(0.0, at - time.monotonic()))
            if not data:
                end()
                return
            write(data)

    out = threading.Thread(target=deliver, daemon=True)
    out.start()
    while True:
        try:
            data = read()
        except OSError:
            data = b""
        waiting.put((time.monotonic() + delay, data))
        if not data:
            break
    out.join()


def main():
    host, port, ms = sys.argv[1], int(sys.argv[2]), float(sys.argv[3])
    link = socket.create_connection((host, port))
    link.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)

    def to_ssh(data):
        while data:
            data = data[os.write(1, data):]

    threading.Thread(target=pump, daemon=True, args=(
        lambda: os.read(0, 65536), link.sendall,
        lambda: link.shutdown(socket.SHUT_WR), ms / 2000)).start()
    pump(lambda: link.recv(65536), to_ssh, lambda: None, ms / 2000)


if __name__ == "__main__":
    main()
