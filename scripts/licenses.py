"""Writes what "Open-source licenses" in Settings opens, the notices of everything that is built into Skew:
crates/shell/res/licenses.txt and, for the file explorer, licenses-files.txt. Run it after a change of the dependencies.
`--check` fails if they are out of date. For the explorer it only looks whether its Cargo.lock is still the same one,
because asking about its hundreds of packages means fetching them."""
import hashlib, json, pathlib, re, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "crates/shell/res/licenses.txt"
OUT_FILES = ROOT / "crates/shell/res/licenses-files.txt"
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

The parts below are built into it under licences of their own. The GNU General Public License
follows them, and after it comes what is built into the file explorer, skewfiles.exe."""


def text(path):
    return path.read_text(encoding="utf-8").replace("\r\n", "\n").strip()


def packages(manifest, name):
    """Everything a program is made of, without what only builds or tests it."""
    cmd = ["cargo", "metadata", "--format-version=1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"]
    # Beside its manifest, for the settings of Cargo that lie there.
    here = ROOT / manifest
    meta = json.loads(subprocess.run(cmd, cwd=here.parent, check=True, stdout=subprocess.PIPE).stdout)
    by_id = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    found, todo = {}, [i for i, p in by_id.items() if p["name"] == name]
    while todo:
        i = todo.pop()
        if i not in found:
            found[i] = by_id[i]
            todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted(found.values(), key=lambda p: (p["name"], p["version"]))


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
        # Its text is that of the licence it names, with those who made it.
        by = ", ".join(re.sub(r" *<.*?>", "", a) for a in p["authors"]) or f"The authors of {p['name']}"
        if re.search(r"\bMIT\b", p["license"] or ""):
            return [MIT.replace("Smooth contributors", by).replace("(c) 2026", "(c)")]
        if p["license"] in PLAIN:
            return [PLAIN[p["license"]]]
        sys.exit(f"{p['name']} {p['version']} ({p['license']}) brings no licence text")
    return [text(f) for f in files]


def listed(manifest, name):
    """Each text once, with the packages it belongs to."""
    texts = {}
    for p in packages(manifest, name):
        # Under the licence of the program itself.
        if p["license"] != "GPL-3.0-only":
            for t in notices(p):
                # Our own have no source and the version of Skew, which says nothing here.
                texts.setdefault(t, []).append(f"{p['name']} {p['version']}" if p["source"] else p["name"])
    return texts


def joined(texts):
    return [", ".join(names) + "\n\n" + t for t, names in texts.items()]


def for_skew():
    texts = listed("Cargo.toml", "skew-shell")
    texts[RUST + MIT.split("to any person obtaining a copy\n", 1)[1]] = ["The standard library of Rust"]
    texts[text(ROOT / "crates/compose/fonts/PixelifySans-OFL.txt")] = ["Pixelify Sans, with some letters drawn anew"]
    for name in "Geist", "Instrument Sans", "Hanken Grotesk", "Onest", "Gabarito":
        texts.setdefault(text(ROOT / f"crates/compose/fonts/{name.replace(' ', '')}-OFL.txt"), []).append(f"The typeface {name}, cut down to two weights")
    texts[text(ROOT / "crates/compose/fonts/Phosphor-MIT.txt")] = ["Phosphor Icons, made into a font"]
    return LINE.join([HEAD, *joined(texts), text(ROOT / "LICENSE")]) + "\n"


def lock():
    return "Made from Cargo.lock " + hashlib.sha256(text(ROOT / "explorer/Cargo.lock").encode()).hexdigest()


def for_files():
    texts = listed("explorer/Cargo.toml", "rf-app")
    for name, font in ("Inal Sans", "InalSans-OFL.txt"), ("The other fonts", "OFL.txt"):
        texts.setdefault(text(ROOT / "explorer/crates/rf-app/assets/fonts" / font), []).append(name)
    texts[text(ROOT / "explorer/crates/rf-ui/assets/icons/LICENSE-LUCIDE")] = ["The icons of Lucide"]
    for name in "Gabarito", "Geist", "HankenGrotesk", "InstrumentSans", "Onest":
        texts.setdefault(text(ROOT / f"crates/compose/fonts/{name}-OFL.txt"), []).append("The font " + re.sub("(?<=[a-z])(?=[A-Z])", " ", name))
    texts.setdefault(text(ROOT / "explorer/crates/rf-ui/assets/signs/LICENSE-PHOSPHOR"), []).append("The icons of Phosphor")
    head = """The file explorer, skewfiles.exe

It is made of the parts below. Their source is at https://crates.io or at the address in explorer/Cargo.lock, in the
source of Skew."""
    return LINE + LINE.join([head, *joined(texts), lock()]) + "\n"


def held(path):
    return path.read_text(encoding="utf-8").replace("\r\n", "\n") if path.exists() else ""


MIT = text(ROOT / "crates/motion/LICENSE-MIT")
PLAIN = {
    "Apache-2.0": text(ROOT / "crates/motion/LICENSE-APACHE"),
    "MPL-2.0": "Mozilla Public License, version 2.0: https://www.mozilla.org/MPL/2.0/\nThe source is at https://crates.io, and that of a changed part in explorer/vendor in the source of Skew.",
}
if "--check" in sys.argv:
    if held(OUT) != for_skew() or not held(OUT_FILES).endswith(lock() + "\n"):
        sys.exit("The licenses in crates/shell/res are out of date: run python scripts/licenses.py")
else:
    for path, new in (OUT, for_skew()), (OUT_FILES, for_files()):
        path.write_text(new, encoding="utf-8", newline="\n")
