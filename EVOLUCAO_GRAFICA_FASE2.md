# Chronos Engine — Evolução Gráfica Fase 2 (G16 a G28)

Documento vivo de auditoria de desempenho, levantamento técnico real do **Bevy 0.20.1**, métricas de linha de base (antes vs. depois), limitações de plataforma e planejamento arquitetural das etapas **G16 a G28** da Chronos Engine (continuidade de `EVOLUCAO_GRAFICA.md`, versão base `0.13.0`).

---

## 1. Estado Geral das Etapas (Fase 2)

| Etapa | Escopo | Prioridade | Estado | Observações |
|---|---|---|---|---|
| **G16** | Auditoria de desempenho, gargalos e orçamento gráfico | ALTA | **Concluída e validada** | Auditoria completa pós-G15 + Bevy 0.20.1, 8 otimizações seguras aplicadas, -39% a -63% de tempo GPU em cenas com IBL do céu |
| **G17** | LOD, instanciamento de props e culling | ALTA | **Concluída e validada** | `src/visual/lod.rs`, `VisibilityRange`/`ConfigLod`/`fator_lod`, cache compartilhado de malhas/materiais (GPU instancing + COW no Play), expansão de `Aabb`, `OcclusionCulling` opt-in com detecção GPU e modos diagnósticos `LimitesAabb`/`NiveisLod` |
| **G18** | Materiais mestres e instâncias (`pai: Option<String>`) | ALTA | **Concluída e validada** | Herança recursiva com recusa de ciclos (`Material::ler_resolvido`, `--conferir`, MCP), serialização parcial em RON, hot-reload propagado e UI 1-clique com ○/● e restauração por campo no editor |
| **G19** | Sistema de decals (`ForwardDecal` / `ClusteredDecal`) | ALTA | **Concluída e validada** | `src/visual/decal.rs` (`ForwardDecal`), albedo/normal/emissivo/filtragem/prioridade/fade/tempo de vida, gizmo direcional `-Y`, `+ Criar > Mundo > Decal 3D` e `criar_decal(...)` em Rhai |
| **G20** | Volumes de pós-processamento e atmosfera por área (`VolumeVisual`) | ALTA | **Concluída e validada** | `src/visual/volume.rs` (Caixa/Esfera/Global, prioridade, peso, `distancia_transicao` smoothstep), interpolação *in-place* (ambiente, neblina, pós, bloom e `@param` WGSL), gizmo duplo e precedência de `VisualNoPlay` |
| **G21** | Light probes e reflection probes | MÉDIA-ALTA | **Concluída e validada** | `src/visual/sondas.rs` (`LightProbe`, `ParallaxCorrection`, `EnvironmentMapLight` congelado *one-shot*), fallback hemisférico, captura `.hdr` em `assets/sondas/`, gizmo de volume/falloff e no-op seguro em `--servidor` |
| **G22** | Clima, ciclo dia/noite e vento global | MÉDIA | **Concluída e validada** | `src/visual/clima.rs` (`VentoGlobal`/`VentoAtivo`, `ClimaDinamico`, 6 presets climáticos, precipitação ligada à câmera), `e.vento` em shaders WGSL, balanço de vegetação, vento em partículas e API Rhai (`vento`, `hora_do_dia`, `velocidade_do_dia`, `clima`, `jogo.vento`/`jogo.hora`/`jogo.clima`) |
| **G23** | Sistema de água | MÉDIA | **Concluída e validada** | `src/visual/agua.rs` (`ConfigAgua`, estilos `Realista`/`Estilizado`/`RetroPsx`, ondas acopladas ao vento, absorção por profundidade e espuma via `DepthPrepass` com fallback seguro, `AguasAtivas` + `altura_da_agua(x, z)` em Rhai) |
| **G24** | Iluminação e shaders 2D | MÉDIA | **Concluída e validada** | `src/visual/luz_2d.rs` (`Luz2d` Pontual/Holofote/Ambiente com camadas, `Efeito2d` com `fn superficie_2d` + `//@param` + normal maps + sombras 2D de `MapaDeBlocos`/oclusores, 5 exemplos 2D, custo zero quando ausente) |
| **G25** | Partículas em GPU (compute / instancing + fallback CPU) | MÉDIA | **Concluída e validada** | `src/particulas/gpu.rs` (`ModoSimulacaoParticulas::Gpu`, compute shader em `RenderGraphSystems::Begin` + vertex pulling em `ShaderBuffer` até 65.536 partículas, fallback automático para CPU em WebGL2/`--servidor`, métricas `particulas_cpu`/`particulas_gpu` no painel e MCP) |
| **G26** | Shader Graph visual (`*.grafo.ron` → `.wgsl`) | MÉDIA | **Concluída e validada** | `src/visual/grafo.rs` + painel **Grafo de shader** (nós tipados, ligações, desfazer, prévia 3D, conversão para WGSL editável), validado pelo mesmo Naga; `--conferir` e MCP entendem o formato |
| **G27** | Mundos grandes (compressão, HLOD e streaming) | MÉDIA | **Concluída, sem UASTC** | BC1/BC3 feito na engine (opt-in), leitura de `.ktx2`, `visual.hlod`, leitura antecipada de trechos e limite de envio à GPU. UASTC/Basis exige baixar `basis-universal` |
| **G28** | Reflexos (SSR) e iluminação global avançada (opt-in) | BAIXA / FUTURA | **SSR concluído; GI não adicionada** | `src/visual/reflexos.rs` (`visual.reflexos` na câmera). `bevy_solari` exige baixar o crate e GPU com ray tracing |

---

## 2. G16 — Auditoria de Desempenho, Gargalos e Orçamento Gráfico

### 2.1 Ambiente de Medição e Metodologia
- **Data**: 2026-12-31
- **Versão base**: `chronos_engine 0.13.0`, `bevy 0.20.1`, `avian3d 0.8`, `rhai 1.27.0`, `naga 30`.
- **Hardware / Driver**: AMD Ryzen 9 5900X (12 núcleos), 31,2 GiB RAM, **NVIDIA GeForce RTX 4060** (driver `620.85.02`, backend **Vulkan**, `GPU clustering` e `GPU preprocessing` suportados, `timestamp queries` ativos).
- **Sistema operacional**: Linux (CachyOS rolling, kernel `7.4.0-6-cachyos`).
- **Instrumentação**: nova variável de ambiente somente-leitura `CHRONOS_PERFIL=<arquivo.json>` (gravada uma única vez no `AppExit` em `src/registro.rs`, custo zero por quadro), combinada a `CHRONOS_SCREENSHOT` com `CHRONOS_CAPTURA_NO_QUADRO=300` (após aquecimento e janela completa de 180 quadros de `Desempenho`).
- **Nota de VSync**: o ambiente desktop utiliza VSync (60 Hz ou 75 Hz dependendo do monitor ativo na criação da janela); por isso, o tempo real de renderização deve ser avaliado principalmente pelos **timestamps reais de GPU (`gpu_ms`, `sombras_gpu_ms`, `pos_gpu_ms`)**, pela **decomposição de passes `render/*`**, pelo **`render_cpu_ms`**, por **estabilidade de quadros (P95/P99)** e pela **eliminação de I/O, clones e mutações por quadro**.

---

### 2.2 Gargalos Concretos Identificados no Código Pós-G15

1. **Crítico (GPU — 2,3 a 2,6 ms/quadro, 60–65% do tempo total de GPU)**: `GeneratedEnvironmentMapLight` mantido ativo todo quadro em `src/visual.rs`.
   - **Causa raiz verificada em `bevy_pbr-0.20.1/src/light_probe/generate.rs`**: enquanto `GeneratedEnvironmentMapLight` permanecer na entidade de câmera, o Bevy extrai o cubemap, cria 15+ bind groups e despacha **5 passes de compute shader (~3,78 milhões de invocações)** (`lightprobe_copy`, `lightprobe_downsampling_first_pass`, `lightprobe_downsampling_second_pass`, `lightprobe_irradiance_map`, `lightprobe_radiance_map`) **a cada quadro**, mesmo quando o céu é 100% estático!
   - **Correção aplicada na G16**: adicionado contador atômico `FiltroAmbienteGpu` acoplado ao `RenderApp` (usando API pública `bevy::pbr::generate::{GeneratorBindGroups, GeneratorPipelines}`), que confirma 3 quadros de filtragem GPU concluídos e então remove `GeneratedEnvironmentMapLight`, preservando o `EnvironmentMapLight` já filtrado (`diffuse_map` + `specular_map`) com custo **0,00 ms/quadro**. Alterações de `ceu.luz` ou `ceu.giro` atualizam `EnvironmentMapLight` *in-place*; alterações em `ceu.fundo` reiniciam a filtragem automaticamente.
2. **Alto (CPU + GPU — re-upload de materiais todo quadro)**: `src/visual/shader.rs::aplicar_do_play()`.
   - **Causa raiz**: injetava `*relogio_mundo` em `ambiente.x` todo quadro para **todos** os objetos com `ParametrosDoArquivo`, mesmo quando o shader nunca lia `.tempo` (ex.: `psx_hd_retro.wgsl`, `__chronos_affine__`). Isso fazia `materiais.get_mut(id_material)` disparar `AssetEvent::Modified` todo quadro, forçando re-extração e re-upload de uniform buffers/bind groups na GPU em todas as views (inclusive 12 faces de sombras pontuais!). Além disso, alocava 4 `String`s (`format!("parametro_{n}")`) e re-empacotava `layout.empacotar(...)` todo quadro mesmo sem overrides Rhai.
   - **Correção aplicada na G16**: análise estática `usa_tempo` em `shader::analisar()`, cache `slots_base` em `ParametrosDoArquivo`, chaves estáticas `["parametro_1"..="parametro_4"]`, e envio de `tempo_uniform = 0.0` (que usa `globals.time` nativo da GPU) sempre que o shader não lê `.tempo` ou fora do Play sem `prepass_shader`.
3. **Alto (I/O de disco + `Commands::insert` por quadro)**: `src/visual.rs::aplicar_nas_cameras()`.
   - **Causa raiz**: quando `efeitos_pos` ou `neblina_avancada` estavam ativos (`testes/graficos`), o sistema relia o `.wgsl` de pós-processamento do disco (`sp.carregar`) e executava `commands.entity(...).insert(PilhaDePos / NeblinaAvancadaAtiva)` **todo quadro**, além de chamar `commands.entity(...).remove::<FogVolume>()` todo quadro mesmo quando `FogVolume` não existia.
   - **Correção aplicada na G16**: cache `pilha_pos_base` em `Local<Aplicado>` (só relê `.wgsl` quando `Visual`, `VisualNoPlay` ou `VersaoDosMateriais` mudam), atualização *in-place* via `Query<&mut PilhaDePos>` e `Query<&mut NeblinaAvancadaAtiva>`, e guarda `Has<FogVolume>`.
4. **Alto (Clonagem massiva por quadro em 2D)**: `src/mapa.rs::sincronizar()`.
   - **Causa raiz**: executava `(*m).clone()` do `MapaDeBlocos` inteiro (até 512×512 = 512 KB de `blocos: Vec<u16>`) **todo quadro** apenas para comparar se o mapa havia mudado.
   - **Correção aplicada na G16**: empréstimo direto do `Arc<MapaDeBlocos>` + caminho rápido sem alocar `String` quando nada mudou.
5. **Alto (Hash de terreno + travessia de modelos por quadro)**: `src/luz.rs::aplicar()`.
   - **Causa raiz**: mesmo sem atlas de lightmap carregado, varria todos os `Tipo::Modelo` alocando `Vec` e chamando `coletar_primitivas_rec` todo quadro; e com atlas carregado (`testes/mundo`), executava `chave()` re-hasheando **todas as alturas do terreno** (até 263.169 floats) e alocando `format!("{tipo:?}")` todo quadro.
   - **Correção aplicada na G16**: saída antecipada quando `atlas.is_none() && com_lightmap.is_empty()` e cache de `chave` por `(Entity, Transform, versao_relevo)` mantendo o hash 100% bit-a-bit idêntico para compatibilidade com lightmaps já gravados.
6. **Médio (Travessias redundantes de hierarquia + alocações)**: `src/cena/montar.rs` e `src/vegetacao/desenho.rs`.
   - `aplicar_material_em_modelos`: passou a reutilizar `Local<Vec<Entity>>`, guardar `NotShadowCaster`/`NotShadowReceiver` com `Has<...>`, evitar alocações de `String` e pular modelos já processados quando nada mudou (`versao`, `Visual`, `MaterialDoModelo`, `Tipo`, `Added<Mesh3d>`).
   - `medir_modelos`: passou a reutilizar `Local<Vec<(Entity, Affine3A)>>` e pular modelos estáticos já medidos quando nenhum `Aabb`/`Children` mudou.
   - `vegetacao/desenho.rs`: evita alocar `Vec<String>` em `preparar` quando não há vegetação e pula `pecas_do_molde` quando todas as espécies já foram plantadas na versão atual.
7. **Médio (Alocações por partícula e I/O em disco por quadro)**: `src/particulas.rs` e `src/particulas/rastro.rs`.
   - `cor_em_com_variacao` e `Rastro::cor_em`: eliminada alocação de `Vec<(f32, Vec4)>` no heap para **cada partícula / amostra de rastro** com `curva_de_cor`.
   - `geometria()`: pré-alocação com `Vec::with_capacity(n * 4)` / `n * 6`.
   - Cache do `Handle<Image>` resolvido em `Desenho` e `MalhaDeRastro` (eliminando `std::fs::metadata` e `Material::ler` do disco por quadro).
8. **Médio (`Core3d` Prepare redundante, invalidação de `Camera` e métricas honestas)**:
   - `pos_efeitos.rs`, `neblina.rs`, `diagnostico.rs`: `remove::<Preparados*>()` agora só roda quando o componente existe; `write_buffer` pulado quando vazio; `diagnostico.rs` agora restaura `DepthPrepass`/`NormalPrepass`/`Msaa` ao sair de `Normais`/`Profundidade`.
   - `resolucao.rs`, `previa_material.rs`, `vista.rs`: removidas atribuições incondicionais em `&mut Camera`, `&mut Projection`, `&mut Sprite` e `&mut Transform` quando os valores não mudaram.
   - `registro.rs`: reutilização de `scratch_ord` para percentis (zero alocação por quadro), cache de `vram_texturas_estimada_mb` (só recalcula quando `Assets<Image>` muda) e filtragem de medições GPU obsoletas (`elapsed > 1s`) para que passes *one-shot* não contaminem `gpu_ms`.

---

### 2.3 Linha de Base Real (Antes vs. Depois na G16 — RTX 4060 / Vulkan)

| Cena (Modo) | `gpu_ms` Antes | `gpu_ms` Depois | Ganho GPU | `lightprobe_*` GPU Antes → Depois | Draw calls (est.) | Triângulos visíveis | VRAM texturas (est.) | RAM processo |
|---|---:|---:|---:|---|---:|---:|---:|---:|
| `testes/graficos` (Play) | 4,18 ms | **2,56 ms** | **-38,7%** | 2,33 ms → **0,00 ms** | 15 | 214 | 17,6 MB | 941 MB |
| `testes/graficos` (Editor) | 3,49 ms | **2,00 ms** | **-42,7%** | 1,93 ms → **0,00 ms** | 13 | 146 | 18,5 MB | 901 MB |
| `testes/visual` (Play) | 4,04 ms | **1,49 ms** | **-63,1%** | 2,49 ms → **0,00 ms** | 14 | 7 748 | 17,4 MB | 813 MB |
| `testes/mundo` (Play) | 3,92 ms | **1,86 ms** | **-52,5%** | 2,61 ms → **0,00 ms** | 864–1 643* | 87k–113k* | 17,7 MB | 838 MB |
| `testes/animacao` (Play) | 0,95 ms | **0,80 ms** | **-15,2%** | N/A | 9 | 98 | 2,7 MB | 691 MB |
| `testes/2d` (Play) | 0,53 ms | **0,45 ms** | **-14,9%** | N/A | 5–6 | 134–136 | 18,7 MB | 702 MB |

*\*Em `testes/mundo`, a contagem de visíveis varia conforme a câmera/trecho e posição do Andarilho no quadro 300; mesmo com quase o dobro de instâncias visíveis (1 643 vs. 864) na execução "Depois", o tempo total de GPU caiu 52,5%.*

#### Observações adicionais de orçamento gráfico reveladas pela auditoria
- **Sombras pontuais (`auxiliary_views`)**: em `testes/graficos`, 2 luzes pontuais com `shadow_maps_enabled: true` (12 faces de cubemap) consomem ~1,37–1,59 ms de GPU e ~3,0–3,3 ms de CPU em `auxiliary_views`. Recomenda-se orçamento padrão de **no máximo 1–2 luzes pontuais com sombra** simultâneas em cenas alvo de 60 FPS em GPUs de entrada.
- **Vegetação / props repetidos em `testes/mundo`**: 1 643 entidades visíveis com `VisibilityRange` já se beneficiam do instancing automático do Bevy (compartilham malha e material por espécie), mas o custo de `per_view_shadow_pass` sobe para 1,14–1,29 ms com 113 mil triângulos — motivando diretamente **G17 (LOD + instanciamento de props + culling)**.
- **Criação de materiais duplicados em `montar.rs::aplicar_tipo()`**: formas primitivas usando o mesmo `.ron` de material criam hoje um `Handle<StandardMaterial>` por objeto (impedindo batching entre objetos com o mesmo material). Isso será endereçado de forma estruturada junto à **G17 (instanciamento de props)** e **G18 (materiais mestres e instâncias)**.

---

### 2.4 Orçamento Gráfico Recomendado (Metas de Produção)

| Perfil Alvo | Tempo quadro | GPU alvo | Draw calls (pós-batching) | Triângulos visíveis | Luzes c/ sombra | VRAM texturas |
|---|---:|---:|---:|---:|---:|---:|
| **Web / Mobile / Entrada (60 FPS)** | ≤ 16,6 ms | ≤ 10 ms | ≤ 150 | ≤ 150k | 1 Sol + 0–1 Pontual | ≤ 256 MB |
| **Desktop Médio (60–120 FPS)** | ≤ 8,3–16,6 ms | ≤ 6–10 ms | ≤ 500 | ≤ 750k | 1 Sol + 2 Pontuais | ≤ 1 GB |
| **Desktop Alto (opt-in G28)** | ≤ 16,6 ms | ≤ 12 ms | ≤ 1 500 | ≤ 2M | 1 Sol + 4 Pontuais/Holofotes | ≤ 2 GB |

---

## 3. Levantamento Real dos Recursos do Bevy `0.20.1`

Verificado diretamente no código-fonte dos crates `bevy_*-0.20.1` no cache local do Cargo:

| Recurso | API exata no Bevy `0.20.1` | Requisitos / Feature Cargo | Limitações reais verificadas |
|---|---|---|---|
| **`VisibilityRange`** | `bevy::camera::visibility::VisibilityRange` (`start_margin`, `end_margin`, `use_aabb`) + `ShadowLodOrigin` | Nenhuma feature extra; não exige `DepthPrepass` | Não possui LOD bias nativo (faremos multiplicação controlada de distâncias na Chronos). Dither via `VISIBILITY_RANGE_DITHER`. Fallback UBO de 64 entradas em WebGL2 (vs. `u16::MAX` com SSBOs). Máximo 32 views. |
| **`NoFrustumCulling` / `Aabb`** | `bevy::camera::visibility::{NoFrustumCulling, NoCpuCulling}`, `bevy::camera::primitives::Aabb` | Nativo | `Aabb` (`center`, `half_extents`) pode ser expandido para vertex shaders sem desligar frustum culling. |
| **`OcclusionCulling`** | `bevy::render::occlusion_culling::OcclusionCulling` (fora de `experimental` em 0.20.1!) | Exige `DepthPrepass`; **incompatível com `DeferredPrepass` e `NoIndirectDrawing`**; suporta MSAA | Requer `GpuPreprocessingMode::Culling` (`INDIRECT_FIRST_INSTANCE \| IMMEDIATES`, compute, >= 12 storage textures). **Desabilitado em WebGL2, WebGPU, Adreno <= 730 (exceto 720) e Mali driver < 48**. Z-buffer máximo 4096×4096 (`12` mips). |
| **`ForwardDecal`** | `bevy::pbr::decal::{ForwardDecal, ForwardDecalMaterial, ForwardDecalMaterialExt}` (`depth_fade_factor`) | Já incluído em `PbrPlugin`. **Exige `DepthPrepass`**. Em WebGPU exige `Msaa::Off`. | **Não funciona em WebGL2**. Quad 1×1 com parallax via depth; aceita `StandardMaterial` completo (albedo, normal, emissive, `depth_bias`, `AlphaMode`). Sem limite de cluster. |
| **`ClusteredDecal`** | `bevy::light::ClusteredDecal` (`base_color_texture`, `normal_map_texture`, `metallic_roughness_texture`, `emissive_texture`, `tag`) | **Exige feature Cargo `pbr_clustered_decals`** (não está no `default`). Não exige `DepthPrepass`. | **Desabilitado em WebGL2, WebGPU, macOS/iOS e Adreno <= 610** (exige bindless). **Sem campo de prioridade** (ordem imprevisível), **sem fade angular/profundidade**, todos compartilham 1 sampler, normal/emissivo não multiplicam por alpha no shader 0.20.1. |
| **`LightProbe` / `EnvironmentMapLight`** | `bevy::light::{LightProbe, EnvironmentMapLight, GeneratedEnvironmentMapLight, ParallaxCorrection, IrradianceVolume}` | Nativo (`EnvironmentMapGenerationPlugin` requer compute; desabilitado em WebGL2) | Mistura suave nativa via `LightProbe::falloff` (até `8` reflection probes + `8` irradiance volumes por view). **Múltiplos probes exigem bindless** (fallback: apenas `EnvironmentMapLight` da câmera e no máximo 1 `IrradianceVolume`). **`IrradianceVolume` é desabilitado em `wasm32`**. Texturas devem ser filtráveis (`Rgba16Float` / `Rgb9e5Ufloat`, nunca `Rgba32Float`). |
| **Compute & Instancing** | `RenderGraph` agora é `ScheduleLabel`; compute via sistemas em `Render`/`Core3d`/`RenderGraph` com `RenderContext`. Instancing automático é padrão quando `Handle<Mesh>` e `Handle<Material>` são compartilhados (`NoAutomaticBatching` para opt-out, `MeshTag` por instância). | Compute exige `DownlevelFlags::COMPUTE_SHADERS` (**indisponível em WebGL2**). | Instancing customizado exige `NoFrustumCulling` na entidade e `NoIndirectDrawing` na câmera se emitir `draw_indexed` manual. |
| **Pipeline 2D** | `Material2d`, `ExtendedMaterial2d`, `SpriteMaterial<M>` (`bevy_sprite_render`), `TilemapChunk`. | Nativo | **Não existem luzes 2D, sombras 2D nem normal maps 2D nativos** no Bevy 0.20.1. Na Chronos, `Tipo::Sprite` e `Tipo::MapaDeBlocos` rodam hoje em malhas 3D no plano XY com câmera ortográfica — o que facilita integrar um `MaterialExtension` 2D com luzes 2D, normal map, sombras 2D e `//@param` sobre o mesmo pipeline da engine! |
| **Compressão KTX2 / Basis** | `bevy_image`: `ktx2` + `zstd_rust` já vêm no `default`; `basis-universal` (UASTC) e `dds` são features opcionais. | `CompressedImageFormatSupport` detecta `BC`, `ASTC_LDR`, `ETC2`, `NONE`. | KTX2 com formato fixo (BC7/ASTC) **não tem fallback em software** (falha se GPU não suporta). **KTX2 UASTC + `basis-universal`** faz transcodificação automática em runtime (`ASTC_LDR → BC7 → ETC2 → RGBA8` descomprimido). ETC1S não faz fallback ainda em 0.20.1. |
| **`ScreenSpaceReflections`** | `bevy::pbr::ScreenSpaceReflections` (não existe `ScreenSpaceReflectionsSettings` em Rust) | `#[require(DepthPrepass, DeferredPrepass)]` + **`DefaultOpaqueRendererMethod::deferred()` obrigatório** + `Msaa::Off` automático | Desabilitado em WebGL2 (`DEPTH_PREPASS_TEXTURE_SUPPORTED == false`). Funciona em Desktop, Android Vulkan e WebGPU. |
| **GI / `bevy_solari`** | Feature opcional `bevy_solari` (`SolariPlugins`, `SolariLighting`, `RaytracingMesh3d`, `Pathtracer`) | `wasm = false`, `Msaa::Off`, `TextureUsages::STORAGE_BINDING`, raytracing em hardware (Vulkan/DX12), DLSS opcional | Experimental em 0.20.1; **não há** VXGI/DDGI/SDFGI em `bevy_pbr`. Avaliar estritamente opt-in na G28. |

---

## 4. Planejamento Técnico Detalhado (G17 a G28)

### G17 — LOD, Instanciamento de Props e Culling
- **Arquivos principais**: `src/visual/lod.rs` (novo), `src/visual.rs`, `src/cena/formato.rs`, `src/cena/montar.rs`, `src/editor/inspetor_visual.rs`, `src/editor/diagnostico.rs`, `src/editor/pincel.rs`, `src/mcp/`.
- **LOD (`ConfigLod` em `Visual`)**:
  - Suporte a `VisibilityRange` nativo (entrada/saída + margem de crossfade dithered) e lista de níveis `NivelDeLod { distancia_maxima, arquivo_modelo / malha, margem_transicao }` (LOD0, LOD1, LOD2, oculto/impostor), retrocompatível em RON (`#[serde(default, skip_serializing_if = "Option::is_none")]`).
  - `fator_lod` global na câmera (`Visual::qualidade` / `ConfigDoProjeto`) multiplicando as faixas efetivas sem editar cada objeto.
- **Instanciamento de props estáticos**:
  - Cache de compartilhamento de `Handle<Mesh>` para primitivas idênticas e `Handle<StandardMaterial>` / `Handle<ComShader>` para objetos sem sobrescrita individual (`UsaMaterial` sem `parametros_material` e sem `obj.cor` no Play, com *copy-on-write* automático quando um script altera cor/parâmetros!), permitindo que o **batching/instancing automático do Bevy 0.20.1** agrupe dezenas/centenas de props em pouquíssimas draw calls sem duplicar assets na GPU.
  - Integração com prefabs e pincel de prefabs (`src/editor/pincel.rs`).
- **Culling avançado**:
  - Exposição de `ignorar_frustum_culling: bool` (`NoFrustumCulling`), `expansao_limites: f32` (expansão real do `Aabb` em vez de desligar culling à força!) e `occlusion_culling: bool` na câmera (desligado por padrão; só insere `OcclusionCulling` + `DepthPrepass` quando `GpuPreprocessingSupport` confirmar `Culling`, evitando panics/erros em WebGL2/WebGPU/Android bloqueados).
  - Modos diagnósticos novos em `diagnostico.rs`: `LimitesAabb` (gizmos de AABB) e `NivelLod` (cores por nível LOD ativo).

### G18 — Materiais Mestres e Instâncias
- **Arquivos principais**: `src/projeto.rs`, `src/cena/montar.rs`, `src/editor/arquivos.rs`, `src/editor/previa_material.rs`, `src/inicio.rs`, `src/mcp/`.
- **Modelo de dados**:
  - `Material::pai: Option<String>` + `Material::sobrescritos: BTreeSet<String>` (ou representação parcial `MaterialParcial` serializada de forma limpa em RON: apenas campos sobrescritos são gravados na instância, mantendo 100% compatibilidade com `.ron` antigos).
  - Resolução recursiva com detecção e recusa de ciclos (`A → B → A`), validada no carregamento, no `--conferir` e no MCP.
  - Hot-reload: editar um mestre incrementa `VersaoDosMateriais` e propaga imediatamente para todas as instâncias na cena e na prévia 3D.
  - Editor: ação "Criar instância de material" no painel Projeto, marcador visual "Herdado" vs. "Sobrescrito" por campo e botão "Restaurar do mestre" no Inspetor de materiais.

### G19 — Sistema de Decals
- **Arquivos principais**: `src/visual/decal.rs` (novo), `src/cena/formato.rs`, `src/cena/montar.rs`, `src/editor/vista.rs`, `src/editor/alcas.rs`, `src/editor/inspetor_visual.rs`, `src/scripts/`, `src/mcp/`.
- **Estratégia técnica (baseada na auditoria do Bevy 0.20.1)**:
  - **Modo padrão**: `ForwardDecal` + `ForwardDecalMaterial<StandardMaterial>` (não exige feature experimental bindless, aceita normal map, emissivo, opacidade, amostragem `Pixelado`/`Suave`, `depth_fade_factor`, `depth_bias`/prioridade, funciona em Desktop, Android Vulkan e WebGPU com `Msaa::Off`).
  - **Fallback WebGL2 / sem `DepthPrepass`**: quad projetado com `depth_bias` suave (ou aviso documentado), sem crash.
  - **Modo opcional futuro (`ClusteredDecal`)**: avaliado para cenas com dezenas de decals sobre MSAA em Vulkan Desktop, documentando suas limitações (sem prioridade/fade nativos em 0.20.1).
  - Novo `Tipo::Decal` (ou componente `Decal` em `Visual`) com gizmo de caixa direcional no editor, fade por ângulo/profundidade, prioridade, tempo de vida (`vida_segundos`, auto-fade e destruição no Play) e API Rhai `criar_decal(...)`.

### G20 — Volumes de Pós-Processamento e Atmosfera por Área
- **Arquivos principais**: `src/visual/volume.rs` (novo), `src/visual.rs`, `src/editor/vista.rs`, `src/editor/inspetor_visual.rs`, `src/mcp/`.
- **Arquitetura**:
  - Componente `VolumeVisual` em `Visual` (`forma: Caixa | Esfera | Global`, `prioridade: i32`, `peso: f32`, `distancia_transicao: f32`, overrides opcionais de `ambiente`, `neblina`, `pos`, `bloom`, `parametros_pos`).
  - Avaliado por quadro a partir da posição da câmera ativa (ou alvo configurado), ordenando volumes por prioridade e interpolando suavemente todos os valores escalares/cores em memória **sem recriar pipelines nem `RenderTarget`s** — atualizando `AmbientLight`, `DistanceFog`, `ColorGrading`, `Bloom`, `NeblinaAvancadaAtiva` e `PilhaDePos` *in-place*.
  - `VisualNoPlay` (Rhai) mantém precedência explícita sobre os volumes e tudo restaura ao sair do Play.

### G21 — Light Probes e Reflection Probes
- **Arquivos principais**: `src/visual/sondas.rs` (novo), `src/visual.rs`, `src/luz.rs`, `src/exportar/`, `src/editor/vista.rs`, `src/editor/inspetor_visual.rs`.
- **Arquitetura**:
  - Novo `Tipo::SondaDeLuz` (ou `Visual::sonda`) integrando `LightProbe`, `EnvironmentMapLight`, `ParallaxCorrection` e `IrradianceVolume` (opcional).
  - Captura/baking no editor: renderização offscreen de 6 faces de cubemap (`Rgba16Float`) a partir da posição da sonda (ou geração a partir do céu + luzes), pré-filtragem difusa/especular (reaproveitando o gerador GPU one-shot ou CPU) e gravação em `assets/sondas/` (incluído no `assets.pak` e build).
  - Fallback automático em plataformas sem bindless (WebGL2/WebGPU/Adreno antigo) para o ambiente global da câmera, e no-op seguro em `--servidor`.

### G22 — Clima, Ciclo Dia/Noite e Vento Global
- **Arquivos principais**: `src/visual/clima.rs` (novo), `src/visual.rs`, `src/visual/shader.rs`, `src/vegetacao/desenho.rs`, `src/particulas.rs`, `src/scripts/`.
- **Arquitetura**:
  - Recurso `VentoGlobal` (`direcao: Vec2`, `forca: f32`, `rajadas: f32`, `turbulencia: f32`) acessível via Rhai (`vento(dx, dz, forca)`, `jogo.vento`), injetado em `DadosDoShader` (binding uniform) para shaders WGSL (`e.vento`), vegetação e emissores de partículas.
  - Componente `ClimaDinamico` opcional (hora `0..24`, velocidade do dia, curvas de cor/lux do Sol + rotação solar opcional, céu, neblina, exposição) e presets interpoláveis (`Limpo`, `Nublado`, `Nebuloso`, `Chuva`, `Tempestade`, `Noite`) reaproveitando a camada de interpolação da G20.

### G23 — Sistema de Água
- **Arquivos principais**: `src/visual/agua.rs` (novo), `src/cena/formato.rs`, `src/editor/inspetor_visual.rs`, `src/scripts/`.
- **Arquitetura**:
  - `Tipo::Agua` (ou componente `SuperficieDeAgua`) com malha subdividida configurável + `MaterialExtension` oficial (`MaterialDeAgua`): ondas Gerstner/senoidais sincronizadas no vertex shader e na CPU, normais animadas acopladas ao `VentoGlobal`, absorção por profundidade + espuma nas interseções via `DepthPrepass` (fallback limpo sem prepass em WebGL2), reflexo do céu/probes e modo estilizado/pixelado.
  - Consulta exata em Rhai `altura_da_agua(x, z)` usando a mesma função matemática das ondas.

### G24 — Iluminação e Shaders 2D
- **Arquivos principais**: `src/sprite.rs`, `src/mapa.rs`, `src/visual/luz_2d.rs` (novo), `src/visual/shader.rs`, `src/visual/shader_exemplos.rs`.
- **Arquitetura**:
  - Como `Tipo::Sprite` e `Tipo::MapaDeBlocos` já usam malhas no plano XY com câmera ortográfica na Chronos, criaremos uma extensão leve `Material2dChronos` (`ExtendedMaterial<StandardMaterial, Extensao2d>`) com suporte a:
    - Shaders WGSL personalizados com `//@param` e 5 exemplos 2D (contorno pixelado, flash de dano, dissolução, água 2D, troca de paleta).
    - Normal maps em sprites (`normal_map_2d`) + buffer uniforme de **luzes 2D** (pontuais, holofotes e ambiente 2D) respeitando camadas/profundidade.
    - Sombras 2D opcionais (raymarch/shadow-map 1D polar sobre oclusores e blocos sólidos do `MapaDeBlocos`, desligadas por padrão para 100% compatibilidade com `testes/2d` e `plataforma-2d`).

### G25 — Partículas em GPU
- **Arquivos principais**: `src/particulas/gpu.rs` (novo), `src/particulas.rs`, `src/editor/inspetor_particulas.rs`, `src/registro.rs`, `src/mcp/mundo.rs`.
- **Arquitetura**:
  - Modo `SimulacaoParticula::Cpu | Gpu` no componente `Particulas` (padrão `Cpu`, preservando colisão `avian3d` e determinismo 60 Hz).
  - Modo `Gpu`: storage buffer de partículas atualizado via compute shader em `RenderGraph` / `Render` + desenho via instancing em GPU, suportando dezenas de milhares de partículas simultâneas (chuva, neve, cinzas, faíscas).
  - Detecção de `DownlevelFlags::COMPUTE_SHADERS` com fallback automático para CPU em WebGL2 e modo no-op no `--servidor`.
  - Contadores separados `particulas_cpu` e `particulas_gpu` em `Desempenho` e `metricas_graficas`.

### G26 — Shader Graph Visual
- **Arquivos principais**: `src/visual/grafo.rs` (novo — dados RON + compilador para WGSL), `src/editor/grafo_shader.rs` (novo — painel encaixável), `src/editor/paineis.rs`, `src/inicio.rs`.
- **Arquitetura**:
  - Arquivos `assets/shaders/*.grafo.ron` compilam diretamente para código WGSL limpo compatível com `src/visual/shader.rs` (`fn superficie`, `fn vertice`, `fn apos_iluminacao` e `//@param`) e passam pela mesma validação `naga` — zero duplicação de pipeline GPU!
  - Editor visual em `egui` (`Janela > Grafo de Shader`) com zoom/pan, nós tipados (Entradas, Matemática/Vetores, Procedurais/Estilização, Saídas), validação de tipos nas portas, desfazer/refazer, prévia 3D ao vivo e ação "Converter para WGSL editável".

### G27 — Otimização de Mundos Grandes (KTX2/BCn/UASTC, HLOD e Streaming)
- **Arquivos principais**: `src/visual/texturas.rs`, `src/exportar/`, `src/trechos.rs`, `src/visual/hlod.rs` (novo), `src/editor/arquivos.rs`.
- **Arquitetura**:
  - **Compressão de texturas**: habilitar `ktx2` + `basis-universal` (UASTC) de forma controlada e validar `CompressedImageFormatSupport` em runtime — garantindo transcodificação automática (`ASTC_LDR → BC7 → ETC2 → RGBA8`) e fallback seguro para PNG/RGBA sem nunca falhar por formato não suportado. Configurações por imagem e por plataforma alvo no Build (tamanho máximo + compressão).
  - **HLOD**: ferramenta no editor para combinar malhas estáticas de um `Tipo::Trecho`/região em uma malha agrupada simplificada + atlas, trocada automaticamente via `VisibilityRange` à distância.
  - **Streaming sob demanda**: carregamento/descarregamento assíncrono de texturas e malhas integrado ao `Tipo::Trecho`, com orçamento configurável de memória e limite de uploads por quadro para evitar *frame spikes*.

### G28 — Reflexos (SSR) e Iluminação Global Avançada (Opt-in)
- **Arquivos principais**: `src/visual.rs`, `src/editor/inspetor_visual.rs`, `src/inicio.rs`.
- **Arquitetura**:
  - **SSR (`ScreenSpaceReflections`)**: componente opt-in na câmera (desligado por padrão), ativando `DefaultOpaqueRendererMethod::deferred()` + `DepthPrepass` + `DeferredPrepass` + `Msaa::Off` apenas quando habilitado e suportado (desabilitado com aviso em WebGL2; fallback automático para probes/céu).
  - **GI dinâmica (`bevy_solari`)**: mantida estritamente como avaliação/feature Cargo opt-in para Desktop Vulkan/DX12 com hardware de raytracing, documentando requisitos mínimos (sem impactar binário padrão, Web ou Android).

---

## 5. Checklist de Validação da G16

- [x] Auditoria completa do pipeline pós-G15 e do código-fonte real do Bevy `0.20.1`.
- [x] Baseline real medido (antes vs. depois) nas 5 cenas de referência (`testes/graficos`, `testes/visual`, `testes/mundo`, `testes/animacao`, `testes/2d`) em Play e Editor na RTX 4060 (Vulkan).
- [x] 8 otimizações seguras de baixo risco aplicadas e validadas sem regressões visuais.
- [x] `cargo fmt --all` executado.
- [x] `cargo test --workspace` (378+ testes, 0 falhas, 0 warnings).
- [x] `cargo check --lib --target wasm32-unknown-unknown` sem erros.
- [x] Modo servidor dedicado validado (`servidor_sem_janela_inicia_sem_render_app_nem_clear_color`).
- [x] `--conferir` sem erros em 8 projetos de teste.
- [x] Capturas reais em GPU (`CHRONOS_SCREENSHOT`) inspecionadas visualmente (`testes/graficos` Play & Editor, `testes/visual`, `testes/mundo`) com zero artefatos e reflexos IBL preservados.
- [x] `EVOLUCAO_GRAFICA_FASE2.md`, `AGENTS.md` e `README.md` atualizados.

---

## 6. Implementação e Validação de G17 a G21

### 6.1 Decisões Arquiteturais e Limitações Documentadas
- **G17 — LOD, Instanciamento e Culling (`src/visual/lod.rs`, `src/cena/montar.rs`, `src/visual/shader.rs`, `src/editor/diagnostico.rs`)**:
  - `Visual::visibilidade` (`ConfigVisibilidade`) e `Visual::lod` (`ConfigLod` com `NivelDeLod` LOD0..LOD7 ou `ocultar`) convertem para `VisibilityRange` nativo do Bevy escalado por `Qualidade::fator_lod` (propaga automaticamente para subárvores `Mesh3d` de `Modelo` e cria/limpa entidades `FilhoDeLod` para níveis LOD1+).
  - **Instanciamento automático na GPU**: `montar.rs::aplicar_tipo` passou a compartilhar `Handle<Mesh>` entre primitivas idênticas e `Handle<StandardMaterial>`/`Handle<ComShader>` entre objetos com o mesmo material (sem overrides por objeto), ativando o batching/instancing automático do Bevy sem duplicar assets na GPU; `acoes.rs` (`CorDoPlay`) e `shader.rs` (`ShaderDoPlay`) aplicam *copy-on-write* automático quando um script Rhai altera cor ou parâmetros de um objeto específico no Play.
  - **Culling avançado**: `Visual::ignorar_culling` (`NoFrustumCulling`), `Visual::expansao_limites` + `Material::expansao_culling` (expansão real de `Aabb::half_extents` com restauração via `AabbOriginal`), e `Qualidade::occlusion_culling` (opt-in, desligado por padrão, protegido por `SuporteOcclusionCulling` sincronizado de `GpuPreprocessingSupport::is_culling_supported()` no `RenderApp`; fallback automático sem erros em WebGL2, WebGPU, DX12, Adreno/Mali sem suporte e `--servidor`).
  - **Diagnóstico visual**: adicionados `ModoDiagnosticoVisual::LimitesAabb` (caixas AABB coloridas por culling/range) e `ModoDiagnosticoVisual::NiveisLod` (cores por nível LOD ativo) — 17 modos no total.
- **G18 — Materiais Mestres e Instâncias (`src/projeto.rs`, `src/editor/arquivos.rs`, `src/inicio.rs`, `src/mcp/escrita.rs`)**:
  - Campo `pai: Option<String>` em `Material` com resolução recursiva `Material::ler_resolvido()` e detecção/recusa de ciclos (`A -> B -> A`), aplicada no runtime (`montar.rs`, `particulas.rs`, `vegetacao/desenho.rs`, `luz.rs`, `inspetor_visual.rs`), no hot-reload (`recarregar.rs`), no `--conferir` (`inicio.rs`) e no MCP (`mcp/escrita.rs`).
  - Serialização parcial em RON (`Material::gravar_instancia`): grava apenas `pai` e os campos/chaves de `parametros_nomeados` efetivamente sobrescritos (mesmo quando sobrescritos para valores-padrão como `dupla_face: false`), preservando 100% de compatibilidade com `.ron` antigos.
  - Editor: criação com 1 clique (`+ Criar instância` no Inspetor de materiais e menu de contexto do painel Projeto), seletor de mestre, indicadores `○` (herdado) / `●` (sobrescrito), botão individual `↺` ("Restaurar do mestre") e "Restaurar tudo".
- **G19 — Sistema de Decals (`src/visual/decal.rs`, `src/scripts/`, `src/editor/vista.rs`, `src/editor/hierarquia.rs`)**:
  - Baseado em `ForwardDecal` + `ForwardDecalMaterial<StandardMaterial>` (suporta albedo, normal map, emissivo, filtragem configurável, cor/opacidade, `fade_profundidade`, `fade_angulo`, `prioridade` via `depth_bias` e `tempo_de_vida` com fade-out suave nos últimos 25% no Play).
  - `aplicar_nas_cameras` habilita `DepthPrepass` (com `Msaa::Off`) automaticamente quando há decals ativos na cena. Em `--servidor` (sem `PbrPlugin`/`ForwardDecalMesh`), o plugin opera como no-op seguro sem panic.
  - **Limitação documentada**: `ForwardDecal` exige `DepthPrepass` (compatível com Desktop Vulkan/DX12/Metal, Android Vulkan e WebGPU; em WebGL2 sem amostragem de depth prepass, degrada sem travar). `ClusteredDecal` não foi usado como backend primário porque exige feature não-padrão `pbr_clustered_decals` + bindless (indisponível em WebGL2, WebGPU, macOS/iOS e Adreno ≤ 610) e não possui prioridade nem fade nativos no Bevy 0.20.1.
  - Integrado a `+ Criar > Mundo > Decal 3D`, gizmo de caixa + seta `-Y` na vista e Rhai `criar_decal(textura, x, y, z, escala, vida)` / `criar_decal(textura, x, y, z, rx, ry, rz, escala, vida)`.
- **G20 — Volumes de Pós-Processamento e Atmosfera por Área (`src/visual/volume.rs`, `src/visual.rs`, `src/editor/vista.rs`)**:
  - `Visual::volume_visual` (`VolumeVisual`: `Caixa`, `Esfera`, `Global`, `prioridade`, `peso`, `distancia_transicao` com smoothstep cúbico).
  - Sistema `aplicar_volumes_visuais` interpola *in-place* (zero recriação de pipelines ou render targets): `AmbientLight`, `DistanceFog`, `NeblinaAvancadaAtiva`, `ColorGrading`, `Vignette`, `ChromaticAberration`, `Bloom` e parâmetros numéricos `//@param` em `PilhaDePos`.
  - Respeita explicitamente a precedência de `VisualNoPlay` (overrides Rhai) e restaura automaticamente ao sair do volume ou parar o Play.
- **G21 — Light Probes e Reflection Probes (`src/visual/sondas.rs`, `src/visual.rs`, `src/editor/vista.rs`)**:
  - `Visual::sonda` (`SondaDeLuz`) integra `LightProbe { falloff }`, `ParallaxCorrection` (`Auto`/`None`) e `GeneratedEnvironmentMapLight` congelado automaticamente *one-shot* em `EnvironmentMapLight` (`Rgba16Float` descomprimido — compatível com todas as GPUs, sem erro de compressão BC/ASTC).
  - Suporta fallback hemisférico imediato (`cor_topo`/`cor_horizonte`/`cor_chao`), panorama `.hdr`/`.png` manual e ação **"Capturar sonda da cena (.hdr)"** que traça raios contra malhas estáticas + luzes + céu na posição da sonda e salva em `assets/sondas/<nome>.hdr` (incluído automaticamente em builds desktop e `assets.pak`).
  - No-op seguro em `--servidor`; mistura suave entre sondas via `suavizacao_borda` em GPUs com bindless e fallback automático para o ambiente da câmera em backends sem bindless.

### 6.2 Métricas Medidas em GPU (RTX 4060 / Vulkan — Pós G17–G21)

| Cena (Modo) | `gpu_ms` | `lightprobe_*` GPU | Draw calls (est.) | Malhas / Materiais | Triângulos visíveis | VRAM texturas (est.) |
|---|---:|---|---:|---|---:|---:|
| `testes/fase2` (Play — G17–G21 completos) | **1,19 ms** | **0,00 ms** (congelado) | 14 | 11 malhas / 5 materiais (colunata instanciada) | 4 520 | 15,1 MB |
| `testes/fase2` (Editor — com gizmos G19–G21) | **1,50 ms** | **0,00 ms** (congelado) | 13 | 14 malhas / 6 materiais | 4 518 | 16,0 MB |
| `testes/graficos` (Play — retrocompatibilidade) | **2,56 ms** | **0,00 ms** | 15 | 100% preservado | 210 | 18,6 MB |
| `testes/visual` (Play — retrocompatibilidade) | **3,82 ms** (com SSAO 0,79 ms) | **0,00 ms** | 14 | 14 malhas / 7 materiais | 7 748 | 18,4 MB |

### 6.3 Checklist de Validação (G17–G21)

- [x] `cargo fmt --all` executado.
- [x] `cargo test --workspace`: **389 testes passando (361 lib + 11 hub + 13 rede + 4 ui), 0 falhas, 0 warnings** (incluindo novos testes unitários de G17, G18, G19, G20, G21 e verificação automática de ajuda F1 para `criar_decal`).
- [x] `cargo check --lib --target wasm32-unknown-unknown` sem erros nem warnings.
- [x] Modo servidor dedicado (`--servidor`) validado sem panics (`servidor_sem_janela_inicia_sem_render_app_nem_clear_color`).
- [x] `--conferir` sem erros em 9 projetos de teste (incluindo a nova demonstração `testes/fase2`).
- [x] Capturas reais em GPU (`CHRONOS_SCREENSHOT`) inspecionadas visualmente (`testes/fase2` Play e Editor, `testes/graficos` Play, `testes/visual` Play) com zero artefatos, zero erros de shader e zero avisos `B0004` em runtime.
- [x] `EVOLUCAO_GRAFICA_FASE2.md`, `AGENTS.md`, `README.md`, `src/mcp/formatos.rs` e `src/editor/completar.rs` atualizados.

---

## 7. G22–G25 — Implementação, Arquitetura e Validação

### 7.1 O que foi implementado

1. **G22 — Clima, Ciclo Dia/Noite e Vento Global (`src/visual/clima.rs`)**
   - **`VentoGlobal` e `VentoAtivo`**: configuração na câmera (`direcao`, `forca`, `rajadas`, `turbulencia`) propagada em tempo real como uniform `vec4(dx, dz, forca_efetiva, turbulencia)` para shaders WGSL (`e.vento` em `fn vertice` e `fn superficie`, com detecção estática `usa_vento` de custo zero para shaders que não leem vento), para o balanço espacial da vegetação (`src/vegetacao/desenho.rs`), para as ondas de água (G23) e para partículas CPU e GPU (`Particulas::vento`).
   - **`ClimaDinamico` e `PresetDeClima`**: ciclo 24 h (`hora`, `velocidade_tempo`, `rotacionar_sol`) com 6 presets interpoláveis (`Limpo`, `Nublado`, `Nebuloso`, `Chuva`, `Tempestade`, `Noite`), ajuste *in-place* da luz solar, ambiente, neblina e exposição, além de precipitação de chuva automática ligada à câmera (`PrecipitacaoDoClima`).
   - **Rhai e Editor**: funções `vento(...)`, `hora_do_dia(h)`, `velocidade_do_dia(v)`, `clima(nome[, intensidade])` e leitura em `jogo.vento`, `jogo.hora` e `jogo.clima`; seções dedicadas no Inspetor da câmera.

2. **G23 — Sistema de Água (`src/visual/agua.rs`)**
   - **`ConfigAgua` e `EstiloDeAgua`**: superfície de água reutilizável anexável via `Visual::agua` (`+ Criar > Mundo > Água (superfície)`), com 3 estilos (`Realista`, `Estilizado`, `RetroPsx` com pixelização e quantização).
   - **Visual e Profundidade**: malha subdividida com ondas por vertex shader + normais analíticas acopladas ao vento global, absorção de cor por profundidade (rasa → profunda), espuma automática nas bordas/interseções via `DepthPrepass` (`bevy_pbr::prepass::utils::prepass_depth` sob `@if(DEPTH_PREPASS)` com fallback seguro por borda de UV quando indisponível), reflexo Fresnel e rugosidade configurável.
   - **Consulta em Rhai**: `altura_da_agua(x, z)` usa exatamente a mesma fórmula determinística das ondas da GPU (`altura_onda_ponto`) via `AguasAtivas`, retornando a altura `Y` exata para flutuação de boias/barcos e efeitos de respingo (ou `()` fora da água).

3. **G24 — Iluminação e Shaders 2D (`src/visual/luz_2d.rs`)**
   - **`Luz2d` (`Pontual`, `Holofote`, `Ambiente`)**: iluminação 2D com cor, alcance, suavidade, cone direcional, altura virtual `Z` para normal maps, filtro por intervalo de camadas (`camada_min..=camada_max`) e sombras 2D projetadas a partir de blocos sólidos de `Tipo::MapaDeBlocos` (`sombras_dos_blocos`) ou objetos marcados (`oclusor_2d`).
   - **`Efeito2d` e Shaders WGSL 2D**: suporte a `fn superficie_2d(e: Entrada2d, s: Superficie2d) -> Superficie2d` com parâmetros `//@param` (incluindo overrides em Rhai via `obj.definir_parametro`), normal maps tangent-space em `Tipo::Sprite` e `Tipo::MapaDeBlocos`, validação completa em Naga (`shader::conferir` e `--conferir`) e 5 novos exemplos 2D em `src/visual/shader_exemplos.rs` (18 exemplos no total).
   - **Retrocompatibilidade e Custo Zero**: quando não há `Luz2d`, shader 2D nem normal map ativos, sprites e tilemaps permanecem no caminho rápido `StandardMaterial { unlit: true }` preservando nitidez `Nearest` e desempenho idêntico em `testes/2d` e `plataforma-2d`.

4. **G25 — Partículas em GPU (`src/particulas/gpu.rs`)**
   - **Compute Shader + Vertex Pulling**: novo `ModoSimulacaoParticulas::Gpu` em `Particulas` (até `65.536` partículas por emissor), simulado em compute shader WGSL no `RenderGraphSystems::Begin` diretamente sobre `ShaderBuffer` (emissão circular sem atômicos, formas `Esfera`/`Caixa`/`Cone`/`Anel`, gravidade, arrasto, vento global, rotação e spritesheet) e desenhado em uma única draw call via `MaterialParticulaGpu` (vertex pulling direto do storage buffer, zero reconstrução de malha na CPU).
   - **Fallback e Métricas**: detecção de suporte real (`DownlevelFlags::COMPUTE_SHADERS` + storage buffers) via `SuporteParticulasGpu`; quando indisponível (WebGL2, `--servidor`, testes headless), o emissor executa automaticamente no simulador CPU sem erros. Métricas separadas `particulas_cpu` e `particulas_gpu` expostas no painel **Desempenho**, em `CHRONOS_PERFIL` e no MCP `metricas_graficas`.

### 7.2 Métricas Reais Medidas na GPU (RTX 4060 / Vulkan)

| Cena (Modo) | `gpu_ms` | Pass `chronos_particulas_gpu` (GPU / CPU) | Partículas CPU / GPU | Draw calls (est.) | Triângulos visíveis | Erros / Avisos |
|---|---:|---|---:|---:|---:|---|
| `testes/ambiente` (Play — G22+G23+G25) | **0,91 ms** | **0,012 ms / 0,0015 ms** | **0 / 16 000** | 12 | 42 988 | 0 |
| `testes/luz2d` (Play — G24 luz+normal+sombras 2D) | **0,35 ms** | N/A | 0 / 0 | 4 | 86 | 0 |
| `testes/2d` (Play — retrocompatibilidade) | **~0,45 ms** | N/A | 0 / 0 | 5 | 134 | 0 |
| `testes/graficos` (Play — retrocompatibilidade) | **~2,56 ms** | N/A | 100% preservado | 15 | 210 | 0 |
| `testes/visual` (Play — retrocompatibilidade) | **~1,49–3,8 ms** | N/A | 100% preservado | 14 | 7 748 | 0 |

### 7.3 Limitações Técnicas Documentadas
- **Água (G23)**: espuma e absorção de profundidade reais dependem de `DepthPrepass` (habilitado automaticamente quando há água ativa); em backends sem prepass, aplica fallback suave baseado na borda da malha.
- **Iluminação 2D (G24)**: suporta até **16 luzes 2D** pontuais/holofotes simultâneas e até **48 oclusores retangulares mesclados** por cena no uniform `Dados2d`, mantendo custo constante (<0,11 ms no fragment pass).
- **Partículas GPU (G25)**: recursos dependentes de física/geometria CPU (`colisao` com `avian3d`, emissão `FormaDeEmissao::Malha`, `rastro` por partícula e curvas multi-ponto) permanecem no modo `Cpu` (padrão); o modo `Gpu` cobre dezenas de milhares de partículas com fallback transparente para `Cpu` em WebGL2 e `--servidor`.

### 7.4 Checklist de Validação (G22–G25)
- [x] `cargo fmt --all` executado.
- [x] `cargo test --workspace`: **397 testes passando (369 lib + 11 hub + 13 rede + 4 ui), 0 falhas, 0 warnings** (incluindo testes unitários de G22, G23, G24, G25, compilação dos 18 exemplos de shader e verificação F1 das novas funções Rhai).
- [x] `cargo check --lib --target wasm32-unknown-unknown` sem erros nem warnings.
- [x] Modo servidor dedicado (`--servidor`) preservado sem panics.
- [x] `--conferir` sem erros em 10 projetos de teste (incluindo as novas demonstrações `testes/ambiente` e `testes/luz2d`).
- [x] Capturas reais em GPU (`CHRONOS_SCREENSHOT`) inspecionadas visualmente (`testes/ambiente` Play e Editor, `testes/luz2d` Play e Editor, `testes/2d`, `testes/graficos` e `testes/visual`) com zero erros de shader e zero avisos em runtime.
- [x] `EVOLUCAO_GRAFICA_FASE2.md`, `AGENTS.md`, `README.md`, `src/mcp/formatos.rs`, `src/mcp/mundo.rs` e `src/editor/completar.rs` atualizados.

---

## 8. G26–G28 — Implementação e Validação

### 8.1 O que foi implementado
- **G26**: nós de entrada, valor (inclusive parâmetros `//@param` e textura), matemática, efeitos (ruído, xadrez, fresnel, pixelar, quantizar, rolar) e saídas de superfície e de vértice. Ciclos são recusados. O `.wgsl` é gerado ao lado; um `.wgsl` escrito à mão nunca é sobrescrito. Demonstração: `testes/grafo`.
- **G27**:
  - *Compressão* (`comprimir_texturas`, desligada por padrão): BC1/BC3 com mipmaps, só em texturas de cor suaves, com lados múltiplos de 4 e placa com BC.
  - *KTX2*: lido como está, com zstd.
  - *HLOD* (`visual.hlod`): no Play, o objeto e os filhos parados viram uma malha com a cor nos vértices (sem texturas), trocada pela distância.
  - *Streaming*: trechos são lidos e têm os modelos pedidos a 1,6 × o raio; `envio_por_quadro_mb` limita o envio à GPU.
  - Demonstração: `testes/mundos`.
- **G28**: SSR desligado por padrão. Ligado, os materiais opacos com luz passam para *deferred* e o MSAA é desligado. Na vista do editor a cena vai para uma imagem à parte, porque o SSR do Bevy 0.20.1 amostra errado quando a câmera desenha num recorte da janela. Demonstração: `testes/reflexos`.

### 8.2 Correções feitas no caminho
- **Resolução interna na vista do editor** (vinha da G10): a imagem ficava preta ou pequena, porque o Bevy recortava o `viewport` antes de ele ser lido. O sistema agora roda antes de `CameraUpdateSystems`.
- **Chuva** (G22): quase invisível; a taxa subiu de 220/480 para 1100/2200 gotas por segundo.

### 8.3 Medidas (RTX 4060 / Vulkan)
| Teste | Antes | Depois |
|---|---|---|
| HLOD, 100 casas vistas de longe (draw calls estimados) | 101 | 2 |
| SSR, `testes/reflexos` no editor (GPU) | 0,24 ms | 0,41 ms |

A compressão foi medida só com uma textura pequena (3,51 → 3,22 MB no total estimado).

### 8.4 Limitações
- Sem UASTC/Basis e sem GI por ray tracing (nenhum dos dois crates foi baixado).
- SSR: só materiais comuns (não os com shader do projeto), só o que está na tela, sem WebGL 2; reflexos com granulado nas bordas, sem filtro temporal.
- HLOD: não junta objetos com script, física, animação, eventos, LOD ou visibilidade próprios, nem sprites; é montado 90 quadros depois do Play.
- Sem orçamento de memória com descarte automático além da saída dos trechos.

### 8.5 Checklist
- [x] `cargo fmt --all`; `cargo test --workspace` com 411 testes, 0 falhas, sem avisos no build.
- [x] `cargo check --lib --target wasm32-unknown-unknown`.
- [x] `--conferir` em 24 projetos de `testes/`.
- [x] Capturas: grafo, HLOD perto e longe, SSR (jogo, abas Cena e Jogo), chuva, servidor dedicado com um cliente.
- [ ] Não testado: Web no navegador, Android, `.ktx2` em cena (só em teste unitário), controles novos do Inspetor clicados à mão, streaming antecipado numa fase grande.
