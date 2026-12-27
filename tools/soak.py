#!/usr/bin/env python3
"""Looks for memory growth: python3 tools/soak.py <program> [captures] [editors]

Repeats captures, then editor openings, and prints the menu bar process's memory along the
way, with the number of screen-sized surfaces it still holds. Those are shared memory, which
neither Activity Monitor nor `leaks` counts. The screen dims for every capture. Needs a program from
`scripts/package.sh --features measure`.
"""
import atexit, os, re, shutil, subprocess, sys, tempfile, time

program = sys.argv[1]
rounds = {"cancel": int(sys.argv[2]) if len(sys.argv) > 2 else 40,
          "edit": int(sys.argv[3]) if len(sys.argv) > 3 else 15}


def output(*command):
    return subprocess.run(command, capture_output=True, text=True).stdout


def state(pid):
    memory = re.search(r"Footprint: (.*?) \(", output("footprint", str(pid)))
    surfaces = re.findall(r"IOSurface.*\[ *([\d.]+)M", output("vmmap", str(pid)))
    return f"{memory.group(1)}, {sum(float(size) > 1 for size in surfaces)} surfaces"


for then, count in rounds.items():
    every = 700 if then == "cancel" else 1700
    data = tempfile.mkdtemp()
    atexit.register(shutil.rmtree, data, ignore_errors=True)
    with open(os.path.join(data, "settings.toml"), "w") as settings:
        # Another copy of boomrust may already hold the usual shortcut.
        settings.write('shortcut = "cmd+ctrl+alt+shift+f19"\n')
    env = dict(os.environ, BOOMRUST_DATA=data, BOOMRUST_BENCH=str(count), BOOMRUST_START="1500",
               BOOMRUST_EVERY=str(every), BOOMRUST_HOLD="200", BOOMRUST_THEN=then)
    app = subprocess.Popen([program], env=env, stderr=subprocess.DEVNULL)
    time.sleep(1)
    print(f"{then}: at start {state(app.pid)}")
    end = time.monotonic() + 0.5 + count * every / 1000
    report = time.monotonic() + (end - time.monotonic()) / 4
    while time.monotonic() < end:
        # End each editor about a second after it opened.
        windows = output("pgrep", "-P", str(app.pid)).split()
        for window in windows[:-1]:
            subprocess.run(["kill", window])
        if time.monotonic() > report:
            print(f"  {state(app.pid)}")
            report = time.monotonic() + count * every / 4000
        time.sleep(0.3)
    time.sleep(1.5)
    for window in output("pgrep", "-P", str(app.pid)).split():
        subprocess.run(["kill", window])
    time.sleep(5)
    print(f"  5 s after the last: {state(app.pid)}")
    print(" ", (re.search(r"\d+ leaks for .*", output("leaks", str(app.pid))) or ["leaks did not run"])[0])
    app.kill()
