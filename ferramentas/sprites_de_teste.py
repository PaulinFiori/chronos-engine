#!/usr/bin/env python3
"""Gera as folhas de sprites e blocos pixel-art da demonstração `testes/2d`."""

import os
import struct
import zlib

DESTINO = os.path.join(os.path.dirname(__file__), "..", "testes", "2d", "assets", "imagens")


def salvar_png(caminho, largura, altura, pixels):
    """Salva uma imagem RGBA (lista de linhas de (r, g, b, a)) em PNG."""
    def bloco(tipo, dados):
        crc = zlib.crc32(tipo + dados) & 0xFFFFFFFF
        return struct.pack("!I", len(dados)) + tipo + dados + struct.pack("!I", crc)

    cru = bytearray()
    for y in range(altura):
        cru.append(0)
        for r, g, b, a in pixels[y]:
            cru.extend((r, g, b, a))
    cabecalho = struct.pack("!IIBBBBB", largura, altura, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + bloco(b"IHDR", cabecalho)
        + bloco(b"IDAT", zlib.compress(bytes(cru), 9))
        + bloco(b"IEND", b"")
    )
    os.makedirs(os.path.dirname(caminho), exist_ok=True)
    with open(caminho, "wb") as f:
        f.write(png)


def tela(largura, altura, fundo=(0, 0, 0, 0)):
    return [[fundo for _ in range(largura)] for _ in range(altura)]


def ret(img, x0, y0, w, h, cor):
    for y in range(max(0, y0), min(len(img), y0 + h)):
        for x in range(max(0, x0), min(len(img[0]), x0 + w)):
            img[y][x] = cor


def gerar_heroi():
    """Folha 4x1 (64x16): personagem pixel-art correndo."""
    img = tela(64, 16)
    pele = (245, 205, 165, 255)
    cabelo = (70, 45, 30, 255)
    roupa = (55, 130, 225, 255)
    cachecol = (230, 65, 65, 255)
    bota = (45, 45, 58, 255)
    olho = (20, 20, 30, 255)
    passos = [(0, 1, 0), (-1, 0, 1), (0, -1, 0), (1, 0, -1)]
    for q, (pe_e, pe_d, salto) in enumerate(passos):
        ox = q * 16
        oy = 1 if salto > 0 else 0
        # Cabeça e cabelo
        ret(img, ox + 5, 2 - oy, 6, 5, pele)
        ret(img, ox + 4, 1 - oy, 8, 2, cabelo)
        ret(img, ox + 4, 3 - oy, 2, 2, cabelo)
        img[4 - oy][ox + 9] = olho
        # Cachecol esvoaçando
        ret(img, ox + 4, 7 - oy, 8, 2, cachecol)
        ret(img, ox + 2, 7 - oy + (q % 2), 3, 2, cachecol)
        # Corpo
        ret(img, ox + 5, 9 - oy, 6, 4, roupa)
        # Pernas / botas alternando
        ret(img, ox + 5 + pe_e, 13, 2, 3, bota)
        ret(img, ox + 9 + pe_d, 13, 2, 3, bota)
    salvar_png(os.path.join(DESTINO, "heroi_folha.png"), 64, 16, img)


def gerar_moeda():
    """Folha 4x1 (64x16): moeda dourada girando."""
    img = tela(64, 16)
    ouro = (248, 204, 48, 255)
    brilho = (255, 240, 145, 255)
    borda = (188, 128, 20, 255)
    larguras = [10, 6, 2, 6]
    for q, w in enumerate(larguras):
        ox = q * 16 + (16 - w) // 2
        ret(img, ox, 3, w, 10, borda)
        if w > 2:
            ret(img, ox + 1, 4, w - 2, 8, ouro)
        if w >= 6:
            ret(img, ox + 2, 5, max(1, w - 5), 6, brilho)
    salvar_png(os.path.join(DESTINO, "moeda_folha.png"), 64, 16, img)


def gerar_blocos():
    """Folha 4x2 (64x32): 8 blocos de 16x16."""
    img = tela(64, 32)
    # 1: grama (0,0)
    ret(img, 0, 0, 16, 16, (124, 82, 48, 255))
    ret(img, 0, 0, 16, 5, (72, 178, 76, 255))
    ret(img, 0, 0, 16, 2, (112, 214, 96, 255))
    for px, py in [(2, 5), (6, 5), (11, 5), (4, 10), (12, 12)]:
        ret(img, px, py, 2, 2, (96, 62, 36, 255))
    # 2: terra (1,0)
    ret(img, 16, 0, 16, 16, (124, 82, 48, 255))
    for px, py in [(18, 3), (24, 7), (20, 12), (28, 11)]:
        ret(img, px, py, 3, 2, (98, 64, 38, 255))
    # 3: tijolo (2,0)
    ret(img, 32, 0, 16, 16, (176, 76, 58, 255))
    for y in (0, 8):
        ret(img, 32, y, 16, 1, (120, 48, 38, 255))
    ret(img, 39, 0, 1, 8, (120, 48, 38, 255))
    ret(img, 35, 8, 1, 8, (120, 48, 38, 255))
    ret(img, 43, 8, 1, 8, (120, 48, 38, 255))
    # 4: pedra (3,0)
    ret(img, 48, 0, 16, 16, (126, 134, 148, 255))
    ret(img, 49, 1, 14, 2, (158, 166, 180, 255))
    ret(img, 49, 13, 14, 2, (92, 98, 110, 255))
    # 5: bloco de ouro (0,1)
    ret(img, 0, 16, 16, 16, (206, 152, 28, 255))
    ret(img, 2, 18, 12, 12, (248, 206, 64, 255))
    ret(img, 4, 20, 4, 4, (255, 242, 160, 255))
    # 6: arbusto decorativo (1,1)
    ret(img, 18, 24, 12, 8, (54, 152, 64, 255))
    ret(img, 20, 20, 8, 10, (74, 184, 78, 255))
    ret(img, 22, 22, 2, 2, (235, 88, 96, 255))
    ret(img, 26, 25, 2, 2, (235, 88, 96, 255))
    # 7: nuvem decorativa (2,1)
    ret(img, 34, 22, 12, 6, (245, 250, 255, 220))
    ret(img, 37, 19, 6, 4, (255, 255, 255, 235))
    # 8: madeira / plataforma (3,1)
    ret(img, 48, 16, 16, 8, (168, 118, 66, 255))
    ret(img, 48, 16, 16, 2, (202, 150, 92, 255))
    ret(img, 48, 22, 16, 2, (118, 78, 42, 255))
    salvar_png(os.path.join(DESTINO, "blocos.png"), 64, 32, img)


def gerar_fundo():
    """Fundo simples com degradê e montanhas suaves (128x64)."""
    img = tela(128, 64)
    for y in range(64):
        t = y / 63.0
        r = int(86 + 74 * t)
        g = int(146 + 68 * t)
        b = int(224 + 24 * t)
        for x in range(128):
            img[y][x] = (r, g, b, 255)
    # Montanhas ao fundo
    for x in range(128):
        h1 = int(22 + 12 * abs(((x + 20) % 48) - 24) / 24.0)
        h2 = int(14 + 10 * abs(((x + 6) % 32) - 16) / 16.0)
        for y in range(64 - h1, 64):
            img[y][x] = (92, 126, 164, 255)
        for y in range(64 - h2, 64):
            img[y][x] = (70, 114, 138, 255)
    salvar_png(os.path.join(DESTINO, "fundo.png"), 128, 64, img)


if __name__ == "__main__":
    gerar_heroi()
    gerar_moeda()
    gerar_blocos()
    gerar_fundo()
    print("Imagens 2D geradas em", DESTINO)
