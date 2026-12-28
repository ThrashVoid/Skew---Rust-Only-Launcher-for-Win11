"""Writes crates/shell/res/licenses.txt, which "Open-source licenses" in Settings opens: the notices of everything that
is built into Skew. Run it after a change of the dependencies. `--check` fails if the file is not what it would write."""
import json, pathlib, re, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "crates/shell/res/licenses.txt"
# The manifest and the package of each program that people get.
PROGRAMS = [("Cargo.toml", "skew-shell")]
RUST = """Copyright (c) The Rust Project Contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
"""
LINE = "\n\n" + "=" * 80 + "\n\n"
HEAD = """Skew
Copyright (C) 2026 ThrashVoid and the contributors of Skew
Copyright (C) 2026 Smooth contributors

Skew is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License,
version 3, as published by the Free Software Foundation. It is distributed in the hope that it will be useful, but
WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.

It is a modified version of Smooth 0.6.0 (https://github.com/fursonek/smooth), changed since 27 December 2026.
Its source is at https://github.com/ThrashVoid/Skew---Rust-Only-Launcher-for-Win11

The parts below are built into it under licences of their own. The GNU General Public License is at the end."""


def text(path):
    return path.read_text(encoding="utf-8").replace("\r\n", "\n").strip()


def packages():
    """Everything a program is made of, without what only builds or tests it."""
    found = {}
    for manifest, name in PROGRAMS:
        cmd = ["cargo", "metadata", "--format-version=1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"]
        out = subprocess.run([*cmd, "--manifest-path", str(ROOT / manifest)], check=True, stdout=subprocess.PIPE).stdout
        meta = json.loads(out)
        by_id = {p["id"]: p for p in meta["packages"]}
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        todo = [i for i, p in by_id.items() if p["name"] == name]
        while todo:
            i = todo.pop()
            if i not in found:
                found[i] = by_id[i]
                todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return found.values()


def notices(p):
    """The texts that have to travel with a package. Where there is a choice, MIT is taken."""
    here = pathlib.Path(p["manifest_path"]).parent
    files = sorted(f for f in here.iterdir() if re.match(r"(?i)(licen[cs]e|copying|notice|copyright)", f.name) and f.is_file())
    mit = [f for f in files if re.search(r"(?i)mit", f.name)]
    if mit and re.search(r"\bMIT\b", p["license"] or ""):
        files = mit + [f for f in files if re.search(r"(?i)unicode|notice", f.name)]
    if not files:
        # A package inside a bigger repository.
        files = sorted(f for f in here.parent.parent.glob("LICENSE*") if f.is_file())
    if not files:
        sys.exit(f"{p['name']} {p['version']} ({p['license']}) brings no licence text")
    return [text(f) for f in files]


def write():
    texts = {}
    for p in sorted(packages(), key=lambda p: (p["name"], p["version"])):
        # Under the licence at the end, like the program.
        if p["license"] != "GPL-3.0-only":
            for t in notices(p):
                # Our own have no source and the version of Skew, which says nothing here.
                texts.setdefault(t, []).append(f"{p['name']} {p['version']}" if p["source"] else p["name"])
    mit = text(ROOT / "crates/motion/LICENSE-MIT")
    texts[RUST + mit.split("to any person obtaining a copy\n", 1)[1]] = ["The standard library of Rust"]
    texts[text(ROOT / "crates/compose/fonts/PixelifySans-OFL.txt")] = ["Pixelify Sans, with some letters drawn anew"]
    parts = [", ".join(names) + "\n\n" + t for t, names in texts.items()]
    return LINE.join([HEAD, *parts, text(ROOT / "LICENSE")]) + "\n"


new = write()
if "--check" in sys.argv:
    if not OUT.exists() or OUT.read_text(encoding="utf-8").replace("\r\n", "\n") != new:
        sys.exit("res/licenses.txt is out of date: run python scripts/licenses.py")
else:
    OUT.write_text(new, encoding="utf-8", newline="\n")
