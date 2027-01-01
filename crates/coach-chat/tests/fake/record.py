#!/usr/bin/env python3
"""Stands between the app and an agent's program in the real trial (`tests/real_acp.rs`) and
keeps the lines that pass, as they are, in a folder of the test's that is thrown away; the test
makes of them what may be kept. `record.py PROGRAM FOLDER [ARGUMENTS]`. A `--cli` command
is passed through and not kept: it prints the account.
"""

import os
import subprocess
import sys
import threading


def copy(source, target, kept):
    with open(kept, "ab") as file:
        for line in source:
            file.write(line)
            file.flush()
            try:
                target.write(line)
                target.flush()
            except (BrokenPipeError, ValueError):
                break
    try:
        target.close()
    except (BrokenPipeError, ValueError):
        pass


def main():
    program, folder, *arguments = sys.argv[1:]
    if arguments[:1] == ["--cli"]:
        os.execv(program, [program, *arguments])
    child = subprocess.Popen([program, *arguments], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    mine = os.getpid()
    to_agent = threading.Thread(
        target=copy,
        args=(sys.stdin.buffer, child.stdin, os.path.join(folder, f"{mine}-to-agent")),
        daemon=True,
    )
    to_agent.start()
    copy(child.stdout, sys.stdout.buffer, os.path.join(folder, f"{mine}-from-agent"))
    os._exit(child.wait())


main()
