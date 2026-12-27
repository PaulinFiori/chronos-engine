#!/usr/bin/env python3
"""Gera as imagens de testes/visual: ladrilhos, o relevo deles e um panorama.

Uso: python3 ferramentas/imagens_de_teste.py testes/visual/assets/imagens
Só usa a biblioteca padrão.
"""
import math
import struct
import sys
import zlib
from pathlib import Path


def png(caminho, largura, altura, pixel):
    linhas = bytearray()
    for y in range(altura):
        linhas.append(0)
        for x in range(largura):
            linhas.extend(max(0, min(255, int(v))) for v in pixel(x, y))

    def bloco(tipo, dados):
        corpo = tipo + dados
        return struct.pack(">I", len(dados)) + corpo + struct.pack(">I", zlib.crc32(corpo))

    cabecalho = struct.pack(">IIBBBBB", largura, altura, 8, 2, 0, 0, 0)
    caminho.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + bloco(b"IHDR", cabecalho)
        + bloco(b"IDAT", zlib.compress(bytes(linhas), 9))
        + bloco(b"IEND", b"")
    )


def altura_do_ladrilho(x, y):
    """0 no rejunte, 1 no meio de cada um dos quatro ladrilhos."""
    borda = min(x % 128, 127 - x % 128, y % 128, 127 - y % 128)
    return min(1.0, borda / 10.0)


def ladrilho(x, y):
    claro = (x // 128 + y // 128) % 2 == 0
    cor = (196, 120, 80) if claro else (150, 86, 62)
    grao = 8 * math.sin(x * 0.9) * math.sin(y * 1.3)
    if altura_do_ladrilho(x, y) < 0.4:
        return (90, 86, 82)
    return tuple(c + grao for c in cor)


def relevo(x, y):
    forca = 4.0
    dx = (altura_do_ladrilho((x + 1) % 256, y) - altura_do_ladrilho((x - 1) % 256, y)) * forca
    # Verde para cima: o y da imagem cresce para baixo.
    dy = (altura_do_ladrilho(x, (y - 1) % 256) - altura_do_ladrilho(x, (y + 1) % 256)) * forca
    n = (-dx, -dy, 1.0)
    tamanho = math.sqrt(sum(v * v for v in n))
    return tuple((v / tamanho * 0.5 + 0.5) * 255 for v in n)


def panorama(x, y):
    u, v = x / 1024, y / 512
    sol = math.hypot((u - 0.62) * 2, v - 0.33)
    if sol < 0.025:
        return (255, 244, 214)
    serra = 0.5 - 0.05 * (math.sin(u * math.tau * 3) + math.sin(u * math.tau * 7) * 0.5) - 0.04
    if v > 0.5:
        return (70, 62, 58)
    if v > serra:
        return (74, 60, 96)
    t = v / 0.5
    brilho = max(0.0, 1.0 - sol * 4) * 90
    return (40 + 210 * t**2 + brilho, 50 + 90 * t**2 + brilho * 0.7, 120 + 10 * t)


destino = Path(sys.argv[1])
destino.mkdir(parents=True, exist_ok=True)
png(destino / "ladrilho.png", 256, 256, ladrilho)
png(destino / "ladrilho_relevo.png", 256, 256, relevo)
png(destino / "entardecer.png", 1024, 512, panorama)


def chao(base, variacao, escala):
    """Uma textura de chão que se repete sem emenda."""

    def pixel(x, y):
        u, v = x / 256 * math.tau, y / 256 * math.tau
        r = (
            math.sin(u * escala + math.sin(v * 3) * 2) * math.sin(v * (escala + 2) + math.sin(u * 2) * 2)
            + 0.5 * math.sin(u * escala * 4 + v * 3) * math.sin(v * escala * 5 - u * 2)
        )
        grao = math.sin(x * 12.9898 + y * 78.233) * 43758.5453
        r += (grao - math.floor(grao)) - 0.5
        return tuple(c + r * variacao for c in base)

    return pixel


png(destino / "grama.png", 256, 256, chao((88, 130, 52), 20, 5))
png(destino / "terra.png", 256, 256, chao((128, 96, 64), 18, 4))
png(destino / "rocha.png", 256, 256, chao((126, 122, 116), 28, 3))
