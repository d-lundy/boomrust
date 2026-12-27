#!/usr/bin/env python3
"""Measures boomrust: python3 tools/measure.py <program> [captures] [idle seconds]

Times are from the moment boomrust is told to capture until macOS says the capture screen
reached the display, seen from a second program (watch-screen.swift). Memory is the
"physical footprint", the number Activity Monitor shows. Needs a program from
`scripts/package.sh --features measure`, and Screen Recording permission for the terminal that runs it. The screen dims briefly for every capture.

With BOOMRUST_THEN=edit each capture opens in the editor, and the time from the selection until the
editor is on the display is measured too.
"""
import atexit, ctypes, os, shutil, statistics, subprocess, sys, tempfile, threading, time

program = sys.argv[1]
captures = int(sys.argv[2]) if len(sys.argv) > 2 else 15
idle_seconds = float(sys.argv[3]) if len(sys.argv) > 3 else 0
EVERY = int(os.environ.get("BOOMRUST_EVERY", 1200))  # milliseconds
# boomrust starts the editor as soon as something is selected. So for the editor, the capture must not
# stay open after that, or the editor gets a head start that is missing in its time.
HOLD = int(os.environ.get("BOOMRUST_HOLD", 1 if os.environ.get("BOOMRUST_THEN") == "edit" else 300))

libproc = ctypes.CDLL("/usr/lib/libproc.dylib")


def usage(pid):
    """(footprint in MB, CPU in ms, wakeups), from rusage_info_v4."""
    data = (ctypes.c_uint64 * 64)()
    if libproc.proc_pid_rusage(pid, 4, ctypes.byref(data)) != 0:
        sys.exit("boomrust stopped unexpectedly")
    fields = data[2:]  # after the 16-byte process id
    ticks = 125 / 3 if os.uname().machine == "arm64" else 1  # CPU time is in mach ticks
    return fields[7] / 1048576, (fields[0] + fields[1]) * ticks / 1e6, fields[2] + fields[3]


def summary(values):
    return f"median {statistics.median(values):.0f}, worst {max(values):.0f} (n={len(values)})"


build = tempfile.mkdtemp()
atexit.register(shutil.rmtree, build, ignore_errors=True)
watcher_path = os.path.join(build, "watch-screen")
source = os.path.join(os.path.dirname(os.path.abspath(__file__)), "watch-screen.swift")
subprocess.run(["swiftc", "-O", "-parse-as-library", source, "-o", watcher_path], check=True)
watcher = subprocess.Popen([watcher_path], stdout=subprocess.PIPE, text=True)
assert "ready" in watcher.stdout.readline()
seen, steps = [], []


def collect(stream, into):
    for line in stream:
        when, _, what = line.strip().partition(" ")
        if when.isdigit():
            into.append((int(when), what))
        else:
            print("  output:", line.strip())


threading.Thread(target=collect, args=(watcher.stdout, seen), daemon=True).start()

env = dict(os.environ, BOOMRUST_BENCH=str(captures), BOOMRUST_EVERY=str(EVERY), BOOMRUST_HOLD=str(HOLD))
# Settings of its own. Without highlighting, the whole display dims, so the watcher sees it.
env["BOOMRUST_DATA"] = os.path.join(build, "data")
os.mkdir(env["BOOMRUST_DATA"])
with open(os.path.join(env["BOOMRUST_DATA"], "settings.toml"), "w") as settings:
    # Another copy of boomrust may already hold the usual shortcut.
    settings.write('shortcut = "cmd+ctrl+alt+shift+f19"\n')
    settings.write("highlight_windows = false\n")
start_delay = 2.5 + idle_seconds
env["BOOMRUST_START"] = str(int(start_delay * 1000))
app = subprocess.Popen([program], stderr=subprocess.PIPE, text=True, env=env)
threading.Thread(target=collect, args=(app.stderr, steps), daemon=True).start()
started = time.monotonic()
time.sleep(2)
before = usage(app.pid)
if idle_seconds:
    time.sleep(idle_seconds)
    after = usage(app.pid)
    print(f"idle for {idle_seconds:.0f} s: {after[1] - before[1]:.2f} ms CPU, {after[2] - before[2]} wakeups")
    before = after
print(f"memory, tray only: {before[0]:.1f} MB")
editing = os.environ.get("BOOMRUST_THEN") == "edit"
editor_memory, ended = [], 0


def windows():
    found = subprocess.run(["pgrep", "-P", str(app.pid)], capture_output=True, text=True)
    return [int(pid) for pid in found.stdout.split()]


peak = 0
while sum(what == "closed" for _, what in steps) < captures:
    if time.monotonic() - started > start_delay + captures * EVERY / 1000 * 1.2 + 5:
        break
    peak = max(peak, usage(app.pid)[0])
    closed = sum(what == "closed" for _, what in steps)
    if editing and closed > ended:
        ended = closed
        time.sleep(0.9)
        for window in windows():
            editor_memory.append(usage(window)[0])
            os.kill(window, 15)
    time.sleep(0.01)
print(f"memory, highest during captures: {peak:.1f} MB")
if editing:
    # Drawing the first frames takes a burst of graphics memory, which macOS soon takes back.
    time.sleep(4)
    settled = [usage(window)[0] for window in windows()]
    for window in windows():
        os.kill(window, 15)
    opened, again = [], 0
    for when, what in steps:
        if what == "closed":
            times = [at for at, event in seen if event == "editor" and 0 < at - when < EVERY * 1e6]
            opened += [(times[0] - when) / 1e6] if times else []
            again += any(event == "editor again" and 0 < at - when < 7e8 for at, event in seen)
    print(f"memory, editor: {summary(settled)} MB" if settled else "no editor opened")
    if editor_memory:
        print(f"  in its first second: {summary(editor_memory)} MB")
    print(f"selection to editor, ms: {summary(opened)}" if opened else "no editor seen")
    print("  each:", " ".join(f"{delay:.0f}" for delay in opened))
    print(f"  an empty window before the picture: {again} times")
last_close = max((when for when, what in steps if what == "closed"), default=0)
if editing:
    last_close = time.clock_gettime_ns(time.CLOCK_UPTIME_RAW)
if not any(what == "closed" for _, what in steps):
    sys.exit(f"no capture finished; steps: {steps[:8]}")
print("memory after the last window closed:", end=" ")
for seconds in (1, 5):
    time.sleep(max(0, seconds - (time.clock_gettime_ns(time.CLOCK_UPTIME_RAW) - last_close) / 1e9))
    print(f"{usage(app.pid)[0]:.1f} MB after {seconds} s", end="  ")
print()
app.kill()
watcher.kill()

triggers = [when for when, what in steps if what == "trigger"]
delays, missed = [], 0
for trigger in triggers:
    shown = [when for when, what in seen if what == "shown" and 0 < when - trigger < EVERY * 1e6]
    if shown:
        delays.append((shown[0] - trigger) / 1e6)
    else:
        missed += 1
if delays:
    print(f"trigger to visible, ms: first {delays[0]:.0f}; all {summary(delays)}; not seen {missed}")
    print("  each:", " ".join(f"{delay:.0f}" for delay in delays))
for name in dict.fromkeys(what for _, what in steps):
    if name in ("trigger", "closed"):
        continue
    since = []
    for trigger in triggers:
        found = [when for when, what in steps if what == name and 0 <= when - trigger < EVERY * 1e6]
        if found:
            since.append((found[0] - trigger) / 1e6)
    if since:
        print(f"  trigger to '{name}', ms: {summary(since)}")
