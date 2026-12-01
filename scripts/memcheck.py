"""The Argos window's memory, read only.

  memcheck.py watch --log F [--every 30] [--rounds 11]
  memcheck.py verdict --log F
  memcheck.py compare --log A --log B

Every `--every` minutes a round writes one JSON line to `--log`: the window's WebKit content
process (footprint, peak, the bytes live in WebKit's allocator, the graphics regions, WebAssembly
Memory, its CPU time), the footprint of argosd and the sum of the `argosd mcp`s, the renderer
`~/.argos/renderer` says, and the output messages argosd sent in one minute (a client that attaches
0x0, which resizes no session). Each round also keeps the page's own counts (elements, live xterms,
screens, the lines kept in them, the pieces drawn, the tabs: `~/.argos/page-stats.json`, which the
window writes every 5 minutes) and each open session's size, read by `raw`, so `verdict` says how
many sessions changed size between two rounds. It runs on the
Mac, since it reads ps, footprint and vmmap, and it only reads.

The content process is the WebKit.WebContent born within 90 s after the window. The verdict is the
criterion of 19/11, read at the round nearest 5 h of the
window's life (4.5 to 5.5 h), with 90,000 messages an hour or more on average up to it:
  peak under 1.0 GB and allocator under 250 MB   fixed
  one of the two                                  partial
  neither                                         not fixed
"""
import argparse, datetime, json, os, re, socket, subprocess, time

WINDOW = "/Applications/Argos.app/Contents/MacOS/argos"
HOME = os.environ.get("ARGOS_HOME", os.path.expanduser("~/.argos"))
SOCK = os.path.join(HOME, "argosd.sock")
ARGOSD = os.path.join(HOME, "bin", "argosd")

AGE_FROM, AGE_TO = 4.5, 5.5      # hours of the window's life: the age the before was read at
PEAK_MAX, MALLOC_MAX = 1024, 250  # MB
BUSY = 90_000                     # messages an hour, at least, on average over the rounds up to the one judged
UNIT = {"K": 1 / 1024, "M": 1, "G": 1024}


def size_mb(text):
    """A vmmap or footprint size (`95.6M`, `1.5G`, `824` bytes) in MB."""
    if text[-1] in UNIT:
        return float(text[:-1]) * UNIT[text[-1]]
    return float(text) / (1024 * 1024)


def parse_footprint(text):
    """The sum of the processes' own `name [pid]: ... Footprint:` lines of a footprint output, in MB
    (never its `Summary Footprint:`, which repeats them); None with none."""
    found = re.findall(r"^\S.*\[\d+\]:.*?Footprint:\s+([\d.]+)\s+([KMG])B", text, re.M)
    return sum(float(n) * UNIT[u] for n, u in found) if found else None


SIZE = r"([\d.]+[KMG]?)"
REGION = re.compile(rf"^(\S.*?)\s+{SIZE}\s+{SIZE}\s+{SIZE}\s+{SIZE}\s+{SIZE}\s+{SIZE}\s+{SIZE}\s+\d+\s*$")


def parse_vmmap(text):
    """From `vmmap --summary`: the peak footprint, the bytes live in the malloc zones (the TOTAL line
    with the allocation count), and the dirty plus swapped bytes of the graphics regions and of
    WebAssembly Memory, all in MB (None when the output has no such line)."""
    peak = re.search(r"Physical footprint \(peak\):\s+([\d.]+[KMG])", text)
    zone = re.search(r"^TOTAL\s+\S+\s+\S+\s+\S+\s+\S+\s+\d+\s+([\d.]+[KMG])", text, re.M)
    graphics = wasm = None
    for line in text.splitlines():
        m = REGION.match(line)
        if not m or m.group(1).startswith(("TOTAL", "REGION", "=")):
            continue
        name, held = m.group(1), size_mb(m.group(4)) + size_mb(m.group(5))
        if "(graphics)" in name:
            graphics = (graphics or 0) + held
        elif name.startswith("WebAssembly Memory"):
            wasm = (wasm or 0) + held
    return {
        "peak_mb": size_mb(peak.group(1)) if peak else None,
        "malloc_live_mb": size_mb(zone.group(1)) if zone else None,
        "graphics_mb": graphics,
        "wasm_mb": wasm,
    }


def renderer(home=HOME):
    """What `<ARGOS_HOME>/renderer` says, as the window's shell reads it (argos_core::renderer)."""
    try:
        with open(os.path.join(home, "renderer")) as f:
            return "dom" if f.read().strip() == "dom" else "webgl"
    except OSError:
        return "webgl"


def cpu_seconds(text):
    """`ps -o time=` (`[[dd-]hh:]mm:ss.cc`) in seconds."""
    text = text.strip()
    days, _, clock = text.rpartition("-")
    parts = [float(p) for p in clock.split(":")]
    seconds = sum(p * 60 ** i for i, p in enumerate(reversed(parts)))
    return seconds + (int(days) * 86400 if days else 0)


# What the rounds read from the Mac.

def run(*cmd, timeout=60):
    return subprocess.run(cmd, capture_output=True, text=True, timeout=timeout,
                          env={**os.environ, "LC_ALL": "C"}).stdout


def started(pid):
    out = run("ps", "-o", "lstart=", "-p", str(pid)).strip()
    return datetime.datetime.strptime(out, "%a %b %d %H:%M:%S %Y") if out else None


def processes():
    """(pid, program, command line) of every process: the program finds the window, the command line
    tells argosd from its `mcp`s."""
    def table(field):
        for line in run("ps", "-axo", f"pid=,{field}=").splitlines():
            pid, _, value = line.strip().partition(" ")
            yield int(pid), value.strip()
    programs = dict(table("comm"))
    return [(pid, programs.get(pid, ""), args) for pid, args in table("args")]


def window_and_content(procs):
    windows = [p for p, c, _ in procs if c == WINDOW]
    if len(windows) != 1:
        return None, None, None
    win, born = windows[0], started(windows[0])
    content = [p for p, c, _ in procs if c.endswith("/com.apple.WebKit.WebContent")
               and (s := started(p)) and 0 <= (s - born).total_seconds() <= 90]
    return win, born, content[0] if len(content) == 1 else None


PAGE_COUNTS = ("dom_nodes", "live", "screens", "lines", "pieces", "tabs")


def page_stats(home=HOME, now=None):
    """The page's own counts (`<ARGOS_HOME>/page-stats.json`, plan 2026-11-22) and their age in
    seconds; nothing from a window of before, or a file that does not read."""
    try:
        with open(os.path.join(home, "page-stats.json")) as f:
            v = json.load(f)
        out = {k: int(v[k]) for k in PAGE_COUNTS}
        # The old pages open in the band; a window from before the band writes none.
        out["pages"] = int(v.get("pages", 0))
        out["page_age_s"] = int((time.time() if now is None else now) - int(v["at"]))
        return out
    except (OSError, ValueError, KeyError, TypeError):
        return {}


def last_size(raw):
    """A session's size at the end of its `raw` message: the last resize, or the size it starts at."""
    size = [raw["cols"], raw["rows"]]
    for e in raw.get("events", []):
        if "resize" in e:
            size = [e["resize"]["cols"], e["resize"]["rows"]]
    return size


def resized(before, row):
    """How many sessions in both rounds changed size between them; None without both readings."""
    a, b = before.get("sizes"), row.get("sizes")
    if not a or not b:
        return None
    return sum(1 for k in a.keys() & b.keys() if a[k] != b[k])


def sizes(keys):
    """Each open session's size now, read by `raw` (which resizes nothing)."""
    s = socket.socket(socket.AF_UNIX)
    s.connect(SOCK)
    s.settimeout(30)
    f = s.makefile("rwb")
    send = lambda o: (f.write((json.dumps(o) + "\n").encode()), f.flush())
    send({"id": 1, "op": "hello", "version": 2})
    for i, k in enumerate(keys):
        send({"id": 100 + i, "op": "raw", "key": k})
    out, replies = {}, 0
    while replies < len(keys):
        line = f.readline()
        if not line:
            break
        m = json.loads(line)
        if m.get("kind") == "raw":
            out[m["key"]] = last_size(m)
        elif m.get("kind") == "reply" and m.get("id", 0) >= 100:
            replies += 1
    s.close()
    return out


def footprints(pids):
    if not pids:
        return None
    return parse_footprint(run("/usr/bin/footprint", *[a for p in pids for a in ("-p", str(p))], timeout=120))


def messages(secs=60):
    s = socket.socket(socket.AF_UNIX)
    s.connect(SOCK)
    f = s.makefile("rwb")
    send = lambda o: (f.write((json.dumps(o) + "\n").encode()), f.flush())
    send({"id": 1, "op": "hello", "version": 2})
    keys = None
    while keys is None:
        m = json.loads(f.readline())
        if m.get("kind") == "sessions":
            keys = [v["key"] for v in m["sessions"] if v.get("open")]
    for i, k in enumerate(keys):
        send({"id": 10 + i, "op": "attach", "key": k, "cols": 0, "rows": 0})
    s.settimeout(1.0)
    count, buf, start = 0, b"", time.time()
    while time.time() - start < secs:
        try:
            chunk = s.recv(1 << 16)
        except socket.timeout:
            continue
        if not chunk:
            break
        buf += chunk
        *lines, buf = buf.split(b"\n")
        count += sum(b'"kind":"output"' in l or b'"kind":"terminal_output"' in l for l in lines)
    s.close()
    return keys, count


def round_now():
    procs = processes()
    win, born, content = window_and_content(procs)
    row = {"at": datetime.datetime.now().isoformat(timespec="seconds"), "window": win,
           "window_born": born.isoformat() if born else None, "content": content,
           "renderer": renderer()}
    if content:
        row["footprint_mb"] = footprints([content])
        try:
            row.update(parse_vmmap(run("/usr/bin/vmmap", "--summary", str(content))))
        except (OSError, subprocess.SubprocessError):
            pass
        row["content_cpu_s"] = cpu_seconds(run("ps", "-o", "time=", "-p", str(content)) or "0")
    row["argosd_mb"] = footprints([p for p, _, a in procs if a == ARGOSD])
    row["argosd_mcp_mb"] = footprints([p for p, _, a in procs if a == ARGOSD + " mcp"])
    keys = []
    try:
        keys, row["messages_per_min"] = messages()
        row["sessions"] = len(keys)
    except (OSError, ValueError) as e:  # a socket that closes mid-read ends in an empty line, not JSON
        row["messages_error"] = str(e)
    try:
        row["sizes"] = sizes(keys)
    except (OSError, ValueError, KeyError) as e:
        row["sizes_error"] = str(e)
    row.update(page_stats())
    return row


def watch(a):
    for r in range(a.rounds):
        row = round_now()
        with open(a.log, "a") as out:
            out.write(json.dumps(row) + "\n")
        print(json.dumps(row), flush=True)
        if r + 1 < a.rounds:
            time.sleep(a.every * 60 - 60)


# The verdict.

def judge(peak, malloc):
    low_peak, low_malloc = peak < PEAK_MAX, malloc < MALLOC_MAX
    if low_peak and low_malloc:
        return "fixed"
    if low_peak or low_malloc:
        return "partial"
    return "not fixed"


def judged(rows):
    """(the verdict, the round judged or None, its age in hours or None) of one window's rounds."""
    rows = [r for r in rows if r.get("footprint_mb")]
    if not rows:
        return "open: no reading", None, None
    if len({(r["window"], r["content"]) for r in rows}) > 1:
        return "open: the window or its content process changed between rounds", None, None
    born = datetime.datetime.fromisoformat(rows[0]["window_born"])
    age = lambda r: (datetime.datetime.fromisoformat(r["at"]) - born).total_seconds() / 3600
    near = [r for r in rows if AGE_FROM <= age(r) <= AGE_TO and r.get("peak_mb") and r.get("malloc_live_mb")]
    if not near:
        return f"open: no round between {AGE_FROM} and {AGE_TO} h of the window's life with peak and allocator", None, None
    last = min(near, key=lambda r: abs(age(r) - 5))
    counted = [r["messages_per_min"] * 60 for r in rows if age(r) <= age(last) and r.get("messages_per_min") is not None]
    busy = sum(counted) / len(counted) if counted else 0
    if busy < BUSY:
        return f"open: {busy:,.0f} messages an hour on average, under {BUSY:,}", last, age(last)
    return judge(last["peak_mb"], last["malloc_live_mb"]), last, age(last)


def read_log(path):
    return [json.loads(l) for l in open(path) if l.strip()]


def verdict(a):
    rows = read_log(a.log[0])
    say, last, at = judged(rows)
    before = {}
    for r in rows:
        print(f"{r['at']}  footprint {r.get('footprint_mb')}  peak {r.get('peak_mb')}  allocator {r.get('malloc_live_mb')}  "
              f"graphics {r.get('graphics_mb')}  messages {(r.get('messages_per_min') or 0) * 60:,.0f}/h"
              + (f"  nodes {r['dom_nodes']}  lines {r['lines']}  pieces {r['pieces']}  tabs {r['tabs']}  pages {r.get('pages', 0)}" if "dom_nodes" in r else "")
              + (f"  resized {n}" if (n := resized(before, r)) is not None else ""))
        before = r
    if last:
        print(f"judged: the round at {at:.1f} h, peak {last['peak_mb']:.0f} MB, allocator {last['malloc_live_mb']:.0f} MB")
    print(say)


FIELDS = ["renderer", "footprint_mb", "peak_mb", "malloc_live_mb", "graphics_mb", "wasm_mb",
          "content_cpu_s", "argosd_mb", "argosd_mcp_mb", "sessions"]


def compare_rows(logs):
    """For each log, the judged round's fields and the verdict, side by side."""
    out = []
    for rows in logs:
        say, last, at = judged(rows)
        out.append({"verdict": say, "age_h": round(at, 1) if at else None,
                    **{k: (last or {}).get(k) for k in FIELDS}})
    return out


def compare(a):
    table = compare_rows([read_log(p) for p in a.log])
    for k in ["verdict", "age_h", *FIELDS]:
        print(f"{k:16}" + "".join(f"{str(t[k]):>22}" for t in table))


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    sub = p.add_subparsers(dest="cmd", required=True)
    w = sub.add_parser("watch")
    w.add_argument("--log", required=True)
    w.add_argument("--every", type=float, default=30)
    w.add_argument("--rounds", type=int, default=11)
    v = sub.add_parser("verdict")
    v.add_argument("--log", required=True, action="append")
    c = sub.add_parser("compare")
    c.add_argument("--log", required=True, action="append")
    a = p.parse_args()
    {"watch": watch, "verdict": verdict, "compare": compare}[a.cmd](a)
