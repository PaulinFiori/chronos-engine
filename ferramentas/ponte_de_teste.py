"""Gera um modelo côncavo (tampo e dois pés) para os testes de colisor.

Uso: python3 ferramentas/ponte_de_teste.py saida.gltf
"""

import base64
import json
import struct
import sys

# (normal, quatro cantos em sinais) de cada face de um cubo, vistas de fora.
FACES = [
    ((1, 0, 0), [(1, -1, 1), (1, -1, -1), (1, 1, -1), (1, 1, 1)]),
    ((-1, 0, 0), [(-1, -1, -1), (-1, -1, 1), (-1, 1, 1), (-1, 1, -1)]),
    ((0, 1, 0), [(-1, 1, 1), (1, 1, 1), (1, 1, -1), (-1, 1, -1)]),
    ((0, -1, 0), [(-1, -1, -1), (1, -1, -1), (1, -1, 1), (-1, -1, 1)]),
    ((0, 0, 1), [(-1, -1, 1), (1, -1, 1), (1, 1, 1), (-1, 1, 1)]),
    ((0, 0, -1), [(1, -1, -1), (-1, -1, -1), (-1, 1, -1), (1, 1, -1)]),
]

PARTES = [
    ("tampo", (0.0, 0.9, 0.0), (3.0, 0.2, 1.0)),
    ("pe_e", (-1.3, 0.0, 0.0), (0.4, 1.6, 1.0)),
    ("pe_d", (1.3, 0.0, 0.0), (0.4, 1.6, 1.0)),
]


def main(saida):
    dados = bytearray()
    vistas, acessores, malhas, nos = [], [], [], []

    def guardar(bruto, componente, tipo, quantos, **extra):
        vistas.append({"buffer": 0, "byteOffset": len(dados), "byteLength": len(bruto)})
        dados.extend(bruto)
        while len(dados) % 4:
            dados.append(0)
        acessores.append(
            {"bufferView": len(vistas) - 1, "componentType": componente,
             "type": tipo, "count": quantos, **extra}
        )
        return len(acessores) - 1

    for nome, centro, tamanho in PARTES:
        meia = [t / 2 for t in tamanho]
        posicoes, normais, indices = [], [], []
        for normal, cantos in FACES:
            base = len(posicoes)
            posicoes += [[s * m for s, m in zip(c, meia)] for c in cantos]
            normais += [normal] * 4
            indices += [base, base + 1, base + 2, base, base + 2, base + 3]
        vetores = lambda lista: b"".join(struct.pack("<3f", *v) for v in lista)
        p = guardar(vetores(posicoes), 5126, "VEC3", len(posicoes),
                    min=[-m for m in meia], max=meia)
        n = guardar(vetores(normais), 5126, "VEC3", len(normais))
        i = guardar(struct.pack(f"<{len(indices)}H", *indices), 5123, "SCALAR", len(indices))
        malhas.append({"primitives": [{"attributes": {"POSITION": p, "NORMAL": n},
                                       "indices": i, "material": 0}]})
        nos.append({"name": nome, "mesh": len(malhas) - 1, "translation": list(centro)})

    gltf = {
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": list(range(len(nos)))}],
        "nodes": nos,
        "meshes": malhas,
        "materials": [{"pbrMetallicRoughness": {
            "baseColorFactor": [0.55, 0.33, 0.16, 1.0],
            "metallicFactor": 0.0, "roughnessFactor": 0.8}}],
        "accessors": acessores,
        "bufferViews": vistas,
        "buffers": [{"byteLength": len(dados), "uri": "data:application/octet-stream;base64,"
                     + base64.b64encode(bytes(dados)).decode()}],
    }
    with open(saida, "w") as arquivo:
        json.dump(gltf, arquivo)


main(sys.argv[1])
