#!/usr/bin/env python3
# Installed by Homelab Manager: draws a Terraria world (.wld) as a PNG map.
# Usage: homelab-terraria-map <world.wld> <out.png>
# Writes <out.png>.status ("drawing", "done" or "error: ...") while it works.
# Only the Python standard library is used. tModLoader keeps modded blocks in a
# separate .twld file, so those show as empty space here.
import os, struct, sys, zlib

SKY, CAVE, HELL = (132, 170, 248), (38, 30, 24), (46, 14, 14)
DEFAULT_TILE, DEFAULT_WALL = (150, 128, 104), (62, 50, 42)
LIQUID = {1: (9, 61, 191), 2: (253, 32, 3), 3: (254, 194, 20)}
SHIMMER = (220, 150, 230)

# Map colours for common blocks (close to Terraria's own map).
TILE = {
    0: (151, 107, 75), 1: (128, 128, 128), 2: (28, 216, 94), 3: (27, 197, 109), 4: (253, 221, 3), 5: (151, 107, 75),
    6: (140, 101, 80), 7: (150, 67, 22), 8: (185, 164, 23), 9: (185, 194, 195), 10: (119, 105, 79), 11: (119, 105, 79),
    12: (174, 24, 69), 19: (191, 142, 111), 21: (233, 207, 94), 22: (98, 95, 167), 23: (141, 137, 223), 24: (122, 116, 218),
    25: (119, 101, 125), 30: (170, 120, 84), 32: (151, 135, 183), 37: (253, 62, 3), 38: (138, 138, 138), 39: (166, 75, 66),
    40: (146, 81, 68), 41: (66, 84, 109), 43: (84, 100, 63), 44: (107, 68, 99), 45: (185, 164, 23), 46: (185, 194, 195),
    47: (150, 67, 22), 48: (133, 133, 133), 51: (157, 176, 175), 52: (23, 177, 76), 53: (186, 168, 84), 54: (200, 246, 254),
    56: (87, 71, 94), 57: (68, 68, 76), 58: (142, 66, 66), 59: (92, 68, 73), 60: (143, 215, 29), 61: (135, 196, 26),
    62: (121, 176, 24), 63: (110, 140, 182), 64: (196, 96, 114), 65: (56, 150, 97), 66: (160, 118, 58), 67: (140, 58, 166),
    68: (125, 191, 197), 69: (190, 150, 92), 70: (93, 127, 255), 71: (182, 175, 130), 72: (182, 175, 130), 73: (27, 197, 109),
    74: (96, 197, 27), 75: (36, 36, 36), 76: (142, 66, 66), 80: (73, 120, 17), 81: (245, 133, 191), 82: (255, 120, 0),
    107: (11, 80, 143), 108: (91, 169, 169), 109: (78, 193, 227), 110: (48, 186, 135), 111: (231, 51, 85), 112: (103, 98, 122),
    113: (48, 208, 234), 115: (33, 132, 162), 116: (238, 225, 218), 117: (181, 172, 190), 118: (238, 225, 218),
    119: (107, 92, 108), 120: (92, 68, 73), 121: (11, 80, 143), 122: (91, 169, 169), 123: (106, 107, 118),
    124: (73, 51, 36), 130: (113, 101, 89), 131: (90, 90, 90), 140: (97, 52, 97), 145: (192, 30, 30), 146: (43, 192, 30),
    147: (211, 236, 241), 148: (180, 211, 220), 150: (128, 26, 52), 151: (190, 171, 94), 152: (128, 133, 184),
    157: (194, 51, 51), 158: (137, 74, 46), 159: (185, 164, 23), 160: (45, 208, 234), 161: (144, 195, 232),
    162: (184, 219, 240), 163: (174, 145, 214), 164: (218, 182, 204), 166: (129, 125, 93), 167: (62, 82, 114),
    168: (132, 157, 127), 169: (152, 171, 198), 170: (228, 219, 162), 179: (49, 134, 114), 180: (126, 134, 49),
    181: (134, 59, 49), 182: (43, 86, 140), 183: (121, 49, 134), 189: (223, 255, 255), 190: (182, 175, 130),
    191: (151, 107, 75), 192: (26, 196, 84), 193: (56, 121, 255), 194: (157, 157, 107), 195: (134, 22, 34),
    196: (147, 144, 178), 197: (97, 200, 225), 199: (216, 77, 77), 200: (147, 84, 105), 201: (208, 80, 80),
    202: (191, 76, 71), 203: (128, 44, 45), 204: (125, 55, 65), 205: (186, 50, 52), 206: (124, 175, 201),
    208: (88, 105, 118), 211: (191, 233, 115), 221: (239, 90, 50), 222: (231, 96, 228), 223: (57, 85, 101),
    224: (107, 132, 139), 225: (227, 125, 22), 226: (141, 56, 0), 229: (255, 156, 12), 230: (131, 79, 13),
    232: (183, 133, 81), 234: (53, 44, 41), 248: (219, 71, 38), 249: (235, 38, 231), 250: (86, 85, 92),
    251: (235, 150, 23), 252: (153, 131, 44), 253: (57, 48, 97), 272: (121, 119, 101), 273: (128, 128, 128),
    274: (190, 171, 94), 311: (117, 61, 25), 312: (204, 93, 73), 313: (87, 150, 154), 315: (113, 101, 89),
    321: (96, 77, 64), 322: (198, 170, 104), 325: (70, 70, 70), 326: (196, 64, 255), 327: (190, 171, 94),
    328: (153, 134, 102), 330: (150, 67, 22), 331: (185, 194, 195), 332: (185, 164, 23), 333: (128, 128, 128),
    346: (83, 46, 57), 367: (168, 178, 204), 368: (50, 46, 104), 369: (50, 46, 104), 370: (127, 116, 194),
    383: (168, 178, 204), 384: (73, 100, 146), 396: (198, 124, 78), 397: (212, 192, 100), 398: (100, 82, 126),
    399: (77, 76, 66), 400: (96, 68, 48), 401: (68, 60, 51), 402: (174, 168, 186), 403: (205, 152, 186),
    404: (212, 148, 88), 407: (140, 140, 140), 408: (85, 255, 160), 409: (122, 217, 232), 415: (249, 75, 7),
    416: (0, 160, 170), 417: (160, 87, 234), 418: (22, 173, 254), 459: (180, 180, 210), 460: (110, 110, 140),
    472: (65, 65, 65), 473: (110, 110, 110), 474: (155, 155, 155), 477: (25, 166, 108), 492: (78, 193, 227),
    495: (60, 60, 60), 496: (90, 90, 90), 498: (170, 170, 170), 500: (230, 220, 200), 507: (130, 90, 180),
    508: (240, 240, 100), 659: (80, 140, 120), 660: (160, 130, 90),
}
WALL = {
    1: (52, 52, 52), 2: (88, 61, 46), 3: (61, 58, 78), 4: (73, 51, 36), 5: (52, 52, 52), 6: (91, 30, 30),
    7: (27, 31, 42), 8: (31, 39, 26), 9: (41, 28, 36), 10: (74, 62, 12), 11: (46, 56, 59), 12: (75, 32, 11),
    13: (67, 37, 37), 14: (15, 15, 15), 15: (52, 43, 45), 16: (88, 61, 46), 17: (27, 31, 42), 18: (31, 39, 26),
    19: (41, 28, 36), 20: (15, 15, 15), 21: (200, 230, 240), 22: (113, 99, 99), 23: (38, 38, 43), 24: (53, 39, 41),
    27: (74, 52, 32), 28: (57, 55, 52), 34: (52, 46, 37), 40: (66, 85, 101), 41: (55, 47, 45), 54: (96, 91, 107),
    55: (64, 86, 39), 56: (43, 48, 82), 59: (51, 41, 32), 61: (36, 40, 50), 63: (31, 70, 40), 64: (55, 99, 26),
    65: (31, 70, 40), 66: (55, 99, 26), 67: (32, 83, 32), 68: (56, 79, 26), 69: (50, 42, 71), 70: (74, 110, 51),
    71: (78, 104, 115), 80: (40, 25, 52), 81: (73, 39, 44), 83: (56, 25, 36), 87: (73, 55, 32), 172: (110, 100, 80),
    178: (60, 59, 72), 179: (32, 32, 61), 180: (48, 46, 66), 183: (60, 52, 36), 187: (82, 70, 46), 216: (78, 60, 40),
    220: (73, 58, 44), 221: (74, 54, 28), 222: (70, 52, 43), 223: (61, 52, 52),
}


def main(src, out):
    status = out + ".status"

    def say(s):
        with open(status + ".tmp", "w") as f:
            f.write(s)
        os.replace(status + ".tmp", status)

    say("drawing")
    d = open(src, "rb").read()
    u32 = lambda p: struct.unpack_from("<I", d, p)[0]
    i32 = lambda p: struct.unpack_from("<i", d, p)[0]
    i16 = lambda p: struct.unpack_from("<h", d, p)[0]

    ver = i32(0)
    p = 4
    if ver >= 135:
        p += 8 + 4 + 8  # "relogic" + file type, revision, favourite flags
    sections = [i32(p + 2 + 4 * i) for i in range(i16(p))]
    p += 2 + 4 * len(sections)
    n_imp = i16(p)
    p += 2
    important = bytearray(n_imp)
    b, mask = 0, 0x80
    for i in range(n_imp):
        if mask == 0x80:
            b, mask = d[p], 1
            p += 1
        else:
            mask <<= 1
        important[i] = 1 if b & mask else 0

    # World header: name, seed…, then the size.
    def rstr(p):
        n = shift = 0
        while True:
            c = d[p]
            p += 1
            n |= (c & 0x7F) << shift
            shift += 7
            if c < 0x80:
                break
        return d[p:p + n].decode("utf-8", "replace"), p + n

    p = sections[0]
    _, p = rstr(p)
    if ver >= 179:
        p = p + 4 if ver == 179 else rstr(p)[1]
    if ver >= 181:
        p += 8 + 16
    p += 4 + 16
    max_y, max_x = i32(p), i32(p + 4)
    if not (100 < max_x < 20000 and 100 < max_y < 10000):
        raise ValueError("this doesn't look like a Terraria world file")

    # Full resolution: one pixel per block. Drawn column by column into three
    # colour planes (column-major), so a run of the same block is one fast slice.
    W, H = max_x, max_y
    R, G, B = bytearray(W * H), bytearray(W * H), bytearray(W * H)
    island_top = int(H * 0.18)  # floating islands live above this; the ground is below
    hell = H - 200
    # Sky: a gradient from deep blue at the top to pale near the ground.
    horizon = max(1, int(H * 0.35))
    sky = [(int(52 + 100 * min(1, y / horizon)), int(92 + 100 * min(1, y / horizon)), int(186 + 66 * min(1, y / horizon))) for y in range(H)]
    SKY_R, SKY_G, SKY_B = bytes(c[0] for c in sky), bytes(c[1] for c in sky), bytes(c[2] for c in sky)
    dim = lambda c, f: (int(c[0] * f), int(c[1] * f), int(c[2] * f))
    wall_cache = {}

    p = sections[1]
    tile_get = TILE.get
    last_ground = int(H * 0.3)
    for x in range(W):
        runs = []
        ground = H
        y = 0
        while y < H:
            h1 = d[p]
            p += 1
            h2 = h3 = 0
            if h1 & 1:
                h2 = d[p]
                p += 1
                if h2 & 1:
                    h3 = d[p]
                    p += 1
                    if h3 & 1:
                        p += 1  # header 4 (coatings): no data of its own
            colour = None
            if h1 & 2:
                if h1 & 0x20:
                    t = d[p] | (d[p + 1] << 8)
                    p += 2
                else:
                    t = d[p]
                    p += 1
                if t < n_imp and important[t]:
                    p += 4
                if h3 & 8:
                    p += 1
                colour = tile_get(t, DEFAULT_TILE)
                if ground == H and y >= island_top:
                    ground = y
            w = 0
            if h1 & 4:
                w = d[p]
                p += 1
                if h3 & 0x10:
                    p += 1
            lq = (h1 & 0x18) >> 3
            if lq:
                p += 1
            if h3 & 0x40:
                w |= d[p] << 8
                p += 1
            k = (h1 & 0xC0) >> 6
            if k == 1:
                rep = d[p]
                p += 1
            elif k >= 2:
                rep = d[p] | (d[p + 1] << 8)
                p += 2
            else:
                rep = 0
            if colour is None:
                if lq:
                    colour = SHIMMER if h3 & 0x80 else LIQUID.get(lq, LIQUID[1])
                    if w:
                        colour = dim(colour, 0.85)
                elif w:
                    # Background walls darker than blocks, so the shapes stand out.
                    colour = wall_cache.get(w)
                    if colour is None:
                        colour = wall_cache[w] = dim(WALL.get(w, DEFAULT_WALL), 0.72)
            if colour is not None:
                runs.append((y, rep + 1, colour))
            y += rep + 1

        # A column with no blocks at all (e.g. modded blocks that aren't in this file):
        # keep the ground where the last column had it, instead of sky all the way down.
        if ground == H:
            ground = last_ground
        last_ground = ground
        base = x * H
        # Empty space: sky above the ground, cave below, the underworld at the bottom.
        R[base:base + ground] = SKY_R[:ground]
        G[base:base + ground] = SKY_G[:ground]
        B[base:base + ground] = SKY_B[:ground]
        if hell > ground:
            n = hell - ground
            R[base + ground:base + hell] = bytes((CAVE[0],)) * n
            G[base + ground:base + hell] = bytes((CAVE[1],)) * n
            B[base + ground:base + hell] = bytes((CAVE[2],)) * n
        lo = max(ground, hell)
        n = H - lo
        R[base + lo:base + H] = bytes((HELL[0],)) * n
        G[base + lo:base + H] = bytes((HELL[1],)) * n
        B[base + lo:base + H] = bytes((HELL[2],)) * n
        for y0, n, (r, g, bl) in runs:
            a = base + y0
            R[a:a + n] = bytes((r,)) * n
            G[a:a + n] = bytes((g,)) * n
            B[a:a + n] = bytes((bl,)) * n
        if x % 400 == 0:
            say("drawing %d%%" % (x * 100 // W))

    # Rows for the PNG: pick every H-th byte of each plane (fast slicing), then interleave.
    comp = zlib.compressobj(6)
    parts = []
    row = bytearray(W * 3)
    for y in range(H):
        row[0::3] = R[y::H]
        row[1::3] = G[y::H]
        row[2::3] = B[y::H]
        parts.append(comp.compress(b"\x00" + bytes(row)))
    parts.append(comp.flush())
    idat = b"".join(parts)

    def chunk(kind, data):
        c = kind + data
        return struct.pack(">I", len(data)) + c + struct.pack(">I", zlib.crc32(c) & 0xFFFFFFFF)

    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0)) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")
    with open(out + ".tmp", "wb") as f:
        f.write(png)
    os.replace(out + ".tmp", out)
    say("done %dx%d" % (max_x, max_y))


if __name__ == "__main__":
    try:
        main(sys.argv[1], sys.argv[2])
    except Exception as e:  # leave a reason for the app to show
        with open(sys.argv[2] + ".status", "w") as f:
            f.write("error: %s" % e)
        sys.exit(1)
