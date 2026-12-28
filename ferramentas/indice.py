"""Escreve o versoes.ron de uma publicação, guardando as versões anteriores.

Uso: indice.py <pasta dos pacotes> <dono/repositório> <etiqueta> [índice anterior]
"""

import hashlib
import pathlib
import re
import sys

pasta, repositorio, etiqueta = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
anterior = pathlib.Path(sys.argv[4]) if len(sys.argv) > 4 else None
versao = etiqueta.removeprefix("v")

# Uma entrada por linha, para as antigas poderem ser copiadas como estão.
entradas = []
for prefixo in (f"chronos-editor-{versao}-", f"chronos-modelo-{versao}-"):
    for pacote in sorted(pasta.glob(f"{prefixo}*.tar.gz")):
        plataforma = pacote.name.removeprefix(prefixo).removesuffix(".tar.gz")
        dados = pacote.read_bytes()
        url = f"https://github.com/{repositorio}/releases/download/{etiqueta}/{pacote.name}"
        entradas.append(
            f'(versao: "{versao}", plataforma: "{plataforma}", url: "{url}", '
            f'tamanho: {len(dados)}, sha256: "{hashlib.sha256(dados).hexdigest()}"),'
        )
if not entradas:
    sys.exit(f"nenhum pacote da versão {versao} em {pasta} (a etiqueta bate com o Cargo.toml?)")

if anterior and anterior.is_file():
    for linha in anterior.read_text().splitlines():
        achada = re.match(r'\s*\(versao: "([^"]+)"', linha)
        if achada and achada.group(1) != versao:
            entradas.append(linha.strip())

texto = "(versoes: [\n" + "".join(f"    {e}\n" for e in entradas) + "])\n"
(pasta / "versoes.ron").write_text(texto)
print(texto)
