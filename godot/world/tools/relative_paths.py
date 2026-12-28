#!/usr/bin/env python3
"""Keeps the world free of `res://` paths, so that a host can put its folder
anywhere. Rewrites preload, extends, #include and load paths into paths that
follow the file. `--check` only reports, with exit code 1 if anything is left.

Usage: python3 -I tools/relative_paths.py [--check]
"""
import os
import re
import sys

WORLD = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FOLDERS = ("core", "kits", "worlds")
STATIC = re.compile(r'((?:preload\(|^extends |^#include )\s*)"res://((?:core|kits|worlds)/[^"]*)"', re.M)
CONST = re.compile(r'^const (\w+) := "res://((?:core|kits|worlds)/[^"]*)"', re.M)
RUNTIME = re.compile(r'"res://((?:core|kits|worlds)/[^"%]*\.\w+)"')


def rewrite(path, text):
    here = os.path.dirname(path)

    def relative(target):
        return os.path.relpath(os.path.join(WORLD, target), here).replace(os.sep, "/")

    text = STATIC.sub(lambda m: f'{m[1]}"{relative(m[2])}"', text)
    if path.endswith(".gd"):
        # load() does not follow the file, so these are found at run time.
        text = CONST.sub(lambda m: f'var {m[1]} := World.root().path_join("{m[2]}") + "/"'
                         if m[2].endswith("/") else f'var {m[1]} := World.root().path_join("{m[2]}")', text)
        text = text.replace('/") + "/"', '") + "/"')
        text = RUNTIME.sub(lambda m: f'World.root().path_join("{m[1]}")', text)
    return text


def main():
    check = "--check" in sys.argv
    found = []
    for folder in FOLDERS:
        for base, _, names in os.walk(os.path.join(WORLD, folder)):
            for name in names:
                if not name.endswith((".gd", ".gdshader", ".gdshaderinc")):
                    continue
                path = os.path.join(base, name)
                with open(path) as f:
                    text = f.read()
                new = rewrite(path, text)
                if new != text:
                    found.append(os.path.relpath(path, WORLD))
                    if not check:
                        with open(path, "w") as f:
                            f.write(new)
    for name in sorted(found):
        print(("has res:// paths: " if check else "made relative: ") + name)
    sys.exit(1 if check and found else 0)


main()
