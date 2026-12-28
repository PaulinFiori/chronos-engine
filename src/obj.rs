//! Conversão de modelos Wavefront `.obj` (com `.mtl` opcional) para `.glb`
//! (glTF 2.0 binário) na importação, reaproveitando todo o pipeline glTF da
//! engine (renderização, colisores, limites, navegação e build).

use std::{collections::HashMap, fs, path::Path};

use serde_json::json;

#[derive(Default)]
struct Primitiva {
    material: Option<String>,
    posicoes: Vec<[f32; 3]>,
    normais: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

/// Lê `origem` (`.obj`, e um `.mtl` vizinho se houver `mtllib`) e devolve os bytes
/// de um arquivo `.glb` (glTF 2.0 binário) válido.
pub fn converter_para_glb(origem: &Path) -> Result<Vec<u8>, String> {
    let texto =
        fs::read_to_string(origem).map_err(|e| format!("não foi possível ler o .obj: {e}"))?;
    let pasta = origem.parent().unwrap_or(Path::new("."));
    let mut materias_mtl: HashMap<String, [f32; 4]> = HashMap::new();

    let mut vs: Vec<[f32; 3]> = Vec::new();
    let mut vns: Vec<[f32; 3]> = Vec::new();
    let mut vts: Vec<[f32; 2]> = Vec::new();

    let mut primitivas: Vec<Primitiva> = Vec::new();
    let mut atual: Option<String> = None;

    for linha in texto.lines() {
        let linha = linha.split('#').next().unwrap_or("").trim();
        if linha.is_empty() {
            continue;
        }
        let mut partes = linha.split_whitespace();
        let Some(cmd) = partes.next() else {
            continue;
        };
        match cmd {
            "mtllib" => {
                let resto = linha.strip_prefix("mtllib").unwrap_or("").trim();
                let caminho_mtl = pasta.join(resto);
                if let Ok(mtl) = fs::read_to_string(&caminho_mtl) {
                    ler_mtl(&mtl, &mut materias_mtl);
                }
            }
            "usemtl" => {
                let nome = linha.strip_prefix("usemtl").unwrap_or("").trim();
                atual = (!nome.is_empty()).then(|| nome.to_string());
            }
            "v" => {
                let nums: Vec<f32> = partes.filter_map(|p| p.parse::<f32>().ok()).collect();
                if nums.len() >= 3 {
                    vs.push([nums[0], nums[1], nums[2]]);
                }
            }
            "vn" => {
                let nums: Vec<f32> = partes.filter_map(|p| p.parse::<f32>().ok()).collect();
                if nums.len() >= 3 {
                    vns.push(normalizar([nums[0], nums[1], nums[2]]));
                }
            }
            "vt" => {
                let nums: Vec<f32> = partes.filter_map(|p| p.parse::<f32>().ok()).collect();
                if nums.len() >= 2 {
                    // Wavefront V=0 embaixo; glTF V=0 em cima.
                    vts.push([nums[0], 1.0 - nums[1]]);
                }
            }
            "f" => {
                let cantos: Vec<(usize, Option<usize>, Option<usize>)> = partes
                    .filter_map(|tok| interpretar_vertice(tok, vs.len(), vts.len(), vns.len()))
                    .collect();
                if cantos.len() < 3 {
                    continue;
                }
                let qual = primitivas.iter().position(|p| p.material == atual);
                let qual = qual.unwrap_or_else(|| {
                    primitivas.push(Primitiva {
                        material: atual.clone(),
                        ..Default::default()
                    });
                    primitivas.len() - 1
                });
                let prim = &mut primitivas[qual];
                // Triangulação em leque para faces de 3+ vértices.
                for i in 1..(cantos.len() - 1) {
                    let tri = [cantos[0], cantos[i], cantos[i + 1]];
                    let p0 = vs[tri[0].0];
                    let p1 = vs[tri[1].0];
                    let p2 = vs[tri[2].0];
                    let normal_face = normal_triangulo(p0, p1, p2);
                    for (vi, ti, ni) in tri {
                        let idx = prim.posicoes.len() as u32;
                        prim.posicoes.push(vs[vi]);
                        prim.normais.push(ni.map_or(normal_face, |n| vns[n]));
                        prim.uvs.push(ti.map_or([0.0, 0.0], |t| vts[t]));
                        prim.indices.push(idx);
                    }
                }
            }
            _ => {}
        }
    }

    primitivas.retain(|p| !p.indices.is_empty());
    if primitivas.is_empty() {
        return Err("o arquivo .obj não tem nenhuma face válida".into());
    }

    montar_glb(&primitivas, &materias_mtl)
}

fn ler_mtl(texto: &str, saida: &mut HashMap<String, [f32; 4]>) {
    let mut atual: Option<String> = None;
    for linha in texto.lines() {
        let linha = linha.split('#').next().unwrap_or("").trim();
        let mut partes = linha.split_whitespace();
        match partes.next() {
            Some("newmtl") => {
                let nome = linha.strip_prefix("newmtl").unwrap_or("").trim();
                if !nome.is_empty() {
                    atual = Some(nome.to_string());
                    saida
                        .entry(nome.to_string())
                        .or_insert([0.8, 0.8, 0.8, 1.0]);
                }
            }
            Some("Kd") => {
                if let Some(nome) = &atual {
                    let nums: Vec<f32> = partes.filter_map(|p| p.parse::<f32>().ok()).collect();
                    if nums.len() >= 3 {
                        let c = saida.entry(nome.clone()).or_insert([0.8, 0.8, 0.8, 1.0]);
                        c[0] = nums[0].clamp(0.0, 1.0);
                        c[1] = nums[1].clamp(0.0, 1.0);
                        c[2] = nums[2].clamp(0.0, 1.0);
                    }
                }
            }
            Some("d") => {
                if let Some(nome) = &atual
                    && let Some(a) = partes.next().and_then(|s| s.parse::<f32>().ok())
                {
                    let c = saida.entry(nome.clone()).or_insert([0.8, 0.8, 0.8, 1.0]);
                    c[3] = a.clamp(0.0, 1.0);
                }
            }
            _ => {}
        }
    }
}

fn resolver_indice(texto: &str, total: usize) -> Option<usize> {
    if texto.is_empty() {
        return None;
    }
    let n: isize = texto.parse().ok()?;
    let idx = if n > 0 {
        (n - 1) as usize
    } else if n < 0 {
        total.checked_sub((-n) as usize)?
    } else {
        return None;
    };
    (idx < total).then_some(idx)
}

fn interpretar_vertice(
    token: &str,
    nv: usize,
    nt: usize,
    nn: usize,
) -> Option<(usize, Option<usize>, Option<usize>)> {
    let mut partes = token.split('/');
    let v = resolver_indice(partes.next()?, nv)?;
    let t = partes.next().and_then(|s| resolver_indice(s, nt));
    let n = partes.next().and_then(|s| resolver_indice(s, nn));
    Some((v, t, n))
}

fn normalizar(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn normal_triangulo(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    normalizar([
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ])
}

fn montar_glb(
    primitivas: &[Primitiva],
    materiais_mtl: &HashMap<String, [f32; 4]>,
) -> Result<Vec<u8>, String> {
    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views = Vec::new();
    let mut accessors = Vec::new();
    let mut materiais_json = Vec::new();
    let mut primitivas_json = Vec::new();

    let alinhar4 = |buf: &mut Vec<u8>| {
        while !buf.len().is_multiple_of(4) {
            buf.push(0);
        }
    };

    for (mi, prim) in primitivas.iter().enumerate() {
        let cor = prim
            .material
            .as_deref()
            .and_then(|n| materiais_mtl.get(n).copied())
            .unwrap_or([0.85, 0.85, 0.85, 1.0]);
        materiais_json.push(json!({
            "name": prim.material.clone().unwrap_or_else(|| format!("material_{mi}")),
            "pbrMetallicRoughness": {
                "baseColorFactor": cor,
                "metallicFactor": 0.0,
                "roughnessFactor": 0.6
            }
        }));

        // POSITION
        alinhar4(&mut bin);
        let pos_off = bin.len();
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in &prim.posicoes {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
                bin.extend_from_slice(&p[k].to_le_bytes());
            }
        }
        let pos_view = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": pos_off,
            "byteLength": prim.posicoes.len() * 12,
            "target": 34962
        }));
        let pos_acc = accessors.len();
        accessors.push(json!({
            "bufferView": pos_view,
            "componentType": 5126,
            "count": prim.posicoes.len(),
            "type": "VEC3",
            "min": min,
            "max": max
        }));

        // NORMAL
        alinhar4(&mut bin);
        let nor_off = bin.len();
        for n in &prim.normais {
            for componente in n {
                bin.extend_from_slice(&componente.to_le_bytes());
            }
        }
        let nor_view = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": nor_off,
            "byteLength": prim.normais.len() * 12,
            "target": 34962
        }));
        let nor_acc = accessors.len();
        accessors.push(json!({
            "bufferView": nor_view,
            "componentType": 5126,
            "count": prim.normais.len(),
            "type": "VEC3"
        }));

        // TEXCOORD_0
        alinhar4(&mut bin);
        let uv_off = bin.len();
        for uv in &prim.uvs {
            bin.extend_from_slice(&uv[0].to_le_bytes());
            bin.extend_from_slice(&uv[1].to_le_bytes());
        }
        let uv_view = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": uv_off,
            "byteLength": prim.uvs.len() * 8,
            "target": 34962
        }));
        let uv_acc = accessors.len();
        accessors.push(json!({
            "bufferView": uv_view,
            "componentType": 5126,
            "count": prim.uvs.len(),
            "type": "VEC2"
        }));

        // INDICES
        alinhar4(&mut bin);
        let idx_off = bin.len();
        for &idx in &prim.indices {
            bin.extend_from_slice(&idx.to_le_bytes());
        }
        let idx_view = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": idx_off,
            "byteLength": prim.indices.len() * 4,
            "target": 34963
        }));
        let idx_acc = accessors.len();
        accessors.push(json!({
            "bufferView": idx_view,
            "componentType": 5125,
            "count": prim.indices.len(),
            "type": "SCALAR"
        }));

        primitivas_json.push(json!({
            "attributes": {
                "POSITION": pos_acc,
                "NORMAL": nor_acc,
                "TEXCOORD_0": uv_acc
            },
            "indices": idx_acc,
            "material": mi
        }));
    }

    alinhar4(&mut bin);
    let doc = json!({
        "asset": { "version": "2.0", "generator": "Chronos Engine" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0, "name": "Modelo" }],
        "meshes": [{ "name": "Malha", "primitives": primitivas_json }],
        "materials": materiais_json,
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": buffer_views,
        "accessors": accessors
    });
    let mut json_bytes = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total);
    // Cabeçalho GLB (magic "glTF", version 2, length)
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total as u32).to_le_bytes());
    // Bloco JSON (0x4E4F534A)
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    // Bloco BIN (0x004E4942)
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    glb.extend_from_slice(&bin);
    Ok(glb)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn converte_obj_com_quad_e_mtl_para_glb_valido() {
        let pasta = std::env::temp_dir().join(format!("chronos-obj-{}", std::process::id()));
        let _ = fs::remove_dir_all(&pasta);
        fs::create_dir_all(&pasta).unwrap();
        fs::write(pasta.join("mat.mtl"), "newmtl Vermelho\nKd 0.9 0.2 0.1\n").unwrap();
        let obj = pasta.join("placa.obj");
        fs::write(
            &obj,
            "mtllib mat.mtl\n\
             v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\n\
             vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
             usemtl Vermelho\n\
             f 1/1 2/2 3/3 4/4\n",
        )
        .unwrap();

        let bytes = converter_para_glb(&obj).unwrap();
        let lido = gltf::Gltf::from_slice(&bytes).unwrap();
        assert_eq!(lido.meshes().count(), 1);
        assert_eq!(lido.materials().count(), 1);
        // 1 quad vira 2 triângulos = 6 índices.
        let prim = lido.meshes().next().unwrap().primitives().next().unwrap();
        assert_eq!(prim.indices().unwrap().count(), 6);
        let cor = lido
            .materials()
            .next()
            .unwrap()
            .pbr_metallic_roughness()
            .base_color_factor();
        assert!((cor[0] - 0.9).abs() < 1e-4);

        fs::remove_dir_all(pasta).unwrap();
    }
}
