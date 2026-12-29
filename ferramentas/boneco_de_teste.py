"""Gera testes/animacao/assets/modelos/boneco.glb: um boneco com esqueleto e as animações `parado`,
`andando` e `atacando`, para conferir a animação sem depender de arte.

    blender --background --python ferramentas/boneco_de_teste.py -- testes/animacao/assets/modelos/boneco.glb

Com `--raiz` depois do caminho, ganha um osso `raiz` e a animação `investida`, que anda para a
frente por ele (root motion): é o de testes/animador. Com `--sem-espada`, é o herói do
projeto-modelo projetos/aventura-3d.
"""

import math
import sys

import bpy

SAIDA = sys.argv[sys.argv.index("--") + 1]
RAIZ = "--raiz" in sys.argv

bpy.ops.wm.read_factory_settings(use_empty=True)
cena = bpy.context.scene
cena.render.fps = 60

# (osso, pai, cabeça, cauda), com Z para cima e o boneco olhando para -Y.
OSSOS = [
    ("tronco", None, (0, 0, 0.9), (0, 0, 1.45)),
    ("cabeca", "tronco", (0, 0, 1.45), (0, 0, 1.75)),
    ("braco_d", "tronco", (-0.32, 0, 1.4), (-0.32, 0, 0.75)),
    ("braco_e", "tronco", (0.32, 0, 1.4), (0.32, 0, 0.75)),
    ("perna_d", None, (-0.13, 0, 0.9), (-0.13, 0, 0.0)),
    ("perna_e", None, (0.13, 0, 0.9), (0.13, 0, 0.0)),
]
# (osso, centro, tamanho, cor)
PECAS = [
    ("tronco", (0, 0, 1.17), (0.45, 0.26, 0.55), (0.10, 0.22, 0.45)),
    ("cabeca", (0, 0, 1.62), (0.28, 0.28, 0.28), (0.55, 0.35, 0.22)),
    ("cabeca", (0, -0.15, 1.65), (0.2, 0.04, 0.06), (0.02, 0.02, 0.02)),
    ("braco_d", (-0.32, 0, 1.08), (0.14, 0.14, 0.66), (0.45, 0.12, 0.10)),
    ("braco_e", (0.32, 0, 1.08), (0.14, 0.14, 0.66), (0.10, 0.35, 0.14)),
    ("braco_d", (-0.32, -0.42, 0.75), (0.05, 0.85, 0.07), (0.7, 0.7, 0.75)),
    ("perna_d", (-0.13, 0, 0.45), (0.17, 0.19, 0.9), (0.05, 0.05, 0.07)),
    ("perna_e", (0.13, 0, 0.45), (0.17, 0.19, 0.9), (0.08, 0.08, 0.11)),
]

if "--sem-espada" in sys.argv:
    PECAS = [p for p in PECAS if p[1] != (-0.32, -0.42, 0.75)]

if RAIZ:
    OSSOS = [("raiz", None, (0, 0, 0), (0, 0, 0.3))] + [
        (nome, pai or "raiz", cabeca, cauda) for nome, pai, cabeca, cauda in OSSOS
    ]

esqueleto = bpy.data.armatures.new("esqueleto")
boneco = bpy.data.objects.new("boneco", esqueleto)
cena.collection.objects.link(boneco)
bpy.context.view_layer.objects.active = boneco
bpy.ops.object.mode_set(mode="EDIT")
for nome, pai, cabeca, cauda in OSSOS:
    osso = esqueleto.edit_bones.new(nome)
    osso.head, osso.tail = cabeca, cauda
    if pai:
        osso.parent = esqueleto.edit_bones[pai]
bpy.ops.object.mode_set(mode="OBJECT")

materiais = {}
for i, (osso, centro, tamanho, cor) in enumerate(PECAS):
    bpy.ops.mesh.primitive_cube_add(size=1, location=centro)
    peca = bpy.context.object
    peca.name = f"peca{i}"
    peca.scale = tamanho
    bpy.ops.object.transform_apply(location=True, rotation=False, scale=True)
    if cor not in materiais:
        material = bpy.data.materials.new(f"cor{len(materiais)}")
        material.use_nodes = True
        base = material.node_tree.nodes["Principled BSDF"]
        base.inputs["Base Color"].default_value = (*cor, 1)
        base.inputs["Roughness"].default_value = 0.8
        materiais[cor] = material
    peca.data.materials.append(materiais[cor])
    grupo = peca.vertex_groups.new(name=osso)
    grupo.add(range(len(peca.data.vertices)), 1.0, "REPLACE")
    peca.parent = boneco
    peca.modifiers.new("esqueleto", "ARMATURE").object = boneco


def animar(nome, poses, avanco=()):
    """poses: {osso: [(quadro, graus em torno do X do mundo), ...]};
    avanco: [(quadro, metros que a raiz andou para a frente), ...]"""
    boneco.animation_data_create()
    acao = bpy.data.actions.new(nome)
    boneco.animation_data.action = acao
    for nome_do_osso, *_ in OSSOS:
        osso = boneco.pose.bones[nome_do_osso]
        osso.rotation_mode = "XYZ"
        ultimo = max(q for chaves in poses.values() for q, _ in chaves)
        for quadro, graus in poses.get(nome_do_osso, [(0, 0), (ultimo, 0)]):
            # O eixo X local de cada osso vertical é (ou é oposto a) o X do mundo.
            sinal = osso.bone.matrix_local.to_3x3().col[0].x
            osso.rotation_euler = (math.radians(graus) * sinal, 0, 0)
            osso.keyframe_insert("rotation_euler", frame=quadro)
    if RAIZ:
        raiz = boneco.pose.bones["raiz"]
        ultimo = max(q for chaves in poses.values() for q, _ in chaves)
        for quadro, metros in avanco or [(0, 0), (ultimo, 0)]:
            # Num osso em pé, o Z local é a frente do boneco (-Y do mundo).
            raiz.location = (0, 0, metros)
            raiz.keyframe_insert("location", frame=quadro)
    trilha = boneco.animation_data.nla_tracks.new()
    trilha.name = nome
    trilha.strips.new(nome, 0, acao)
    boneco.animation_data.action = None


animar("parado", {
    "braco_d": [(0, 0), (30, -6), (60, 0)],
    "braco_e": [(0, 0), (30, -6), (60, 0)],
    "cabeca": [(0, 0), (30, 6), (60, 0)],
})
animar("andando", {
    "perna_d": [(0, 35), (30, -35), (60, 35)],
    "perna_e": [(0, -35), (30, 35), (60, -35)],
    "braco_d": [(0, -30), (30, 30), (60, -30)],
    "braco_e": [(0, 30), (30, -30), (60, 30)],
})
# Levanta a espada (0 a 14), golpeia (18 a 26) e volta.
animar("atacando", {
    "braco_d": [(0, 0), (14, -160), (18, -150), (26, -20), (45, 0)],
    "tronco": [(0, 0), (14, -12), (26, 22), (45, 0)],
})

if RAIZ:
    animar("investida", {
        "perna_d": [(0, 0), (12, 45), (24, -35), (40, 0)],
        "perna_e": [(0, 0), (12, -35), (24, 45), (40, 0)],
        "tronco": [(0, 0), (12, 20), (40, 0)],
    }, avanco=[(0, 0), (8, 0.1), (30, 1.4), (40, 1.5)])

bpy.ops.export_scene.gltf(
    filepath=SAIDA,
    export_format="GLB",
    export_animation_mode="NLA_TRACKS",
    export_force_sampling=True,
    export_apply=False,
)
