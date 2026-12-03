//! Dibujo de la escena de Simplified sobre kiss3d.
//!
//! Aquí vive todo lo que necesita hablar con la tarjeta gráfica para
//! *representar* un proyecto: crear y subir texturas, convertir las mallas de
//! `simplified-geometry` al formato de kiss3d, construir la jerarquía de nodos
//! (grupos → formas) y la cúpula de cielo del fondo.
//!
//! **No** contiene la interfaz, ni el bucle de la ventana, ni el teclado: eso
//! es responsabilidad de cada aplicación. Tanto el modelador como el futuro
//! animador pueden construir su escena con `rebuild_shapes` y dibujar sus
//! propios controles encima.
//!
//! Depende de `kiss3d` (OpenGL), `simplified-core` (qué dibujar),
//! `simplified-geometry` (mallas a medida) y `simplified-materials` (aspecto).

use image::RgbaImage;
use kiss3d::context::{Context, Texture};
use kiss3d::nalgebra as na;
use kiss3d::resource::vertex_index::VertexIndex;
use kiss3d::resource::{Mesh, TextureManager};
use kiss3d::scene::SceneNode;
use simplified_core::{FormaData, FormaTipo, GrupoData, mallas_forma};
use simplified_geometry::{MallaDatos, malla_esfera};
use simplified_materials::material_pbr;
use std::cell::RefCell;
use std::rc::Rc;

pub struct ShapeGroup {
    pub group: SceneNode,
    pub nodes: Vec<SceneNode>,
    pub textures: Vec<Rc<Texture>>,
    /// Versión de los píxeles que hay ahora mismo en estas texturas de la GPU.
    /// Se compara con `FormaData::revision` para saber si hay que subirlos.
    pub revision: u64,
}

/// Nombre único para cada textura que se registra en kiss3d.
fn tex_id() -> String {
    static C: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    format!("t_{}", C.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// Crea una textura en la GPU a partir de los píxeles RGBA de una cara.
///
/// kiss3d espera la imagen con el eje Y al revés que nuestras texturas, por
/// eso se voltea en vertical. El filtrado es `NEAREST` para que el pixel art
/// se vea nítido y no borroso.
pub fn crear_textura(pixeles: &[u8], tex_size: usize) -> Rc<Texture> {
    let mut img = RgbaImage::from_raw(tex_size as u32, tex_size as u32, pixeles.to_vec()).unwrap();
    image::imageops::flip_vertical_in_place(&mut img);
    let dyn_img = image::DynamicImage::ImageRgba8(img);
    let tex = TextureManager::get_global_manager(|tm| tm.add_image(dyn_img.clone(), &tex_id()));
    let ctxt = Context::get();
    ctxt.bind_texture(Context::TEXTURE_2D, Some(&tex));
    ctxt.tex_parameteri(
        Context::TEXTURE_2D,
        Context::TEXTURE_MAG_FILTER,
        Context::NEAREST as i32,
    );
    ctxt.tex_parameteri(
        Context::TEXTURE_2D,
        Context::TEXTURE_MIN_FILTER,
        Context::NEAREST as i32,
    );
    tex
}

/// Actualiza una textura ya creada (mismo tamaño) con píxeles nuevos.
///
/// Se usa al pintar: solo se sube la imagen de la forma que se está editando.
pub fn subir_textura(tex: &Texture, pixeles: &[u8], tex_size: usize) {
    let mut img = RgbaImage::from_raw(tex_size as u32, tex_size as u32, pixeles.to_vec()).unwrap();
    image::imageops::flip_vertical_in_place(&mut img);
    let ctxt = Context::get();
    ctxt.bind_texture(Context::TEXTURE_2D, Some(tex));
    ctxt.tex_sub_image2d(
        Context::TEXTURE_2D,
        0,
        0,
        0,
        tex_size as i32,
        tex_size as i32,
        Context::RGBA,
        Some(img.as_raw()),
    );
}

/// Convierte una `MallaDatos` (posiciones, normales, UVs e índices) en una
/// malla de kiss3d lista para añadir a la escena.
pub fn mesh_desde_datos(m: &MallaDatos) -> Rc<RefCell<Mesh>> {
    let vertices: Vec<na::Point3<f32>> = m
        .pos
        .iter()
        .map(|p| na::Point3::new(p[0], p[1], p[2]))
        .collect();
    let normals: Vec<na::Vector3<f32>> = m
        .normals
        .iter()
        .map(|n| na::Vector3::new(n[0], n[1], n[2]))
        .collect();
    let uvs: Vec<na::Point2<f32>> = m.uvs.iter().map(|u| na::Point2::new(u[0], u[1])).collect();
    let indices: Vec<na::Point3<VertexIndex>> = m
        .indices
        .chunks_exact(3)
        .map(|t| {
            na::Point3::new(
                t[0] as VertexIndex,
                t[1] as VertexIndex,
                t[2] as VertexIndex,
            )
        })
        .collect();
    let mesh = Mesh::new(vertices, indices, Some(normals), Some(uvs), false);
    Rc::new(RefCell::new(mesh))
}

/// Construye la malla de una sola cara plana (triángulo o cuádruple) a partir
/// de los vértices de la forma y los índices de esa cara.
///
/// Cubo, cuboide y pirámide se dibujan así: una malla por cara para poder dar
/// a cada una su propia textura pintada.
pub fn crear_mesh_cara(verts: &[[f32; 3]], face: &[usize]) -> Rc<RefCell<Mesh>> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut uvs = Vec::new();
    match face.len() {
        3 => {
            for &idx in face {
                let v = verts[idx];
                vertices.push(na::Point3::new(v[0], v[1], v[2]));
            }
            uvs.push(na::Point2::new(0.0, 0.0));
            uvs.push(na::Point2::new(1.0, 0.0));
            uvs.push(na::Point2::new(0.5, 1.0));
            indices.push(na::Point3::new(0u32 as VertexIndex, 1, 2));
        }
        4 => {
            for &idx in face {
                let v = verts[idx];
                vertices.push(na::Point3::new(v[0], v[1], v[2]));
            }
            uvs.push(na::Point2::new(0.0, 0.0));
            uvs.push(na::Point2::new(1.0, 0.0));
            uvs.push(na::Point2::new(1.0, 1.0));
            uvs.push(na::Point2::new(0.0, 1.0));
            indices.push(na::Point3::new(0u32 as VertexIndex, 1, 2));
            indices.push(na::Point3::new(0u32 as VertexIndex, 2, 3));
        }
        _ => {}
    }
    let mesh = Mesh::new(vertices, indices, None, Some(uvs), false);
    Rc::new(RefCell::new(mesh))
}

/// Reconstruye toda la escena: primero los nodos de grupo, después una forma
/// por cada `FormaData` (colgando de su grupo si lo tiene), con su material y
/// sus texturas.
///
/// Devuelve los nodos creados para que la app pueda moverlos, ocultarlos o
/// volver a pintarlos sin reconstruir todo.
pub fn rebuild_shapes(
    formas: &[FormaData],
    grupos: &[GrupoData],
    tex_size: usize,
    root: &mut SceneNode,
) -> (Vec<ShapeGroup>, Vec<SceneNode>) {
    let mut grupo_nodes = Vec::new();
    for g in grupos {
        let mut n = root.add_group();
        n.set_local_translation(na::Translation3::new(
            g.posicion[0],
            g.posicion[1],
            g.posicion[2],
        ));
        n.set_local_rotation(na::UnitQuaternion::from_euler_angles(
            g.rotacion[0],
            g.rotacion[1],
            g.rotacion[2],
        ));
        n.set_local_scale(g.escala[0], g.escala[1], g.escala[2]);
        grupo_nodes.push(n);
    }

    let mut groups = Vec::new();
    for forma in formas {
        let mat = material_pbr(forma.material, forma.transparencia)
            .expect("no se pudo crear material PBR");
        let parent = match forma.grupo {
            Some(gf) if gf < grupo_nodes.len() => &mut grupo_nodes[gf],
            _ => root,
        };
        let mut group = parent.add_group();
        group.set_local_translation(na::Translation3::new(
            forma.posicion[0],
            forma.posicion[1],
            forma.posicion[2],
        ));
        group.set_local_rotation(na::UnitQuaternion::from_euler_angles(
            forma.rotacion[0],
            forma.rotacion[1],
            forma.rotacion[2],
        ));
        let mut nodes = Vec::new();
        let mut textures = Vec::new();
        match forma.tipo {
            FormaTipo::Cubo | FormaTipo::Cuboide | FormaTipo::PirCuadrada => {
                for (_i, face) in forma.shape_faces.iter().enumerate() {
                    let mesh = crear_mesh_cara(&forma.shape_vertices, face);
                    let mut node = group.add_mesh(mesh, na::Vector3::new(1.0, 1.0, 1.0));
                    let tex = crear_textura(&forma.pixeles[_i], tex_size);
                    node.set_texture(tex.clone());
                    node.set_lines_color(Some(na::Point3::new(0.0, 0.0, 0.0)));
                    node.set_material(mat.clone());
                    nodes.push(node);
                    textures.push(tex);
                }
            }
            _ => {
                if let Some(mallas) = mallas_forma(forma) {
                    for (i, malla) in mallas.iter().enumerate() {
                        let mesh = mesh_desde_datos(malla);
                        let mut node = group.add_mesh(mesh, na::Vector3::new(1.0, 1.0, 1.0));
                        if forma.tipo == FormaTipo::Plano {
                            node.enable_backface_culling(false);
                        }
                        let tex =
                            crear_textura(&forma.pixeles[i.min(forma.pixeles.len() - 1)], tex_size);
                        node.set_texture(tex.clone());
                        node.set_lines_color(Some(na::Point3::new(0.0, 0.0, 0.0)));
                        node.set_material(mat.clone());
                        nodes.push(node);
                        textures.push(tex);
                    }
                }
            }
        }
        groups.push(ShapeGroup {
            group,
            nodes,
            textures,
            revision: forma.revision,
        });
    }
    (groups, grupo_nodes)
}

/// Añade al fondo una esfera grande con un degradado de cielo.
///
/// Se dibuja desde dentro (normales invertidas y sin descarte de caras), así
/// que no tapa la escena.
pub fn agregar_cielo(root: &mut SceneNode) {
    let mut sky_group = root.add_group();
    let sky_tex_size = 64usize;
    let mut grad = vec![0u8; sky_tex_size * sky_tex_size * 4];
    for y in 0..sky_tex_size {
        let t = y as f32 / (sky_tex_size - 1) as f32;
        let (r, g, b) = if t < 0.5 {
            let u = t * 2.0;
            (30.0 + 130.0 * u, 80.0 + 130.0 * u, 180.0 + 75.0 * u)
        } else {
            let u = (t - 0.5) * 2.0;
            (
                160.0 * (1.0 - u) + 80.0 * u,
                210.0 * (1.0 - u) + 140.0 * u,
                255.0 * (1.0 - u) + 180.0 * u,
            )
        };
        let (r, g, b) = (r as u8, g as u8, b as u8);
        for x in 0..sky_tex_size {
            let i = (y * sky_tex_size + x) * 4;
            grad[i] = r;
            grad[i + 1] = g;
            grad[i + 2] = b;
            grad[i + 3] = 255;
        }
    }
    let mut sky_datos = malla_esfera(50.0, 32);
    for n in sky_datos.normals.iter_mut() {
        n[0] = -n[0];
        n[1] = -n[1];
        n[2] = -n[2];
    }
    let sky_mesh = mesh_desde_datos(&sky_datos);
    let mut sky_node = sky_group.add_mesh(sky_mesh, na::Vector3::new(1.0, 1.0, 1.0));
    let sky_tex = crear_textura(&grad, sky_tex_size);
    sky_node.set_texture(sky_tex);
    sky_node.enable_backface_culling(false);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `num_pts()` cuenta los índices dibujados (3 por triángulo), no los
    /// vértices; para comprobar la malla miramos la lista de coordenadas.
    fn vertices_de(mesh: &Rc<RefCell<Mesh>>) -> usize {
        mesh.borrow().coords().read().unwrap().len()
    }

    /// Crear una malla no necesita OpenGL (solo se sube a la GPU al dibujar),
    /// así que estos tests sí pueden ejecutarse sin ventana.
    #[test]
    fn cara_triangular_tiene_tres_vertices() {
        let verts = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let mesh = crear_mesh_cara(&verts, &[0, 1, 2]);
        assert_eq!(vertices_de(&mesh), 3);
    }

    #[test]
    fn cara_cuadrada_tiene_cuatro_vertices() {
        let verts = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let mesh = crear_mesh_cara(&verts, &[0, 1, 2, 3]);
        assert_eq!(vertices_de(&mesh), 4);
    }

    #[test]
    fn mesh_desde_datos_conserva_los_vertices() {
        let datos = malla_esfera(2.0, 8);
        let mesh = mesh_desde_datos(&datos);
        assert_eq!(vertices_de(&mesh), datos.pos.len());
    }
}
