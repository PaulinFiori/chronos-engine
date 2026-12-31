# Evolução do Sistema Gráfico e de Shaders — Chronos Engine

Documento vivo de auditoria técnica, decisões de arquitetura e acompanhamento das etapas **G1 a G15** para evolução gráfica da Chronos Engine (suporte nativo a estilos 3D como PSX HD-Retro, low-poly, pixel art 3D, toon shading e fantasia sombria, de forma genérica e reutilizável).

---

## 1. Estado Geral das Etapas

| Etapa | Escopo | Estado | Observações |
|---|---|---|---|
| **G1** | Auditoria da arquitetura gráfica e planejamento técnico | **Concluída** | Auditoria completa da engine v0.12.2 e Bevy 0.20.1 registrada neste documento |
| **G2** | Filtragem de texturas, mipmaps e configurações de amostragem | **Concluída e testada** | `texturas.rs` multi-sampler, `Padrao`/`Pixelado`/`Suave`/`Personalizado` em materiais, mapas, GLB/GLTF animados e partículas; trava anisotropia=1 com `Nearest` para WebGPU |
| **G3** | Iluminação colorida e controle dinâmico por Rhai | **Concluída e testada** | `cor`, `ligada`, `raio`, `angulo_interno`, bias fino em Sol/LuzPontual/Holofote; atualização *in-place* no Play via `obj.cor_luz` etc. e lightmaps coloridos |
| **G4** | Parâmetros nomeados e expansão do sistema de materiais | **Concluída e testada** | Parser `//@param` (10 tipos, 16 slots Vec4 + 4 texturas auxiliares), `definir_parametro`/`ler_parametro`, PBR completo em `Material` e prévia 3D no editor (`previa_material.rs`) |
| **G5** | Materiais individuais em modelos GLB e GLTF | **Concluída e testada** | `Visual::materiais_do_modelo` por nome/`#indice` via `GltfMaterialName`, sobrevive a cena/prefab/hot-reload/animação/reimportação com detecção de slots órfãos |
| **G6** | Vertex shaders personalizados e suporte a vertex snapping | **Concluída e testada** | `fn vertice(e: EntradaVertice, v: Vertice) -> Vertice` pós-skinning/morph + `prepass_shader` para sombras/profundidade/motion vectors + `usar_clip` + `expansao_culling` |
| **G7** | Shaders após iluminação e interpolação affine | **Concluída e testada** | `fn apos_iluminacao(e: Entrada, r: Iluminacao) -> Iluminacao` (HDR linear com emissão isolada) + `@interpolate(linear) uv_affine` nativo WGSL + `intensidade_affine` |
| **G8** | Editor de shaders e demonstração PSX HD-Retro | **Concluída e testada** | Destaque WGSL (`realce_wgsl.rs`), numeração de linhas, erro na linha, autocompletar, referência, recompilação automática e 13 exemplos funcionais validados com Naga (`shader_exemplos.rs`) |
| **G9** | Bloom avançado e sombras configuráveis | **Concluída e testada** | `ConfigBloom` completo por câmera (fallback `brilho_ao_redor`, modo seletivo explícito), `PointLightShadowMap`, `FiltroDeSombra` (Duro/Suave/Temporal), cascatas e pré-ajustes |
| **G10** | Sistema de pós-processamento personalizado e resolução interna | **Concluída e testada** | `pos_efeitos.rs` ordenável no `Core3d` (3 etapas + cor/profundidade/normais) e `resolucao.rs` (`Nativa`/`Escala`/`Fixa`, escala inteira, `Nearest`/`Linear`, UI independente, raycasts convertidos) |
| **G11** | Partículas avançadas e rastros contínuos | **Concluída e testada** | Orientações/billboards, rotação, alongamento por velocidade, variação de cor, mistura `Alfa`/`Aditivo`/`Multiplicativo`, quadro inicial aleatório e `particulas/rastro.rs` (`Rastro` 1 ou 2 pontos/ossos) |
| **G12** | Neblina avançada e efeitos volumétricos | **Concluída e testada** | `ExponencialQuadratica`, `Atmosferica`, `neblina.rs` (neblina por altura analítica O(1) + até 16 volumes caixa/esfera com ruído e movimento) + `VolumetricFog`/`VolumetricLight`/`FogVolume` opcionais |
| **G13** | Lightmaps em modelos GLB estáticos | **Concluída e testada** | Leitura e validação de `TEXCOORD_1` (`validar_uv2` com grade de sobreposição) por primitiva estática, avisos no editor, nunca aplicado a `SkinnedMesh`/móveis |
| **G14** | Diagnóstico gráfico, otimização e ferramentas de desempenho | **Concluída e testada** | `RenderDiagnosticsPlugin` (GPU real via timestamp quando suportado), P95/P99/1% low, geometria visível/culled, VRAM estimada, 15 modos visuais em `diagnostico.rs` e MCP `metricas_graficas` |
| **G15** | Testes integrados, documentação e polimento | **Concluída e validada** | Projeto `testes/graficos` validado com `--conferir` e capturas reais em Vulkan (RTX 4060), 377/377 testes da workspace passando, `AGENTS.md` e `README.md` atualizados, release `0.13.0` |

---

## 2. Auditoria da Arquitetura Atual (G1)

### 2.1 Base tecnológica verificada no repositório

- **Engine**: `chronos_engine` `0.12.2` (Rust edition `2024`).
- **Motor de renderização**: **Bevy `0.20.1`** (`bevy_pbr`, `bevy_light`, `bevy_post_process`, `bevy_core_pipeline`, `bevy_image`, `bevy_gltf`, `bevy_ui_render`, `bevy_render`).
- **Validação de shaders**: `naga 30` (`wgsl-in`).
- **Scripting**: `rhai 1.27.0` (`sync`, `debugging`).
- **Física**: `avian3d 0.8`.
- **Editor**: `bevy_egui 0.43.2`, `egui_dock 0.21`.
- **Plataformas suportadas**: Desktop (Linux/Windows), Web (`wasm32-unknown-unknown`, `assets.pak`), Android (`aarch64-linux-android`, `NativeActivity`), Servidor dedicado sem GPU (`sem_janela` em `src/lib.rs`, que desabilita `RenderPlugin`, `PbrPlugin`, `PostProcessPlugin`, `CorePipelinePlugin`, `UiRenderPlugin`).

> **Regra crítica para servidor dedicado**: qualquer novo plugin ou sistema gráfico deve proteger o acesso ao `RenderApp` (`let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return; }`) e usar `Option<Res<...>>` para recursos de renderização no mundo principal.

### 2.2 Inventário técnico: o que já existe vs. o que falta

#### 1. Filtragem de texturas (`src/visual/texturas.rs`, `src/cena/montar.rs`, `src/particulas.rs`)
- **Já existe**:
  - Cache `Texturas(HashMap<(String, Modo), (Option<SystemTime>, Handle<Image>)>)` com recarga no mesmo `Handle<Image>` ao mudar no disco.
  - Diferenciação sRGB (`Rgba8UnormSrgb`) vs. dados lineares (`Rgba8Unorm`).
  - Geração de mipmaps na CPU via `image::imageops::resize(..., FilterType::Triangle)`.
  - Modo `SpritePixelado` (`ImageFilterMode::Nearest` + `ClampToEdge`, sem mipmaps) para sprites/mapas 2D.
- **Lacunas**:
  - Texturas 3D (`Modo::Cor` / `Modo::Dados`) têm sampler fixo: `Repeat`, `Linear` em mag/min/mipmap, `anisotropy_clamp: 8` e mipmaps sempre gerados.
  - Não há configuração de amostragem em `Material` nem por slot de textura.
  - `src/particulas.rs` carrega texturas via `AssetServer::load` direto (ignorando `Texturas` e sem modo `Nearest` ou controle de mipmaps).
  - Modelos `.glb`/`.gltf` usam os samplers embutidos carregados pelo `GltfLoader` sem opção de sobrescrever filtragem (ex.: forçar pixelado em um modelo animado).
  - **Restrição do Bevy/wgpu verificada**: em `bevy_image::ImageSamplerDescriptor`, se `anisotropy_clamp > 1`, todos os filtros (`mag_filter`, `min_filter`, `mipmap_filter`) **precisam ser `Linear`** (exigência da especificação WebGPU/wgpu; caso contrário há erro de validação). Portanto, sempre que qualquer filtro for `Nearest`, `anisotropy_clamp` deve ser automaticamente travado em `1`.

#### 2. Shaders personalizados — Vértice, Superfície e Pós-iluminação (`src/visual/shader.rs`)
- **Já existe**:
  - `ComShader = ExtendedMaterial<StandardMaterial, DoProjeto>` com `#[uniform(100)] parametros: Vec4`, `#[texture(101)]/#[sampler(102)] textura`.
  - Validação prévia via `naga` (`shader::conferir`) com mapeamento de número de linha e preservação da última versão válida em `Shaders`.
  - Geração de shader WESL (`Shader::from_wesl`) encaixando `fn superficie(e: Entrada, s: Superficie) -> Superficie` antes de `apply_pbr_lighting`.
  - Em `MaterialExtension::specialize`, troca apenas `descriptor.fragment.shader` quando `!PREPASS_PIPELINE`.
- **Lacunas**:
  - Não há etapa de vértice programável (`fn vertice(...)`).
  - Não há etapa após iluminação (`fn apos_iluminacao(...)`).
  - Não há interpolação affine de UVs.
  - Apenas 4 floats anônimos (`parametros: vec4<f32>`) e 1 textura (`textura(uv)`).
  - `globals.time` não segue pausa nem `escala_do_tempo` (pode ser complementado com tempo do mundo via uniform sem quebrar `tempo`).
  - `discard` no fragment shader não recorta sombras/depth prepass porque `PREPASS_PIPELINE` usa o shader padrão.
- **Verificações no Bevy `0.20.1`**:
  - `bevy_pbr::render::mesh.wesl` executa `decompress_vertex` -> `morph_vertex` (`@if(MORPH_TARGETS)`) -> `skinning::skin_model` / `skinning::skin_normals` (`@if(SKINNED)`) -> `mesh_position_local_to_world` -> `position_world_to_clip`.
  - `bevy_pbr::prepass::prepass.wesl` segue o mesmo fluxo, acrescido de `MOTION_VECTOR_PREPASS` (usando `morph_prev_vertex` / `skin_prev_model`) e `UNCLIPPED_DEPTH_ORTHO_EMULATION` (sombras direcionais ortográficas).
  - `forward_io::VertexOutput` ocupa `@location(0..=7)`. É totalmente viável usar uma struct estendida `ChronosVertexOutput` com `@location(8) @interpolate(linear) uv_affine: vec2<f32>` (e `@location(9)` se necessário para `uv_b_affine`), mantendo conversão direta para `VertexOutput` antes de `pbr_input_from_standard_material`.
  - **Limitação arquitetural verificada em `apply_pbr_lighting`**: em `bevy_pbr::render::pbr_functions.wesl`, `apply_pbr_lighting(pbr_input)` calcula e soma `view.exposure * (transmitted_light + direct_light + indirect_light) + emissive_light` retornando um único `vec4<f32>` em espaço HDR linear. Ele **não** retorna difusa e especular em campos separados. Separar `emissao` é trivial e limpo (zerar `pbr_input.material.emissive` antes de `apply_pbr_lighting` e aplicá-la separadamente na struct `Iluminacao`); já separar difusa/especular exatas exigiria duplicar ~500 linhas internas de `pbr_functions.wesl` (frágil entre versões do Bevy). Em `apos_iluminacao`, forneceremos `cor` (iluminada sem emissão, HDR linear), `emissao` (HDR linear), `cor_base`, `luminosidade`/`fator_luz`, além de controle de especularidade na etapa `superficie` (`rugosidade`, `metalico`, `refletancia`) e acesso completo a `normal`, `vista`, `posicao`, `tela` (`frag_coord.xy`) para toon/cel/PSX/rim/dithering.

#### 3. Materiais PBR e Modelos GLB/GLTF (`src/projeto.rs`, `src/cena/montar.rs`, `src/editor/arquivos.rs`)
- **Já existe**:
  - `Material` em `.ron` com: `cor`, `metalico`, `rugosidade`, `textura`, `normal`, `textura_de_metal`, `oclusao`, `cor_emissiva`, `brilho`, `textura_emissiva`, `repeticao`, `deslocamento`, `opacidade`, `recorte`, `dupla_face`, `sem_luz`, `shader`, `parametros`.
  - `UsaMaterial(String)` funciona em formas primitivas e em `Tipo::Modelo` (sobrescrevendo todos os sub-materiais do GLB via `MaterialDoModelo` + `MaterialOriginalDoModelo`).
- **Lacunas**:
  - `StandardMaterial` do Bevy `0.20.1` oferece nativamente campos ainda não expostos em `Material`: `reflectance`, `specular_tint`, `flip_normal_map_y`, `emissive_exposure_weight`, `fog_enabled`, `cull_mode` (`Back`/`Front`/`None`), `alpha_mode` (`Opaque`, `Mask`, `Blend`, `Premultiplied`, `Add`, `Multiply`, `AlphaToCoverage`), `depth_bias`, rotação de UV em `uv_transform`, e seleção de canal UV (`UvChannel::Uv0`/`Uv1`) por textura.
  - **Limitação nativa verificada no Bevy `0.20.1`**: `StandardMaterial` **não possui** campos `normal_map_scale` nem `occlusion_strength`. Serão suportados na Chronos via processamento controlado no carregamento de textura ou extensão leve de material (detalhado na G4).
  - `NotShadowCaster` e `NotShadowReceiver` (de `bevy_light`) ainda não estão expostos em materiais nem em objetos.
  - Não existe substituição individual por slot/material interno de modelos GLB/GLTF, apesar de o `bevy_gltf` `0.20.1` já anexar `GltfMaterialName(String)` e `GltfMeshName(String)` nas primitivas carregadas.
  - Não há pré-visualização 3D de material no editor.

#### 4. Iluminação (`src/cena/formato.rs`, `src/cena/montar.rs`, `src/visual.rs`, `src/luz.rs`)
- **Já existe**:
  - `Tipo::Sol { lux }`, `Tipo::LuzPontual { lumens, alcance }`, `Tipo::Holofote { lumens, alcance, angulo }`.
  - `Visual::sombra: Option<Sombra>` (`ligada`, `distancia`, `vies`) e `Visual::qualidade` (`resolucao` do `DirectionalLightShadowMap`, `suave` alternando `Gaussian` vs. `Hardware2x2`).
  - `Ambiente` (`cor`, `intensidade`) e `Ceu` (`Cor`, `Degrade`, `Imagem`, `brilho`, `giro`, `luz`).
- **Lacunas**:
  - Nenhuma das três luzes (`Sol`, `LuzPontual`, `Holofote`) expõe `cor` (são sempre brancas!), `ligada` (ativa/desativa a luz em si), `raio` (em `PointLight`/`SpotLight`), `angulo_interno` configurável (fixo em `0.8 * angulo` no `Holofote`), nem bias de profundidade e normal separados (`shadow_depth_bias` e `shadow_normal_bias`).
  - Não há API Rhai para ler/alterar luzes em tempo de execução (`obj.cor_luz`, `obj.intensidade_luz`, `obj.alcance_luz`, `obj.sombra_luz`, `obj.luz_ligada`, etc.).
  - `src/cena/montar.rs` recria o componente de luz inteiro quando `Tipo`/`Visual` mudam; no Play precisaremos de atualização *in-place* em `PointLight`/`SpotLight`/`DirectionalLight` sem recriar componentes/recursos.
  - `src/luz.rs::lampadas` usa `Vec3::splat(...)` (luz branca) no baking de lightmaps.
  - `PointLightShadowMap`, número/distribuição de cascatas (`CascadeShadowConfig`), `ShadowFilteringMethod::Temporal` e `NotShadowCaster`/`NotShadowReceiver` não são configuráveis.

#### 5. Bloom, Neblina e Pós-processamento (`src/visual.rs`, `src/particulas.rs`, `src/config.rs`)
- **Já existe**:
  - `ConfigDoProjeto::brilho_ao_redor: f32` aplicado via `particulas.rs::brilho_ao_redor` usando `Bloom::NATURAL` com apenas `intensity`.
  - `Neblina` (`cor`, `Linear`/`Densidade`, `cor_do_sol`).
  - `Pos` (`Tom`, `exposicao`, `saturacao`, `contraste`, `temperatura`, `matiz`, `vinheta`, `aberracao`, `desfoque` DoF, `suavizacao` MSAA/FXAA, `oclusao` SSAO).
  - **Descoberta importante no Bevy `0.20.1`**:
    - O pipeline 3D usa o **schedule `Core3d`** (`Core3dSystems::Prepass` -> `MainPass` -> `PostProcess` -> `upscaling`).
    - `bloom` roda em `Core3d` `.before(tonemapping).in_set(Core3dSystems::PostProcess)`.
    - `ui_pass` (`bevy_ui_render`) já roda em `Core3d` `.after(Core3dSystems::PostProcess).before(upscaling)`. Ou seja, **bloom e pós-processamento em `Core3dSystems::PostProcess` já não afetam a interface `bevy_ui` por padrão!**
    - `FogFalloff` já possui `ExponentialSquared` e `Atmospheric`; `bevy_light` + `bevy_pbr` já possuem `VolumetricFog`, `FogVolume` e `VolumetricLight`.
    - `Bloom` já possui `intensity`, `prefilter` (`threshold`, `threshold_softness`), `low_frequency_boost`, `low_frequency_boost_curvature`, `high_pass_frequency`, `composite_mode` (`EnergyConserving`/`Additive`), `max_mip_dimension`, `scale`.
- **Lacunas**:
  - Bloom só tem 1 float global no projeto (sem configuração por câmera, limiar, dispersão, frequências, qualidade ou modo seletivo explícito).
  - Sem neblina `ExponentialSquared`, neblina por altura, volumes locais (caixa/esfera com ruído), influência no céu ou iluminação volumétrica opcional.
  - Sem cadeia ordenável de shaders WGSL de pós-processamento personalizados.
  - Sem controle de resolução interna independente da interface (com upscaling nearest/linear e preservação de mouse/picking/raycast).

#### 6. Partículas e Rastros (`src/particulas.rs`, `src/particulas/forma.rs`)
- **Já existe**:
  - Simulação determinística na CPU em 60 Hz (`FixedUpdate`), múltiplos emissores (`outros`), `tempo_real`, `no_mundo`, `gravidade`, `arrasto`, `FormaDeEmissao` (`Esfera`, `Cone`, `Caixa`, `Anel`, `Malha`), `FormaDaParticula` (`Ponto`, `Traco`), `curva_de_tamanho`, `curva_de_cor`, `brilho` HDR, `aditivo` (`Add`/`Blend`), `textura`, `folha` + `quadros_por_segundo` (spritesheet), `rastro` por partícula, `colisao` contra cenário.
- **Lacunas**:
  - Filtragem `nearest` e controle de mipmaps por emissor (hoje usa `AssetServer::load`).
  - Material/shader personalizado opcional e controle individual de bloom.
  - Rotação aleatória inicial e velocidade angular.
  - Modos de orientação: billboard esférico (atual), billboard cilíndrico, orientado pela velocidade, fixo no mundo, além de alongamento proporcional à velocidade.
  - Variação de cor inicial, modo `Multiply`, quadro inicial aleatório da spritesheet e soft particles (suavização nas interseções via `DepthPrepass`).
  - Sistema reutilizável de **rastros contínuos (trails)** independentes para objetos e ossos animados (ex.: guarda e ponta de espada).

#### 7. Lightmaps em Modelos GLB (`src/luz.rs`, `src/luz/assar.rs`)
- **Já existe**:
  - Baking CPU multi-rebote em thread separada para formas primitivas e terreno, salvando `.ron` + `.hdr` em `assets/luz/`, aplicando `bevy::pbr::Lightmap` com invalidação por hash de transformação/forma.
  - `bevy_gltf 0.20.1` já carrega `TEXCOORD_1` para `Mesh::ATTRIBUTE_UV_1`.
- **Lacunas**:
  - `src/luz.rs::reunir` ignora `ATTRIBUTE_UV_1` em `Tipo::Modelo` (usa o modelo só como oclusor/rebote com cor fixa `0.4`).
  - Falta validação de `TEXCOORD_1` (ausência, fora de `[0,1]`, área degenerada, sobreposição), suporte a múltiplas primitivas/materiais de um GLB, extração real de cor/emissão por primitiva e avisos no editor.

#### 8. Diagnóstico Gráfico e Desempenho (`src/registro.rs`, `src/editor/desempenho.rs`, `src/mcp/`)
- **Já existe**:
  - `Desempenho` em `src/registro.rs`: histórico de 180 quadros (`ms`), `media_ms`, `pior_ms`, `fps`, `scripts_ms`, `objetos`, `entidades`, `malhas`, `materiais`, `imagens`, `memoria_mb` (Linux `/proc/self/status`), exportação CSV e exposição parcial via MCP (`estado`).
  - Bevy `0.20.1` traz `RenderDiagnosticsPlugin` (CPU/GPU por render pass via timestamp queries em Vulkan/DX12, e somente CPU em Metal/WebGPU/WebGL2; estatísticas de pipeline quando suportadas), `MaterialAllocatorDiagnosticPlugin`, `MeshAllocatorDiagnosticPlugin`, e `WireframePlugin`.
- **Lacunas**:
  - Sem percentis (P95, P99, 1% low FPS), sem tempos separados de física, animação, CPU total, GPU real (quando suportado), sombras e pós-processamento.
  - Sem contagens de draw calls, triângulos/vértices visíveis, objetos visíveis vs. descartados por culling, memória estimada de texturas, luzes ativas/com sombra, emissores/partículas vivas, pipelines compilados.
  - Sem modos visuais de diagnóstico (wireframe, normais, UV, albedo, rugosidade, metálico, emissão, profundidade, iluminação isolada, mapas de sombra, lightmaps, overdraw, complexidade).
  - Sem ferramenta MCP dedicada de auditoria gráfica.

#### 9. Editor de Shaders (`src/editor/arquivos.rs`, `src/editor/script/`)
- **Já existe**:
  - Edição básica de `.wgsl` em um `TextEdit::multiline` simples dentro do inspetor de arquivo, com conferência via `naga` e 5 exemplos (`Textura simples`, `Água`, `Holograma`, `Dissolver`, `Pulso`).
  - Infraestrutura completa de editor de código em `src/editor/script/` (abas, linhas, busca/substituir, dobras, marcadores, realce, autocompletar, F1).
- **Lacunas**:
  - Shaders não têm destaque de sintaxe WGSL, numeração de linhas, marcador visual na linha do erro, autocompletar da API Chronos WGSL, painel de variáveis/parâmetros, recompilação automática ao editar, prévia 3D ao vivo nem os 13 exemplos estilizados/retro solicitados.

---

## 3. Decisões de Arquitetura Globais

1. **Compatibilidade total com projetos antigos**:
   - Todos os novos campos em `Material`, `Objeto`, `Tipo`, `Visual`, `Particulas`, `ConfigDoProjeto` usarão `#[serde(default, skip_serializing_if = "...")]` para que arquivos RON existentes continuem válidos e só gravem o que diferir do padrão.
   - Shaders `.wgsl` que só definem `fn superficie(...)` continuam compilando sem alteração; `fn vertice(...)` e `fn apos_iluminacao(...)` são 100% opcionais.
   - `obj.parametro_1..4`, `e.parametros` e `ConfigDoProjeto::brilho_ao_redor` continuam funcionando integralmente.
2. **Sem recompilação de shader ao alterar valores**:
   - Pipelines de material/pós-processamento são indexados apenas pelo identificador do shader + flags estruturais (ex.: usa vértice customizado, usa pós-iluminação, usa affine). Alterações de floats, vetores, cores, booleanos, enums e texturas atualizam apenas uniform buffers / bind groups.
3. **Separação rigorosa de UI vs. Mundo 3D**:
   - Pós-processamento e bloom operam em `Core3dSystems::PostProcess`, antes do `ui_pass`.
   - Com resolução interna reduzida, uma câmera de composição/UI em resolução nativa apresenta o render target 3D com upscaling configurável (`Nearest`/`Linear`) e recebe a `bevy_ui` (`UiTargetCamera`), mantendo texto e HUD nítidos.
4. **Honestidade nas métricas**:
   - Toda métrica no painel Desempenho e no MCP distinguirá explicitamente valores **medidos** (ex.: GPU timestamp query em Vulkan/DX12) de **estimativas** (ex.: VRAM estimada de texturas) e **indisponível** (ex.: GPU time em backend sem timestamp queries — nunca reportar CPU como GPU).
5. **Generalidade**:
   - Nenhuma lógica específica de jogo (como Grimveil ou Chronos Edge) entra no código Rust da engine.
6. **Validação e Exportação sincronizadas**:
   - Cada etapa atualiza `--conferir` (`src/inicio.rs`), `src/exportar/` (`assets.pak` / empacotamento), `src/mcp/` (`formato_dos_componentes`, leitura/escrita), `AGENTS.md`, `README.md` e este `EVOLUCAO_GRAFICA.md`.

---

## 4. Planejamento Técnico Detalhado (G2 a G15)

### G2 — Filtragem de texturas, mipmaps e configurações de amostragem
- **Arquivos principais**: `src/visual/texturas.rs`, `src/projeto.rs`, `src/cena/montar.rs`, `src/particulas.rs`, `src/editor/arquivos.rs`, `src/editor/inspetor.rs`, `src/inicio.rs`, `src/mcp/formatos.rs`.
- **Modelo de dados (`src/visual/texturas.rs` e `src/projeto.rs`)**:
  - `ModoDeFiltragem`: `Padrao`, `Pixelado`, `Suave`, `Personalizado`.
  - `FiltroDeTextura`: `Nearest`, `Linear`.
  - `RepeticaoDeTextura`: `Repetir` (`Repeat`), `PrenderNaBorda` (`ClampToEdge`), `Espelhar` (`MirrorRepeat`).
  - `Amostragem`: `modo`, `ampliacao` (`mag_filter`), `reducao` (`min_filter`), `mipmaps: bool`, `filtro_mipmap` (`mipmap_filter`), `anisotropia: u16` (1..=16, travado em 1 se algum filtro for `Nearest`), `repeticao_u`, `repeticao_v`, `lod_min: f32`, `lod_max: f32`.
  - Campo `amostragem: Amostragem` (padrão = comportamento atual: Linear/Linear/Linear, mipmaps=true, Repeat, anisotropia=8) em `Material`, além de sobrescrita opcional por slot de textura (`amostragem_por_mapa: BTreeMap<String, Amostragem>`).
  - Opção de filtragem em `Tipo::Modelo` (ou componente `FiltragemDoModelo`) para aplicar `Pixelado`/`Personalizado` diretamente aos `Handle<Image>` das texturas carregadas de `.glb`/`.gltf` (inclusive modelos animados!), preservando sRGB e clonando o asset apenas quando uma mesma imagem é usada com outra configuração de amostragem.
  - Em `src/visual/texturas.rs`: chave de cache passa a `(String, bool /* srgb */, ChaveDeAmostragem)`. Cache secundário de bytes decodificados (`Arc<Vec<u8>>` + dimensões) indexado por `(String, SystemTime)` para evitar re-decodificar PNG/JPG/WebP e minimizar overhead ao usar a mesma imagem com samplers distintos. Em `Pixelado` (`Nearest` + sem mipmaps + `ClampToEdge` opcional para atlas), evita completamente vazamento entre regiões de atlas.
  - `src/particulas.rs` passa a carregar texturas via `Texturas` respeitando configuração do emissor (preparando para G11).
- **Validação**: testes unitários de chave de cache, sRGB, clamping de anisotropia, compatibilidade RON antigo, capturas comparando `Padrao` vs. `Pixelado` em cubo, modelo animado GLB e atlas.

### G3 — Iluminação colorida e controle dinâmico por Rhai
- **Arquivos principais**: `src/cena/formato.rs`, `src/cena/montar.rs`, `src/visual.rs`, `src/luz.rs`, `src/editor/inspetor.rs`, `src/editor/inspetor_visual.rs`, `src/editor/inspetor_varios.rs`, `src/scripts/mod.rs`, `src/scripts/api.rs`, `src/editor/completar.rs`, `src/mcp/`.
- **Modelo de dados**:
  - `Tipo::Sol`: adicionar `#[serde(default = "branco", skip_serializing_if = "e_branco")] cor: (u8, u8, u8)` e `#[serde(default = "sim", skip_serializing_if = "e_sim")] ligada: bool`.
  - `Tipo::LuzPontual`: adicionar `cor`, `ligada`, `#[serde(default, skip_serializing_if = "e_zero")] raio: f32`.
  - `Tipo::Holofote`: adicionar `cor`, `ligada`, `raio`, `#[serde(default, skip_serializing_if = "Option::is_none")] angulo_interno: Option<f32>` (fallback `angulo * 0.8` para cenas antigas).
  - `Visual::sombra`: suportar `vies_profundidade: Option<f32>` e `vies_normal: Option<f32>` além do multiplicador legado `vies` (compatível com cenas antigas).
- **Runtime dinâmico (sem recriar componentes)**:
  - Sistema `atualizar_luzes_no_play` que sincroniza variáveis de `DoObjeto` (`cor_luz`, `intensidade_luz`, `alcance_luz`, `sombra_luz`, `luz_ligada`, `raio_luz`, `angulo_luz`, `angulo_interno_luz`) diretamente nos componentes `PointLight`, `SpotLight`, `DirectionalLight` existentes, restaurando no Parar.
  - Expor leitura inicial dos campos no `obj` em `scripts/mod.rs`.
- **Lightmapping (`src/luz.rs`)**: `lampadas()` passa a multiplicar intensidade pela cor linear da luz (e ignorar luzes com `ligada == false`).
- **Validação**: testes de serialização retrô, atualização in-place sem recriação, script Rhai de tocha oscilante, baking com luz colorida, captura comparativa.

### G4 — Parâmetros nomeados e expansão do sistema de materiais
- **Arquivos principais**: `src/visual/shader.rs`, `src/projeto.rs`, `src/cena/montar.rs`, `src/cena/formato.rs`, `src/editor/arquivos.rs`, `src/editor/inspetor.rs`, `src/editor/previa_material.rs` (novo), `src/scripts/`.
- **Parâmetros nomeados de shader**:
  - Sintaxe declarativa em comentários WGSL (mantendo WGSL 100% válido no `naga`):
    - Ex.: `//@param intensidade_dithering: float = 0.25 [0.0..1.0 passo=0.05] "Intensidade do dithering" @categoria("Retro")`
    - Tipos suportados: `float`, `int`, `bool`, `vec2`, `vec3`, `vec4`, `cor` (RGB), `cor_rgba` (RGBA), `textura`, `enum(Op1, Op2, ...)`.
    - Metadados: nome interno, nome exibido, tipo, padrão, min/max, passo, descrição, categoria, ordem (ordem de declaração ou `@ordem(N)`).
  - Transporte GPU eficiente sem recompilação:
    - `DoProjeto` expandido com `#[uniform(100)] cabecalho: ParametrosUniform` (contendo `parametros_legados: Vec4` + `tempo_mundo: f32` + `resolucao: Vec2` + `intensidade_affine: f32` + `slots: [Vec4; 16]` = 64 floats empacotados de forma determinística em `std140`, documentando limite real: até 64 escalares empacotados / 16 vec4 + até 4 texturas auxiliares `@binding(103..110)`).
    - O montador gera getters/variáveis WGSL tipadas (ex.: `let intensidade_dithering: f32 = chronos_dados.slots[0].x;`) automaticamente para cada `@param`, preservando `e.parametros` legado.
  - Sobrescritas por objeto: componente `ParametrosDeObjeto` (`BTreeMap<String, ValorDeParametro>`) no `Objeto`; `aplicar_tipo` compartilha `Handle<ComShader>` entre objetos sem override e faz cópia sob demanda apenas quando o objeto tem overrides ou alteração via Rhai (`obj.definir_parametro(...)` / `obj.ler_parametro(...)`).
- **Expansão PBR (`Material` + `StandardMaterial`)**:
  - Novos campos com padrão compatível: `refletancia` (`0.5`), `cor_especular` (`(255,255,255)`), `inverter_normal_y`, `intensidade_normal` (`1.0`), `intensidade_oclusao` (`1.0`), `peso_exposicao_emissiva` (`0.0`), `receber_neblina` (`true`), `receber_sombras` (`true`), `projetar_sombras` (`true`), `faces` (`Frente`/`Tras`/`Ambas`), `modo_transparencia` (`Automatico`/`Opaco`/`Recorte`/`Mistura`/`PreMultiplicado`/`Aditivo`/`Multiplicativo`/`AlphaToCoverage`), `vies_profundidade` (`0.0`), `rotacao_uv` (`0.0`), `canal_uv` (`Uv0`/`Uv1` geral ou por mapa).
  - Nota sobre `intensidade_normal` e `intensidade_oclusao`: como `StandardMaterial` do Bevy `0.20.1` não possui esses dois scalars nativamente, quando forem != `1.0` eles serão aplicados de forma determinística na textura cacheada (`Texturas` com chave incluindo a escala quantizada) ou via `MaterialExtension` se o material já usar shader — sem custo quando `1.0`.
- **Prévia 3D de material no editor**:
  - Render target offscreen (ex.: 256×256) numa `RenderLayers` isolada, exibido no inspetor de material via `EguiUserTextures`, com seletor de forma (Esfera, Cubo, Plano, Modelo do projeto), rotação com mouse, direção/intensidade de luz e fundo claro/escuro.

### G5 — Materiais individuais em modelos GLB e GLTF
- **Arquivos principais**: `src/cena/formato.rs`, `src/cena/montar.rs`, `src/editor/inspetor.rs`, `src/editor/prefab.rs`, `src/editor/historico.rs`, `src/inicio.rs`, `src/mcp/`.
- **Identificação estável**:
  - Leitura dos nomes de materiais do GLB via `GltfMaterialName` (anexado pelo `bevy_gltf` `0.20.1`) e/ou inspeção do JSON do glTF (para listar imediatamente todos os slots mesmo antes de spawn assíncrono).
  - Componente `MateriaisDoModelo` em `Objeto`: `BTreeMap<String, SubstituicaoDeMaterial>` indexado primariamente pelo nome do material no GLB (com fallback `"#0"`, `"#1"` para materiais sem nome).
  - `SubstituicaoDeMaterial`: `material: Option<String>`, `shader: Option<String>`, `parametros: BTreeMap<String, ValorDeParametro>`, `amostragem: Option<Amostragem>`.
  - `UsaMaterial` continua funcionando como sobrescrita global (prioridade menor que substituições por slot, ou modo explícito "Global vs. Por material").
  - `MaterialOriginalDoModelo` passa a guardar o `Handle<StandardMaterial>` + nome/índice original por primitiva, permitindo restaurar individualmente e sobreviver a hot reload, animações, prefabs e reimportação (slots removidos no GLB viram aviso não-destrutivo no Inspetor com botão de limpar/remapear).

### G6 — Vertex shaders personalizados e suporte a vertex snapping
- **Arquivos principais**: `src/visual/shader.rs`, `src/cena/montar.rs`, `src/projeto.rs`.
- **API WGSL opcional**:
  ```wgsl
  fn vertice(e: EntradaVertice, v: Vertice) -> Vertice {
      return v;
  }
  ```
  - `EntradaVertice`: `posicao_local`, `posicao_mundo`, `posicao_camera`, `posicao_clip`, `normal`, `tangente`, `uv`, `uv_b`, `cor`, `tempo`, `resolucao`, `camera`, `parametros`, `mundo_de_local: mat4x4<f32>`, `clip_de_mundo: mat4x4<f32>`, `camera_de_mundo: mat4x4<f32>`.
  - `Vertice`: `posicao_mundo: vec3<f32>`, `posicao_clip: vec4<f32>`, `usar_clip: bool` (se `true`, usa `v.posicao_clip` direto — ideal para **vertex snapping** pós-skinning sem quebrar animação; se `false`, recalcula `position_world_to_clip(v.posicao_mundo)` automaticamente!), `normal: vec3<f32>`, `uv: vec2<f32>`, `uv_b: vec2<f32>`, `cor: vec4<f32>`.
- **Etapas de transformação (documentadas)**:
  1. `decompress_vertex` (Bevy 0.20)
  2. `morph_vertex` (`@if(MORPH_TARGETS)`)
  3. `skinning::skin_model` & `skinning::skin_normals` (`@if(SKINNED)`)
  4. `mesh_position_local_to_world` -> `world_position`
  5. `position_world_to_clip` -> `clip_position`
  6. **`fn vertice(e, v)`** (recebe geometria já deformada por morph+skinning; respeita transformações hierárquicas, escalas negativas via `mesh_normal_local_to_world`, instanciamento e projeções perspectiva/ortográfica!)
- **Consistência entre passes (Main + Prepass + Sombras + Motion Vectors)**:
  - `DoProjeto` gera e especializa tanto o shader principal (`vertex` + `fragment`) quanto o shader de prepass (`prepass_vertex` baseado em `bevy_pbr::prepass::prepass.wesl`), aplicando a mesma deformação de `vertice()` em profundidade, normais, sombras e `previous_world_position` (motion vectors).
  - Suporte a `expansao_culling: f32` (no material/objeto) para expandir o `Aabb` e evitar culling prematuro de malhas deformadas.
  - Validação `naga` estendida para detectar presença de `fn vertice` e validar suas assinaturas com número de linha exato.

### G7 — Shaders após iluminação e interpolação affine
- **Arquivos principais**: `src/visual/shader.rs`, `src/projeto.rs`, `src/cena/montar.rs`, `src/editor/arquivos.rs`.
- **Função opcional `fn apos_iluminacao(e: Entrada, r: Iluminacao) -> Iluminacao`**:
  - `Iluminacao`: `cor: vec4<f32>` (resultado da iluminação PBR sem emissão, HDR linear), `emissao: vec3<f32>` (HDR linear), `cor_base: vec4<f32>` (albedo após `superficie`), `metalico: f32`, `rugosidade: f32`.
  - `Entrada` ganha `tela: vec2<f32>` (`frag_coord.xy`), `resolucao: vec2<f32>` e `camera: vec3<f32>` (compatibilidade total com shaders existentes que não leem esses campos, pois a struct é construída pela engine).
  - Ordem exata do pipeline do fragmento:
    1. `superficie` (pré-iluminação: albedo, rugosidade, metálico, emissão, `discard`)
    2. `apply_pbr_lighting` (com `emissive` zerado para isolar emissão; materiais `unlit` preservam `base_color`)
    3. **`apos_iluminacao`** (em espaço linear HDR — preserva valores > 1.0 para bloom!)
    4. Composição `saida = vec4(r.cor.rgb + r.emissao, r.cor.a)`
    5. `main_pass_post_lighting_processing` (neblina, tonemapping não-HDR, premultiply)
    6. Passes `Core3dSystems::PostProcess` (bloom, tonemapping HDR, color grading, pós-processamento customizado, conversão sRGB)
  - Limitação documentada: `apply_pbr_lighting` do Bevy 0.20.1 não retorna difusa e especular separadas; o usuário tem acesso a `cor`, `emissao`, `cor_base`, `normal`, `vista`, `posicao`, `tela`, `rugosidade`, `metalico` (além de controle pré-iluminação de `refletancia`/`rugosidade` em `superficie`).
- **Interpolação affine de texturas**:
  - `Material::intensidade_affine: f32` (0.0..=1.0, padrão `0.0`).
  - Quando `intensidade_affine > 0.0` (ou em shader customizado), utiliza `ChronosVertexOutput` com `@location(8) @interpolate(linear) uv_affine: vec2<f32>` (qualificador nativo WGSL), computando `uv_final = mix(uv_perspectiva, uv_affine, intensidade_affine)` antes de amostrar as texturas do material e antes de `superficie`.
  - Funciona em modelos animados (skinning) e em câmera ortográfica produz naturalmente o mesmo resultado da projeção normal sem artifícios falsos.

### G8 — Editor de shaders e demonstração PSX HD-Retro
- **Arquivos principais**: `src/editor/shader_editor.rs` (novo ou integrado a `src/editor/script/`), `src/editor/realce_wgsl.rs` (novo), `src/visual/shader.rs`, `src/editor/paineis.rs`, `testes/graficos/` (início da demo PSX HD-Retro).
- **Editor de shaders**:
  - Realce de sintaxe WGSL (palavras-chave, tipos vetoriais/matriciais, built-ins, anotações `//@param`, comentários, números).
  - Numeração de linhas, destaque da linha com erro `naga` e mensagem legível em português.
  - Autocompletar das funções/tipos da Chronos (`superficie`, `vertice`, `apos_iluminacao`, `Entrada`, `Superficie`, `EntradaVertice`, `Vertice`, `Iluminacao`, `textura`, `//@param`, etc.) e lista lateral de variáveis disponíveis + documentação contextual.
  - Recompilação automática com debounce (ex.: 250 ms) preservando a última versão válida (nunca fecha editor nem jogo).
  - Visualização ao vivo dos parâmetros `@param` e pré-visualização 3D em tempo real.
- **13 exemplos originais na API pública da Chronos**:
  1. Textura simples
  2. Pixelização
  3. PSX HD-Retro (combinando vertex snapping, affine, quantização de cores e iluminação, dithering Bayer)
  4. Toon shading
  5. Dithering Bayer
  6. Vertex snapping
  7. Água animada
  8. Vegetação ao vento
  9. Dissolução
  10. Fresnel
  11. Material emissivo
  12. Contorno
  13. Pós-processamento de paleta reduzida (integrado à G10 / referência)

### G9 — Bloom avançado e sombras configuráveis
- **Arquivos principais**: `src/visual.rs`, `src/particulas.rs`, `src/config.rs`, `src/cena/montar.rs`, `src/editor/inspetor_visual.rs`, `src/editor/janelas/config.rs`.
- **Bloom avançado**:
  - Nova estrutura `Visual::bloom: Option<ConfigBloom>` por câmera (fallback para `ConfigDoProjeto::brilho_ao_redor` em projetos antigos!):
    - `ligado`, `intensidade`, `limiar` (`threshold`), `suavidade_limiar` (`threshold_softness`), `dispersao` (`low_frequency_boost` / `high_pass_frequency`), `curvatura_frequencias` (`low_frequency_boost_curvature`), `modo` (`Conservador` / `Aditivo`), `qualidade` (`max_mip_dimension`: 256 / 512 / 1024), `escala: (f32, f32)`, `seletivo: ModoBloom` (`PorLuminosidade` | `Explicito`).
  - **Modo explícito de bloom**: avaliaremos e implementaremos isolamento real (via passe de extração/máscara em `Core3d` usando `RenderLayers` ou buffer de máscara para objetos/materiais/emissores marcados com `bloom: true`, garantindo que objetos não marcados não produzam halo mesmo muito iluminados, preservando UI 100% nítida).
- **Sombras configuráveis**:
  - Ampliação de `Visual::qualidade` (câmera): `resolucao` (Sol: `DirectionalLightShadowMap`), `resolucao_pontual` (`PointLightShadowMap`: 256..=2048), `filtro` (`Hardware2x2` / `Gaussiano` / `Temporal`), `cascatas` (1..=4), `primeira_cascata`, `sobreposicao_cascatas`, `distancia_maxima`, e pré-ajustes (`RetroDuro`, `Padrao`, `Alto`).
  - Por objeto e por material: `projetar_sombras` (`NotShadowCaster`) e `receber_sombras` (`NotShadowReceiver`).
  - Por luz: `vies_profundidade` e `vies_normal` independentes.

### G10 — Sistema de pós-processamento personalizado e resolução interna
- **Arquivos principais**: `src/visual/pos_efeitos.rs` (novo), `src/visual/resolucao.rs` (novo), `src/visual.rs`, `src/editor/vista.rs`, `src/ui.rs`, `src/entrada.rs`, `src/scripts/`.
- **Pós-processamento WGSL personalizado (`Core3d` do Bevy `0.20.1`)**:
  - `Visual::efeitos_pos: Vec<EfeitoDePos>` (lista ordenável: `arquivo`, `ativo`, `etapa`, `parametros`, `texturas`).
  - Etapas claramente documentadas:
    - `AntesDoTonemapping` (`.before(tonemapping).in_set(Core3dSystems::PostProcess)` — HDR linear)
    - `DepoisDoTonemapping` (`.after(tonemapping).in_set(Core3dSystems::PostProcess)`)
    - `AntesDaInterface` (`.after(Core3dSystems::PostProcess).before(ui_pass)`)
  - Contrato WGSL validado com `naga`: `fn efeito(e: EntradaPos) -> vec4<f32>` com acesso a `cor_da_cena(uv)`, `profundidade(uv)` (ativa `DepthPrepass` quando usado), `normal_da_cena(uv)` (ativa `NormalPrepass` quando usado), `textura_1..4(uv)`, `e.uv`, `e.pixel`, `e.resolucao`, `e.tempo`, `e.parametros`, matrizes da câmera (`clip_de_mundo`, `mundo_de_clip`).
  - Usa `ViewTarget::post_process_write()` (ping-pong sem cópias extras).
  - Controle no Inspetor (adicionar, remover, reordenar, ativar/desativar, editar parâmetros `@param`) e por Rhai (`ativar_efeito_pos`, `definir_parametro_pos`).
- **Resolução interna independente**:
  - `Visual::resolucao_interna: Option<ResolucaoInterna>`: `Nativa`, `Escala(f32)` (ex.: 0.25..=2.0), `Fixa { largura: u32, altura: u32 }`, com `preservar_proporcao: bool`, `escala_inteira: bool`, `filtro: FiltroDeTextura` (`Nearest` / `Linear`).
  - Quando ativa, a câmera 3D renderiza para um `RenderTarget::Image` redimensionado sob demanda; uma câmera auxiliar de apresentação em resolução nativa desenha esse buffer na área da vista/janela e hospeda o `bevy_ui` (`UiTargetCamera`) em resolução nativa!
  - Conversão centralizada de coordenadas de tela -> área do mundo para `mouse_no_chao()`, `mouse_2d()`, `raio_do_mouse()`, `raio_da_tela()`, picking, redimensionamento e câmera ortográfica/perspectiva.

### G11 — Partículas avançadas e rastros contínuos
- **Arquivos principais**: `src/particulas.rs`, `src/particulas/rastro.rs` (novo), `src/cena/formato.rs`, `src/editor/inspetor_particulas.rs`, `src/scripts/`.
- **Ampliação de `Particulas`**:
  - `amostragem: Amostragem` (inclui `Nearest` + mipmaps via `Texturas`), `material: Option<String>` / `shader: Option<String>`, `bloom: bool`, `rotacao_inicial: (f32, f32)`, `velocidade_angular: (f32, f32)`, `orientacao: OrientacaoDaParticula` (`BillboardEsferico`, `BillboardCilindrico`, `PelaVelocidade`, `FixoNoMundo`), `alongamento_velocidade: f32`, `suavizar_intersecao: f32` (soft particles com `DepthPrepass`, fallback limpo sem ele), `variacao_cor: Option<(u8, u8, u8, u8)>`, `mistura: ModoMisturaParticula` (`Alfa`, `Aditivo`, `Multiplicativo`), `quadro_inicial_aleatorio: bool`.
- **Rastros contínuos (`Rastro` / trails)**:
  - Componente opcional `rastro: Option<Rastro>` em `Objeto` (sem vínculo a dano/colisão!).
  - Dois modos de ancoragem: dois pontos (osso ou objeto `inicio` + osso ou objeto `fim`, ideal para guarda e ponta de espada) ou fita centrada no objeto com `largura`.
  - Campos: `ativo`, `tempo_de_vida`, `largura`, `curva_de_largura`, `curva_de_cor`, `textura`, `amostragem`, `material`, `brilho` (emissão HDR), `maximo_segmentos`, `distancia_minima`, `tempo_real`.
  - Integração com `GlobalTransform` pós-animação, pausa e `escala_do_tempo`; controle Rhai: `obj.rastro_ativo = true/false`, `limpar_rastro()`.

### G12 — Neblina avançada e efeitos volumétricos
- **Arquivos principais**: `src/visual.rs`, `src/visual/neblina.rs` (novo), `src/cena/formato.rs`, `src/editor/inspetor_visual.rs`, `src/scripts/`.
- **Ampliação de `Neblina`**:
  - `QuedaDaNeblina`: manter `Linear` e `Densidade` (`Exponential`), adicionar `ExponencialQuadratica(f32)` (`FogFalloff::ExponentialSquared`) e `Atmosferica`.
  - `NeblinaPorAltura`: `altura_inicial`, `decaimento_vertical`, `densidade`, `cor`, `influencia_ceu`, `influencia_sol` — executada em passe leve pós-MainPass usando `DepthPrepass` (compatível com perspectiva e ortográfica, desligada por padrão, com aviso/fallback documentado em WebGL2).
  - Volumes locais de neblina (`Tipo::VolumeDeNeblina` ou componente `VolumeDeNeblina` em `Visual`): forma `Caixa` ou `Esfera`, `cor`, `densidade`, `borda_suave`, `ruido_escala`, `ruido_intensidade`, `velocidade: (f32, f32, f32)` (movimento lento).
  - Modo volumétrico nativo do Bevy (`VolumetricFog` + `VolumetricLight` + `FogVolume`) opcional e **desligado por padrão**, com controles de qualidade (`passos`, `jitter`, `luz_ambiente`).

### G13 — Lightmaps em modelos GLB estáticos
- **Arquivos principais**: `src/luz.rs`, `src/luz/assar.rs`, `src/editor/inspetor.rs`, `src/editor/inspetor_visual.rs`.
- **Implementação**:
  - Em `reunir`, coletar todas as primitivas (`Mesh3d`, `GlobalTransform`, `MeshMaterial3d`, `GltfMeshName`, `GltfMaterialName`) de modelos estáticos (`parado == true` e sem `SkinnedMesh` / `Animacao`).
  - Validar `Mesh::ATTRIBUTE_UV_1`: verificar existência, limites `[0, 1]`, área total > 0 e teste de sobreposição de triângulos em grade UV.
  - Ler albedo base/média de textura e emissão real de cada material da primitiva.
  - Gravar cada primitiva no atlas com identificador estável `(nome_objeto, indice_primitiva)` e aplicar `Lightmap` em cada entidade filha `Mesh3d` (preservando `ATTRIBUTE_UV_0`, materiais e shaders customizados).
  - Nunca aplicar lightmap estático em modelos com `SkinnedMesh`, `Animacao`, `Fisica` dinâmica/personagem ou `UsaScripts`.
  - Exibir aviso claro no Inspetor do objeto/câmera para modelos estáticos sem `TEXCOORD_1` válido e documentar o preparo de UV2 no Blender.

### G14 — Diagnóstico gráfico, otimização e ferramentas de desempenho
- **Arquivos principais**: `src/registro.rs`, `src/editor/desempenho.rs`, `src/editor/diagnostico.rs` (novo), `src/editor/mod.rs`, `src/mcp/mundo.rs`, `src/mcp/ferramentas.rs`.
- **Métricas (medidas vs. estimadas)**:
  - Integrar `RenderDiagnosticsPlugin` (quando não-servidor) e `MaterialAllocatorDiagnosticPlugin` / `MeshAllocatorDiagnosticPlugin`.
  - Métricas de tempo: FPS, quadro total, CPU total, GPU real (**somente** quando backend suportar timestamp queries — Vulkan/DX12 — caso contrário reportar `indisponível`), scripts, física, animação, sombras e pós-processamento (via spans do `DiagnosticsRecorder`).
  - Estatísticas de distribuição: média, pior quadro, **P95**, **P99**, **1% low FPS** sobre janela configurável.
  - Contagens: draw calls (quando exposto pelo diagnóstico/fases), triângulos e vértices visíveis (medidos sobre `Mesh3d` com `ViewVisibility::get() == true`), objetos visíveis vs. descartados pelo culling, materiais ativos, texturas carregadas, **memória estimada de texturas** (rotulada como estimativa), memória GPU (quando reportada pelo driver/alocador), luzes ativas, luzes com sombra, emissores ativos, partículas vivas, pipelines gráficos.
- **Modos visuais de diagnóstico (opcionais, impacto zero quando `Normal`)**:
  - `Wireframe` (via `WireframePlugin` + `WireframeConfig` global/por câmera), `Normais`, `UV`, `Albedo`, `Rugosidade`, `Metalico`, `Emissao`, `Profundidade`, `IluminacaoIsolada`, `MapasDeSombra`, `Lightmaps`, `Overdraw`, `Complexidade`.
- **MCP**: nova ferramenta somente-leitura `metricas_graficas` (e resumo em `estado`) retornando todas as métricas com tag explícita `"origem": "medido" | "estimativa" | "indisponivel"`.

### G15 — Testes integrados, documentação e polimento
- **Projeto de demonstração `testes/graficos`**:
  - Cena completa com câmera perspectiva e alternância para ortográfica, modelos estáticos e animado com esqueleto, materiais `Nearest`/`Linear`/`Trilinear`, emissivos HDR, GLB com múltiplos materiais substituídos individualmente, luzes coloridas e tochas oscilantes em Rhai, sombras dinâmicas, neblina por altura/distância, partículas estilizadas, rastro de espada preso a ossos, bloom seletivo, pós-processamento personalizado, resolução interna reduzida com HUD nítido em alta resolução.
  - Controles/atalhos para ligar e desligar individualmente cada efeito PSX HD-Retro (textura nearest, quantização de cores, dithering Bayer, vertex snapping, affine UV, iluminação quantizada, sombras duras).
- **Documentação e verificação final**:
  - Atualização completa de `AGENTS.md`, `README.md`, guia de shaders/materiais/lightmap no Blender, MCP, `--conferir` em todos os projetos de `testes/` e `projetos/`, `cargo test --workspace`, `cargo fmt --all`, e verificação de builds/compatibilidade.

---

## 5. Limitações Técnicas Conhecidas (Identificadas na G1)

| Área | Limitação verificada no Bevy `0.20.1` / WebGPU | Mitigação planejada |
|---|---|---|
| **Anisotropia + Nearest** | WebGPU/wgpu proíbe `anisotropy_clamp > 1` quando qualquer filtro (`mag`, `min`, `mipmap`) é `Nearest`. | Travar automaticamente `anisotropy_clamp = 1` ao usar `Nearest` e indicar no Inspetor. |
| **Difusa vs. Especular em `apos_iluminacao`** | `bevy_pbr::render::pbr_functions::apply_pbr_lighting` retorna `vec4<f32>` combinado (sem expor difusa e especular separados). | Isolar `emissao` (zerando-a antes de `apply_pbr_lighting`), expor `cor`, `emissao`, `cor_base`, `normal`, `vista`, `tela`, `rugosidade`, `metalico`, e manter controle especular em `superficie`. Evita forkar 500+ linhas internas do Bevy. |
| **`normal_map_scale` e `occlusion_strength`** | `StandardMaterial` do Bevy `0.20.1` não possui esses dois campos escalares nativamente. | Aplicar via cache de textura ajustada quando != `1.0` ou via extensão de material, com custo zero no padrão `1.0`. |
| **DepthPrepass / NormalPrepass na Web (WebGL2)** | `DEPTH_PREPASS_TEXTURE_SUPPORTED == false` em WebGL2 (`bevy_core_pipeline`). | Fallback seguro: desabilitar recursos dependentes de leitura de depth/normal (soft particles, neblina por altura por depth, contornos de pós-processamento por depth) com aviso claro; funciona normalmente em Desktop, Android Vulkan e WebGPU. |
| **GPU time / Pipeline stats** | `RenderDiagnosticsPlugin` só coleta GPU timestamp queries e pipeline stats em Vulkan e DX12; Metal/WebGPU/WebGL2 medem apenas CPU. | Diferenciar explicitamente "Medido (GPU)", "Medido (CPU)", "Estimativa" e "Indisponível neste backend" no painel Desempenho e MCP. |
| **Memória de textura com samplers distintos** | No Bevy, `ImageSampler` vive dentro de cada `Assets<Image>` (um `Handle<Image>` tem um único sampler). | Reutilizar cache de imagem decodificada em CPU e só criar segundo `Handle<Image>` quando a mesma imagem for efetivamente usada com dois samplers diferentes ao mesmo tempo. |

---

## 6. Registro de Testes e Linha de Base (G1)

- **Data da auditoria**: 2026-12-31.
- **Versão base**: `chronos_engine 0.12.2` / `bevy 0.20.1`.
- **Arquivos modificados na G1**: apenas criação de `EVOLUCAO_GRAFICA.md` (nenhuma alteração em código Rust nem no projeto Grimveil).
- **Linha de base de testes**: `cargo test --workspace` executado com sucesso (`exit code 0`, 0 falhas, duração ~21 s).

---

## 7. Melhorias Futuras (Pós-G15)

- Geração automática de segundo canal UV (`TEXCOORD_1`) para modelos estáticos sem UV2 (ex.: xatlas ou empacotamento automático).
- Suporte a múltiplas câmeras ativas simultâneas (render-to-texture / espelhos / câmeras de segurança) reaproveitando a infraestrutura de `RenderTarget::Image` da G10.
- Editor visual de grafos de shader / nós (se desejado futuramente, sobre a mesma camada de `MaterialExtension` e `@param`).

---

## 6. Resultados de Validação Final (G1–G15, versão 0.13.0)

### 6.1 Testes automatizados e validação CLI
- `cargo test --workspace`: **377 testes passando, 0 falhas** (`chronos_engine`: 349, `chronos_hub`: 11, `chronos_rede`: 13, `chronos_ui`: 4).
- `chronos_engine --conferir` executado sem erros em **8 projetos**: `testes/graficos`, `testes/visual`, `testes/brilho`, `testes/mundo`, `testes/animacao`, `testes/particulas`, `testes/2d` e `testes/menus`.
- Capturas reais validadas em GPU **NVIDIA GeForce RTX 4060 (Vulkan)** para `testes/graficos` (Play e Editor) e `testes/visual` (retrocompatibilidade de projetos anteriores), sem erros de shader nem de validação wgpu.

### 6.2 Limitações técnicas verificadas e documentadas
1. **Separação difusa/especular em `fn apos_iluminacao`**: `bevy_pbr::render::pbr_functions::apply_pbr_lighting` no Bevy `0.20.1` retorna um único `vec4<f32>` combinado. A Chronos isola a emissão (`Iluminacao.emissao` em HDR linear) e expõe `cor` (iluminada sem emissão), `cor_base`, `metalico`, `rugosidade`, `normal`, `vista`, `posicao` e `tela`.
2. **Anisotropia com filtragem `Nearest`**: exigência do WebGPU/wgpu impõe `anisotropy_clamp = 1` sempre que `mag_filter`, `min_filter` ou `mipmap_filter` for `Nearest` ou `mipmaps == false`; a Chronos aplica essa proteção automaticamente em `src/visual/texturas.rs`.
3. **`Vignette` (`effect_stack`) + `Bloom` (`Hdr`) no `Core3d` do Bevy `0.20.1`**: no Bevy `0.20.1`, `bevy_post_process::effect_stack::post_processing` no `Core3d` não declara `.after(bloom)` (ao contrário do `Core2d`), podendo produzir conflito de `post_process_write()` quando `vinheta > 0` e `Bloom` estão ativos simultaneamente. Para vinheta junto com bloom, recomenda-se usar um efeito WGSL na pilha `Visual::efeitos_pos` (etapa `DepoisDoTonemapping`).
4. **Tempo de GPU real vs. estimativas**: `Desempenho.gpu_ms` (e `metricas_graficas`) é preenchido **exclusivamente** via timestamp queries reais de GPU (`RenderDiagnosticsPlugin`), exibindo `N/D` em drivers/backends sem suporte — nunca misturando medições de CPU. `draw_calls_estimados` e `vram_texturas_estimada_mb` são rotulados explicitamente como estimativas; `memoria_gpu_mb` permanece `None` pois o `wgpu` não expõe VRAM total do driver.
5. **Prepass em pós-processamento e neblina avançada**: quando `NeblinaPorAltura`, `VolumeDeNeblina` ou um shader de pós-processamento usa `profundidade()` / `normal_da_cena()`, a câmera ativa `DepthPrepass`/`NormalPrepass` com `Msaa::Off` (como já ocorre no SSAO do Bevy). Quando desativados, o custo adicional é zero.

### 6.3 Como preparar um modelo no Blender para receber Lightmap (G13)
1. Selecione a malha estática no Blender e abra **Object Data Properties » UV Maps**.
2. Mantenha o primeiro UV (`UVMap`, exportado como `TEXCOORD_0`) para as texturas do material.
3. Clique em **+** para criar um segundo UV Map (ex.: `LightmapUV`, exportado como `TEXCOORD_1`).
4. Com o segundo UV selecionado no **Edit Mode**, selecione todas as faces (`A`) e execute **UV » Lightmap Pack** (ou **Smart UV Project** com margem `0.02` a `0.04`), garantindo que:
   - todas as ilhas fiquem dentro do quadrado `[0, 1] × [0, 1]`;
   - não haja faces sobrepostas no segundo UV;
   - nenhum triângulo tenha área nula no espaço UV2.
5. Exporte como `.glb` com **UVs** habilitado. Objetos com esqueleto (`SkinnedMesh`) ou movimento continuam com iluminação dinâmica e nunca recebem lightmap estático.
