#!/usr/bin/env python3
"""Apply unlock-rules.json to the server (run ON the server, from this folder):

    python3 build_unlocks.py            # show what would change
    python3 build_unlocks.py apply      # write it, then run /reload in game (or restart)

It rewrites, from the one rules file:
  - the homelab datapack's unlock checks (hl:unlocks) and the scoreboard objectives they need,
  - the "how to unlock" text and rules in /opt/homelab/rare-shop.json (read by the bank helper,
    which also grants unlocks from players' saved statistics for things done in the past).
Per-item smithing-template unlocks and the item lists/prices are kept as they are."""
import json, os, shutil, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
WORLD = "/opt/homelab/minecraft/data/minecraft2"
FN = WORLD + "/datapacks/homelab/data/hl/function"
SHOP = "/opt/homelab/rare-shop.json"
APPLY = "apply" in sys.argv

rules = json.load(open(os.path.join(HERE, "unlock-rules.json")))["groups"]
shop = json.load(open(SHOP))
KINDS = {"mined": "m", "killed": "k", "crafted": "c", "used": "u"}

objectives = {}


def obj(kind, thing):
    name = "hl.%s.%s" % (KINDS[kind], thing)
    objectives[name] = "minecraft.%s:minecraft.%s" % (kind, thing)
    return name


def selector(tag, option):
    scores = ",".join("%s=1.." % obj(k, t) for k, t in option if k != "adv")
    advs = ",".join("minecraft:%s=true" % t for k, t in option if k == "adv")
    parts = ["tag=!" + tag] + (["scores={%s}" % scores] if scores else []) + (["advancements={%s}" % advs] if advs else [])
    return "@a[%s]" % ",".join(parts)


lines = ["schedule function hl:unlocks 20t replace"]
for g in shop["groups"]:
    r = rules.get(g["key"])
    if not r or g.get("each"):
        continue
    for option in r["need"]:
        for k, t in option:
            if k not in KINDS and k != "adv":
                sys.exit("unknown step %r in %s" % (k, g["key"]))
        lines.append("execute as %s run function hl:unlock/%s" % (selector("hl.e." + g["key"], option), g["key"]))
    print("%-10s %-58s %s" % (g["key"], r["how"], r["need"]))
    if APPLY:
        g["how"], g["need"] = r["how"], r["need"]
        g["tag"] = "hl.e." + g["key"]
        g["fn"] = "hl:unlock/" + g["key"]

old = open(FN + "/unlocks.mcfunction").read().splitlines()
lines += [l for l in old if "hl.e.i." in l]        # per-item template unlocks stay as they are
load = open(FN + "/load.mcfunction").read()
missing = ["scoreboard objectives add %s %s" % (n, c) for n, c in objectives.items() if " %s " % n not in load]
print("unlock checks: %d, new scoreboard objectives: %s" % (len(lines) - 1, [m.split()[3] for m in missing] or "none"))

if APPLY:
    stamp = time.strftime("%Y%m%d-%H%M%S")
    shutil.copy2(FN + "/unlocks.mcfunction", FN + "/unlocks.mcfunction.before-" + stamp)
    shutil.copy2(SHOP, SHOP + ".before-" + stamp)
    open(FN + "/unlocks.mcfunction", "w").write("\n".join(lines) + "\n")
    if missing:
        open(FN + "/load.mcfunction", "a").write("\n".join(missing) + "\n")
    json.dump(shop, open(SHOP + ".tmp", "w"), indent=1)
    os.replace(SHOP + ".tmp", SHOP)
    print("applied - run /reload (or restart Minecraft); the bank helper picks up the rules within a minute")
