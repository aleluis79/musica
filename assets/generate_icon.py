#!/usr/bin/env python3
"""Genera el ícono de Winamp Player (assets/icon.png e icon.ico).

Diseño: panel oscuro con esquinas redondeadas y un ecualizador de barras
verdes estilo Winamp. No requiere dependencias externas: escribe PNG a mano
con zlib y un ICO con entradas PNG embebidas.
"""

import struct
import zlib

SIZE = 256
CORNER = 48          # radio de las esquinas redondeadas
BG = (16, 20, 17, 255)        # panel casi negro, tinte verde
BG_EDGE = (58, 70, 60, 255)   # borde sutil
BAR_GREEN = (60, 232, 96, 255)     # verde Winamp
BAR_TOP = (170, 255, 190, 255)     # realce superior de la barra

# (x inicial, ancho, alto) de las barras, en coordenadas de 256px.
BARS = [
    (36, 20, 90),
    (64, 20, 150),
    (92, 20, 205),
    (120, 20, 125),
    (148, 20, 175),
    (176, 20, 85),
    (204, 20, 135),
]
BASELINE = 216  # y del pie de las barras


def clamp(v, lo, hi):
    return max(lo, min(hi, v))


def inside_rounded(x, y, size, radius):
    """Distancia suavizada al borde del rectángulo redondeado (0 dentro, 1 fuera)."""
    cx = clamp(x, radius, size - radius)
    cy = clamp(y, radius, size - radius)
    dx = x - cx
    dy = y - cy
    import math
    dist = math.hypot(dx, dy)
    if dist <= radius:
        return 0.0
    return clamp((dist - radius) / 1.5, 0.0, 1.0)


def render(size):
    """Devuelve un buffer RGBA size*size del ícono."""
    scale = size / SIZE
    pixels = bytearray(size * size * 4)
    for py in range(size):
        y = (py + 0.5) / scale  # centro del píxel en coords de 256
        for px in range(size):
            x = (px + 0.5) / scale
            out = inside_rounded(x, y, SIZE, CORNER)
            # color base: panel con degradado vertical sutil
            t = y / SIZE
            r = BG[0] + int((BG_EDGE[0] - BG[0]) * (1 - t) * 0.25)
            g = BG[1] + int((BG_EDGE[1] - BG[1]) * (1 - t) * 0.25)
            b = BG[2] + int((BG_EDGE[2] - BG[2]) * (1 - t) * 0.25)
            # borde de 2px (en coords 256)
            edge = inside_rounded(x - 2.5, y - 2.5, SIZE - 5, CORNER - 3)
            ring = inside_rounded(x, y, SIZE, CORNER) - inside_rounded(
                x - 3, y - 3, SIZE - 6, CORNER - 3
            )
            if ring > 0.5:
                r, g, b = 40, 52, 44
            # barras
            for bx, bw, bh in BARS:
                top = BASELINE - bh
                if bx <= x < bx + bw and top <= y <= BASELINE:
                    # degradado vertical en la barra + realce de 4px arriba
                    vt = (y - top) / bh
                    r = int(BAR_GREEN[0] * (1 - vt) + 24 * vt)
                    g = int(BAR_GREEN[1] * (1 - 0.45 * vt) + 90 * vt)
                    b = int(BAR_GREEN[2] * (1 - vt) + 30 * vt)
                    if y - top < 4:
                        r, g, b = BAR_TOP[:3]
                    break
            # antialias en las esquinas redondeadas
            alpha = int(255 * (1 - out))
            i = (py * size + px) * 4
            pixels[i] = clamp(r, 0, 255)
            pixels[i + 1] = clamp(g, 0, 255)
            pixels[i + 2] = clamp(b, 0, 255)
            pixels[i + 3] = alpha
    return bytes(pixels)


def downsample(buffer256, size):
    """Reduce el ícono de 256 a `size` con filtro de caja (tamaño entero)."""
    factor = SIZE // size
    out = bytearray(size * size * 4)
    for py in range(size):
        for px in range(size):
            r = g = b = a = 0
            for dy in range(factor):
                for dx in range(factor):
                    i = ((py * factor + dy) * SIZE + px * factor + dx) * 4
                    r += buffer256[i]
                    g += buffer256[i + 1]
                    b += buffer256[i + 2]
                    a += buffer256[i + 3]
            n = factor * factor
            i = (py * size + px) * 4
            out[i] = r // n
            out[i + 1] = g // n
            out[i + 2] = b // n
            out[i + 3] = a // n
    return bytes(out)


def png_chunk(tag, data):
    return (
        struct.pack(">I", len(data))
        + tag
        + data
        + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    )


def write_png(path, size, buffer_rgba):
    raw = b"".join(
        b"\x00" + buffer_rgba[y * size * 4 : (y + 1) * size * 4]
        for y in range(size)
    )
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", ihdr)
        + png_chunk(b"IDAT", zlib.compress(raw, 9))
        + png_chunk(b"IEND", b"")
    )
    with open(path, "wb") as f:
        f.write(png)


def write_ico(path, pngs):
    """ICO con entradas PNG (Vista+). pngs: lista de (size, png_bytes)."""
    count = len(pngs)
    header = struct.pack("<HHH", 0, 1, count)
    entries = b""
    offset = len(header) + 16 * count
    blobs = b""
    for size, data in pngs:
        w = h = 0 if size >= 256 else size
        entries += struct.pack(
            "<BBBBHHII", w, h, 0, 0, 1, 32, len(data), offset
        )
        blobs += data
        offset += len(data)
    with open(path, "wb") as f:
        f.write(header + entries + blobs)


if __name__ == "__main__":
    import os

    here = os.path.dirname(os.path.abspath(__file__))
    full = render(SIZE)
    write_png(os.path.join(here, "icon.png"), SIZE, full)
    ico_pngs = []
    for s in (16, 24, 32, 48, 64, 128, 256):
        buf = full if s == SIZE else downsample(full, s)
        # serializar PNG en memoria
        raw = b"".join(b"\x00" + buf[y * s * 4 : (y + 1) * s * 4] for y in range(s))
        ihdr = struct.pack(">IIBBBBB", s, s, 8, 6, 0, 0, 0)
        data = (
            b"\x89PNG\r\n\x1a\n"
            + png_chunk(b"IHDR", ihdr)
            + png_chunk(b"IDAT", zlib.compress(raw, 9))
            + png_chunk(b"IEND", b"")
        )
        ico_pngs.append((s, data))
    write_ico(os.path.join(here, "icon.ico"), ico_pngs)
    print("OK: icon.png y icon.ico generados en", here)