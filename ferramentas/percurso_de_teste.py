"""Gera testes/fisica/assets/modelos/percurso.glb: uma escada com paredes e duas
rampas (uma de 30 e outra de 55 graus), para conferir o Mesh Collider, o degrau
e a inclinação máxima sem depender de arte.

    blender --background --python ferramentas/percurso_de_teste.py -- testes/fisica/assets/modelos/percurso.glb
"""

import math
import sys

import bpy

SAIDA = sys.argv[sys.argv.index("--") + 1]

bpy.ops.wm.read_factory_settings(use_empty=True)
cena = bpy.context.scene

DEGRAUS, ALTURA, PISO = 8, 0.25, 0.35


def material(nome, cor):
    m = bpy.data.materials.new(nome)
    m.use_nodes = True
    no = m.node_tree.nodes["Principled BSDF"]
    no.inputs["Base Color"].default_value = (*cor, 1)
    no.inputs["Roughness"].default_value = 0.8
    return m


def prisma(nome, perfil, x0, x1, mat):
    """Um perfil (frente, altura) esticado de x0 a x1. A frente é o -Z do jogo,
    que no Blender é o +Y."""
    n = len(perfil)
    vertices = [(x, f, h) for x in (x0, x1) for f, h in perfil]
    faces = [tuple(range(n)), tuple(range(2 * n - 1, n - 1, -1))]
    faces += [(i, i + n, (i + 1) % n + n, (i + 1) % n) for i in range(n)]
    malha = bpy.data.meshes.new(nome)
    malha.from_pydata(vertices, [], faces)
    malha.validate()
    malha.materials.append(mat)
    objeto = bpy.data.objects.new(nome, malha)
    cena.collection.objects.link(objeto)


def caixa(nome, x0, x1, f0, f1, altura, mat):
    prisma(nome, [(f0, 0), (f1, 0), (f1, altura), (f0, altura)], x0, x1, mat)


pedra = material("pedra", (0.35, 0.33, 0.30))
parede = material("parede", (0.16, 0.20, 0.30))
rampa = material("rampa", (0.30, 0.45, 0.25))
ingreme = material("ingreme", (0.55, 0.20, 0.12))

# A escada começa em frente = 0 e termina num patamar.
topo = DEGRAUS * ALTURA
fim = DEGRAUS * PISO + 2.0
perfil = [(0, 0)]
for i in range(DEGRAUS):
    perfil += [(i * PISO, (i + 1) * ALTURA), ((i + 1) * PISO, (i + 1) * ALTURA)]
perfil += [(fim, topo), (fim, 0)]
prisma("escada", perfil, -1.0, 1.0, pedra)

caixa("parede_esquerda", -1.2, -1.0, -0.2, fim, topo + 1.2, parede)
caixa("parede_direita", 1.0, 1.2, -0.2, fim, topo + 1.2, parede)
caixa("parede_do_fundo", -1.2, 1.2, fim, fim + 0.2, topo + 1.2, parede)

for nome, x, graus, mat in [("rampa", -4.0, 30, rampa), ("ingreme", 4.0, 55, ingreme)]:
    comprimento = 1.5 / math.tan(math.radians(graus))
    perfil = [(0, 0), (comprimento + 1.5, 0), (comprimento + 1.5, 1.5), (comprimento, 1.5)]
    prisma(nome, perfil, x - 1.0, x + 1.0, mat)

bpy.ops.object.select_all(action="SELECT")
bpy.context.view_layer.objects.active = cena.collection.objects[0]
bpy.ops.object.mode_set(mode="EDIT")
bpy.ops.mesh.select_all(action="SELECT")
bpy.ops.mesh.normals_make_consistent(inside=False)
bpy.ops.object.mode_set(mode="OBJECT")

bpy.ops.export_scene.gltf(filepath=SAIDA, export_format="GLB", export_yup=True)
print("percurso gravado em", SAIDA)
