# homelab-manager shop rules 1
"""Price rules for the shop editor (EconomyCraft prices.json).

Reads a JSON request on stdin:
  {"dir": server data dir, "rules": {...}, "changes": [{"id", "buy", "sell", "sellEdited"}]}
and prints {"changes": [{"id", "oldBuy", "oldSell", "buy", "sell", "why"}], "notes": [...]}:
every price that changes because of the edits, following the rules:
  sellFollowsBuy + sellPercent  sell price = that % of the buy price
  craftedFollow                 crafted items move with their ingredients: if the ingredients
                                get 20% dearer, so does the item (keeps any premium you set)
  niceNumbers                   round buy prices ($1,250 not $1,237)
  fixed                         items the rules never change
Other modes ("mode" in the request):
  rarity   -> {"items": {id: tier}}: each item's rarity (common .. legendary)
  adjust   -> like a preview, but every price is set from the baseline price times its
              rarity tier's multipliers (rules.rarity.tiers), then checked as below
  rebase   -> saves the current prices as the baseline (what "adjust" starts from)
Always: buying costs more than selling, and buying the ingredients, crafting and selling
never makes money. Nothing is written; the app saves what the owner accepts."""
import collections, glob, json, math, os, re, sys, zipfile

req = json.load(sys.stdin)
DATA = req["dir"]
PRICES = DATA + "/config/economycraft/prices.json"
CACHE = "/opt/homelab/shop-recipes-2.json"
rules = {"sellFollowsBuy": True, "sellPercent": 25, "craftedFollow": True, "niceNumbers": True, "fixed": []}
rules.update(req.get("rules") or {})
pct = max(0.0, min(float(rules["sellPercent"]), 90.0)) / 100
fixed = set(rules.get("fixed") or [])


# ---------------------------------------------------------------- recipes (cached per mod set)
def jar_list():
    j = sorted(glob.glob(DATA + "/libraries/net/neoforged/minecraft-server-patched/*/minecraft-server-patched-*.jar"))[-1:]
    return j + sorted(glob.glob(DATA + "/mods/*.jar"))


def build_recipes(jars):
    raw, tags = [], collections.defaultdict(list)
    for j in jars:
        try:
            z = zipfile.ZipFile(j)
        except Exception:
            continue
        for n in z.namelist():
            parts = n.split("/")
            if len(parts) >= 4 and parts[0] == "data" and parts[2] in ("recipe", "recipes") and n.endswith(".json"):
                try:
                    raw.append(json.loads(z.read(n)))
                except Exception:
                    pass
            elif len(parts) >= 5 and parts[0] == "data" and parts[2] == "tags" and parts[3] in ("item", "items") and n.endswith(".json"):
                try:
                    tags[parts[1] + ":" + "/".join(parts[4:])[:-5]] += json.loads(z.read(n)).get("values", [])
                except Exception:
                    pass

    def expand(tag, seen):
        out = []
        for v in tags.get(tag, []):
            v = v["id"] if isinstance(v, dict) else v
            if v.startswith("#"):
                if v[1:] not in seen:
                    seen.add(v[1:])
                    out += expand(v[1:], seen)
            else:
                out.append(v)
        return out

    def opts(ing):
        if isinstance(ing, list):
            return [x for i in ing for x in opts(i)]
        if isinstance(ing, dict):
            if "tag" in ing:
                return expand(ing["tag"], set())
            if "item" in ing:
                return [ing["item"]]
            if "items" in ing:
                return opts(ing["items"])
            return []
        if isinstance(ing, str):
            return expand(ing[1:], set()) if ing.startswith("#") else [ing]
        return []

    out = []
    for r in raw:
        t, res = r.get("type", ""), r.get("result")
        if isinstance(res, str):
            item, cnt = res, 1
        elif isinstance(res, dict):
            item, cnt = res.get("id") or res.get("item"), res.get("count", 1)
        else:
            continue
        if not item:
            continue
        if t == "minecraft:crafting_shaped":
            key = r.get("key", {})
            ins = [opts(key[ch]) for row in r.get("pattern", []) for ch in row if ch != " " and ch in key]
        elif t == "minecraft:crafting_shapeless":
            ins = [opts(i) for i in r.get("ingredients", [])]
        elif t in ("minecraft:smelting", "minecraft:blasting", "minecraft:smoking", "minecraft:campfire_cooking", "minecraft:stonecutting"):
            ins = [opts(r.get("ingredient"))]
        elif t == "minecraft:crafting_transmute":
            ins = [opts(r.get("input")), opts(r.get("material"))]
        elif t == "minecraft:smithing_transform":
            ins = [opts(r.get("template")), opts(r.get("base")), opts(r.get("addition"))]
        else:
            continue
        # copying recipes (a smithing template + diamonds -> 2 templates) say nothing about price
        if ins and all(ins) and not any(item in slot for slot in ins):
            out.append([item, cnt, ins])
    return out


jars = jar_list()
key = [[j, os.path.getsize(j)] for j in jars]
try:
    cache = json.load(open(CACHE))
    if cache.get("key") != key:
        raise ValueError
    recipes = cache["recipes"]
except (OSError, ValueError, KeyError):
    recipes = build_recipes(jars)
    try:
        json.dump({"key": key, "recipes": recipes}, open(CACHE, "w"))
    except OSError:
        pass

by_out, uses = collections.defaultdict(list), collections.defaultdict(set)
for i, (o, c, ins) in enumerate(recipes):
    by_out[o].append(i)
    for slot in ins:
        for x in slot:
            uses[x].add(i)

# ---------------------------------------------------------------- prices
p = json.load(open(PRICES))
old = {k: (v.get("unit_buy", 0), v.get("unit_sell", 0)) for k, v in p.items() if not k.startswith("_") and isinstance(v, dict)}
cur = dict(old)
why = {}
CAT = {k: v.get("category", "") for k, v in p.items() if not k.startswith("_") and isinstance(v, dict)}


def nice(x):
    if not rules["niceNumbers"] or x < 100:
        return max(1, int(round(x)))
    step = 5 if x < 1000 else (50 if x < 10000 else 500)
    return int(round(x / step) * step)


def short(i):
    return i.split(":", 1)[1].replace("_", " ")


# ---------------------------------------------------------------- rarity
TIERS = ["common", "uncommon", "rare", "epic", "legendary"]
_L = """nether_star beacon dragon_egg dragon_head heavy_core mace enchanted_golden_apple conduit netherite_block
recovery_compass""".split()
_E = """elytra totem_of_undying trident netherite_ingot netherite_scrap ancient_debris netherite_upgrade_smithing_template
shulker_shell wither_skeleton_skull heart_of_the_sea echo_shard sniffer_egg end_crystal dragon_breath ominous_trial_key
music_disc_pigstep music_disc_otherside music_disc_relic music_disc_5 music_disc_creator""".split()
_R = """diamond emerald ghast_tear golden_apple name_tag nautilus_shell turtle_scute breeze_rod sponge wet_sponge ominous_bottle
trial_key goat_horn disc_fragment_5 experience_bottle phantom_membrane rabbit_foot totem enchanting_table
budding_amethyst spawner""".split()
_U = """iron_ingot gold_ingot raw_iron raw_gold redstone lapis_lazuli quartz ender_pearl blaze_rod slime_ball honey_bottle
honeycomb glowstone_dust magma_cream saddle obsidian crying_obsidian amethyst_shard prismarine_shard prismarine_crystals
glow_ink_sac armadillo_scute ender_eye nether_wart chorus_fruit end_stone shroomlight blue_ice packed_ice
glistering_melon_slice golden_carrot spider_eye fermented_spider_eye""".split()
FIXED_TIER = {}
for t, names in (("legendary", _L), ("epic", _E), ("rare", _R), ("uncommon", _U)):
    for n in names:
        FIXED_TIER.setdefault("minecraft:" + n, t)
TREASURE = ("mending", "frost_walker", "soul_speed", "swift_sneak", "wind_burst", "binding_curse", "vanishing_curse")


def guess_tier(k):
    s = k.split(":", 1)[1]
    if k in FIXED_TIER:
        return FIXED_TIER[k]
    if s.endswith("_armor_trim_smithing_template") or s.endswith("shulker_box"):
        return "epic"
    if s.startswith("enchanted_book"):
        return "epic" if any(t in s for t in TREASURE) else "rare"
    if s.startswith("music_disc"):
        return "rare"
    if s.endswith(("_diamond_ore", "diamond_ore")) or s.endswith(("_emerald_ore", "emerald_ore")):
        return "rare"
    if s.endswith("_ore") or s.startswith("raw_"):
        return "uncommon"
    if "potion" in s or s.startswith(("arrow_of_", "splash_", "lingering_")):
        return "uncommon"
    return None


def rarity_map():
    rank = {t: i for i, t in enumerate(TIERS)}
    tier = {}
    for k in cur:
        g = guess_tier(k)
        if g:
            tier[k] = g
    # crafted items: as rare as the rarest ingredient of their least-rare recipe
    for _ in range(12):
        moved = False
        for k in cur:
            if k in FIXED_TIER or guess_tier(k) and k in tier and k not in by_out:
                continue
            best = None
            for ri in by_out.get(k, []):
                worst = 0
                for slot in recipes[ri][2]:
                    worst = max(worst, min(rank.get(tier.get(x, "common"), 0) for x in slot))
                best = worst if best is None else min(best, worst)
            if best is None:
                continue
            g = guess_tier(k)
            t = TIERS[max(best, rank[g]) if g else best]
            if tier.get(k) != t:
                tier[k] = t
                moved = True
        if not moved:
            break
    for k in cur:
        tier.setdefault(k, "common")
    for k, t in ((rules.get("rarity") or {}).get("overrides") or {}).items():
        if k in tier and t in TIERS:
            tier[k] = t
    return tier


MODE = req.get("mode", "preview")
BASELINE = DATA + "/config/economycraft/homelab-baseline.json"
if MODE == "sales":
    # What players sold to / bought from the shop over the last 7 days: {id: [sold, $ paid out, bought, $ taken in]}
    import time as _t, datetime as _dt
    since = _t.time() - 7 * 86400
    out = {}
    for f in sorted(glob.glob(DATA + "/config/economycraft/logs/transactions-*.log"))[-8:]:
        try:
            fh = open(f, errors="replace")
        except OSError:
            continue
        for line in fh:
            try:
                t = json.loads(line)
                ts = _dt.datetime.fromisoformat(t["time"][:19] + "+00:00").timestamp()
                src, item = t.get("source", ""), t.get("item")
            except Exception:  # one odd log line mustn't blank the whole week
                continue
            if ts < since or not item or src not in ("economycraft:shop_sale", "economycraft:shop_purchase"):
                continue
            m = re.match(r"(\d+)x ", t.get("detail", ""))
            n = int(m.group(1)) if m else 1
            r = out.setdefault(item, [0, 0, 0, 0])
            if src.endswith("sale"):
                r[0] += n
                r[1] += abs(int(t.get("amount", 0)))
            else:
                r[2] += n
                r[3] += abs(int(t.get("amount", 0)))
    print(json.dumps({"items": out}))
    sys.exit(0)
if MODE == "item":
    # One item: what it's made from (cheapest recipe), what uses it, and a suggested price from its parts.
    it = req.get("item", "")
    made, mat_buy, mat_sell = [], None, None
    for ri in by_out.get(it, []):
        o, n, ins = recipes[ri]
        if it in [x for slot in ins for x in slot]:
            continue
        cb = cs = 0
        parts = collections.Counter()
        ok = True
        for slot in ins:
            priced = [x for x in slot if x in cur]
            if not priced:
                ok = False
                break
            pick = min(priced, key=lambda x: cur[x][0] or 10 ** 9)
            parts[pick] += 1
            cb += cur[pick][0]
            cs += cur[pick][1]
        if ok and (mat_buy is None or cb / n < mat_buy):
            mat_buy, mat_sell = cb / n, cs / n
            made = [{"id": k, "count": c, "per": n} for k, c in parts.items()]
    used = sorted({recipes[ri][0] for ri in uses.get(it, ()) if recipes[ri][0] != it})[:40]
    print(json.dumps({
        "madeFrom": made, "usedIn": used,
        "materialBuy": round(mat_buy, 2) if mat_buy is not None else None,
        "materialSell": round(mat_sell, 2) if mat_sell is not None else None,
        "suggestedBuy": nice(mat_buy * 1.1) if mat_buy else None,
        "suggestedSell": int(mat_sell * 0.75) if mat_sell else None,
    }))
    sys.exit(0)
if MODE == "rarity":
    print(json.dumps({"items": rarity_map()}))
    sys.exit(0)
if MODE == "rebase":
    json.dump({k: list(v) for k, v in old.items()}, open(BASELINE + ".tmp", "w"))
    os.replace(BASELINE + ".tmp", BASELINE)
    print(json.dumps({"ok": True}))
    sys.exit(0)

user = set()
if MODE == "adjust":
    # Every price from the baseline (the shop as it was before any rarity adjusting) times its tier.
    try:
        base = {k: tuple(v) for k, v in json.load(open(BASELINE)).items()}
    except (OSError, ValueError):
        base = dict(old)
        json.dump({k: list(v) for k, v in old.items()}, open(BASELINE, "w"))
    tiers = {t.get("name"): t for t in ((rules.get("rarity") or {}).get("tiers") or [])}
    rmap = rarity_map()
    for k in cur:
        if k in fixed or CAT.get(k) == "misc":
            continue
        b0, s0 = base.get(k, old[k])
        t = tiers.get(rmap[k], {})
        bm, sm = float(t.get("buy", 1)), float(t.get("sell", 1))
        nb = (b0 if bm == 1 else nice(b0 * bm)) if (b0 > 0 and t.get("buyable", True)) else 0
        ns = int(s0 * sm) if t.get("sellable", True) else 0
        if (nb, ns) != old[k]:
            cur[k] = (nb, ns)
            why[k] = "%s: buy x%g, sell x%g%s" % (rmap[k].capitalize(), bm, sm, "" if t.get("buyable", True) or not b0 else ", not for sale")
    rules["craftedFollow"] = False      # every item already has its own price

for ch in (req.get("changes", []) if MODE != "adjust" else []):
    k = ch["id"]
    if k not in cur:
        continue
    b, s = max(0, int(ch["buy"])), max(0, int(ch["sell"]))
    if rules["sellFollowsBuy"] and not ch.get("sellEdited") and b != old[k][0] and b > 0:
        s = int(b * pct)
        why[k] = "you changed it (sell = %d%% of buy)" % round(pct * 100)
    else:
        why[k] = "you changed it"
    cur[k] = (b, s)
    user.add(k)


def recipe_cost(i, which, prices=None):
    """Cheapest total of one recipe's ingredients (buy=0 / sell=1), or None if any slot has no price."""
    prices = prices or cur
    total = 0
    for slot in recipes[i][2]:
        vals = [prices[x][which] for x in slot if x in prices and prices[x][which] > 0]
        if not vals:
            return None
        total += min(vals)
    return total


if rules["craftedFollow"]:
    queue, seen = collections.deque(user), collections.Counter()
    while queue:
        c = queue.popleft()
        for ri in sorted(uses.get(c, ())):
            o = recipes[ri][0]
            if o not in cur or o in user or o in fixed or CAT.get(o) == "misc" or seen[o] >= 3:
                continue
            # the recipe that uses the changed ingredient; the item moves by the same % as its ingredients
            ob, os_ = cur[o]
            rb = rs = None
            src = None
            for rj in by_out[o]:
                if not any(c in slot for slot in recipes[rj][2]):
                    continue
                nb_, ob_ = recipe_cost(rj, 0), recipe_cost(rj, 0, old)
                ns_, os2 = recipe_cost(rj, 1), recipe_cost(rj, 1, old)
                if nb_ and ob_:
                    rb, src = nb_ / ob_, rj
                if ns_ and os2:
                    rs = ns_ / os2
                if rb is not None:
                    break
            if rb is None and rs is None:
                continue
            nb = nice(old[o][0] * rb) if (rb is not None and old[o][0] > 0) else ob
            ns = int(old[o][1] * rs) if (rs is not None and old[o][1] > 0) else os_
            if (nb, ns) != (ob, os_):
                cur[o] = (nb, ns)
                ing = recipes[src][2] if src is not None else []
                names = sorted({short(x) for slot in ing for x in slot if x in user or x in why})[:2]
                why[o] = "made from " + (", ".join(names) if names else short(c))
                seen[o] += 1
                queue.append(o)

# ---------------------------------------------------------------- always-on protections
VILLAGER = {"emerald": 3, "emerald_block": 27, "experience_bottle": 3, "bread": 1, "apple": 2, "pumpkin_pie": 2,
            "cookie": 1, "cooked_chicken": 1, "cooked_porkchop": 2, "brick": 1}


def gear_cap(s):
    # Diamond/iron gear used to be capped low because villagers sell it for emeralds. The server's
    # bank helper now limits how much gear each player can sell a day instead, so gear can sell
    # for a fair share of its materials here.
    return None


touched = set(why)
if MODE == "adjust":
    touched = set(cur)
for k in list(touched):
    b, s = cur[k]
    s_name = k.split(":", 1)[1]
    cap = VILLAGER.get(s_name, gear_cap(s_name))
    if cap is not None and s > cap:
        cur[k] = (b, cap)
        why[k] = why.get(k, "") + "; sell kept at $%d (villagers sell it cheap)" % cap
    b, s = cur[k]
    if b > 0 and s >= b:
        cur[k] = (b, b // 2)
        why[k] = why.get(k, "") + "; sell lowered below buy"

# buying ingredients -> crafting -> selling must never make money
check = set()
for k in touched:
    check |= uses.get(k, set())
    check |= set(by_out.get(k, []))
for ri in sorted(check):
    o, n, _ = recipes[ri]
    if o not in cur or not cur[o][1]:
        continue
    cb = recipe_cost(ri, 0)
    if cb is not None and cur[o][1] * n > cb:
        cur[o] = (cur[o][0], int(cb // n))
        why[o] = why.get(o, "") + ("; " if o in why else "") + "sell lowered so crafting it isn't free money"

out = [{"id": k, "oldBuy": old[k][0], "oldSell": old[k][1], "buy": cur[k][0], "sell": cur[k][1], "why": why.get(k, "")}
       for k in cur if cur[k] != old[k]]
out.sort(key=lambda c: (c["id"] not in user, c["id"]))
notes = []
if len(recipes) == 0:
    notes.append("Couldn't read any recipes, so crafted items weren't updated.")
print(json.dumps({"changes": out, "notes": notes}))
