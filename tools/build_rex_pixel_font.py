#!/usr/bin/env python3
"""Compile Rex Rumble's in-game bitmap font (native/src/ui/pixel_font.rs)
into a self-hosted WOFF 1.0 vector pixel font (fonts/RexPixel.woff).

Zero external dependencies (Python 3 stdlib only).
"""

from __future__ import annotations

import pathlib
import re
import struct
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC_RS = ROOT / "native" / "src" / "ui" / "pixel_font.rs"
OUT_WOFF = ROOT / "fonts" / "RexPixel.woff"

UPM = 1000
PX = 100  # 10 rows * 100 = 1000 unitsPerEm
BASELINE_ROW = 8  # rows 0..8 above baseline (cap height = 800), rows 8..10 descender (-200)
TRACKING = 1

# Extra webpage UI glyphs matching the same 10-row (8 cap + 2 descender) pixel grid.
EXTRA_GLYPHS: dict[str, tuple[int, list[str]]] = {
    "…": (
        7,
        [
            ".......",
            ".......",
            ".......",
            ".......",
            ".......",
            ".......",
            "##.#.##",
            "##.#.##",
            ".......",
            ".......",
        ],
    ),
    "–": (
        5,
        [
            ".....",
            ".....",
            ".....",
            "#####",
            "#####",
            ".....",
            ".....",
            ".....",
            ".....",
            ".....",
        ],
    ),
    "←": (
        6,
        [
            "......",
            "......",
            "..##..",
            ".###..",
            "######",
            ".###..",
            "..##..",
            "......",
            "......",
            "......",
        ],
    ),
    "→": (
        6,
        [
            "......",
            "......",
            "..##..",
            "..###.",
            "######",
            "..###.",
            "..##..",
            "......",
            "......",
            "......",
        ],
    ),
    "↑": (
        6,
        [
            "......",
            "..##..",
            ".####.",
            "######",
            "..##..",
            "..##..",
            "..##..",
            "......",
            "......",
            "......",
        ],
    ),
    "↓": (
        6,
        [
            "......",
            "..##..",
            "..##..",
            "..##..",
            "######",
            ".####.",
            "..##..",
            "......",
            "......",
            "......",
        ],
    ),
    "⛶": (
        6,
        [
            "......",
            "##..##",
            "#....#",
            "......",
            "......",
            "#....#",
            "##..##",
            "......",
            "......",
            "......",
        ],
    ),
}

NOTDEF_GLYPH: tuple[int, list[str]] = (
    5,
    [
        "#####",
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        "#...#",
        "#####",
        ".....",
        ".....",
    ],
)


def parse_rust_glyphs(src: str) -> dict[str, tuple[int, list[str]]]:
    """Parse `'ch' => g(w, [row0, ..., row9])` arms from pixel_font.rs."""
    arm_re = re.compile(
        r"""'((?:\\.|[^\\'])+)'\s*=>\s*g\(\s*(\d+)\s*,\s*\[(.*?)\]\s*\)""",
        re.DOTALL,
    )
    row_re = re.compile(r'"([.#]+)"')

    glyphs: dict[str, tuple[int, list[str]]] = {}
    for m in arm_re.finditer(src):
        raw_ch, w_str, body = m.group(1), m.group(2), m.group(3)
        if raw_ch == r"\'":
            ch = "'"
        elif raw_ch == r"\\":
            ch = "\\"
        elif len(raw_ch) == 1:
            ch = raw_ch
        else:
            raise ValueError(f"Unsupported char escape in pixel_font.rs: {raw_ch!r}")
        w = int(w_str)
        rows = row_re.findall(body)
        if len(rows) != 10:
            raise ValueError(f"Glyph {ch!r}: expected 10 rows, got {len(rows)}")
        for r_i, row in enumerate(rows):
            if len(row) != w:
                raise ValueError(f"Glyph {ch!r} row {r_i}: expected width {w}, got {len(row)}")
        glyphs[ch] = (w, rows)
    return glyphs


def trace_contours(w: int, rows: list[str]) -> list[list[tuple[int, int]]]:
    """Merge filled bitmap cells into closed TrueType contours (CW outer, CCW hole)."""
    h = len(rows)
    filled = {
        (c, r)
        for r in range(h)
        for c in range(w)
        if rows[r][c] == "#"
    }
    if not filled:
        return []

    outgoing: dict[tuple[int, int], list[tuple[int, int]]] = {}

    def add_edge(p0: tuple[int, int], p1: tuple[int, int]) -> None:
        outgoing.setdefault(p0, []).append(p1)

    for c, r in filled:
        y_top = BASELINE_ROW - r
        y_bot = y_top - 1
        if (c, r - 1) not in filled:
            add_edge((c, y_top), (c + 1, y_top))  # right
        if (c + 1, r) not in filled:
            add_edge((c + 1, y_top), (c + 1, y_bot))  # down
        if (c, r + 1) not in filled:
            add_edge((c + 1, y_bot), (c, y_bot))  # left
        if (c - 1, r) not in filled:
            add_edge((c, y_bot), (c, y_top))  # up

    # Chain directed edges into closed loops; at saddle vertices turn right (dy, -dx)
    # so filled interiors stay on the right and contours never cross.
    loops: list[list[tuple[int, int]]] = []
    remaining = {k: list(v) for k, v in outgoing.items()}

    while True:
        start = next((k for k, v in remaining.items() if v), None)
        if start is None:
            break
        nxt = remaining[start].pop(0)
        loop = [start]
        prev = start
        curr = nxt
        while curr != start:
            loop.append(curr)
            cands = remaining.get(curr, [])
            if not cands:
                raise RuntimeError(f"Open contour at {curr}")
            if len(cands) == 1:
                chosen = cands.pop(0)
            else:
                dx = curr[0] - prev[0]
                dy = curr[1] - prev[1]
                right_dir = (dy, -dx)
                pick_idx = 0
                for idx, cand in enumerate(cands):
                    if (cand[0] - curr[0], cand[1] - curr[1]) == right_dir:
                        pick_idx = idx
                        break
                chosen = cands.pop(pick_idx)
            prev = curr
            curr = chosen

        # Remove collinear intermediate vertices
        simplified: list[tuple[int, int]] = []
        n = len(loop)
        for i in range(n):
            a = loop[(i - 1) % n]
            b = loop[i]
            c = loop[(i + 1) % n]
            if (b[0] - a[0]) * (c[1] - b[1]) != (b[1] - a[1]) * (c[0] - b[0]):
                simplified.append(b)
        loops.append([((px * PX), (py * PX)) for px, py in simplified])

    return loops


def encode_simple_glyph(contours: list[list[tuple[int, int]]]) -> tuple[bytes, tuple[int, int, int, int]]:
    """Encode a simple TrueType glyph with all on-curve points and int16 delta coords."""
    if not contours:
        return b"", (0, 0, 0, 0)

    pts: list[tuple[int, int]] = []
    end_pts: list[int] = []
    for loop in contours:
        pts.extend(loop)
        end_pts.append(len(pts) - 1)

    xs = [p[0] for p in pts]
    ys = [p[1] for p in pts]
    bbox = (min(xs), min(ys), max(xs), max(ys))

    out = bytearray()
    out += struct.pack(">hhhhh", len(contours), *bbox)
    for ep in end_pts:
        out += struct.pack(">H", ep)
    out += struct.pack(">H", 0)  # instructionLength = 0
    out += bytes([0x01] * len(pts))  # all on-curve, int16 x & y deltas

    prev_x = 0
    for x, _ in pts:
        out += struct.pack(">h", x - prev_x)
        prev_x = x
    prev_y = 0
    for _, y in pts:
        out += struct.pack(">h", y - prev_y)
        prev_y = y

    return bytes(out), bbox


def pad4(data: bytes) -> bytes:
    rem = len(data) % 4
    return data if rem == 0 else data + b"\x00" * (4 - rem)


def sfnt_checksum(data: bytes) -> int:
    padded = pad4(data)
    total = 0
    for (word,) in struct.iter_unpack(">I", padded):
        total = (total + word) & 0xFFFFFFFF
    return total


def build_cmap_format4(char_to_gid: dict[int, int]) -> bytes:
    cps = sorted(char_to_gid.keys())
    # Group contiguous codepoints with constant (gid - cp) delta
    segments: list[tuple[int, int, int]] = []
    i = 0
    while i < len(cps):
        start = cps[i]
        delta = char_to_gid[start] - start
        end = start
        i += 1
        while i < len(cps) and cps[i] == end + 1 and (char_to_gid[cps[i]] - cps[i]) == delta:
            end = cps[i]
            i += 1
        segments.append((start, end, delta & 0xFFFF))
    segments.append((0xFFFF, 0xFFFF, 1))

    seg_count = len(segments)
    seg_count_x2 = seg_count * 2
    search_range = 2 * (1 << (seg_count.bit_length() - 1))
    entry_selector = (search_range // 2).bit_length() - 1
    range_shift = seg_count_x2 - search_range

    sub = bytearray()
    length = 16 + 8 * seg_count
    sub += struct.pack(">HHHHHHH", 4, length, 0, seg_count_x2, search_range, entry_selector, range_shift)
    for _, end, _ in segments:
        sub += struct.pack(">H", end)
    sub += struct.pack(">H", 0)  # reservedPad
    for start, _, _ in segments:
        sub += struct.pack(">H", start)
    for _, _, delta in segments:
        sub += struct.pack(">H", delta)
    for _ in segments:
        sub += struct.pack(">H", 0)  # idRangeOffset

    sub_bytes = bytes(sub)
    header = struct.pack(">HH", 0, 2)  # version 0, 2 encoding records
    enc_offset = 4 + 2 * 8
    rec0 = struct.pack(">HHI", 0, 3, enc_offset)  # Unicode BMP
    rec1 = struct.pack(">HHI", 3, 1, enc_offset)  # Windows Unicode BMP
    return header + rec0 + rec1 + sub_bytes


def build_name_table() -> bytes:
    records = [
        (1, "Rex Pixel"),
        (2, "Regular"),
        (3, "RexPixel-1.0"),
        (4, "Rex Pixel"),
        (5, "Version 1.0"),
        (6, "RexPixel-Regular"),
        (13, "MIT License"),
    ]
    records.sort(key=lambda r: r[0])

    str_data = bytearray()
    entries = bytearray()
    for name_id, text in records:
        enc = text.encode("utf-16-be")
        offset = len(str_data)
        str_data += enc
        entries += struct.pack(">HHHHHH", 3, 1, 0x0409, name_id, len(enc), offset)

    header = struct.pack(">HHH", 0, len(records), 6 + len(entries))
    return header + bytes(entries) + bytes(str_data)


def build_sfnt_tables(glyph_defs: list[tuple[str | None, int, list[str]]]) -> dict[str, bytes]:
    num_glyphs = len(glyph_defs)
    glyf_parts: list[bytes] = []
    loca_offsets: list[int] = [0]
    hmtx_parts: list[bytes] = []

    char_to_gid: dict[int, int] = {}
    max_points = 0
    max_contours = 0
    min_x = 0
    min_y = 0
    max_x = 0
    max_y = 0
    has_bbox = False
    adv_max = 0
    min_lsb = 0
    min_rsb = 0
    max_extent = 0
    adv_sum = 0
    adv_count = 0

    for gid, (ch, w, rows) in enumerate(glyph_defs):
        contours = trace_contours(w, rows)
        g_bytes, bbox = encode_simple_glyph(contours)
        if g_bytes:
            g_bytes = pad4(g_bytes)
            glyf_parts.append(g_bytes)
            n_pts = sum(len(lp) for lp in contours)
            max_points = max(max_points, n_pts)
            max_contours = max(max_contours, len(contours))
            gx0, gy0, gx1, gy1 = bbox
            if not has_bbox:
                min_x, min_y, max_x, max_y = gx0, gy0, gx1, gy1
                min_lsb = gx0
                adv_w = (w + TRACKING) * PX
                min_rsb = adv_w - gx1
                max_extent = gx1
                has_bbox = True
            else:
                min_x = min(min_x, gx0)
                min_y = min(min_y, gy0)
                max_x = max(max_x, gx1)
                max_y = max(max_y, gy1)
                adv_w = (w + TRACKING) * PX
                min_lsb = min(min_lsb, gx0)
                min_rsb = min(min_rsb, adv_w - gx1)
                max_extent = max(max_extent, gx1)
            lsb = gx0
        else:
            adv_w = (w + TRACKING) * PX
            lsb = 0

        loca_offsets.append(loca_offsets[-1] + len(g_bytes))
        hmtx_parts.append(struct.pack(">Hh", adv_w, lsb))
        adv_max = max(adv_max, adv_w)
        if ch is not None:
            char_to_gid[ord(ch)] = gid
            adv_sum += adv_w
            adv_count += 1

    glyf = b"".join(glyf_parts)
    loca = b"".join(struct.pack(">I", off) for off in loca_offsets)
    hmtx = b"".join(hmtx_parts)
    cmap = build_cmap_format4(char_to_gid)
    name = build_name_table()

    # maxp v1.0 (32 bytes)
    maxp = struct.pack(
        ">IHHHHHHHHHHHHHH",
        0x00010000,
        num_glyphs,
        max_points,
        max_contours,
        0,  # maxCompositePoints
        0,  # maxCompositeContours
        2,  # maxZones
        0,  # maxTwilightPoints
        0,  # maxStorage
        0,  # maxFunctionDefs
        0,  # maxInstructionDefs
        0,  # maxStackElements
        0,  # maxSizeOfInstructions
        0,  # maxComponentElements
        0,  # maxComponentDepth
    )

    # hhea v1.0 (36 bytes)
    hhea = struct.pack(
        ">IhhhHhhhhhhhhhhhH",
        0x00010000,
        800,  # ascender
        -200,  # descender
        200,  # lineGap
        adv_max,
        min_lsb,
        min_rsb,
        max_extent,
        1,  # caretSlopeRise
        0,  # caretSlopeRun
        0,  # caretOffset
        0, 0, 0, 0,  # reserved
        0,  # metricDataFormat
        num_glyphs,  # numberOfHMetrics
    )
    assert len(hhea) == 36, f"hhea len={len(hhea)}"

    # OS/2 v4 (96 bytes)
    x_avg = round(adv_sum / max(1, adv_count))
    first_cp = min(char_to_gid.keys())
    last_cp = min(max(char_to_gid.keys()), 0xFFFF)
    os2 = struct.pack(
        ">HhHHHhhhhhhhhhhh10sIIII4sHHHhhhHHIIhhHHH",
        4,  # version
        x_avg,
        400,  # usWeightClass
        5,  # usWidthClass
        0,  # fsType (installable)
        600,  # ySubscriptXSize
        600,  # ySubscriptYSize
        0,  # ySubscriptXOffset
        100,  # ySubscriptYOffset
        600,  # ySuperscriptXSize
        600,  # ySuperscriptYSize
        0,  # ySuperscriptXOffset
        300,  # ySuperscriptYOffset
        100,  # yStrikeoutSize
        300,  # yStrikeoutPosition
        0,  # sFamilyClass
        bytes(10),  # panose
        0x00000003,  # ulUnicodeRange1 (Basic Latin + Latin-1)
        0x00000001,  # ulUnicodeRange2 (General Punctuation / Arrows approx)
        0,
        0,
        b"REXR",  # achVendID
        0x00C0,  # fsSelection (REGULAR | USE_TYPO_METRICS)
        first_cp,
        last_cp,
        800,  # sTypoAscender
        -200,  # sTypoDescender
        200,  # sTypoLineGap
        800,  # usWinAscent
        200,  # usWinDescent
        1,  # ulCodePageRange1 (Latin 1)
        0,  # ulCodePageRange2
        600,  # sxHeight
        800,  # sCapHeight
        0,  # usDefaultChar
        0x20,  # usBreakChar
        0,  # usMaxContext
    )
    assert len(os2) == 96, f"OS/2 len={len(os2)}"

    # post v3.0 (32 bytes)
    post = struct.pack(">IihhIIIII", 0x00030000, 0, -100, 100, 0, 0, 0, 0, 0)
    assert len(post) == 32

    # head (54 bytes), checkSumAdjustment filled after assembling SFNT
    head = struct.pack(
        ">HHIIIHHqqhhhhHHhhh",
        1,  # majorVersion
        0,  # minorVersion
        0x00010000,  # fontRevision 1.0
        0,  # checkSumAdjustment placeholder
        0x5F0F3CF5,  # magicNumber
        0x000B,  # flags
        UPM,
        0,  # created
        0,  # modified
        min_x,
        min_y,
        max_x,
        max_y,
        0,  # macStyle
        10,  # lowestRecPPEM
        2,  # fontDirectionHint
        1,  # indexToLocFormat (long uint32)
        0,  # glyphDataFormat
    )
    assert len(head) == 54, f"head len={len(head)}"

    tables = {
        "OS/2": os2,
        "cmap": cmap,
        "glyf": glyf,
        "head": head,
        "hhea": hhea,
        "hmtx": hmtx,
        "loca": loca,
        "maxp": maxp,
        "name": name,
        "post": post,
    }

    # Compute exact SFNT checkSumAdjustment and patch head bytes 8..12
    sorted_tags = sorted(tables.keys())
    n_tables = len(sorted_tags)
    pow2 = 1 << (n_tables.bit_length() - 1)
    search_range = pow2 * 16
    entry_selector = pow2.bit_length() - 1
    range_shift = n_tables * 16 - search_range

    sfnt_header = struct.pack(">IHHHH", 0x00010000, n_tables, search_range, entry_selector, range_shift)
    dir_parts = []
    offset = 12 + 16 * n_tables
    table_blobs = []
    for tag in sorted_tags:
        raw = tables[tag]
        chk = sfnt_checksum(raw)
        dir_parts.append(struct.pack(">4sIII", tag.encode("ascii"), chk, offset, len(raw)))
        padded = pad4(raw)
        table_blobs.append(padded)
        offset += len(padded)

    full_sfnt = sfnt_header + b"".join(dir_parts) + b"".join(table_blobs)
    adj = (0xB1B0AFBA - sfnt_checksum(full_sfnt)) & 0xFFFFFFFF
    tables["head"] = head[:8] + struct.pack(">I", adj) + head[12:]
    return tables


def pack_woff1(tables: dict[str, bytes]) -> bytes:
    sorted_tags = sorted(tables.keys())
    n_tables = len(sorted_tags)
    total_sfnt_size = 12 + 16 * n_tables + sum(len(pad4(tables[t])) for t in sorted_tags)

    dir_offset = 44
    data_offset = dir_offset + 20 * n_tables
    woff_dir = bytearray()
    woff_data = bytearray()

    for tag in sorted_tags:
        raw = tables[tag]
        orig_len = len(raw)
        if tag == "head":
            # OTS/SFNT spec computes head checksum with checkSumAdjustment zeroed.
            head_zero = raw[:8] + b"\x00\x00\x00\x00" + raw[12:]
            orig_chk = sfnt_checksum(head_zero)
        else:
            orig_chk = sfnt_checksum(raw)

        compressed = zlib.compress(raw, level=9)
        if len(compressed) < orig_len:
            stored = compressed
            comp_len = len(compressed)
        else:
            stored = raw
            comp_len = orig_len

        woff_dir += struct.pack(
            ">4sIIII",
            tag.encode("ascii"),
            data_offset + len(woff_data),
            comp_len,
            orig_len,
            orig_chk,
        )
        woff_data += pad4(stored)

    total_len = data_offset + len(woff_data)
    header = struct.pack(
        ">IIIHHIHHIIIII",
        0x774F4646,  # 'wOFF'
        0x00010000,  # TrueType flavor
        total_len,
        n_tables,
        0,  # reserved
        total_sfnt_size,
        1,  # majorVersion
        0,  # minorVersion
        0, 0, 0,  # meta
        0, 0,  # priv
    )
    assert len(header) == 44, f"WOFF header len={len(header)}"
    return header + bytes(woff_dir) + bytes(woff_data)


def main() -> None:
    src = SRC_RS.read_text(encoding="utf-8")
    rust_glyphs = parse_rust_glyphs(src)
    print(f"Parsed {len(rust_glyphs)} glyphs from {SRC_RS.relative_to(ROOT)}")

    # Merge webpage extras (and alias right single quote to straight apostrophe)
    merged = dict(rust_glyphs)
    for ch, val in EXTRA_GLYPHS.items():
        if ch not in merged:
            merged[ch] = val
    if "'" in merged and "’" not in merged:
        merged["’"] = merged["'"]

    glyph_defs: list[tuple[str | None, int, list[str]]] = [(None, NOTDEF_GLYPH[0], NOTDEF_GLYPH[1])]
    for ch in sorted(merged.keys(), key=ord):
        w, rows = merged[ch]
        glyph_defs.append((ch, w, rows))

    tables = build_sfnt_tables(glyph_defs)
    woff = pack_woff1(tables)
    OUT_WOFF.parent.mkdir(parents=True, exist_ok=True)
    OUT_WOFF.write_bytes(woff)

    total_pts = 0
    total_contours = 0
    for _, w, rows in glyph_defs:
        cs = trace_contours(w, rows)
        total_contours += len(cs)
        total_pts += sum(len(lp) for lp in cs)

    print(
        f"Wrote {OUT_WOFF.relative_to(ROOT)} ({len(woff)} bytes, "
        f"{len(glyph_defs)} glyphs incl. .notdef, {total_contours} contours, {total_pts} points)"
    )


if __name__ == "__main__":
    main()
