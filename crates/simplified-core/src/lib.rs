//! Modelo de datos de Simplified: formas, grupos y materiales.
//!
//! Este crate describe **qué es un proyecto**: una lista de formas, cada una
//! con su tipo, transformación, parámetros, píxeles y material; y una lista de
//! grupos que agrupan formas. No sabe nada de ventanas ni de `.glb`, así que
//! lo comparten el modelador y el futuro animador.
//!
//! La dependencia va en un solo sentido:
//!
//! ```text
//! app  →  simplified-core  →  simplified-geometry
//! ```
//!
//! Aquí viven también las operaciones puras sobre esos datos: crear una forma
//! con sus valores por defecto, regenerar sus vértices al cambiar un parámetro,
//! obtener sus mallas y redimensionar sus texturas.

use serde::{Deserialize, Serialize};
use simplified_geometry::{
    MallaDatos, malla_capsula, malla_esfera, malla_plano, mallas_cilindro, mallas_cono,
};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum FormaTipo {
    Cubo,
    Cuboide,
    PirCuadrada,
    Esfera,
    Cilindro,
    Cono,
    Capsula,
    Plano,
}

fn exportar_como_grupo_por_defecto() -> bool {
    true
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct GrupoData {
    pub nombre: String,
    pub posicion: [f32; 3],
    pub rotacion: [f32; 3],
    pub escala: [f32; 3],
    /// Si es `true`, el GLB guarda el grupo como un nodo padre con sus formas
    /// dentro, para que en Blender/Godot se puedan mover juntas. Si es
    /// `false`, cada forma se exporta como un objeto suelto con la
    /// transformación del grupo ya aplicada.
    #[serde(default = "exportar_como_grupo_por_defecto")]
    pub exportar_como_grupo: bool,
}

impl Default for GrupoData {
    fn default() -> Self {
        Self {
            nombre: "Grupo".into(),
            posicion: [0.0, 0.0, 0.0],
            rotacion: [0.0, 0.0, 0.0],
            escala: [1.0, 1.0, 1.0],
            exportar_como_grupo: true,
        }
    }
}

impl GrupoData {
    pub fn new() -> Self {
        Self::default()
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum MaterialTipo {
    Plastico,
    Metal,
    Mate,
    Espejo,
}

impl MaterialTipo {
    pub fn factor_pgr(&self) -> (f32, f32) {
        match self {
            MaterialTipo::Plastico => (0.0, 0.7),
            MaterialTipo::Metal => (1.0, 0.4),
            MaterialTipo::Mate => (0.0, 1.0),
            MaterialTipo::Espejo => (1.0, 0.05),
        }
    }
}

pub fn default_shape_data(tipo: FormaTipo) -> (Vec<[f32; 3]>, Vec<Vec<usize>>) {
    match tipo {
        FormaTipo::Cubo => (
            vec![
                [-0.5, -0.5, 0.5],
                [0.5, -0.5, 0.5],
                [0.5, 0.5, 0.5],
                [-0.5, 0.5, 0.5],
                [-0.5, -0.5, -0.5],
                [0.5, -0.5, -0.5],
                [0.5, 0.5, -0.5],
                [-0.5, 0.5, -0.5],
            ],
            vec![
                vec![0, 1, 2, 3],
                vec![5, 4, 7, 6],
                vec![4, 0, 3, 7],
                vec![1, 5, 6, 2],
                vec![3, 2, 6, 7],
                vec![4, 5, 1, 0],
            ],
        ),
        FormaTipo::Cuboide => (
            vec![
                [-1.0, -0.5, 0.25],
                [1.0, -0.5, 0.25],
                [1.0, 0.5, 0.25],
                [-1.0, 0.5, 0.25],
                [-1.0, -0.5, -0.25],
                [1.0, -0.5, -0.25],
                [1.0, 0.5, -0.25],
                [-1.0, 0.5, -0.25],
            ],
            vec![
                vec![0, 1, 2, 3],
                vec![5, 4, 7, 6],
                vec![4, 0, 3, 7],
                vec![1, 5, 6, 2],
                vec![3, 2, 6, 7],
                vec![4, 5, 1, 0],
            ],
        ),
        FormaTipo::PirCuadrada => (
            vec![
                [0.0, 0.5, 0.0],
                [-0.5, -0.5, 0.5],
                [0.5, -0.5, 0.5],
                [0.5, -0.5, -0.5],
                [-0.5, -0.5, -0.5],
            ],
            vec![
                vec![0, 1, 2],
                vec![0, 2, 3],
                vec![0, 3, 4],
                vec![0, 4, 1],
                vec![4, 3, 2, 1],
            ],
        ),
        FormaTipo::Esfera
        | FormaTipo::Cilindro
        | FormaTipo::Cono
        | FormaTipo::Capsula
        | FormaTipo::Plano => (vec![], vec![]),
    }
}

pub fn face_count(tipo: FormaTipo) -> usize {
    match tipo {
        FormaTipo::Cilindro => 6,
        FormaTipo::Cono => 5,
        FormaTipo::Esfera | FormaTipo::Capsula | FormaTipo::Plano => 1,
        FormaTipo::PirCuadrada => 5,
        _ => 6,
    }
}

pub fn crear_pixeles(color: &[u8; 4], tex_size: usize, count: usize) -> Vec<Vec<u8>> {
    (0..count)
        .map(|_| {
            let mut p = vec![0u8; tex_size * tex_size * 4];
            for px in p.chunks_exact_mut(4) {
                px.copy_from_slice(color);
            }
            p
        })
        .collect()
}

pub fn malla_forma(forma: &FormaData) -> Option<MallaDatos> {
    match forma.tipo {
        FormaTipo::Esfera => Some(malla_esfera(forma.esfera_radio, forma.segmentos)),
        FormaTipo::Capsula => Some(malla_capsula(
            forma.capsula_ancho,
            forma.capsula_alto,
            forma.segmentos,
        )),
        FormaTipo::Plano => Some(malla_plano(forma.plano_ancho, forma.plano_alto)),
        _ => None,
    }
}

pub fn mallas_forma(forma: &FormaData) -> Option<Vec<MallaDatos>> {
    match forma.tipo {
        FormaTipo::Cilindro => Some(mallas_cilindro(
            forma.cilindro_radio,
            forma.cilindro_alto,
            forma.segmentos,
        )),
        FormaTipo::Cono => Some(mallas_cono(
            forma.cono_radio,
            forma.cono_alto,
            forma.segmentos,
        )),
        _ => malla_forma(forma).map(|m| vec![m]),
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct FormaData {
    pub nombre: String,
    pub tipo: FormaTipo,
    pub posicion: [f32; 3],
    pub rotacion: [f32; 3],
    pub cubo_escala: f32,
    pub cuboide_ancho: f32,
    pub cuboide_alto: f32,
    pub cuboide_profundo: f32,
    pub esfera_radio: f32,
    pub segmentos: usize,
    pub cilindro_radio: f32,
    pub cilindro_alto: f32,
    pub cono_radio: f32,
    pub cono_alto: f32,
    pub capsula_ancho: f32,
    pub capsula_alto: f32,
    pub plano_ancho: f32,
    pub plano_alto: f32,
    pub pyramid_scale: f32,
    pub shape_vertices: Vec<[f32; 3]>,
    pub shape_faces: Vec<Vec<usize>>,
    pub cara_sel: usize,
    pub pixeles: Vec<Vec<u8>>,
    pub material: MaterialTipo,
    #[serde(default)]
    pub grupo: Option<usize>,
    #[serde(default)]
    pub transparencia: f32,
    #[serde(default)]
    pub bloqueada: bool,
    #[serde(default)]
    pub oculta: bool,
    /// Número de versión de los píxeles de esta forma. No se guarda en el
    /// archivo: solo sirve para que el visor sepa si la textura de la GPU está
    /// al día. Sube cada vez que se pinta o se rellena una cara, así que no
    /// importa en qué orden cambien la forma activa la interfaz y el visor.
    #[serde(skip)]
    pub revision: u64,
}

impl FormaData {
    pub fn new(tipo: FormaTipo, tex_size: usize, nombre: String) -> Self {
        let (shape_vertices, shape_faces) = default_shape_data(tipo);
        let count = face_count(tipo);
        let pixeles = crear_pixeles(&[128, 128, 128, 255], tex_size, count);
        Self {
            nombre,
            tipo,
            posicion: [0.0, 0.0, 0.0],
            rotacion: [0.0, 0.0, 0.0],
            cubo_escala: 1.0,
            cuboide_ancho: 2.0,
            cuboide_alto: 1.0,
            cuboide_profundo: 0.5,
            esfera_radio: 1.0,
            segmentos: 24,
            cilindro_radio: 0.5,
            cilindro_alto: 1.0,
            cono_radio: 0.5,
            cono_alto: 1.0,
            capsula_ancho: 0.6,
            capsula_alto: 1.0,
            plano_ancho: 2.0,
            plano_alto: 2.0,
            pyramid_scale: 1.0,
            shape_vertices,
            shape_faces,
            cara_sel: 0,
            material: MaterialTipo::Plastico,
            grupo: None,
            transparencia: 0.0,
            bloqueada: false,
            oculta: false,
            revision: 0,
            pixeles,
        }
    }

    pub fn actualizar_vertices(&mut self) {
        match self.tipo {
            FormaTipo::Cubo => {
                let s = self.cubo_escala / 2.0;
                let v = &mut self.shape_vertices;
                v[0] = [-s, -s, s];
                v[1] = [s, -s, s];
                v[2] = [s, s, s];
                v[3] = [-s, s, s];
                v[4] = [-s, -s, -s];
                v[5] = [s, -s, -s];
                v[6] = [s, s, -s];
                v[7] = [-s, s, -s];
            }
            FormaTipo::Cuboide => {
                let (w, h, d) = (
                    self.cuboide_ancho / 2.0,
                    self.cuboide_alto / 2.0,
                    self.cuboide_profundo / 2.0,
                );
                let v = &mut self.shape_vertices;
                v[0] = [-w, -h, d];
                v[1] = [w, -h, d];
                v[2] = [w, h, d];
                v[3] = [-w, h, d];
                v[4] = [-w, -h, -d];
                v[5] = [w, -h, -d];
                v[6] = [w, h, -d];
                v[7] = [-w, h, -d];
            }
            FormaTipo::PirCuadrada => {
                let base = default_shape_data(self.tipo);
                let s = self.pyramid_scale;
                for (i, v) in self.shape_vertices.iter_mut().enumerate() {
                    v[0] = base.0[i][0] * s;
                    v[1] = base.0[i][1] * s;
                    v[2] = base.0[i][2] * s;
                }
            }
            FormaTipo::Esfera
            | FormaTipo::Cilindro
            | FormaTipo::Cono
            | FormaTipo::Capsula
            | FormaTipo::Plano => {}
        }
    }
}

/// Cuántas horas se conserva algo en la papelera antes de borrarse de verdad.
pub const HORAS_PAPELERA: u64 = 48;

/// Segundos que se conserva algo en la papelera.
pub const SEGUNDOS_PAPELERA: u64 = HORAS_PAPELERA * 60 * 60;

/// Momento actual en segundos desde el 1 de enero de 1970 (hora Unix).
pub fn ahora_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Una forma guardada en la papelera, con el momento en que se borró.
#[derive(Clone, Serialize, Deserialize)]
pub struct FormaPapelera {
    pub forma: FormaData,
    pub eliminada: u64,
}

/// Un grupo guardado en la papelera. `miembros` son los nombres de las formas
/// que pertenecían al grupo al borrarlo; al restaurar se vuelven a enlazar las
/// que sigan existiendo con ese nombre.
#[derive(Clone, Serialize, Deserialize)]
pub struct GrupoPapelera {
    pub grupo: GrupoData,
    pub miembros: Vec<String>,
    pub eliminado: u64,
}

/// Algo que el usuario borró y todavía se puede recuperar.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "tipo")]
pub enum ElementoPapelera {
    Forma(FormaPapelera),
    Grupo(GrupoPapelera),
}

impl ElementoPapelera {
    /// Momento en que se borró, en segundos Unix.
    pub fn eliminado(&self) -> u64 {
        match self {
            ElementoPapelera::Forma(f) => f.eliminada,
            ElementoPapelera::Grupo(g) => g.eliminado,
        }
    }

    /// Nombre visible para la interfaz.
    pub fn nombre(&self) -> &str {
        match self {
            ElementoPapelera::Forma(f) => &f.forma.nombre,
            ElementoPapelera::Grupo(g) => &g.grupo.nombre,
        }
    }

    /// ¿Ya pasaron las 48 horas?
    ///
    /// Se usa `saturating_sub` para que un reloj atrasado no borre cosas por
    /// error: si el tiempo "va hacia atrás", se considera reciente.
    pub fn expirado(&self, ahora: u64) -> bool {
        ahora.saturating_sub(self.eliminado()) >= SEGUNDOS_PAPELERA
    }

    /// Horas que le quedan antes de borrarse de verdad (redondeando hacia
    /// arriba, para no mostrar "0 h" cuando aún queda un rato).
    pub fn horas_restantes(&self, ahora: u64) -> u64 {
        let pasado = ahora.saturating_sub(self.eliminado());
        let quedan = SEGUNDOS_PAPELERA.saturating_sub(pasado);
        quedan.div_ceil(3600)
    }
}

/// Quita de la papelera lo que ya cumplió sus 48 horas. Devuelve cuántos
/// elementos se borraron.
pub fn limpiar_papelera(papelera: &mut Vec<ElementoPapelera>, ahora: u64) -> usize {
    let antes = papelera.len();
    papelera.retain(|e| !e.expirado(ahora));
    antes - papelera.len()
}

/// Cambia el tamaño de todas las caras (8×8 → 32×32, etc.) sin deformarlas:
/// cada píxel de origen se estira o se encoge de forma proporcional
/// ("vecino más cercano", el método clásico de pixel-art).
pub fn redimensionar_pixeles(pixeles: &mut [Vec<u8>], old_size: usize, new_size: usize) {
    if old_size == new_size || old_size == 0 || new_size == 0 {
        return;
    }
    for cara in pixeles.iter_mut() {
        let mut nuevos = vec![0u8; new_size * new_size * 4];
        for y in 0..new_size {
            // Regla de tres: la fila/columna de destino se lleva a su
            // equivalente en la imagen original.
            let oy = (y * old_size / new_size).min(old_size - 1);
            for x in 0..new_size {
                let ox = (x * old_size / new_size).min(old_size - 1);
                let src = (oy * old_size + ox) * 4;
                let dst = (y * new_size + x) * 4;
                nuevos[dst..dst + 4].copy_from_slice(&cara[src..src + 4]);
            }
        }
        *cara = nuevos;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redimensionar_escala_proporcional() {
        // Imagen 2×2: rojo verde / azul blanco
        let mut pixeles = vec![vec![
            255, 0, 0, 255, 0, 255, 0, 255, //
            0, 0, 255, 255, 255, 255, 255, 255,
        ]];
        redimensionar_pixeles(&mut pixeles, 2, 4);
        let c = &pixeles[0];
        let px = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 4 + x) * 4;
            [c[i], c[i + 1], c[i + 2], c[i + 3]]
        };
        // Al duplicar, cada píxel de origen ocupa un bloque 2×2.
        for (x, y) in [(0, 0), (1, 1)] {
            assert_eq!(px(x, y), [255, 0, 0, 255], "rojo en ({x},{y})");
        }
        for (x, y) in [(2, 0), (3, 1)] {
            assert_eq!(px(x, y), [0, 255, 0, 255], "verde en ({x},{y})");
        }
        for (x, y) in [(0, 2), (1, 3)] {
            assert_eq!(px(x, y), [0, 0, 255, 255], "azul en ({x},{y})");
        }
        for (x, y) in [(2, 2), (3, 3)] {
            assert_eq!(px(x, y), [255, 255, 255, 255], "blanco en ({x},{y})");
        }

        // Y al reducir de nuevo a 2×2 se conservan las esquinas.
        redimensionar_pixeles(&mut pixeles, 4, 2);
        let c = &pixeles[0];
        assert_eq!(&c[0..4], &[255, 0, 0, 255]);
        assert_eq!(&c[12..16], &[255, 255, 255, 255]);
    }

    #[test]
    fn mallas_validas() {
        for tipo in [
            FormaTipo::Esfera,
            FormaTipo::Cilindro,
            FormaTipo::Cono,
            FormaTipo::Capsula,
            FormaTipo::Plano,
        ] {
            let f = FormaData::new(tipo, 8, "x".into());
            let mallas = mallas_forma(&f).expect("malla");
            assert_eq!(mallas.len(), face_count(tipo), "{tipo:?}: nº de caras");
            for (ic, m) in mallas.iter().enumerate() {
                let tag = format!("{tipo:?} cara {ic}");
                assert!(!m.pos.is_empty(), "{tag}: sin posiciones");
                assert_eq!(m.pos.len(), m.uvs.len(), "{tag}: uvs");
                assert_eq!(m.pos.len(), m.normals.len(), "{tag}: normales");
                assert_eq!(m.indices.len() % 3, 0, "{tag}: indices");
                let max_idx = *m.indices.iter().max().unwrap() as usize;
                assert!(max_idx < m.pos.len(), "{tag}: índice fuera de rango");
                for n in &m.normals {
                    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    assert!((l - 1.0).abs() < 1e-4, "{tag}: normal no unitaria {l}");
                }
                let indices = &m.indices;
                for tri in indices.chunks_exact(3) {
                    let (a, b, c) = (
                        m.pos[tri[0] as usize],
                        m.pos[tri[1] as usize],
                        m.pos[tri[2] as usize],
                    );
                    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                    let n = [
                        u[1] * w[2] - u[2] * w[1],
                        u[2] * w[0] - u[0] * w[2],
                        u[0] * w[1] - u[1] * w[0],
                    ];
                    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    assert!(l > 1e-6, "{tag}: triángulo degenerado");
                    let vn = m.normals[tri[0] as usize];
                    let dot = n[0] * vn[0] + n[1] * vn[1] + n[2] * vn[2];
                    assert!(dot > 0.0, "{tag}: triángulo invertido (winding): {:?}", tri);
                }
            }
        }
    }

    #[test]
    fn crear_pixeles_rellena_todo() {
        let pixeles = crear_pixeles(&[10, 20, 30, 255], 4, 3);
        assert_eq!(pixeles.len(), 3);
        for cara in &pixeles {
            assert_eq!(cara.len(), 4 * 4 * 4);
            for px in cara.chunks_exact(4) {
                assert_eq!(px, [10, 20, 30, 255]);
            }
        }
    }

    #[test]
    fn el_cubo_tiene_seis_caras_y_ocho_vertices() {
        assert_eq!(face_count(FormaTipo::Cubo), 6);
        let (vertices, caras) = default_shape_data(FormaTipo::Cubo);
        assert_eq!(vertices.len(), 8);
        assert_eq!(caras.len(), 6);
    }

    #[test]
    fn la_revision_es_interna_y_no_se_guarda() {
        let mut f = FormaData::new(FormaTipo::Cubo, 8, "cubo".into());
        f.revision = 42;
        let json = serde_json::to_string(&f).unwrap();
        assert!(
            !json.contains("revision"),
            "la revisión no debe viajar en el archivo: {json}"
        );
        let copia: FormaData = serde_json::from_str(&json).unwrap();
        assert_eq!(copia.revision, 0);
    }

    #[test]
    fn cambiar_la_escala_regenera_el_cubo() {
        let mut f = FormaData::new(FormaTipo::Cubo, 8, "cubo".into());
        f.cubo_escala = 2.0;
        f.actualizar_vertices();
        assert_eq!(f.shape_vertices[0], [-1.0, -1.0, 1.0]);
        assert_eq!(f.shape_vertices[6], [1.0, 1.0, -1.0]);
    }

    fn forma_en_papelera(eliminada: u64) -> ElementoPapelera {
        ElementoPapelera::Forma(FormaPapelera {
            forma: FormaData::new(FormaTipo::Cubo, 8, "vieja".into()),
            eliminada,
        })
    }

    #[test]
    fn la_papelera_expira_a_las_48_horas() {
        let ahora = 1_000_000;
        assert!(!forma_en_papelera(ahora - SEGUNDOS_PAPELERA + 1).expirado(ahora));
        assert!(forma_en_papelera(ahora - SEGUNDOS_PAPELERA).expirado(ahora));
        assert!(!forma_en_papelera(ahora + 500).expirado(ahora));
    }

    #[test]
    fn las_horas_restantes_se_redondean_hacia_arriba() {
        let ahora = 1_000_000;
        let reciente = forma_en_papelera(ahora);
        assert_eq!(reciente.horas_restantes(ahora), 48);
        let casi = forma_en_papelera(ahora - (47 * 3600 + 1800));
        assert_eq!(casi.horas_restantes(ahora), 1);
        let viejo = forma_en_papelera(ahora - SEGUNDOS_PAPELERA);
        assert_eq!(viejo.horas_restantes(ahora), 0);
    }

    #[test]
    fn limpiar_la_papelera_quita_solo_lo_expirado() {
        let ahora = 1_000_000;
        let mut papelera = vec![
            forma_en_papelera(ahora - SEGUNDOS_PAPELERA - 1),
            forma_en_papelera(ahora - 10),
        ];
        assert_eq!(limpiar_papelera(&mut papelera, ahora), 1);
        assert_eq!(papelera.len(), 1);
        assert_eq!(papelera[0].nombre(), "vieja");
    }
}
