import os, sys, time
commands = os.path.join(os.environ.get("TMPDIR", "/tmp"), "rustcord-dev-input.txt")
end = time.time() + 10
while os.path.exists(commands) and time.time() < end: time.sleep(0.05)
with open(commands + ".new", "w", encoding="utf-8") as f: f.write(sys.argv[1] + "\n")
os.rename(commands + ".new", commands)
end = time.time() + 10
while os.path.exists(commands) and time.time() < end: time.sleep(0.05)
if os.path.exists(commands): print("NOT READ:", sys.argv[1]); os.remove(commands)
time.sleep(0.4)
