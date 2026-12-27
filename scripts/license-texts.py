#!/usr/bin/env python3
"""Prints the license texts for NOTICE. scripts/notice.sh gives it the list of libraries:
one a line, as `name v1.2.3 | MIT OR Apache-2.0 | https://...`.

A library with several licenses to choose from is used under the first one in ORDER for which it
has a file. The same text appears once, with all libraries it covers. Many differ only in the lines
at the top that name the license and the authors. Those lines are kept for each library.
"""
import json, os, re, subprocess, sys, textwrap

ORDER = ["MIT", "Zlib", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Unicode-3.0", "Apache-2.0", "MPL-2.0", "CC0-1.0"]
# Words that only the full text of a license has, as `plain` writes them.
SIGNS = {
    "MIT": "the above copyright notice and this permission notice shall be included",
    "Zlib": "this notice may not be removed or altered from any source distribution",
    "BSD-2-Clause": "redistributions in binary form must reproduce the above copyright notice",
    "BSD-3-Clause": "may be used to endorse or promote products derived from",
    "ISC": "permission to use, copy, modify, and or distribute this software for any purpose",
    "Unicode-3.0": "unicode license v3",
    "Apache-2.0": "terms and conditions for use, reproduction, and distribution",
    "MPL-2.0": "mozilla public license version 2.0",
    "CC0-1.0": "cc0 1.0 universal",
}
LICENSE_FILE = re.compile(r"(?i)^(un)?(licen[sc]e|copying|copyright|notice)")
# About code from others inside the library, so it counts whatever the library's own license is.
ALWAYS = re.compile(r"(?i)third.?party|unicode|libm|copyright|notice")


def plain(text):
    return " ".join(re.sub(r"[*#/]", " ", text).lower().split())


def read(path):
    data = open(path, "rb").read()
    try:
        text = data.decode("utf-8-sig")
    except UnicodeDecodeError:
        text = data.decode("latin-1")
    return "\n".join(line.rstrip() for line in text.splitlines()).strip("\n")


# Lines above the text itself.
HEAD = re.compile(r"(?i)^\s*$|^\W*(copyright\b|\(c\)|©|all rights reserved|(the )?mit license(\W+\(?mit\)?)?\W*$)")


def split(text):
    """The lines at the top that are only about this library, and the license after them."""
    lines = text.split("\n")
    start = next((i for i, line in enumerate(lines) if not HEAD.match(line)), 0)
    return "\n".join(line for line in lines[:start] if line.strip()), "\n".join(lines[start:])


def license_files(folder):
    found = {}
    for parent, folders, names in os.walk(folder):
        # Tests are not part of the program.
        folders[:] = sorted(f for f in folders if f not in ("tests", "test", "benches", "examples"))
        for name in sorted(names):
            if LICENSE_FILE.match(name) and not name.endswith((".rs", ".spdx")):
                path = os.path.join(parent, name)
                found[os.path.relpath(path, folder)] = read(path)
    return found


def protocol_texts(folder):
    """The copyright notices in the descriptions of Wayland's protocols, from which code is made."""
    for parent, _, names in sorted(os.walk(folder)):
        for name in sorted(names):
            if name.endswith(".xml"):
                notice = re.search(r"<copyright>(.*?)</copyright>", read(os.path.join(parent, name)), re.S)
                if notice:
                    text = notice[1].replace("<![CDATA[", "").replace("]]>", "")
                    yield name, textwrap.dedent(text.strip("\n")).strip()


def choose(expression, files):
    """The licenses to use, each with its texts. A license without a file has none."""
    choices = [c.strip(" ()").split(" AND ") for c in re.split(r" OR |/", expression)]
    choices = [[one.strip() for one in c] for c in choices]
    choices = [c for c in choices if all(one in ORDER for one in c)]
    if not choices:
        sys.exit(f"No known license in {expression!r}. Add it to scripts/license-texts.py.")
    choices.sort(key=lambda c: max(ORDER.index(one) for one in c))
    found = [{one: [t for t in files.values() if SIGNS[one] in plain(t)] for one in c} for c in choices]
    return next((f for f in found if all(f.values())), found[0])


libraries = [line.split(" | ") for line in sys.stdin.read().splitlines() if " | " in line]
metadata = subprocess.run(
    ["cargo", "metadata", "--locked", "--format-version", "1"], check=True, capture_output=True, text=True
)
packages = {(p["name"], p["version"]): p for p in json.loads(metadata.stdout)["packages"]}
texts, without, mozilla, protocols = {}, {}, [], {}
for title, expression, _ in libraries:
    name, version = title.split()[:2]
    package = packages[name, version.removeprefix("v")]
    folder = os.path.dirname(package["manifest_path"])
    files = license_files(folder)
    if name.startswith("wayland-protocols"):
        for file, text in protocol_texts(folder):
            protocols.setdefault(plain(text), (text, []))[1].append(file)
    chosen = choose(expression, files)
    if "MPL-2.0" in chosen:
        mozilla.append(f"{name} {version}: https://crates.io/crates/{name}/{version[1:]}")
    for one, found in chosen.items():
        if not found:
            without.setdefault(one, []).append((f"{name} {version}", ", ".join(package["authors"])))
    own = [text for found in chosen.values() for text in found]
    extra = [text for file, text in files.items() if ALWAYS.search(file)]
    for text in dict.fromkeys(own + extra):
        texts.setdefault(plain(text), (text, []))[1].append(f"{name} {version}")

# The terms of the Apache License, from their title to their end. Some libraries put more around them.
TERMS = re.compile(r"[^\n]*TERMS AND CONDITIONS FOR USE.*?END OF TERMS AND CONDITIONS", re.S)
printed = set()


def once(body):
    """The text, but the terms of the Apache License only where they are printed for the first time."""

    def short(terms):
        words = plain(terms[0])
        if words not in printed:
            printed.add(words)
            return terms[0]
        return "[Here is the same text as above, from TERMS AND CONDITIONS to END OF TERMS AND CONDITIONS.]"

    return TERMS.sub(short, body)


line = "-" * 80
if mozilla:
    print("The source code of these libraries is under the Mozilla Public License 2.0, unchanged, at:\n")
    print("\n".join(mozilla) + "\n")
print("The license texts follow. Where a library offers a choice, this is the one boomrust uses.")
groups = {}
for text, users in sorted(texts.values(), key=lambda entry: entry[1]):
    head, body = split(text)
    groups.setdefault(plain(body), (body, []))[1].append((head, users))
for body, entries in groups.values():
    names = "\n\n".join(f"{', '.join(users)}\n{head}".strip() for head, users in entries)
    print(f"\n{line}\n{names}\n{line}\n\n{once(body)}")
for one, users in sorted(without.items()):
    if one == "Apache-2.0" and any(SIGNS[one] in text for text in texts):
        # Its text names nobody, so it is the same for all.
        print(f"\n{line}\nThese libraries come without a license file. They name the Apache License 2.0, which is above.\n")
        for name, authors in users:
            print(f"{name}: {authors or 'none named'}")
        print(line)
        continue
    if one != "MIT":
        sys.exit(f"No text for {one}, for {users}")
    standard = read("scripts/mit-license.txt")
    print(f"\n{line}\nThese libraries come without a license file. They name the MIT license, so this is its")
    print("standard text. After each name are the authors it gives.\n")
    for name, authors in users:
        print(f"{name}: {authors or 'none named'}")
    print(f"{line}\n\n{standard}")

if protocols:
    print(f"\n{line}\nOn Linux, parts of the wayland-protocols libraries are made from the descriptions of Wayland's")
    print("protocols: names, numbers and the order of values. These are the notices in those files.")
    print("Those under the LGPL are KDE's. The files are unchanged, at")
    print(f"https://crates.io/crates/wayland-protocols-plasma\n{line}")
    notices = {}
    for text, users in sorted(protocols.values(), key=lambda entry: entry[1]):
        head, body = split(text)
        notices.setdefault(plain(body), (body, []))[1].append((head, users))
    for body, entries in notices.values():
        for head, users in entries:
            print(f"\n{', '.join(users)}\n{head}".rstrip())
        print("\n" + textwrap.indent(body, "    ", lambda line: line.strip() != ""))
