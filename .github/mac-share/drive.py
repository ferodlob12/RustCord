# Temporary: drives a demo RustCord on a Mac through its developer hooks, and photographs it.
import os, struct, subprocess, sys, time
name, out, tools = sys.argv[1], sys.argv[2], sys.argv[3]
steps = sys.argv[4:]
tmp = os.environ.get("TMPDIR", "/tmp")
commands = os.path.join(tmp, "rustcord-dev-input.txt")
def send(line):
    end = time.time() + 10
    while os.path.exists(commands) and time.time() < end: time.sleep(0.05)
    with open(commands + ".new", "w") as f: f.write(line + "\n")
    os.rename(commands + ".new", commands)
    end = time.time() + 10
    while os.path.exists(commands) and time.time() < end: time.sleep(0.05)
    if os.path.exists(commands): print("NOT READ:", line); os.remove(commands)
    time.sleep(0.4)
size = (1280, 800)
def shot(what):
    global size
    raw = os.path.join(out, f"{name}-{what}.raw")
    for _ in range(2):
        if os.path.exists(raw): os.remove(raw)
        send("shot " + raw)
        end = time.time() + 6
        while not os.path.exists(raw) and time.time() < end: time.sleep(0.05)
        time.sleep(0.3)
    if not os.path.exists(raw): print("NO FRAME:", what); return
    data = open(raw, "rb").read(); os.remove(raw)
    w, h = struct.unpack("<II", data[:8]); size = (w, h)
    rgb = bytearray(w * h * 3)
    rgb[0::3], rgb[1::3], rgb[2::3] = data[8::4], data[9::4], data[10::4]
    open(os.path.join(out, f"{name}-{what}.ppm"), "wb").write(b"P6\n%d %d\n255\n" % (w, h) + rgb)
    print("shot", what, w, h)
def dialog():
    # The Go Live window, as share_picker_ui in golive.rs lays it out.
    W, H = size
    width = int(min(W - 48, 960)); height = int(min(H - 80, 720))
    return (W - width) / 2, (H - height - 24) / 2, width, height
def tab(index, count):
    left, top, width, _ = dialog()
    each = (width - 48 - 4 - 4 * count) / count
    return left + 24 + 4 + index * (each + 4) + each / 2, top + 43
def tile(index):
    left, top, width, _ = dialog()
    each = int(min((width - 64) / 2, 447))
    return left + 24 + index * (each + 16) + each / 2, top + 8 + 70 + 8 + 60
def bar():
    # How bright the top of the screen is: the menu bar is light, Apple's chooser dark.
    png, bmp = os.path.join(out, "bar.png"), os.path.join(out, "bar.bmp")
    subprocess.run(["screencapture", "-x", png])
    subprocess.run(["sips", "-s", "format", "bmp", png, "--out", bmp], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    d = open(bmp, "rb").read()
    start, w, h, bpp = struct.unpack("<I", d[10:14])[0], *struct.unpack("<ii", d[18:26]), struct.unpack("<H", d[28:30])[0]
    row, n = ((w * bpp + 31) // 32) * 4, bpp // 8
    y = 12 if h < 0 else abs(h) - 1 - 12
    line = d[start + y * row:start + y * row + row]
    px = [line[x * n:x * n + 3] for x in range(700, 1300, 10)]
    return sum(sum(p) / 3 for p in px) / len(px)
def chooser(limit):
    began = time.time()
    while time.time() - began < limit:
        if bar() < 110:
            print("CHOOSER ON SCREEN after %.0f s" % (time.time() - began)); time.sleep(2); return True
        time.sleep(1)
    print("NO CHOOSER within %d s" % limit); return False
def answer(limit):
    log, began = os.path.join(out, name + ".log"), time.time()
    while time.time() - began < limit:
        said = [l.strip() for l in open(log, errors="replace") if "chooser: " in l and "present" not in l]
        if said: print("ANSWER after %.1f s: %s" % (time.time() - began, said[-1])); return
        time.sleep(0.2)
    print("NO ANSWER within %d s" % limit)
for step in steps:
    op, _, rest = step.partition(":")
    if op == "chooser":
        if not chooser(int(rest)): break
        continue
    if op == "answer": answer(int(rest)); continue
    if op == "wait": time.sleep(float(rest))
    elif op == "shot": shot(rest)
    elif op == "tab": send("click %d %d" % tab(*map(int, rest.split("/"))))
    elif op == "tile": send("click %d %d" % tile(int(rest)))
    elif op == "in": send(rest)
    elif op == "screen": subprocess.run(["screencapture", "-x", os.path.join(out, f"{name}-{rest}.png")])
    elif op == "click":
        x, y = rest.split()
        subprocess.run([os.path.join(tools, "click"), x, y]); time.sleep(1)
        subprocess.run([os.path.join(tools, "click"), x, y, "click"])
