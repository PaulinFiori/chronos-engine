#!/usr/bin/env python3
"""Gera as texturas procedurais usadas na cena de demonstração `testes/fase2` (G17–G21)."""

import math
import os
import struct
import zlib

DESTINO = os.path.join(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
    "testes",
    "fase2",
    "assets",
    "imagens",
)


def salvar_png(caminho, largura, altura, pixels_rgba):
    def bloco(tipo, dados):
        crc = zlib.crc32(tipo + dados) & 0xFFFFFFFF
        return struct.pack(">I", len(dados)) + tipo + dados + struct.pack(">I", crc)

    bruto = bytearray()
    for y in range(altura):
        bruto.append(0)
        inicio = y * largura * 4
        bruto.extend(pixels_rgba[inicio : inicio + largura * 4])

    ihdr = struct.pack(">IIBBBBB", largura, altura, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + bloco(b"IHDR", ihdr)
        + bloco(b"IDAT", zlib.compress(bytes(bruto), 6))
        + bloco(b"IEND", b"")
    )
    os.makedirs(os.path.dirname(caminho), exist_ok=True)
    with open(caminho, "wb") as f:
        f.write(png)


def gerar_pedra(n=128):
    px = bytearray(n * n * 4)
    for y in range(n):
        for x in range(n):
            bx = x % 32
            by = y % 32
            junta = bx < 2 or by < 2
            ruido = ((x * 37 ^ y * 17) & 31) - 16
            base = 92 if junta else 168 + ruido
            r = max(0, min(255, base + 4))
            g = max(0, min(255, base + 2))
            b = max(0, min(255, base - 4))
            i = (y * n + x) * 4
            px[i : i + 4] = bytes((r, g, b, 255))
    salvar_png(os.path.join(DESTINO, "pedra.png"), n, n, px)


def gerar_decal_runa(n=128):
    albedo = bytearray(n * n * 4)
    emissivo = bytearray(n * n * 4)
    cx = cy = (n - 1) * 0.5
    for y in range(n):
        for x in range(n):
            dx = (x - cx) / (n * 0.5)
            dy = (y - cy) / (n * 0.5)
            r = math.hypot(dx, dy)
            ang = math.atan2(dy, dx)
            anel_ext = abs(r - 0.80) < 0.065
            anel_int = abs(r - 0.48) < 0.045
            raios = r < 0.80 and r > 0.48 and abs(math.sin(ang * 4.0)) < 0.14
            centro = r < 0.18
            estrela = r < 0.48 and abs(math.sin(ang * 3.0 + 0.5)) < 0.11
            desenho = anel_ext or anel_int or raios or centro or estrela
            suave = max(0.0, 1.0 - abs(r - 0.80) / 0.12) * 0.35
            i = (y * n + x) * 4
            if desenho:
                albedo[i : i + 4] = bytes((60, 225, 255, 245))
                emissivo[i : i + 4] = bytes((80, 235, 255, 255))
            elif suave > 0.05 and r < 0.94:
                a = int(suave * 255)
                albedo[i : i + 4] = bytes((35, 115, 165, a))
                emissivo[i : i + 4] = bytes((25, 90, 140, 255))
            else:
                albedo[i : i + 4] = bytes((0, 0, 0, 0))
                emissivo[i : i + 4] = bytes((0, 0, 0, 255))
    salvar_png(os.path.join(DESTINO, "decal_runa.png"), n, n, albedo)
    salvar_png(os.path.join(DESTINO, "decal_runa_emissivo.png"), n, n, emissivo)


def gerar_decal_rachadura(n=128):
    px = bytearray(n * n * 4)
    cx = cy = (n - 1) * 0.5
    for y in range(n):
        for x in range(n):
            dx = (x - cx) / (n * 0.5)
            dy = (y - cy) / (n * 0.5)
            r = math.hypot(dx, dy)
            ang = math.atan2(dy, dx)
            zigue = 0.08 * math.sin(r * 22.0)
            fenda = r < 0.88 and abs(math.sin(ang * 2.5 + zigue * 6.0)) < (0.09 * (1.0 - r * 0.6))
            nucleo = r < 0.22
            mancha = max(0.0, 1.0 - r / 0.85) * 0.45
            i = (y * n + x) * 4
            if fenda or nucleo:
                px[i : i + 4] = bytes((28, 22, 18, 235))
            elif mancha > 0.08:
                px[i : i + 4] = bytes((52, 42, 34, int(mancha * 190)))
            else:
                px[i : i + 4] = bytes((0, 0, 0, 0))
    salvar_png(os.path.join(DESTINO, "decal_rachadura.png"), n, n, px)


if __name__ == "__main__":
    gerar_pedra()
    gerar_decal_runa()
    gerar_decal_rachadura()
    print(f"Texturas geradas em {DESTINO}")
