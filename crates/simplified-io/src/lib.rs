//! Lectura y escritura de proyectos Simplified en formato `.glb`.
//!
//! El archivo `.glb` es un glTF 2.0 binario: la escena visible (mallas,
//! materiales y texturas) para abrirlo en Blender/Unity, más un bloque
//! `extras` con el estado completo del editor (píxeles, grupos, parámetros)
//! para poder seguir editando al reabrirlo.
//!
//! Este crate solo conoce el formato y el modelo de datos (`simplified-core`);
//! no sabe nada de ventanas ni de botones.

use serde::{Deserialize, Serialize};
use simplified_core::{
    AnimacionData, ElementoPapelera, FormaData, FormaTipo, GrupoData, MaterialTipo, RigData,
    ahora_unix, limpiar_papelera, mallas_forma,
};
use std::path::{Path, PathBuf};

/// Versión actual del formato de datos del editor (lo que va en `extras`).
///
/// Cada vez que cambie el esquema de `ProjectData` o de sus formas hay que
/// subir este número y añadir el paso correspondiente en `migrar_extras`.
pub const VERSION_PROYECTO: u32 = 9;

#[derive(Clone, Serialize, Deserialize)]
pub struct ProjectData {
    pub formas: Vec<FormaData>,
    pub forma_activa: usize,
    pub tex_size: usize,
    pub paleta: [[u8; 4]; 8],
    pub fill_color: [u8; 4],
    #[serde(default)]
    pub grupos: Vec<GrupoData>,
    /// Formas y grupos borrados que todavía se pueden recuperar. Se vacía
    /// automáticamente a las 48 horas.
    #[serde(default)]
    pub papelera: Vec<ElementoPapelera>,
    /// Último id repartido + 1. Se guarda para que las formas y grupos nuevos
    /// no reutilicen el id de algo que sigue en la papelera.
    #[serde(default = "siguiente_id_por_defecto")]
    pub siguiente_id: u64,
    /// Esqueleto del proyecto. Vacío hasta el hito H3.
    #[serde(default)]
    pub rig: RigData,
    /// Animaciones guardadas en el proyecto. Vacías hasta el hito H4.
    #[serde(default)]
    pub animaciones: Vec<AnimacionData>,
    /// Versión del esquema con la que se guardó el proyecto. Los archivos
    /// antiguos no la tienen, así que se leen como versión 0.
    #[serde(default)]
    pub version_proyecto: u32,
    /// Versión antigua de la que se migró este proyecto al abrirlo. Solo se
    /// usa para hacer una copia `.bak` antes de sobrescribir el original; no
    /// forma parte del archivo.
    #[serde(skip)]
    pub migrado_desde: Option<u32>,
}

fn siguiente_id_por_defecto() -> u64 {
    1
}

impl ProjectData {
    /// Deja únicos y distintos de cero los ids de formas y grupos.
    ///
    /// Los proyectos anteriores a la versión 7 no guardaban ids. Se conservan
    /// los que ya sean válidos y se numeran los que falten o estén repetidos,
    /// incluidos los elementos de la papelera (pueden volver a la escena).
    /// Devuelve `true` si hubo que cambiar algo.
    pub fn normalizar_ids(&mut self) -> bool {
        let mut maximo = self
            .formas
            .iter()
            .map(|f| f.id)
            .chain(self.grupos.iter().map(|g| g.id))
            .max()
            .unwrap_or(0);
        for elemento in &self.papelera {
            maximo = maximo.max(id_maximo_elemento(elemento));
        }

        let mut siguiente = self.siguiente_id.max(maximo.saturating_add(1)).max(1);
        let mut usados = std::collections::HashSet::new();
        let mut cambiado = false;

        for forma in &mut self.formas {
            cambiado |= normalizar_id(&mut forma.id, &mut siguiente, &mut usados);
        }
        for grupo in &mut self.grupos {
            cambiado |= normalizar_id(&mut grupo.id, &mut siguiente, &mut usados);
        }
        for elemento in &mut self.papelera {
            cambiado |= normalizar_id_elemento(elemento, &mut siguiente, &mut usados);
        }

        if self.siguiente_id != siguiente {
            self.siguiente_id = siguiente;
            cambiado = true;
        }
        cambiado
    }
}

/// Asigna un id nuevo si el actual es 0 o ya estaba usado.
fn normalizar_id(
    id: &mut u64,
    siguiente: &mut u64,
    usados: &mut std::collections::HashSet<u64>,
) -> bool {
    if *id != 0 && usados.insert(*id) {
        return false;
    }
    *id = *siguiente;
    usados.insert(*siguiente);
    *siguiente += 1;
    true
}

fn id_maximo_elemento(elemento: &ElementoPapelera) -> u64 {
    match elemento {
        ElementoPapelera::Forma(p) => p.forma.id,
        ElementoPapelera::Capa(p) => p.forma.id,
        ElementoPapelera::Grupo(p) => p.grupo.id,
        ElementoPapelera::Plano(p) => {
            let mut maximo = p.grupo.id;
            for capa in &p.capas {
                maximo = maximo.max(capa.id);
            }
            maximo
        }
    }
}

fn normalizar_id_elemento(
    elemento: &mut ElementoPapelera,
    siguiente: &mut u64,
    usados: &mut std::collections::HashSet<u64>,
) -> bool {
    match elemento {
        ElementoPapelera::Forma(p) => normalizar_id(&mut p.forma.id, siguiente, usados),
        ElementoPapelera::Capa(p) => normalizar_id(&mut p.forma.id, siguiente, usados),
        ElementoPapelera::Grupo(p) => normalizar_id(&mut p.grupo.id, siguiente, usados),
        ElementoPapelera::Plano(p) => {
            let mut cambiado = normalizar_id(&mut p.grupo.id, siguiente, usados);
            for capa in &mut p.capas {
                cambiado |= normalizar_id(&mut capa.id, siguiente, usados);
            }
            cambiado
        }
    }
}

/// Preferencias de la aplicación (no del proyecto). Se guardan en un
/// `ajustes.json` pequeño junto a los proyectos.
#[derive(Clone, Serialize, Deserialize)]
pub struct Ajustes {
    #[serde(default = "confirmar_por_defecto")]
    pub confirmar_borrado: bool,
}

fn confirmar_por_defecto() -> bool {
    true
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            confirmar_borrado: true,
        }
    }
}

/// Lee `ajustes.json`. Si no existe o está roto, devuelve los valores por
/// defecto (la app nunca se queda sin arrancar por un archivo de ajustes).
pub fn cargar_ajustes(path: &Path) -> Ajustes {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|texto| serde_json::from_str(&texto).ok())
        .unwrap_or_default()
}

pub fn guardar_ajustes(path: &Path, ajustes: &Ajustes) -> Result<(), String> {
    let texto = serde_json::to_string_pretty(ajustes).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, texto).map_err(|e| e.to_string())
}

pub fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn align4(n: usize) -> usize {
    (n + 3) & !3
}

fn push_buffer_view(
    buffer: &mut Vec<u8>,
    views: &mut Vec<serde_json::Value>,
    data: &[u8],
    target: Option<u32>,
) -> usize {
    while !buffer.len().is_multiple_of(4) {
        buffer.push(0);
    }
    let offset = buffer.len();
    buffer.extend_from_slice(data);
    let mut view = serde_json::json!({
        "buffer": 0,
        "byteOffset": offset,
        "byteLength": data.len(),
    });
    if let Some(t) = target {
        view["target"] = serde_json::json!(t);
    }
    views.push(view);
    views.len() - 1
}

fn push_accessor(
    accessors: &mut Vec<serde_json::Value>,
    view: usize,
    component_type: u32,
    count: usize,
    ty: &str,
    min: Option<[f32; 3]>,
    max: Option<[f32; 3]>,
) -> usize {
    let mut acc = serde_json::json!({
        "bufferView": view,
        "componentType": component_type,
        "count": count,
        "type": ty,
    });
    if let (Some(mi), Some(ma)) = (min, max) {
        acc["min"] = serde_json::json!([mi[0], mi[1], mi[2]]);
        acc["max"] = serde_json::json!([ma[0], ma[1], ma[2]]);
    }
    accessors.push(acc);
    accessors.len() - 1
}

fn add_png_image(
    buffer: &mut Vec<u8>,
    views: &mut Vec<serde_json::Value>,
    images: &mut Vec<serde_json::Value>,
    pixeles: &[u8],
    tex_size: u32,
    nombre: &str,
) -> Result<usize, String> {
    let img = image::RgbaImage::from_raw(tex_size, tex_size, pixeles.to_vec())
        .ok_or_else(|| "textura inválida".to_string())?;
    let mut cursor = std::io::Cursor::new(Vec::new());
    img.write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    let png = cursor.into_inner();
    let view = push_buffer_view(buffer, views, &png, None);
    images.push(serde_json::json!({
        "bufferView": view,
        "mimeType": "image/png",
        "name": nombre,
    }));
    Ok(images.len() - 1)
}

#[allow(clippy::too_many_arguments)]
fn add_material_gltf(
    buffer: &mut Vec<u8>,
    views: &mut Vec<serde_json::Value>,
    images: &mut Vec<serde_json::Value>,
    textures: &mut Vec<serde_json::Value>,
    materials: &mut Vec<serde_json::Value>,
    pixeles: &[u8],
    tex_size: u32,
    nombre: &str,
    material: MaterialTipo,
    transparencia: f32,
) -> Result<usize, String> {
    let img = add_png_image(buffer, views, images, pixeles, tex_size, nombre)?;
    let tex = textures.len();
    textures.push(serde_json::json!({ "source": img, "sampler": 0 }));
    let (metallic, roughness) = material.factor_pgr();
    let alpha = (1.0 - transparencia).clamp(0.0, 1.0);
    let mut pbr = serde_json::json!({
        "baseColorTexture": { "index": tex },
        "metallicFactor": metallic,
        "roughnessFactor": roughness,
    });
    if transparencia > 0.0 {
        pbr["baseColorFactor"] = serde_json::json!([1.0, 1.0, 1.0, alpha]);
    }
    let mut mtl = serde_json::json!({
        "name": nombre,
        "pbrMetallicRoughness": pbr,
    });
    if transparencia > 0.0 {
        mtl["alphaMode"] = serde_json::json!("BLEND");
    }
    let mat = materials.len();
    materials.push(mtl);
    Ok(mat)
}

fn normal_de_cara(v: &[[f32; 3]]) -> [f32; 3] {
    let (a, b, c) = (v[0], v[1], v[2]);
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * w[2] - u[2] * w[1],
        u[2] * w[0] - u[0] * w[2],
        u[0] * w[1] - u[1] * w[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
    [n[0] / len, n[1] / len, n[2] / len]
}

fn euler_a_quaternion(roll: f32, pitch: f32, yaw: f32) -> [f32; 4] {
    let (sr, cr) = (roll * 0.5).sin_cos();
    let (sp, cp) = (pitch * 0.5).sin_cos();
    let (sy, cy) = (yaw * 0.5).sin_cos();
    [
        sr * cp * cy - cr * sp * sy,
        cr * sp * cy + sr * cp * sy,
        cr * cp * sy - sr * sp * cy,
        cr * cp * cy + sr * sp * sy,
    ]
}

/// Multiplica dos cuaterniones en formato `[x, y, z, w]`.
fn multiplicar_quaterniones(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (ax, ay, az, aw) = (a[0], a[1], a[2], a[3]);
    let (bx, by, bz, bw) = (b[0], b[1], b[2], b[3]);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// Rota un vector con un cuaternión unitario `[x, y, z, w]`.
fn rotar_vector(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let u = [q[0], q[1], q[2]];
    let s = q[3];
    let uv = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let uuv = [
        u[1] * uv[2] - u[2] * uv[1],
        u[2] * uv[0] - u[0] * uv[2],
        u[0] * uv[1] - u[1] * uv[0],
    ];
    [
        v[0] + 2.0 * (s * uv[0] + uuv[0]),
        v[1] + 2.0 * (s * uv[1] + uuv[1]),
        v[2] + 2.0 * (s * uv[2] + uuv[2]),
    ]
}

/// Transformación final de una forma cuando su grupo **no** se exporta como
/// nodo padre: la posición, rotación y escala del grupo se aplican a la forma
/// y el resultado se guarda en un único nodo.
///
/// Con escala uniforme la composición es exacta. Con escala no uniforme y una
/// forma rotada podría aparecer un pequeño cizallamiento que glTF no puede
/// representar en un nodo; en ese caso se conserva la aproximación más cercana.
fn transformar_forma_en_grupo(
    grupo: &GrupoData,
    forma: &FormaData,
) -> ([f32; 3], [f32; 4], [f32; 3]) {
    let qg = euler_a_quaternion(grupo.rotacion[0], grupo.rotacion[1], grupo.rotacion[2]);
    let qf = euler_a_quaternion(forma.rotacion[0], forma.rotacion[1], forma.rotacion[2]);
    let posicion_local = [
        grupo.escala[0] * forma.posicion[0],
        grupo.escala[1] * forma.posicion[1],
        grupo.escala[2] * forma.posicion[2],
    ];
    let desplazamiento = rotar_vector(qg, posicion_local);
    let posicion = [
        grupo.posicion[0] + desplazamiento[0],
        grupo.posicion[1] + desplazamiento[1],
        grupo.posicion[2] + desplazamiento[2],
    ];
    (posicion, multiplicar_quaterniones(qg, qf), grupo.escala)
}

fn add_primitive_gltf(
    buffer: &mut Vec<u8>,
    views: &mut Vec<serde_json::Value>,
    accessors: &mut Vec<serde_json::Value>,
    positions: &[[f32; 3]],
    uvs: &[[f32; 2]],
    normals: &[[f32; 3]],
    indices: &[u32],
) -> Result<serde_json::Value, String> {
    let mut pos_bytes = Vec::new();
    for p in positions {
        for c in p {
            pos_bytes.extend_from_slice(&c.to_le_bytes());
        }
    }
    let mut uv_bytes = Vec::new();
    for uv in uvs {
        for c in uv {
            uv_bytes.extend_from_slice(&c.to_le_bytes());
        }
    }
    let mut nor_bytes = Vec::new();
    for n in normals {
        for c in n {
            nor_bytes.extend_from_slice(&c.to_le_bytes());
        }
    }
    let mut idx_bytes = Vec::new();
    for i in indices {
        idx_bytes.extend_from_slice(&i.to_le_bytes());
    }
    let view_pos = push_buffer_view(buffer, views, &pos_bytes, Some(34962));
    let view_uv = push_buffer_view(buffer, views, &uv_bytes, Some(34962));
    let view_nor = push_buffer_view(buffer, views, &nor_bytes, Some(34962));
    let view_idx = push_buffer_view(buffer, views, &idx_bytes, Some(34963));
    let mut min = [f32::MAX; 3];
    let mut max = [f32::MIN; 3];
    for p in positions {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    let a_pos = push_accessor(
        accessors,
        view_pos,
        5126,
        positions.len(),
        "VEC3",
        Some(min),
        Some(max),
    );
    let a_uv = push_accessor(accessors, view_uv, 5126, uvs.len(), "VEC2", None, None);
    let a_nor = push_accessor(accessors, view_nor, 5126, normals.len(), "VEC3", None, None);
    let a_idx = push_accessor(
        accessors,
        view_idx,
        5125,
        indices.len(),
        "SCALAR",
        None,
        None,
    );
    Ok(serde_json::json!({
        "attributes": {
            "POSITION": a_pos,
            "NORMAL": a_nor,
            "TEXCOORD_0": a_uv,
        },
        "indices": a_idx,
        "mode": 4,
    }))
}

pub fn exportar_glb(proyecto: &ProjectData, path: &Path) -> Result<String, String> {
    let tex_size = proyecto.tex_size as u32;
    let mut buffer: Vec<u8> = Vec::new();
    let mut views: Vec<serde_json::Value> = Vec::new();
    let mut accessors: Vec<serde_json::Value> = Vec::new();
    let mut images: Vec<serde_json::Value> = Vec::new();
    let mut textures: Vec<serde_json::Value> = Vec::new();
    let mut materials: Vec<serde_json::Value> = Vec::new();
    let mut nodes: Vec<serde_json::Value> = Vec::new();
    let mut meshes: Vec<serde_json::Value> = Vec::new();
    let mut scene_nodes: Vec<u32> = Vec::new();
    // Índice del nodo glTF de cada forma, en el mismo orden que `state.formas`.
    let mut nodos_de_forma: Vec<u32> = Vec::new();

    for forma in &proyecto.formas {
        let base = sanitize_filename(&forma.nombre);
        let mut prims: Vec<serde_json::Value> = Vec::new();
        match forma.tipo {
            FormaTipo::Esfera
            | FormaTipo::Cilindro
            | FormaTipo::Cono
            | FormaTipo::Capsula
            | FormaTipo::Plano
            | FormaTipo::Poligono => {
                let mallas = mallas_forma(forma).ok_or_else(|| "forma sin malla".to_string())?;
                for (i, malla) in mallas.iter().enumerate() {
                    let nombre_mtl = if mallas.len() > 1 {
                        format!("{}_face_{}", base, i)
                    } else {
                        base.clone()
                    };
                    let mat = add_material_gltf(
                        &mut buffer,
                        &mut views,
                        &mut images,
                        &mut textures,
                        &mut materials,
                        &forma.pixeles[i.min(forma.pixeles.len() - 1)],
                        tex_size,
                        &nombre_mtl,
                        forma.material,
                        forma.transparencia,
                    )?;
                    if forma.tipo == FormaTipo::Plano || forma.poligono_plano() {
                        materials[mat]["doubleSided"] = serde_json::json!(true);
                    }
                    let mut prim = add_primitive_gltf(
                        &mut buffer,
                        &mut views,
                        &mut accessors,
                        &malla.pos,
                        &malla.uvs,
                        &malla.normals,
                        &malla.indices,
                    )?;
                    prim["material"] = serde_json::json!(mat);
                    prims.push(prim);
                }
            }
            _ => {
                let mut centro = [0.0f32; 3];
                for v in &forma.shape_vertices {
                    for (c, vk) in centro.iter_mut().zip(v.iter()) {
                        *c += vk;
                    }
                }
                let n_verts = forma.shape_vertices.len().max(1) as f32;
                for c in &mut centro {
                    *c /= n_verts;
                }
                for (i, face) in forma.shape_faces.iter().enumerate() {
                    let positions: Vec<[f32; 3]> =
                        face.iter().map(|&ix| forma.shape_vertices[ix]).collect();
                    let mut normal = normal_de_cara(&positions);
                    let mut fc = [0.0f32; 3];
                    for p in &positions {
                        for (fc_k, p_k) in fc.iter_mut().zip(p.iter()) {
                            *fc_k += p_k;
                        }
                    }
                    let n_fc = positions.len().max(1) as f32;
                    for fc_k in &mut fc {
                        *fc_k /= n_fc;
                    }
                    if (fc[0] - centro[0]) * normal[0]
                        + (fc[1] - centro[1]) * normal[1]
                        + (fc[2] - centro[2]) * normal[2]
                        < 0.0
                    {
                        for n in &mut normal {
                            *n = -*n;
                        }
                    }
                    let uvs = match face.len() {
                        3 => vec![[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]],
                        _ => vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                    };
                    let normals = vec![normal; positions.len()];
                    let indices: Vec<u32> = match face.len() {
                        3 => vec![0, 1, 2],
                        4 => vec![0, 1, 2, 0, 2, 3],
                        _ => return Err("cara con más de 4 vértices".into()),
                    };
                    let nombre_mtl = format!("{}_face_{}", base, i);
                    let mat = add_material_gltf(
                        &mut buffer,
                        &mut views,
                        &mut images,
                        &mut textures,
                        &mut materials,
                        &forma.pixeles[i],
                        tex_size,
                        &nombre_mtl,
                        forma.material,
                        forma.transparencia,
                    )?;
                    let mut prim = add_primitive_gltf(
                        &mut buffer,
                        &mut views,
                        &mut accessors,
                        &positions,
                        &uvs,
                        &normals,
                        &indices,
                    )?;
                    prim["material"] = serde_json::json!(mat);
                    prims.push(prim);
                }
            }
        }
        let mesh_idx = meshes.len();
        meshes.push(serde_json::json!({
            "name": forma.nombre,
            "primitives": prims,
        }));
        let q = euler_a_quaternion(forma.rotacion[0], forma.rotacion[1], forma.rotacion[2]);
        let node_idx = nodes.len() as u32;
        nodes.push(serde_json::json!({
            "name": forma.nombre,
            "translation": [forma.posicion[0], forma.posicion[1], forma.posicion[2]],
            "rotation": q,
            "mesh": mesh_idx,
        }));
        nodos_de_forma.push(node_idx);
    }

    // Jerarquía de grupos. Con "Exportar como agrupación" encendido, la forma
    // cuelga de un nodo "grupo" (raíz → grupo → forma), igual que en el visor.
    // Apagado, la transformación del grupo se hornea en cada forma y todas
    // quedan como objetos sueltos en la raíz del GLB.
    let mut hijos_de_grupo: Vec<Vec<u32>> = vec![Vec::new(); proyecto.grupos.len()];
    for (i, forma) in proyecto.formas.iter().enumerate() {
        match forma.grupo {
            Some(g) if g < proyecto.grupos.len() => {
                let grupo = &proyecto.grupos[g];
                if grupo.exportar_como_grupo {
                    hijos_de_grupo[g].push(nodos_de_forma[i]);
                } else {
                    let (posicion, rotacion, escala) = transformar_forma_en_grupo(grupo, forma);
                    let nodo = &mut nodes[nodos_de_forma[i] as usize];
                    nodo["translation"] = serde_json::json!(posicion);
                    nodo["rotation"] = serde_json::json!(rotacion);
                    nodo["scale"] = serde_json::json!(escala);
                    scene_nodes.push(nodos_de_forma[i]);
                }
            }
            // Forma suelta (sin grupo): cuelga directamente de la raíz.
            _ => scene_nodes.push(nodos_de_forma[i]),
        }
    }
    for (gi, grupo) in proyecto.grupos.iter().enumerate() {
        if !grupo.exportar_como_grupo {
            continue;
        }
        let q = euler_a_quaternion(grupo.rotacion[0], grupo.rotacion[1], grupo.rotacion[2]);
        let node_idx = nodes.len() as u32;
        nodes.push(serde_json::json!({
            "name": grupo.nombre,
            "translation": [grupo.posicion[0], grupo.posicion[1], grupo.posicion[2]],
            "rotation": q,
            "scale": [grupo.escala[0], grupo.escala[1], grupo.escala[2]],
            "children": hijos_de_grupo[gi].clone(),
        }));
        scene_nodes.push(node_idx);
    }

    let mut root = serde_json::json!({
        "asset": { "version": "2.0", "generator": "Simplified 3D 0.2.0" },
        "scene": 0,
        "scenes": [{ "nodes": scene_nodes }],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "textures": textures,
        "samplers": [{
            "magFilter": 9728,
            "minFilter": 9728,
            "wrapS": 33071,
            "wrapT": 33071,
        }],
        "images": images,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{ "byteLength": buffer.len() }],
        "extras": proyecto,
    });
    // Sella siempre la versión actual, aunque quien llame a `exportar_glb`
    // haya construido el `ProjectData` a mano y se haya olvidado de ponerla.
    root["extras"]["version_proyecto"] = serde_json::json!(VERSION_PROYECTO);

    let json_str = serde_json::to_string(&root).map_err(|e| e.to_string())?;
    let json_len = align4(json_str.len());
    let bin_len = align4(buffer.len());

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&((12 + 8 + json_len + 8 + bin_len) as u32).to_le_bytes());
    out.extend_from_slice(&(json_len as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(json_str.as_bytes());
    out.extend(std::iter::repeat_n(b' ', json_len - json_str.len()));
    out.extend_from_slice(&(bin_len as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&buffer);
    out.extend(std::iter::repeat_n(0u8, bin_len - buffer.len()));

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, &out).map_err(|e| e.to_string())?;
    Ok(format!("Guardado en: {}", path.display()))
}

pub fn importar_glb(path: &Path) -> Result<ProjectData, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() < 12 || &bytes[0..4] != b"glTF" {
        return Err("El archivo no es un .glb".into());
    }
    let mut offset = 12usize;
    let mut json_str = String::new();
    while offset + 8 <= bytes.len() {
        let len = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        let ctype = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
        offset += 8;
        if offset + len > bytes.len() {
            return Err("GLB corrupto".into());
        }
        if ctype == 0x4E4F534A {
            json_str = String::from_utf8_lossy(&bytes[offset..offset + len])
                .trim()
                .to_string();
        }
        offset += len;
    }
    let root: serde_json::Value = serde_json::from_str(&json_str).map_err(|e| e.to_string())?;
    let mut extras = root
        .get("extras")
        .cloned()
        .ok_or_else(|| "No es un proyecto de Simplified 3D (falta extras)".to_string())?;
    let migrado = migrar_extras(&mut extras)?;
    let mut data: ProjectData =
        serde_json::from_value(extras).map_err(|e| format!("Error al leer el proyecto: {}", e))?;
    data.version_proyecto = VERSION_PROYECTO;
    data.migrado_desde = migrado;
    // Los archivos antiguos no tenían ids; si alguno viene a cero o repetido
    // (por una edición manual), se corrige aquí antes de tocar la escena.
    data.normalizar_ids();
    data.rig.normalizar_ids();
    // Lo que ya cumplió 48 horas en la papelera se descarta al abrir.
    limpiar_papelera(&mut data.papelera, ahora_unix());
    Ok(data)
}

/// Adapta el bloque `extras` de un archivo antiguo al esquema actual.
///
/// Devuelve la versión de origen si hubo que migrar, o `None` si el archivo
/// ya estaba al día. Se trabaja sobre el JSON en crudo (antes de convertirlo a
/// `ProjectData`) porque los nombres de los campos pueden haber cambiado.
fn migrar_extras(extras: &mut serde_json::Value) -> Result<Option<u32>, String> {
    let obj = extras
        .as_object_mut()
        .ok_or_else(|| "El proyecto no tiene datos válidos (extras no es un objeto)".to_string())?;

    let version_cruda = obj
        .get("version_proyecto")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    if version_cruda > VERSION_PROYECTO as u64 {
        return Err(format!(
            "Este proyecto se guardó con una versión más nueva de Simplified ({}); \
             esta versión entiende hasta la {}. Actualiza el programa para abrirlo.",
            version_cruda, VERSION_PROYECTO
        ));
    }
    let version = version_cruda as u32;
    if version == VERSION_PROYECTO {
        return Ok(None);
    }
    if !obj.get("formas").is_some_and(|v| v.is_array()) {
        return Err("El proyecto no contiene formas; no parece un proyecto de Simplified".into());
    }

    // Campos de nivel superior que las versiones antiguas podían no guardar.
    obj.entry("forma_activa").or_insert(serde_json::json!(0));
    obj.entry("tex_size").or_insert(serde_json::json!(8));
    obj.entry("paleta")
        .or_insert(serde_json::to_value([[0u8, 0, 0, 255]; 8]).map_err(|e| e.to_string())?);
    obj.entry("fill_color")
        .or_insert(serde_json::json!([128, 128, 128, 255]));
    obj.entry("grupos").or_insert(serde_json::json!([]));
    // v2 añadió la papelera; los proyectos anteriores no la tienen.
    obj.entry("papelera").or_insert(serde_json::json!([]));
    // v3 añadió "Exportar como agrupación" a cada grupo. Los grupos antiguos
    // se exportaban como nodo padre, así que el valor por defecto es `true`.
    if let Some(grupos) = obj.get_mut("grupos").and_then(|v| v.as_array_mut()) {
        for grupo in grupos {
            if let Some(grupo_obj) = grupo.as_object_mut() {
                grupo_obj
                    .entry("exportar_como_grupo")
                    .or_insert(serde_json::json!(true));
            }
        }
    }
    // v4 añadió el contorno y el grosor del polígono; v5, su escala uniforme.
    // El bucle de campos nuevos de más abajo los rellena con los valores por
    // defecto de `FormaData::new` (cuadrado de 1×1, grosor 1.0 y escala 1.0).
    // v6 añadió los planos 2D: sus capas son polígonos planos dentro de un
    // grupo marcado con `es_plano`. Los grupos anteriores no lo eran.
    if let Some(grupos) = obj.get_mut("grupos").and_then(|v| v.as_array_mut()) {
        for grupo in grupos {
            if let Some(grupo_obj) = grupo.as_object_mut() {
                grupo_obj
                    .entry("es_plano")
                    .or_insert(serde_json::json!(false));
            }
        }
    }
    // v7 añadió ids estables, el contador `siguiente_id`, el rig y las
    // animaciones. Los ids que falten (o estén repetidos) los asigna
    // `normalizar_ids` después de leer el proyecto.
    obj.entry("siguiente_id").or_insert(serde_json::json!(1));
    obj.entry("rig").or_insert(serde_json::json!({}));
    obj.entry("animaciones").or_insert(serde_json::json!([]));
    // v8 añadió los huesos dentro del rig. Un archivo v7 trae `rig: {}`; se
    // completa aquí y, después de deserializar, `RigData::normalizar_ids`
    // reparte ids únicos a los huesos que vengan sin id o repetidos.
    if let Some(rig) = obj.get_mut("rig").and_then(|v| v.as_object_mut()) {
        rig.entry("huesos").or_insert(serde_json::json!([]));
        rig.entry("siguiente_id").or_insert(serde_json::json!(1));
    }
    // v9 añadió la pose de reposo (bind) del rig para la deformación rígida.
    // Las entradas se completan después de deserializar con la pose actual,
    // así que un proyecto antiguo se abre sin deformación.
    if let Some(rig) = obj.get_mut("rig").and_then(|v| v.as_object_mut()) {
        rig.entry("reposo").or_insert(serde_json::json!([]));
    }
    let tex_size = obj
        .get("tex_size")
        .and_then(|v| v.as_u64())
        .unwrap_or(8)
        .clamp(1, 1024) as usize;
    // Guarda el valor ya corregido: un `tex_size` de 0 o absurdo rompería las
    // texturas al abrir el proyecto.
    obj.insert("tex_size".into(), serde_json::json!(tex_size));

    let formas = obj
        .get_mut("formas")
        .and_then(|v| v.as_array_mut())
        .ok_or_else(|| "El proyecto no contiene formas válidas".to_string())?;

    for forma in formas.iter_mut() {
        let forma_obj = forma
            .as_object_mut()
            .ok_or_else(|| "Una de las formas del proyecto no es válida".to_string())?;

        // La versión 0 llamaba `esfera_segmentos` a lo que hoy es `segmentos`.
        if let Some(valor) = forma_obj.remove("esfera_segmentos") {
            forma_obj.entry("segmentos").or_insert(valor);
        }

        // El resto de campos nuevos se rellenan con los valores por defecto
        // de una forma recién creada, para no duplicar números aquí.
        let tipo: FormaTipo = forma_obj
            .get("tipo")
            .cloned()
            .ok_or_else(|| "Una de las formas no tiene tipo".to_string())
            .and_then(|v| {
                serde_json::from_value(v)
                    .map_err(|_| "Una de las formas tiene un tipo desconocido".to_string())
            })?;
        let nombre = forma_obj
            .get("nombre")
            .and_then(|v| v.as_str())
            .unwrap_or("Forma")
            .to_string();
        let base = FormaData::new(tipo, tex_size, nombre);
        let base = serde_json::to_value(&base).map_err(|e| e.to_string())?;
        let base = base
            .as_object()
            .ok_or_else(|| "No se pudieron calcular los valores por defecto".to_string())?;
        for (clave, valor) in base {
            if !forma_obj.contains_key(clave) {
                forma_obj.insert(clave.clone(), valor.clone());
            }
        }
    }

    obj.insert(
        "version_proyecto".into(),
        serde_json::json!(VERSION_PROYECTO),
    );
    Ok(Some(version))
}

/// Ruta de la copia de seguridad de un proyecto:
/// `mi_proyecto.glb` → `mi_proyecto.glb.bak`.
pub fn ruta_copia_de_seguridad(path: &Path) -> PathBuf {
    let mut nombre = path.as_os_str().to_os_string();
    nombre.push(".bak");
    PathBuf::from(nombre)
}

/// Copia `path` a `<path>.bak` si esa copia aún no existe.
///
/// Se usa antes de guardar por primera vez un proyecto abierto de una versión
/// antigua: así el archivo original nunca se pierde aunque la migración no
/// sea perfecta. Devuelve `true` si creó la copia.
pub fn copia_de_seguridad(path: &Path) -> Result<bool, String> {
    let copia = ruta_copia_de_seguridad(path);
    if copia.exists() || !path.exists() {
        return Ok(false);
    }
    std::fs::copy(path, &copia)
        .map_err(|e| format!("no se pudo crear {}: {}", copia.display(), e))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use simplified_core::{FormaData, contorno_cuadrado_por_defecto};

    fn proyecto_de_prueba() -> ProjectData {
        let mut cubo = FormaData::new(FormaTipo::Cubo, 8, "Cubo".into());
        cubo.id = 1;
        ProjectData {
            formas: vec![cubo],
            forma_activa: 0,
            tex_size: 8,
            paleta: [[0, 0, 0, 255]; 8],
            fill_color: [128, 128, 128, 255],
            grupos: Vec::new(),
            papelera: Vec::new(),
            siguiente_id: 2,
            rig: RigData::default(),
            animaciones: Vec::new(),
            version_proyecto: VERSION_PROYECTO,
            migrado_desde: None,
        }
    }

    /// Escribe un `.glb` mínimo cuyo bloque JSON es `root` y sin binario.
    fn escribir_glb_json(path: &Path, root: &serde_json::Value) {
        let json = serde_json::to_string(root).unwrap();
        let json_len = align4(json.len());
        let bin_len = 0usize;
        let mut out = Vec::new();
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&((12 + 8 + json_len + 8 + bin_len) as u32).to_le_bytes());
        out.extend_from_slice(&(json_len as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(json.as_bytes());
        out.extend(std::iter::repeat_n(b' ', json_len - json.len()));
        out.extend_from_slice(&(bin_len as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        std::fs::write(path, out).unwrap();
    }

    /// Devuelve el JSON del GLB (el primer chunk del archivo).
    fn json_de_glb(path: &Path) -> serde_json::Value {
        let bytes = std::fs::read(path).unwrap();
        let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        serde_json::from_slice(&bytes[20..20 + len]).unwrap()
    }

    fn ruta(nombre: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("simplified3d_test");
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(nombre)
    }

    #[test]
    fn roundtrip_glb() {
        let mut proyecto = proyecto_de_prueba();
        proyecto.formas[0].nombre = "Cubo pintado".into();
        proyecto.formas[0].posicion = [0.5, -1.0, 2.0];
        proyecto.formas[0].rotacion = [0.2, 0.5, -0.3];
        proyecto
            .formas
            .push(FormaData::new(FormaTipo::Esfera, 8, "Mi esfera".into()));
        proyecto.formas[1].esfera_radio = 1.5;
        proyecto.formas[1].segmentos = 12;
        proyecto.formas[1].posicion = [1.0, 2.0, 3.0];
        proyecto.formas[1].pixeles[0][0..4].copy_from_slice(&[255, 0, 0, 255]);
        for (tipo, nombre) in [
            (FormaTipo::Cilindro, "Cilindro"),
            (FormaTipo::Cono, "Cono"),
            (FormaTipo::Capsula, "Cápsula"),
            (FormaTipo::Plano, "Plano"),
        ] {
            proyecto.formas.push(FormaData::new(tipo, 8, nombre.into()));
        }
        proyecto.formas[2].cilindro_radio = 0.7;
        proyecto.formas[2].cilindro_alto = 2.0;
        proyecto.formas[3].cono_radio = 0.9;
        proyecto.formas[3].cono_alto = 1.5;
        proyecto.formas[4].capsula_ancho = 1.2;
        proyecto.formas[4].capsula_alto = 2.4;
        proyecto.formas[5].plano_ancho = 3.0;
        proyecto.formas[5].plano_alto = 1.5;

        let path = ruta("test.glb");
        exportar_glb(&proyecto, &path).expect("exportar_glb");

        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"glTF");
        let data = importar_glb(&path).expect("importar_glb");

        assert_eq!(data.formas.len(), 6);
        assert_eq!(data.formas[0].nombre, "Cubo pintado");
        assert_eq!(data.formas[0].posicion, [0.5, -1.0, 2.0]);
        assert_eq!(data.formas[0].rotacion, [0.2, 0.5, -0.3]);
        assert_eq!(data.formas[1].nombre, "Mi esfera");
        assert_eq!(data.formas[1].esfera_radio, 1.5);
        assert_eq!(data.formas[1].pixeles[0], proyecto.formas[1].pixeles[0]);
        assert_eq!(data.formas[2].cilindro_radio, 0.7);
        assert_eq!(data.formas[2].cilindro_alto, 2.0);
        assert_eq!(data.formas[3].cono_radio, 0.9);
        assert_eq!(data.formas[3].cono_alto, 1.5);
        assert_eq!(data.formas[4].capsula_ancho, 1.2);
        assert_eq!(data.formas[4].capsula_alto, 2.4);
        assert_eq!(data.formas[5].plano_ancho, 3.0);
        assert_eq!(data.formas[5].plano_alto, 1.5);
        assert_eq!(data.tex_size, 8);
    }

    #[test]
    fn exporta_poligono_como_una_malla_por_cara() {
        let mut proyecto = proyecto_de_prueba();
        let mut poligono = FormaData::nuevo_poligono(
            vec![
                [0.0, 0.0],
                [2.0, 0.0],
                [2.0, 1.0],
                [1.0, 1.0],
                [1.0, 2.0],
                [0.0, 2.0],
            ],
            1.5,
            8,
            "Polígono".into(),
        );
        poligono.posicion = [1.0, 1.0, 0.0];
        proyecto.formas.push(poligono);
        proyecto.forma_activa = 1;

        let path = ruta("poligono.glb");
        exportar_glb(&proyecto, &path).expect("exportar_glb");

        let root = json_de_glb(&path);
        let prims = root["meshes"][1]["primitives"].as_array().unwrap();
        assert_eq!(prims.len(), 8, "2 tapas + 6 lados");
        for prim in prims {
            assert!(prim.get("material").is_some());
        }

        let data = importar_glb(&path).expect("importar_glb");
        let p = &data.formas[1];
        assert_eq!(p.tipo, FormaTipo::Poligono);
        assert_eq!(p.poligono_puntos.len(), 6);
        assert!((p.poligono_profundidad - 1.5).abs() < 1e-6);
        assert_eq!(p.pixeles.len(), 8);
    }

    #[test]
    fn un_poligono_sin_grosor_se_exporta_como_plano_de_doble_cara() {
        let mut proyecto = proyecto_de_prueba();
        proyecto.formas[0] = FormaData::nuevo_poligono(
            vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]],
            0.0,
            8,
            "Plano".into(),
        );

        let plano = ruta("poligono_plano.glb");
        exportar_glb(&proyecto, &plano).expect("exportar_glb plano");
        let root = json_de_glb(&plano);
        assert_eq!(
            root["meshes"][0]["primitives"].as_array().unwrap().len(),
            1,
            "un plano no tiene lados"
        );
        assert!(
            root["materials"]
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m["doubleSided"].as_bool() == Some(true)),
            "el plano debe verse por los dos lados"
        );

        let data = importar_glb(&plano).expect("importar_glb plano");
        assert_eq!(data.formas[0].pixeles.len(), 1);

        // Con grosor vuelve a ser un sólido de 6 caras y sin doble cara.
        proyecto.formas[0].poligono_profundidad = 1.0;
        proyecto.formas[0].refrescar_poligono(8);
        let solido = ruta("poligono_solido.glb");
        exportar_glb(&proyecto, &solido).expect("exportar_glb sólido");
        let root = json_de_glb(&solido);
        assert_eq!(root["meshes"][0]["primitives"].as_array().unwrap().len(), 6);
        assert!(
            root["materials"]
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m["doubleSided"].as_bool() != Some(true)),
            "un sólido no necesita doble cara"
        );
    }

    #[test]
    fn un_plano_con_capas_se_guarda_y_se_recupera() {
        let mut proyecto = proyecto_de_prueba();
        proyecto.grupos.push(GrupoData {
            nombre: "Plano 1".into(),
            posicion: [2.0, 0.0, 0.0],
            es_plano: true,
            ..GrupoData::default()
        });
        let g = proyecto.grupos.len() - 1;
        for (nombre, z, color) in [
            ("Base", 0.0, [255u8, 255, 255, 255]),
            ("Capa 1", 0.02, [0, 0, 255, 255]),
        ] {
            let mut capa =
                FormaData::nuevo_poligono(contorno_cuadrado_por_defecto(), 0.0, 8, nombre.into());
            capa.grupo = Some(g);
            capa.posicion = [0.0, 0.0, z];
            for px in capa.pixeles[0].as_chunks_mut::<4>().0 {
                px.copy_from_slice(&color);
            }
            proyecto.formas.push(capa);
        }

        let path = ruta("plano_capas.glb");
        exportar_glb(&proyecto, &path).expect("exportar_glb");

        // El plano sale como un nodo de grupo con sus capas dentro.
        let root = json_de_glb(&path);
        let grupos: Vec<&serde_json::Value> = root["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["name"] == "Plano 1")
            .collect();
        assert_eq!(grupos.len(), 1, "el plano debe ser un nodo");
        assert_eq!(grupos[0]["children"].as_array().unwrap().len(), 2);
        // Las dos capas son planos: exactamente dos materiales de doble cara
        // (el cubo de la escena de prueba sigue siendo de una cara).
        let dobles = root["materials"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["doubleSided"].as_bool() == Some(true))
            .count();
        assert_eq!(dobles, 2, "cada capa debe verse por los dos lados");

        let data = importar_glb(&path).expect("importar_glb");
        assert_eq!(data.grupos.len(), 1);
        assert!(data.grupos[0].es_plano);
        let capas: Vec<&FormaData> = data.formas.iter().filter(|f| f.grupo == Some(0)).collect();
        assert_eq!(capas.len(), 2);
        assert_eq!(capas[0].nombre, "Base");
        assert_eq!(capas[1].nombre, "Capa 1");
        assert!(capas.iter().all(|f| f.poligono_plano()));
        assert!((capas[1].posicion[2] - 0.02).abs() < 1e-6);
        assert_eq!(&capas[1].pixeles[0][0..4], &[0, 0, 255, 255]);
    }

    #[test]
    fn migra_grupos_v5_sin_es_plano() {
        let mut proyecto = proyecto_de_prueba();
        proyecto.grupos.push(GrupoData {
            id: 2,
            nombre: "G".into(),
            ..GrupoData::default()
        });
        let mut extras = serde_json::to_value(&proyecto).unwrap();
        extras["version_proyecto"] = serde_json::json!(5);
        extras["grupos"][0]
            .as_object_mut()
            .unwrap()
            .remove("es_plano");

        let path = ruta("v5_grupo.glb");
        escribir_glb_json(
            &path,
            &serde_json::json!({"asset": {"version": "2.0"}, "extras": extras}),
        );

        let data = importar_glb(&path).expect("un proyecto v5 debe migrar");
        assert_eq!(data.version_proyecto, VERSION_PROYECTO);
        assert_eq!(data.migrado_desde, Some(5));
        assert!(!data.grupos[0].es_plano);
    }

    #[test]
    fn v7_reparte_ids_unicos_a_formas_y_grupos_antiguos() {
        let mut proyecto = proyecto_de_prueba();
        proyecto
            .formas
            .push(FormaData::new(FormaTipo::Esfera, 8, "B".into()));
        proyecto.grupos.push(GrupoData {
            nombre: "G".into(),
            ..GrupoData::default()
        });

        let mut extras = serde_json::to_value(&proyecto).unwrap();
        extras["version_proyecto"] = serde_json::json!(6);
        // Un proyecto v6 no guardaba ids ni el contador de ids.
        for forma in extras["formas"].as_array_mut().unwrap() {
            forma.as_object_mut().unwrap().remove("id");
        }
        extras["grupos"][0].as_object_mut().unwrap().remove("id");
        for campo in ["siguiente_id", "rig", "animaciones"] {
            extras.as_object_mut().unwrap().remove(campo);
        }

        let path = ruta("v6_sin_ids.glb");
        escribir_glb_json(
            &path,
            &serde_json::json!({"asset": {"version": "2.0"}, "extras": extras}),
        );

        let data = importar_glb(&path).expect("un proyecto v6 debe migrar");
        assert_eq!(data.migrado_desde, Some(6));
        let ids: Vec<u64> = data
            .formas
            .iter()
            .map(|f| f.id)
            .chain(data.grupos.iter().map(|g| g.id))
            .collect();
        assert!(
            ids.iter().all(|&id| id != 0),
            "no puede quedar ningún id a 0"
        );
        let unicos: std::collections::HashSet<u64> = ids.iter().copied().collect();
        assert_eq!(unicos.len(), ids.len(), "los ids deben ser únicos");
        assert_eq!(
            data.siguiente_id,
            ids.iter().copied().max().unwrap() + 1,
            "el contador debe quedar por encima del id más alto"
        );
        assert_eq!(data.rig, RigData::default());
        assert!(data.animaciones.is_empty());
    }

    #[test]
    fn v8_completa_el_rig_vacio_de_un_proyecto_v7() {
        let proyecto = proyecto_de_prueba();
        let mut extras = serde_json::to_value(&proyecto).unwrap();
        extras["version_proyecto"] = serde_json::json!(7);
        // Los proyectos v7 guardaban el rig como un objeto vacío.
        extras["rig"] = serde_json::json!({});

        let path = ruta("v7_rig_vacio.glb");
        escribir_glb_json(
            &path,
            &serde_json::json!({"asset": {"version": "2.0"}, "extras": extras}),
        );

        let data = importar_glb(&path).expect("un proyecto v7 debe migrar a la versión actual");
        assert_eq!(data.migrado_desde, Some(7));
        assert_eq!(data.version_proyecto, VERSION_PROYECTO);
        assert!(data.rig.huesos.is_empty());
        assert_eq!(data.rig.siguiente_id, 1);
    }

    #[test]
    fn v8_gana_la_pose_de_reposo_al_migrar() {
        let mut proyecto = proyecto_de_prueba();
        proyecto.rig = RigData::automatico(&proyecto.formas, &proyecto.grupos);
        assert!(!proyecto.rig.reposo.is_empty());

        let mut extras = serde_json::to_value(&proyecto).unwrap();
        extras["version_proyecto"] = serde_json::json!(8);
        // Un archivo v8 guardaba los huesos, pero no su pose de reposo.
        extras["rig"].as_object_mut().unwrap().remove("reposo");

        let path = ruta("v8_sin_reposo.glb");
        escribir_glb_json(
            &path,
            &serde_json::json!({"asset": {"version": "2.0"}, "extras": extras}),
        );

        let data = importar_glb(&path).expect("un proyecto v8 debe migrar a la versión actual");
        assert_eq!(data.migrado_desde, Some(8));
        assert_eq!(data.version_proyecto, VERSION_PROYECTO);
        assert_eq!(data.rig.reposo.len(), data.rig.huesos.len());
        assert!(
            !data.rig.pose_distinta_del_reposo(),
            "la pose actual pasa a ser el reposo, sin deformar"
        );
    }

    #[test]
    fn roundtrip_conserva_el_rig() {
        let mut proyecto = proyecto_de_prueba();
        proyecto.rig = RigData::automatico(&proyecto.formas, &proyecto.grupos);
        assert!(!proyecto.rig.huesos.is_empty());

        let path = ruta("rig.glb");
        exportar_glb(&proyecto, &path).unwrap();
        let data = importar_glb(&path).unwrap();

        assert_eq!(data.rig, proyecto.rig, "el rig debe volver igual");
        assert_eq!(data.version_proyecto, VERSION_PROYECTO);
    }

    #[test]
    fn normalizar_ids_corrige_ceros_y_repetidos() {
        let mut proyecto = proyecto_de_prueba();
        proyecto.formas[0].id = 0;
        let mut segunda = FormaData::new(FormaTipo::Esfera, 8, "B".into());
        segunda.id = 0;
        proyecto.formas.push(segunda);
        proyecto.grupos.push(GrupoData::default());
        proyecto.siguiente_id = 1;

        assert!(proyecto.normalizar_ids());
        let ids: Vec<u64> = proyecto
            .formas
            .iter()
            .map(|f| f.id)
            .chain(proyecto.grupos.iter().map(|g| g.id))
            .collect();
        assert!(ids.iter().all(|&id| id != 0));
        let unicos: std::collections::HashSet<u64> = ids.iter().copied().collect();
        assert_eq!(unicos.len(), ids.len());
        assert_eq!(
            proyecto.siguiente_id,
            ids.iter().copied().max().unwrap() + 1
        );

        // Una segunda pasada no cambia nada.
        assert!(!proyecto.normalizar_ids());
    }

    #[test]
    fn roundtrip_conserva_ids_y_contador() {
        let mut proyecto = proyecto_de_prueba();
        proyecto.formas[0].id = 10;
        proyecto.siguiente_id = 20;
        proyecto.grupos.push(GrupoData {
            id: 11,
            nombre: "G".into(),
            ..GrupoData::default()
        });

        let path = ruta("ids.glb");
        exportar_glb(&proyecto, &path).unwrap();
        let data = importar_glb(&path).unwrap();

        assert_eq!(data.formas[0].id, 10);
        assert_eq!(data.grupos[0].id, 11);
        assert_eq!(data.siguiente_id, 20);
        assert_eq!(data.rig, RigData::default());
        assert!(data.animaciones.is_empty());
        assert_eq!(
            json_de_glb(&path)["extras"]["rig"],
            serde_json::json!({ "huesos": [], "siguiente_id": 1, "reposo": [] })
        );
    }

    #[test]
    fn migra_un_poligono_v3_sin_contorno() {
        let proyecto = proyecto_de_prueba();
        let mut extras = serde_json::to_value(&proyecto).unwrap();
        extras["version_proyecto"] = serde_json::json!(3);
        extras["formas"][0]["tipo"] = serde_json::json!("Poligono");
        let forma = extras["formas"][0].as_object_mut().unwrap();
        forma.remove("poligono_puntos");
        forma.remove("poligono_profundidad");

        let path = ruta("v3_poligono.glb");
        escribir_glb_json(
            &path,
            &serde_json::json!({"asset": {"version": "2.0"}, "extras": extras}),
        );

        let data = importar_glb(&path).expect("un proyecto v3 debe migrar");
        assert_eq!(data.version_proyecto, VERSION_PROYECTO);
        assert_eq!(data.migrado_desde, Some(3));
        assert_eq!(data.formas[0].tipo, FormaTipo::Poligono);
        assert_eq!(data.formas[0].poligono_puntos.len(), 4);
        assert!((data.formas[0].poligono_profundidad - 1.0).abs() < 1e-6);
        assert!((data.formas[0].poligono_escala - 1.0).abs() < 1e-6);
    }

    #[test]
    fn exportar_grupos_como_jerarquia() {
        let mut proyecto = proyecto_de_prueba();
        proyecto
            .formas
            .push(FormaData::new(FormaTipo::Cubo, 8, "B".into()));
        proyecto.grupos.push(GrupoData {
            id: 2,
            nombre: "G".into(),
            posicion: [1.0, 2.0, 3.0],
            rotacion: [0.0, 0.0, 0.0],
            escala: [2.0, 2.0, 2.0],
            exportar_como_grupo: true,
            es_plano: false,
        });
        proyecto.formas[1].grupo = Some(0);

        let path = ruta("grupos.glb");
        exportar_glb(&proyecto, &path).expect("exportar_glb");

        let root = json_de_glb(&path);
        let escena: Vec<u64> = root["scenes"][0]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap())
            .collect();
        // La forma suelta (0) y el grupo (2) cuelgan de la raíz; la forma 1
        // ya no, porque está dentro del grupo.
        assert_eq!(escena, vec![0, 2]);

        let grupo = &root["nodes"][2];
        assert_eq!(grupo["name"], "G");
        assert_eq!(grupo["translation"], serde_json::json!([1.0, 2.0, 3.0]));
        assert_eq!(grupo["scale"], serde_json::json!([2.0, 2.0, 2.0]));
        assert_eq!(grupo["children"], serde_json::json!([1]));
    }

    #[test]
    fn exportar_grupo_desactivado_deja_objetos_sueltos() {
        let mut proyecto = proyecto_de_prueba();
        proyecto
            .formas
            .push(FormaData::new(FormaTipo::Cubo, 8, "B".into()));
        proyecto.grupos.push(GrupoData {
            id: 2,
            nombre: "G".into(),
            posicion: [1.0, 2.0, 3.0],
            rotacion: [0.0, 0.0, 0.0],
            escala: [2.0, 2.0, 2.0],
            exportar_como_grupo: false,
            es_plano: false,
        });
        proyecto.formas[1].grupo = Some(0);
        proyecto.formas[1].posicion = [0.5, 0.0, 0.0];

        let path = ruta("grupos_sueltos.glb");
        exportar_glb(&proyecto, &path).expect("exportar_glb");

        let root = json_de_glb(&path);
        let escena: Vec<u64> = root["scenes"][0]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap())
            .collect();
        // No hay nodo de grupo: las dos formas cuelgan de la raíz.
        assert_eq!(escena, vec![0, 1]);
        assert_eq!(root["nodes"].as_array().unwrap().len(), 2);

        // La transformación del grupo quedó aplicada a la forma.
        let forma = &root["nodes"][1];
        assert_eq!(forma["translation"], serde_json::json!([2.0, 2.0, 3.0]));
        assert_eq!(forma["rotation"], serde_json::json!([0.0, 0.0, 0.0, 1.0]));
        assert_eq!(forma["scale"], serde_json::json!([2.0, 2.0, 2.0]));
    }

    #[test]
    fn migra_grupos_viejos_con_exportacion_activada() {
        let mut proyecto = proyecto_de_prueba();
        proyecto.grupos.push(GrupoData::default());
        let mut extras = serde_json::to_value(&proyecto).unwrap();
        extras["version_proyecto"] = serde_json::json!(2);
        extras["grupos"][0]
            .as_object_mut()
            .unwrap()
            .remove("exportar_como_grupo");

        let path = ruta("v2_grupo.glb");
        escribir_glb_json(
            &path,
            &serde_json::json!({"asset": {"version": "2.0"}, "extras": extras}),
        );

        let data = importar_glb(&path).expect("un proyecto v2 debe migrar");
        assert_eq!(data.version_proyecto, VERSION_PROYECTO);
        assert_eq!(data.migrado_desde, Some(2));
        assert!(data.grupos[0].exportar_como_grupo);
    }

    #[test]
    fn rechaza_archivos_que_no_son_proyectos() {
        let path = ruta("basura.glb");
        std::fs::write(&path, b"no soy un glb").unwrap();
        assert!(importar_glb(&path).is_err());

        // GLB válido pero sin extras: no es un proyecto de Simplified.
        let path = ruta("sin_extras.glb");
        escribir_glb_json(&path, &serde_json::json!({"asset": {"version": "2.0"}}));
        assert!(importar_glb(&path).is_err());
    }

    /// Convierte un proyecto actual en el `extras` que escribía la versión 0:
    /// sin versión, sin grupos y con los campos de forma más antiguos.
    fn extras_version_0(proyecto: &ProjectData) -> serde_json::Value {
        let mut extras = serde_json::to_value(proyecto).unwrap();
        let obj = extras.as_object_mut().unwrap();
        obj.remove("version_proyecto");
        obj.remove("grupos");
        obj.remove("papelera");
        obj.remove("siguiente_id");
        obj.remove("rig");
        obj.remove("animaciones");
        let forma = extras["formas"][0].as_object_mut().unwrap();
        for campo in [
            "id",
            "segmentos",
            "material",
            "transparencia",
            "grupo",
            "bloqueada",
            "oculta",
            "cilindro_radio",
            "cilindro_alto",
            "cono_radio",
            "cono_alto",
            "capsula_ancho",
            "capsula_alto",
            "plano_ancho",
            "plano_alto",
        ] {
            forma.remove(campo);
        }
        forma.insert("esfera_segmentos".into(), serde_json::json!(24));
        extras
    }

    #[test]
    fn migra_un_proyecto_antiguo_sin_perder_datos() {
        let mut proyecto = proyecto_de_prueba();
        proyecto.formas[0].nombre = "Viejo".into();
        proyecto.formas[0].cara_sel = 5;
        proyecto.formas[0].pixeles[0][0] = 7;

        let extras = extras_version_0(&proyecto);
        let path = ruta("antiguo.glb");
        escribir_glb_json(
            &path,
            &serde_json::json!({"asset": {"version": "2.0"}, "extras": extras}),
        );

        let data = importar_glb(&path).expect("el proyecto antiguo debe migrar");
        assert_eq!(data.version_proyecto, VERSION_PROYECTO);
        assert_eq!(data.migrado_desde, Some(0));
        // Lo que había se conserva...
        assert_eq!(data.formas[0].nombre, "Viejo");
        assert_eq!(data.formas[0].cara_sel, 5);
        assert_eq!(data.formas[0].pixeles[0][0], 7);
        // ...y lo que faltaba toma valores por defecto sanos.
        assert_eq!(data.formas[0].segmentos, 24);
        assert_eq!(data.formas[0].material, MaterialTipo::Plastico);
        assert_eq!(data.formas[0].transparencia, 0.0);
        assert!(!data.formas[0].bloqueada);
        assert!(!data.formas[0].oculta);
        assert_eq!(data.formas[0].grupo, None);
        assert!(data.grupos.is_empty());
        assert!(data.papelera.is_empty());
        // v7: la forma recibe un id estable y el contador queda listo.
        assert_eq!(data.formas[0].id, 1);
        assert_eq!(data.siguiente_id, 2);
        assert_eq!(data.rig, RigData::default());
        assert!(data.animaciones.is_empty());
    }

    #[test]
    fn migra_un_proyecto_v1_a_la_papelera_vacia() {
        let proyecto = proyecto_de_prueba();
        let mut extras = serde_json::to_value(&proyecto).unwrap();
        extras["version_proyecto"] = serde_json::json!(1);
        extras.as_object_mut().unwrap().remove("papelera");

        let path = ruta("v1.glb");
        escribir_glb_json(
            &path,
            &serde_json::json!({"asset": {"version": "2.0"}, "extras": extras}),
        );

        let data = importar_glb(&path).expect("un proyecto v1 debe migrar");
        assert_eq!(data.version_proyecto, VERSION_PROYECTO);
        assert_eq!(data.migrado_desde, Some(1));
        assert!(data.papelera.is_empty());
    }

    #[test]
    fn la_papelera_expirada_no_sobrevive_al_abrir() {
        use simplified_core::{ElementoPapelera, FormaPapelera, SEGUNDOS_PAPELERA, ahora_unix};

        let mut proyecto = proyecto_de_prueba();
        let ahora = ahora_unix();
        proyecto.papelera = vec![
            ElementoPapelera::Forma(FormaPapelera {
                forma: FormaData::new(FormaTipo::Cubo, 8, "caducada".into()),
                eliminada: ahora.saturating_sub(SEGUNDOS_PAPELERA + 10),
            }),
            ElementoPapelera::Forma(FormaPapelera {
                forma: FormaData::new(FormaTipo::Cubo, 8, "reciente".into()),
                eliminada: ahora,
            }),
        ];

        let path = ruta("papelera.glb");
        exportar_glb(&proyecto, &path).unwrap();
        let data = importar_glb(&path).unwrap();
        assert_eq!(data.papelera.len(), 1);
        assert_eq!(data.papelera[0].nombre(), "reciente");
    }

    #[test]
    fn los_ajustes_se_leen_y_se_guardan() {
        let path = ruta("ajustes.json");
        let _ = std::fs::remove_file(&path);

        // Sin archivo, se usan los valores por defecto.
        let por_defecto = cargar_ajustes(&path);
        assert!(por_defecto.confirmar_borrado);

        let ajustes = Ajustes {
            confirmar_borrado: false,
        };
        guardar_ajustes(&path, &ajustes).unwrap();
        assert!(!cargar_ajustes(&path).confirmar_borrado);

        // Un archivo roto no impide arrancar: vuelve al valor por defecto.
        std::fs::write(&path, b"esto no es json").unwrap();
        assert!(cargar_ajustes(&path).confirmar_borrado);
    }

    #[test]
    fn un_proyecto_actual_no_se_marca_como_migrado() {
        let path = ruta("actual.glb");
        exportar_glb(&proyecto_de_prueba(), &path).unwrap();
        let data = importar_glb(&path).unwrap();
        assert_eq!(data.version_proyecto, VERSION_PROYECTO);
        assert_eq!(data.migrado_desde, None);
    }

    #[test]
    fn rechaza_proyectos_de_una_version_futura() {
        let mut extras = serde_json::to_value(proyecto_de_prueba()).unwrap();
        extras["version_proyecto"] = serde_json::json!(VERSION_PROYECTO + 1);
        let path = ruta("futuro.glb");
        escribir_glb_json(
            &path,
            &serde_json::json!({"asset": {"version": "2.0"}, "extras": extras}),
        );

        let error = match importar_glb(&path) {
            Ok(_) => panic!("no debe abrir un proyecto del futuro"),
            Err(e) => e,
        };
        assert!(error.contains("más nueva"), "{error}");
    }

    #[test]
    fn la_copia_de_seguridad_se_crea_una_sola_vez() {
        let path = ruta("copia.glb");
        let copia = ruta("copia.glb.bak");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&copia);

        std::fs::write(&path, b"original").unwrap();
        assert!(copia_de_seguridad(&path).unwrap());
        assert_eq!(std::fs::read(&copia).unwrap(), b"original");

        // Si ya existe, no se pisa con el contenido nuevo.
        std::fs::write(&path, b"nuevo").unwrap();
        assert!(!copia_de_seguridad(&path).unwrap());
        assert_eq!(std::fs::read(&copia).unwrap(), b"original");
        assert_eq!(ruta_copia_de_seguridad(&path), copia);
    }

    #[test]
    fn quaternion_es_unidad() {
        for (r, p, y) in [(0.0, 0.0, 0.0), (1.0, 2.0, -3.0), (0.1, -0.4, 2.7)] {
            let q = euler_a_quaternion(r, p, y);
            let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
            assert!((len - 1.0).abs() < 1e-6, "no unit: {}", len);
        }
    }

    #[test]
    fn sanitiza_nombres_de_archivo() {
        assert_eq!(sanitize_filename("mi cubo/rojo"), "mi_cubo_rojo");
        assert_eq!(sanitize_filename("forma-1_ok"), "forma-1_ok");
    }
}
