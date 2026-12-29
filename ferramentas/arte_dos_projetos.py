#!/usr/bin/env python3
"""Gera a arte e os sons dos projetos-modelo (`projetos/`): tudo calculado aqui, sem nada de
terceiros. Precisa do numpy e do ffmpeg. O herói 3D sai de outro script, no Blender:

    python3 ferramentas/arte_dos_projetos.py
    blender --background --python ferramentas/boneco_de_teste.py -- \\
        projetos/aventura-3d/assets/modelos/heroi.glb --sem-espada
"""

import os
import subprocess
import tempfile
import wave

import numpy as np

import sprites_de_teste as sprites

RAIZ = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "projetos")
TAXA = 22050


# --- Sons ---

def gravar(amostras, projeto, nome):
    destino = os.path.join(RAIZ, projeto, "assets", "audios", nome)
    os.makedirs(os.path.dirname(destino), exist_ok=True)
    dados = (np.clip(amostras, -1, 1) * 32767).astype("<i2")
    with tempfile.NamedTemporaryFile(suffix=".wav") as temporario:
        with wave.open(temporario.name, "wb") as arquivo:
            arquivo.setnchannels(1)
            arquivo.setsampwidth(2)
            arquivo.setframerate(TAXA)
            arquivo.writeframes(dados.tobytes())
        subprocess.run(
            ["ffmpeg", "-y", "-loglevel", "error", "-i", temporario.name, "-c:a", "libvorbis",
             "-q:a", "3", "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact", destino],
            check=True)


def nota(semitons, duracao, forma="sino", volume=0.3):
    """Uma nota a tantos semitons do lá de 440 Hz."""
    t = np.arange(int(TAXA * duracao)) / TAXA
    f = 440 * 2 ** (semitons / 12)
    if forma == "sino":
        onda = np.sin(2 * np.pi * f * t) + 0.35 * np.sin(4 * np.pi * f * t)
        envelope = np.exp(-5 * t / duracao)
    else:
        onda = 2 / np.pi * np.arcsin(np.sin(2 * np.pi * f * t))
        envelope = np.exp(-2 * t / duracao)
    ataque = np.minimum(1, t / 0.005)
    saida = np.minimum(1, (duracao - t) / 0.01)
    return volume * onda * envelope * ataque * saida


def sequencia(notas, passo, duracao, forma="sino", volume=0.3):
    total = np.zeros(int(TAXA * (passo * (len(notas) - 1) + duracao)) + 1)
    for i, n in enumerate(notas):
        som = nota(n, duracao, forma, volume)
        inicio = int(TAXA * passo * i)
        total[inicio:inicio + len(som)] += som
    return total


def deslize(de, ate, duracao, volume=0.3):
    t = np.arange(int(TAXA * duracao)) / TAXA
    f = de * (ate / de) ** (t / duracao)
    fase = 2 * np.pi * np.cumsum(f) / TAXA
    return volume * np.sign(np.sin(fase)) * 0.5 * (1 - t / duracao) * np.minimum(1, t / 0.004)


def musica(acordes, passo, volume=0.12):
    """Arpejo que emenda no começo: o fim de cada nota dá a volta."""
    notas = [a + d for a, tom in acordes for d in (0, *tom, 12, *reversed(tom), 0, tom[0])][: len(acordes) * 8]
    total = np.zeros(int(TAXA * passo * len(notas)))
    for i, n in enumerate(notas):
        som = nota(n, passo * 3, "triangulo", volume)
        indices = (int(TAXA * passo * i) + np.arange(len(som))) % len(total)
        np.add.at(total, indices, som)
    for i, (a, _) in enumerate(acordes):
        som = nota(a - 24, passo * 8, "triangulo", volume * 1.3)
        indices = (int(TAXA * passo * 8 * i) + np.arange(len(som))) % len(total)
        np.add.at(total, indices, som)
    return total


MENOR, MAIOR = (3, 7), (4, 7)


def sons():
    for projeto in ("aventura-3d", "plataforma-2d"):
        gravar(sequencia([3, 10, 15], 0.06, 0.35), projeto, "coleta.ogg")
        gravar(deslize(420, 90, 0.35), projeto, "dano.ogg")
        gravar(deslize(260, 620, 0.16, 0.18), projeto, "pulo.ogg")
        gravar(sequencia([-9, -5, -2, 3, 7, 10, 15], 0.12, 0.8), projeto, "vitoria.ogg")
        gravar(sequencia([-2, -5, -9, -14], 0.22, 0.9), projeto, "derrota.ogg")
    gravar(musica([(-12, MENOR), (-16, MAIOR), (-9, MAIOR), (-14, MAIOR)], 0.25), "aventura-3d", "musica.ogg")
    gravar(musica([(-9, MAIOR), (-12, MENOR), (-16, MAIOR), (-14, MAIOR)], 0.17), "plataforma-2d", "musica.ogg")


# --- Imagens ---

def salvar(imagem, projeto, nome):
    """Uma matriz altura x largura x 3 ou 4, de 0 a 255."""
    imagem = np.clip(imagem, 0, 255).astype(int)
    if imagem.shape[2] == 3:
        imagem = np.dstack([imagem, np.full(imagem.shape[:2], 255)])
    destino = os.path.join(RAIZ, projeto, "assets", "imagens", nome)
    altura, largura = imagem.shape[:2]
    sprites.salvar_png(destino, largura, altura, [[tuple(p) for p in linha] for linha in imagem.tolist()])


def ruido(lado, passos, semente):
    """Manchas suaves que se repetem sem emenda."""
    sorteio = np.random.default_rng(semente)
    total = np.zeros((lado, lado))
    for passo, peso in passos:
        n = lado // passo
        grade = sorteio.random((n, n))
        eixo = np.arange(lado) / passo
        i = eixo.astype(int)
        f = eixo - i
        f = f * f * (3 - 2 * f)
        a, b = i % n, (i + 1) % n
        alto = grade[a][:, a] * (1 - f) + grade[a][:, b] * f
        baixo = grade[b][:, a] * (1 - f) + grade[b][:, b] * f
        total += peso * (alto * (1 - f[:, None]) + baixo * f[:, None])
    return total / sum(p for _, p in passos)


def texturas_3d():
    lado = 128
    n = ruido(lado, [(32, 3), (8, 2), (2, 2)], 7)[..., None]
    salvar(np.array([64, 108, 52]) * (0.7 + 0.6 * n), "aventura-3d", "grama.png")
    n = ruido(lado, [(32, 2), (4, 1), (2, 1)], 11)
    linha = np.arange(lado)
    y, x = np.meshgrid(linha, linha, indexing="ij")
    fiada = y // 32
    junta = (y % 32 < 3) | ((x + 32 * (fiada % 2)) % 64 < 3)
    claro = np.where(junta, 0.45, 0.75 + 0.45 * n)[..., None]
    salvar(np.array([148, 146, 156]) * claro, "aventura-3d", "pedra.png")


def cabe(img, x0, y0, linhas, cores):
    """Desenha um desenho de letras; o ponto é transparente."""
    for j, linha in enumerate(linhas):
        for i, letra in enumerate(linha):
            if letra != ".":
                img[y0 + j][x0 + i] = cores[letra]


def sprites_2d():
    pasta = os.path.join(RAIZ, "plataforma-2d", "assets", "imagens")
    sprites.DESTINO = pasta
    sprites.gerar_heroi()
    sprites.gerar_moeda()
    sprites.gerar_blocos()
    sprites.gerar_fundo()

    # Espinhos, 16x16.
    img = sprites.tela(16, 16)
    for q in range(4):
        for y in range(8):
            meia = y // 4
            sprites.ret(img, q * 4 + 1 - meia, 8 + y, 2 + 2 * meia, 1, (196, 204, 216, 255))
            img[8 + y][q * 4 + 1 - meia] = (240, 244, 250, 255)
    sprites.salvar_png(os.path.join(pasta, "espinhos.png"), 16, 16, img)

    # Gosma que se espreme ao andar, 2 quadros de 16x16.
    img = sprites.tela(32, 16)
    corpo, brilho, olho = (190, 70, 200, 255), (232, 140, 236, 255), (30, 16, 40, 255)
    for q, (largura, altura) in enumerate([(12, 9), (14, 7)]):
        x, y = q * 16 + (16 - largura) // 2, 16 - altura
        sprites.ret(img, x + 2, y, largura - 4, altura, corpo)
        sprites.ret(img, x, y + 3, largura, altura - 3, corpo)
        sprites.ret(img, x + 3, y + 1, 3, 1, brilho)
        for lado in (3, largura - 5):
            sprites.ret(img, x + lado, y + 3, 2, 2, olho)
    sprites.salvar_png(os.path.join(pasta, "gosma_folha.png"), 32, 16, img)

    # Bandeira da chegada, 2 quadros de 16x32.
    img = sprites.tela(32, 32)
    for q in range(2):
        ox = q * 16
        sprites.ret(img, ox + 2, 1, 2, 31, (112, 82, 54, 255))
        sprites.ret(img, ox + 1, 0, 4, 2, (248, 204, 48, 255))
        for i in range(11):
            onda = [0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 1][(i + 4 * q) % 11]
            sprites.ret(img, ox + 4 + i, 3 + onda, 1, 9, (214, 64, 64, 255))
            sprites.ret(img, ox + 4 + i, 3 + onda, 1, 2, (244, 118, 108, 255))
    sprites.salvar_png(os.path.join(pasta, "bandeira_folha.png"), 32, 32, img)


def icones():
    """Um losango (3D) e uma moeda (2D) sobre fundo escuro, 128x128."""
    linha = (np.arange(128) - 63.5) / 64
    y, x = np.meshgrid(linha, linha, indexing="ij")
    fundo = np.dstack([28 + 20 * y, 36 + 24 * y, 58 + 30 * y])
    dentro = np.abs(x) / 0.5 + np.abs(y) / 0.72
    cor = np.dstack([70 + 60 * (x > 0) - 40 * y, 190 + 30 * (y < 0) - 50 * (x < 0), 235 + 20 * (x > 0)])
    salvar(np.where((dentro < 1)[..., None], cor, fundo), "aventura-3d", "icone.png")
    raio = np.hypot(x, y)
    ouro = np.dstack([248 - 50 * y, 200 - 50 * y, 60 - 20 * y])
    borda = np.dstack([np.full_like(x, 180), np.full_like(x, 120), np.full_like(x, 24)])
    img = np.where((raio < 0.62)[..., None], ouro, np.where((raio < 0.72)[..., None], borda, fundo))
    salvar(np.where(((np.abs(x) < 0.09) & (np.abs(y) < 0.34))[..., None], borda, img), "plataforma-2d", "icone.png")


if __name__ == "__main__":
    sons()
    texturas_3d()
    sprites_2d()
    icones()
