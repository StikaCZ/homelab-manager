"""homelab-manager: make a Terraria world by answering the server's own new-world questions.

Config files can't choose the world evil (Corruption or Crimson), but the server's console
asks for it when you make a world by hand. This starts a temporary copy of the server,
answers each question as it comes up, waits until the world is saved (the world list shows
again), then stops the copy. Prints the new world's file name.

Input (JSON on stdin): {"cmd": [...docker run...], "name": container name, "dir": host worlds
folder, "answers": [[regex, answer, optional?], ...], "timeout": seconds}
"""
import json
import os
import re
import select
import subprocess
import sys
import time

a = json.load(sys.stdin)
d = a["dir"]


def worlds():
    return {f: os.path.getmtime(os.path.join(d, f)) for f in os.listdir(d) if f.endswith(".wld")}


before = worlds()
start = time.time()
deadline = start + int(a.get("timeout", 1500))
p = subprocess.Popen(a["cmd"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
answers = a["answers"]
buf, tail, step, done = "", "", 0, False
try:
    while time.time() < deadline:
        ready, _, _ = select.select([p.stdout], [], [], 2)
        if ready:
            chunk = os.read(p.stdout.fileno(), 65536)
            if not chunk:
                break
            text = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07|\x1b[=>]", "", chunk.decode("utf-8", "replace"))
            buf += text
            tail = (tail + text)[-4000:]
        # An answer marked optional (a question only some versions ask) is skipped if the
        # world list comes back first.
        if step < len(answers) and re.search(answers[step][0], buf):
            p.stdin.write((answers[step][1] + "\n").encode())
            p.stdin.flush()
            buf, step = "", step + 1
        elif (step >= len(answers) or (len(answers[step]) > 2 and answers[step][2])) and "Choose World:" in buf:
            done = True
            break
finally:
    subprocess.run(["docker", "kill", a["name"]], capture_output=True)
    try:
        p.wait(60)
    except Exception:
        p.kill()

if not done:
    last = "\n".join(l for l in tail.splitlines() if l.strip())[-700:]
    sys.exit("The world wasn't finished in time. The last thing the server said:\n" + last)
new = [f for f, t in worlds().items() if t >= start - 5 and before.get(f) != t]
if not new:
    sys.exit("The server said it was done, but no new world file appeared.")
print(max(new, key=lambda f: os.path.getmtime(os.path.join(d, f))))
