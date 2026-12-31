#!/usr/bin/env python3
"""Gera sprites pixel-art e normal maps procedurais para a demonstração G24 (`testes/luz2d`)."""

import math
import os
import struct
import zlib

OUT = os.path.join(os.path.dirname(__file__), "..", "testes", "luz2d", "assets", "imagens")
os.makedirs(OUT, exist_ok=True)


def salvar_png(caminho, w, h, pixels):
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        for x in range(w):
            r, g, b, a = pixels[y * w + x]
            raw.extend((r, g, b, a))

    def bloco(tipo, dados):
        crc = zlib.crc32(tipo + dados) & 0xFFFFFFFF
        return struct.pack(">I", len(dados)) + tipo + dados + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + bloco(b"IHDR", ihdr)
        + bloco(b"IDAT", zlib.compress(bytes(raw), 9))
        + bloco(b"IEND", b"")
    )
    with open(caminho, "wb") as f:
        f.write(png)


def gerar_normal_de_altura(w, h, altura, forca=2.6):
    out = []
    for y in range(h):
        for x in range(w):
            xm = (x - 1) % w
            xp = (x + 1) % w
            ym = (y - 1) % h
            yp = (y + 1) % h
            dx = (altura[y * w + xp] - altura[y * w + xm]) * forca
            dy = (altura[yp * w + x] - altura[ym * w + x]) * forca
            # Convenção tangent-space Y para cima em espaço 2D
            nx, ny, nz = -dx, dy, 1.0
            comp = math.sqrt(nx * nx + ny * ny + nz * nz)
            nx, ny, nz = nx / comp, ny / comp, nz / comp
            out.append((
                int((nx * 0.5 + 0.5) * 255),
                int((ny * 0.5 + 0.5) * 255),
                int((nz * 0.5 + 0.5) * 255),
                255,
            ))
    return out


def gerar_folha_blocos():
    # Folha 2x2 de blocos 16x16 (32x32 total):
    # 0: tijolo de pedra escura (parede)
    # 1: tijolo com musgo
    # 2: pilar entalhado
    # 3: grade metálica
    w, h = 32, 32
    cor = [(0, 0, 0, 255)] * (w * h)
    alt = [0.5] * (w * h)
    for ty in range(2):
        for tx in range(2):
            id_b = ty * 2 + tx
            for ly in range(16):
                for lx in range(16):
                    gx, gy = tx * 16 + lx, ty * 16 + ly
                    if id_b in (0, 1):
                        linha = ly // 4
                        off = 4 if (linha % 2) else 0
                        argamassa = (ly % 4 == 0) or ((lx + off) % 8 == 0)
                        if argamassa:
                            hval = 0.15
                            c = (48, 52, 66, 255)
                        else:
                            borda = (ly % 4 == 1) or ((lx + off) % 8 == 1)
                            hval = 0.92 if borda else 0.78
                            ruido = ((lx * 13 + ly * 29 + id_b * 7) % 19) - 9
                            c = (
                                max(0, min(255, 118 + ruido)),
                                max(0, min(255, 124 + ruido)),
                                max(0, min(255, 146 + ruido)),
                                255,
                            )
                            if id_b == 1 and ly < 5 and ((lx + ly) % 3 != 0):
                                c = (74, 142, 82, 255)
                                hval = 0.85
                    elif id_b == 2:
                        borda = lx in (0, 15) or ly in (0, 15)
                        centro = 4 <= lx <= 11 and 4 <= ly <= 11
                        hval = 0.25 if borda else (0.98 if centro else 0.65)
                        c = (165, 148, 122, 255) if centro else (112, 102, 92, 255)
                    else:
                        barra = lx in (3, 4, 11, 12) or ly in (3, 4, 11, 12)
                        hval = 0.9 if barra else 0.2
                        c = (150, 165, 185, 255) if barra else (45, 50, 62, 255)
                    cor[gy * w + gx] = c
                    alt[gy * w + gx] = hval
    salvar_png(os.path.join(OUT, "blocos.png"), w, h, cor)
    salvar_png(os.path.join(OUT, "blocos_normal.png"), w, h, gerar_normal_de_altura(w, h, alt, 3.2))


def gerar_chao():
    w, h = 64, 64
    cor = []
    alt = []
    for y in range(h):
        for x in range(w):
            lx, ly = x % 16, y % 16
            junta = lx == 0 or ly == 0
            bevel = lx == 1 or ly == 1 or lx == 15 or ly == 15
            ruido = ((x * 17 + y * 31) % 15) - 7
            if junta:
                alt.append(0.15)
                cor.append((44, 48, 60, 255))
            elif bevel:
                alt.append(0.65)
                cor.append((86 + ruido, 92 + ruido, 110 + ruido, 255))
            else:
                alt.append(0.88)
                cor.append((102 + ruido, 108 + ruido, 126 + ruido, 255))
    salvar_png(os.path.join(OUT, "chao.png"), w, h, cor)
    salvar_png(os.path.join(OUT, "chao_normal.png"), w, h, gerar_normal_de_altura(w, h, alt, 2.5))


def gerar_heroi():
    # Esfera/escudo metálico pixel-art 32x32 com relevo esférico real no normal map!
    w, h = 32, 32
    cor = []
    norm = []
    cx, cy = 15.5, 15.5
    for y in range(h):
        for x in range(w):
            dx = (x - cx) / 12.0
            dy = (cy - y) / 12.0
            r2 = dx * dx + dy * dy
            if r2 > 1.0:
                cor.append((0, 0, 0, 0))
                norm.append((128, 128, 255, 255))
            else:
                nz = math.sqrt(max(0.0, 1.0 - r2))
                r = math.sqrt(r2)
                if r > 0.82:
                    c = (232, 192, 92, 255)  # borda dourada
                elif abs(dx) < 0.16 or abs(dy) < 0.16:
                    c = (235, 238, 245, 255)  # cruz de prata
                else:
                    c = (74, 132, 212, 255)  # escudo azul
                cor.append(c)
                norm.append((
                    int((dx * 0.5 + 0.5) * 255),
                    int((dy * 0.5 + 0.5) * 255),
                    int((nz * 0.5 + 0.5) * 255),
                    255,
                ))
    salvar_png(os.path.join(OUT, "escudo.png"), w, h, cor)
    salvar_png(os.path.join(OUT, "escudo_normal.png"), w, h, norm)


def gerar_agua_tile():
    w, h = 32, 32
    cor = []
    for y in range(h):
        for x in range(w):
            onda = math.sin(x * 0.55) * 0.5 + math.cos(y * 0.55) * 0.5
            r = int(42 + onda * 16)
            g = int(148 + onda * 28)
            b = int(208 + onda * 26)
            cor.append((r, g, b, 235))
    salvar_png(os.path.join(OUT, "poco_agua.png"), w, h, cor)


if __name__ == "__main__":
    gerar_folha_blocos()
    gerar_chao()
    gerar_heroi()
    gerar_agua_tile()
    print("Imagens de testes/luz2d geradas em:", OUT)
