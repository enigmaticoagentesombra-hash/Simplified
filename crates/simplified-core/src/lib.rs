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
pub use simplified_geometry::{ErrorContorno, contorno_valido, normalizar_contorno};
use simplified_geometry::{
    MallaDatos, centro_contorno, malla_capsula, malla_esfera, malla_plano, mallas_cilindro,
    mallas_cono, mallas_poligono,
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
    /// Silueta 2D dibujada por el usuario y extruida en Z.
    Poligono,
}

fn exportar_como_grupo_por_defecto() -> bool {
    true
}

fn profundidad_poligono_por_defecto() -> f32 {
    1.0
}

fn escala_poligono_por_defecto() -> f32 {
    1.0
}

/// Cuadrado de 1×1 que se usa como punto de partida de un polígono.
///
/// Sirve para que `FormaData::new(Poligono, ...)` siempre tenga una silueta
/// válida; la interfaz lo reemplaza por el contorno que dibuje el usuario.
pub fn contorno_cuadrado_por_defecto() -> Vec<[f32; 2]> {
    vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]
}

/// Identificador estable de una forma o un grupo dentro de un proyecto.
///
/// Se asigna una sola vez y no cambia aunque el usuario reordene, renombre o
/// agrupe los elementos. El rig y las animaciones usarán estos ids para
/// apuntar a sus piezas, en vez de depender de la posición en las listas.
pub type IdElemento = u64;

/// Identificador estable de un hueso dentro del rig.
pub type IdHueso = u64;

/// Un hueso del esqueleto.
///
/// La transformación (`posicion`, `rotacion`) es la **pose actual** y se
/// guarda en el espacio del hueso padre. El `elemento` dice qué forma o grupo
/// mueve este hueso; como los ids de formas y grupos son únicos entre sí, no
/// hace falta distinguir el tipo.
///
/// La **pose de reposo** (bind) no se guarda aquí: vive en `RigData::reposo`
/// y es la referencia contra la que se calcula la deformación rígida. Al
/// arrastrar un hueso se edita la pose actual; la malla se mueve con ella.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HuesoData {
    /// Identificador estable del hueso.
    #[serde(default)]
    pub id: IdHueso,
    #[serde(default = "nombre_hueso_por_defecto")]
    pub nombre: String,
    /// Hueso padre. `None` significa que es una raíz.
    #[serde(default)]
    pub padre: Option<IdHueso>,
    /// Forma o grupo que controla este hueso. `None` en la raíz.
    #[serde(default)]
    pub elemento: Option<IdElemento>,
    /// Posición de la cabeza del hueso respecto al padre.
    #[serde(default)]
    pub posicion: [f32; 3],
    /// Rotación de reposo en radianes, igual que en formas y grupos.
    #[serde(default)]
    pub rotacion: [f32; 3],
    /// Longitud con la que se dibuja el hueso. No afecta a la transformación.
    #[serde(default = "largo_hueso_por_defecto")]
    pub largo: f32,
}

impl Default for HuesoData {
    fn default() -> Self {
        Self {
            id: 0,
            nombre: nombre_hueso_por_defecto(),
            padre: None,
            elemento: None,
            posicion: [0.0; 3],
            rotacion: [0.0; 3],
            largo: largo_hueso_por_defecto(),
        }
    }
}

fn nombre_hueso_por_defecto() -> String {
    "Hueso".into()
}

fn largo_hueso_por_defecto() -> f32 {
    0.5
}

fn siguiente_id_hueso_por_defecto() -> IdHueso {
    1
}

/// Transformación de un hueso en la **pose de reposo** (bind).
///
/// Es la referencia contra la que se mide la pose actual para deformar la
/// malla de forma rígida: cada pieza se mueve entera con su hueso, sin
/// deformarla por vértice. Si un hueso no tiene entrada aquí se usa su
/// transformación actual, así un proyecto antiguo se abre sin deformarse.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ReposoHueso {
    pub id: IdHueso,
    pub posicion: [f32; 3],
    pub rotacion: [f32; 3],
}

/// Esqueleto del proyecto.
///
/// En H3 se crea automáticamente: una raíz en el origen y un hueso por cada
/// grupo (o por cada forma suelta, para que nada quede sin controlar). El
/// usuario puede renombrar y mover los huesos desde el animador.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RigData {
    #[serde(default)]
    pub huesos: Vec<HuesoData>,
    /// Último id de hueso repartido + 1.
    #[serde(default = "siguiente_id_hueso_por_defecto")]
    pub siguiente_id: IdHueso,
    /// Pose de reposo de cada hueso, usada para la deformación rígida.
    ///
    /// Los huesos que no aparezcan aquí usan su pose actual como reposo, así
    /// que no se deforman. `capturar_reposo` la fija a la pose actual y
    /// `volver_al_reposo` devuelve el esqueleto a ella.
    #[serde(default)]
    pub reposo: Vec<ReposoHueso>,
}

impl Default for RigData {
    fn default() -> Self {
        Self {
            huesos: Vec::new(),
            siguiente_id: 1,
            reposo: Vec::new(),
        }
    }
}

impl RigData {
    /// Crea un rig sencillo a partir de los grupos y las formas del proyecto.
    ///
    /// Hay una raíz en el origen y, colgando de ella, un hueso por grupo. Las
    /// formas que no pertenecen a ningún grupo reciben su propio hueso para
    /// que también se puedan animar. Los huesos se colocan en la posición y
    /// rotación del grupo o la forma, y esa misma pose se guarda como reposo:
    /// el rig nace sin deformar la malla.
    pub fn automatico(formas: &[FormaData], grupos: &[GrupoData]) -> Self {
        use std::collections::HashSet;

        let mut huesos = Vec::new();
        let mut usados = HashSet::new();
        let mut siguiente = 1;

        let raiz_id = siguiente;
        siguiente += 1;
        usados.insert("Raíz".to_string());
        huesos.push(HuesoData {
            id: raiz_id,
            nombre: "Raíz".into(),
            padre: None,
            elemento: None,
            posicion: [0.0; 3],
            rotacion: [0.0; 3],
            largo: 1.0,
        });

        for grupo in grupos {
            let nombre = nombre_hueso_unico(&mut usados, &grupo.nombre, "Grupo");
            huesos.push(HuesoData {
                id: siguiente,
                nombre,
                padre: Some(raiz_id),
                elemento: Some(grupo.id),
                posicion: grupo.posicion,
                rotacion: grupo.rotacion,
                largo: 0.5,
            });
            siguiente += 1;
        }

        for forma in formas {
            if forma.grupo.is_some() {
                continue;
            }
            let nombre = nombre_hueso_unico(&mut usados, &forma.nombre, "Forma");
            huesos.push(HuesoData {
                id: siguiente,
                nombre,
                padre: Some(raiz_id),
                elemento: Some(forma.id),
                posicion: forma.posicion,
                rotacion: forma.rotacion,
                largo: 0.5,
            });
            siguiente += 1;
        }

        let mut rig = Self {
            huesos,
            siguiente_id: siguiente,
            reposo: Vec::new(),
        };
        rig.capturar_reposo();
        rig
    }

    /// Busca un hueso por su id.
    pub fn hueso(&self, id: IdHueso) -> Option<&HuesoData> {
        self.huesos.iter().find(|h| h.id == id)
    }

    /// Busca la pose de reposo de un hueso.
    pub fn reposo_de(&self, id: IdHueso) -> Option<&ReposoHueso> {
        self.reposo.iter().find(|r| r.id == id)
    }

    /// Fija la pose de reposo actual como referencia de la deformación.
    ///
    /// Se usa al crear un rig automático. Un hueso nuevo sobre un padre ya
    /// posado se ajusta en el animador con `reposo_desde_actual`, porque su
    /// reposo tiene que medirse contra el reposo del padre.
    pub fn capturar_reposo(&mut self) {
        self.reposo = self
            .huesos
            .iter()
            .map(|h| ReposoHueso {
                id: h.id,
                posicion: h.posicion,
                rotacion: h.rotacion,
            })
            .collect();
    }

    /// Deja `reposo` coherente con la lista de huesos.
    ///
    /// Quita entradas de huesos que ya no existen y añade las que falten con
    /// la pose actual (sin deformación). Devuelve `true` si cambió algo.
    pub fn asegurar_reposo(&mut self) -> bool {
        let ids: std::collections::HashSet<IdHueso> = self.huesos.iter().map(|h| h.id).collect();
        let antes = self.reposo.len();
        let mut vistos = std::collections::HashSet::new();
        self.reposo
            .retain(|r| ids.contains(&r.id) && vistos.insert(r.id));
        let mut cambiado = self.reposo.len() != antes;
        let faltan: Vec<ReposoHueso> = self
            .huesos
            .iter()
            .filter(|h| !vistos.contains(&h.id))
            .map(|h| ReposoHueso {
                id: h.id,
                posicion: h.posicion,
                rotacion: h.rotacion,
            })
            .collect();
        if !faltan.is_empty() {
            self.reposo.extend(faltan);
            cambiado = true;
        }
        cambiado
    }

    /// Devuelve el esqueleto a la pose de reposo. Devuelve `true` si cambió
    /// alguna transformación.
    pub fn volver_al_reposo(&mut self) -> bool {
        let reposo: std::collections::HashMap<IdHueso, ([f32; 3], [f32; 3])> = self
            .reposo
            .iter()
            .map(|r| (r.id, (r.posicion, r.rotacion)))
            .collect();
        let mut cambiado = false;
        for hueso in &mut self.huesos {
            let Some((posicion, rotacion)) = reposo.get(&hueso.id) else {
                continue;
            };
            if hueso.posicion != *posicion || hueso.rotacion != *rotacion {
                hueso.posicion = *posicion;
                hueso.rotacion = *rotacion;
                cambiado = true;
            }
        }
        cambiado
    }

    /// ¿La pose actual es distinta de la de reposo?
    pub fn pose_distinta_del_reposo(&self) -> bool {
        self.huesos.iter().any(|h| {
            self.reposo_de(h.id)
                .is_some_and(|r| h.posicion != r.posicion || h.rotacion != r.rotacion)
        })
    }

    /// Busca un hueso por su id para editarlo.
    pub fn hueso_mut(&mut self, id: IdHueso) -> Option<&mut HuesoData> {
        self.huesos.iter_mut().find(|h| h.id == id)
    }

    /// Devuelve el siguiente id libre para un hueso nuevo.
    pub fn nuevo_id(&mut self) -> IdHueso {
        let id = self.siguiente_id.max(1);
        self.siguiente_id = id + 1;
        id
    }

    /// Cantidad de huesos que cuelgan de `id` (sin contarlo a él).
    ///
    /// Se usa para dibujar la lista del rig con sangría. Un padre inexistente
    /// o un ciclo se tratan como raíz, así que nunca se cuelga la interfaz.
    pub fn profundidad(&self, id: IdHueso) -> usize {
        let mut profundidad = 0;
        let mut actual = self.hueso(id).and_then(|h| h.padre);
        let mut visitados = std::collections::HashSet::new();
        while let Some(padre) = actual {
            if !visitados.insert(padre) || profundidad > self.huesos.len() {
                break;
            }
            profundidad += 1;
            actual = self.hueso(padre).and_then(|h| h.padre);
        }
        profundidad
    }

    /// Reparte ids únicos a los huesos que no los tengan o estén repetidos.
    ///
    /// Al abrir un proyecto se llama junto a `ProjectData::normalizar_ids`:
    /// un archivo retocado a mano (o un rig creado por una versión anterior)
    /// nunca puede dejar dos huesos con el mismo id. La pose de reposo se
    /// remapea con los ids nuevos y se completan las entradas que falten.
    pub fn normalizar_ids(&mut self) -> bool {
        let maximo = self.huesos.iter().map(|h| h.id).max().unwrap_or(0);
        let mut siguiente = self.siguiente_id.max(maximo.saturating_add(1)).max(1);
        let mut usados = std::collections::HashSet::new();
        let mut cambiado = false;

        // El reposo se asocia por índice de hueso para sobrevivir a un cambio
        // de id (por ejemplo, dos huesos que llegaban con el mismo).
        let reposo_por_indice: Vec<Option<ReposoHueso>> = self
            .huesos
            .iter()
            .map(|h| self.reposo_de(h.id).cloned())
            .collect();

        for hueso in &mut self.huesos {
            if hueso.id != 0 && usados.insert(hueso.id) {
                continue;
            }
            hueso.id = siguiente;
            usados.insert(siguiente);
            siguiente += 1;
            cambiado = true;
        }

        self.reposo = self
            .huesos
            .iter()
            .enumerate()
            .filter_map(|(i, hueso)| {
                reposo_por_indice
                    .get(i)
                    .and_then(|r| r.clone())
                    .map(|mut r| {
                        r.id = hueso.id;
                        r
                    })
            })
            .collect();
        if self.asegurar_reposo() {
            cambiado = true;
        }

        if self.siguiente_id != siguiente {
            self.siguiente_id = siguiente;
            cambiado = true;
        }
        cambiado
    }
}

/// Devuelve un nombre que no esté repetido dentro del rig.
fn nombre_hueso_unico(
    usados: &mut std::collections::HashSet<String>,
    base: &str,
    respaldo: &str,
) -> String {
    let base = base.trim();
    let base = if base.is_empty() { respaldo } else { base };
    if usados.insert(base.to_string()) {
        return base.to_string();
    }
    let mut n = 2;
    loop {
        let candidato = format!("{base} ({n})");
        if usados.insert(candidato.clone()) {
            return candidato;
        }
        n += 1;
    }
}

/// Animación guardada en el proyecto.
///
/// En la versión 8 la lista está vacía; la línea de tiempo y las animaciones
/// prefabricadas llegan en el hito H4. Igual que `RigData`, se guarda ya para
/// que el modelador no descarte lo que añada el animador.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AnimacionData {}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct GrupoData {
    /// Identificador estable dentro del proyecto. `0` significa «sin asignar»;
    /// la app lo asigna al crear el grupo o al migrar un archivo antiguo.
    #[serde(default)]
    pub id: IdElemento,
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
    /// Si es `true`, el grupo es un **plano 2D con capas**.
    ///
    /// Un plano no es una forma aparte: es un grupo cuyos miembros son
    /// polígonos planos (grosor 0) apilados en Z. La pestaña «Planos» lo
    /// gestiona como una unidad (base, capa 1, capa 2…) y el visor lo dibuja
    /// con la ruta normal de formas y grupos.
    #[serde(default)]
    pub es_plano: bool,
}

impl Default for GrupoData {
    fn default() -> Self {
        Self {
            id: 0,
            nombre: "Grupo".into(),
            posicion: [0.0, 0.0, 0.0],
            rotacion: [0.0, 0.0, 0.0],
            escala: [1.0, 1.0, 1.0],
            exportar_como_grupo: true,
            es_plano: false,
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
        | FormaTipo::Plano
        | FormaTipo::Poligono => (vec![], vec![]),
    }
}

pub fn face_count(tipo: FormaTipo) -> usize {
    match tipo {
        FormaTipo::Cilindro => 6,
        FormaTipo::Cono => 5,
        FormaTipo::Esfera | FormaTipo::Capsula | FormaTipo::Plano => 1,
        FormaTipo::PirCuadrada => 5,
        // El cuadrado por defecto tiene 4 aristas: 2 tapas + 4 lados. Para un
        // polígono de verdad manda `FormaData::num_caras()`.
        FormaTipo::Poligono => 6,
        FormaTipo::Cubo | FormaTipo::Cuboide => 6,
    }
}

pub fn crear_pixeles(color: &[u8; 4], tex_size: usize, count: usize) -> Vec<Vec<u8>> {
    (0..count)
        .map(|_| {
            let mut p = vec![0u8; tex_size * tex_size * 4];
            for px in p.as_chunks_mut::<4>().0 {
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
        FormaTipo::Poligono => {
            // La escala se aplica al generar la malla, no al contorno guardado:
            // así el usuario puede agrandarlo o encogerlo sin deformar los
            // puntos base que se editan en el lienzo 2D.
            let escala = forma.poligono_escala.clamp(0.01, 100.0);
            let puntos: Vec<[f32; 2]> = forma
                .poligono_puntos
                .iter()
                .map(|p| [p[0] * escala, p[1] * escala])
                .collect();
            mallas_poligono(&puntos, forma.poligono_profundidad).ok()
        }
        _ => malla_forma(forma).map(|m| vec![m]),
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct FormaData {
    /// Identificador estable dentro del proyecto. `0` significa «sin asignar»;
    /// la app lo asigna al crear la forma o al migrar un archivo antiguo.
    #[serde(default)]
    pub id: IdElemento,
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
    /// Contorno 2D del polígono, en el plano X/Y y en coordenadas locales.
    #[serde(default)]
    pub poligono_puntos: Vec<[f32; 2]>,
    /// Grosor de la extrusión en Z, repartido simétrico alrededor del plano.
    #[serde(default = "profundidad_poligono_por_defecto")]
    pub poligono_profundidad: f32,
    /// Multiplicador uniforme del contorno. 1.0 deja el polígono como se dibujó.
    #[serde(default = "escala_poligono_por_defecto")]
    pub poligono_escala: f32,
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
            id: 0,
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
            poligono_puntos: if tipo == FormaTipo::Poligono {
                contorno_cuadrado_por_defecto()
            } else {
                Vec::new()
            },
            poligono_profundidad: 1.0,
            poligono_escala: 1.0,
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
            | FormaTipo::Plano
            | FormaTipo::Poligono => {}
        }
    }

    /// ¿El polígono no tiene grosor y por tanto es un plano?
    ///
    /// Un plano tiene una sola cara pintable y se ve por los dos lados; un
    /// polígono con grosor tiene tapa frontal, tapa trasera y un lado por
    /// arista.
    pub fn poligono_plano(&self) -> bool {
        self.tipo == FormaTipo::Poligono && self.poligono_profundidad <= 0.0
    }

    /// Cantidad de caras pintables.
    ///
    /// En un polígono depende del contorno: tapa frontal + tapa trasera + un
    /// lado por cada arista, o una sola cara si no tiene grosor. En el resto
    /// de formas es un número fijo.
    pub fn num_caras(&self) -> usize {
        if self.poligono_plano() {
            1
        } else if self.tipo == FormaTipo::Poligono {
            2 + self.poligono_puntos.len()
        } else {
            face_count(self.tipo)
        }
    }

    /// Ajusta las texturas cuando cambia el contorno de un polígono.
    ///
    /// Conserva las caras que ya existían, añade grises para las nuevas y
    /// recorta las que sobran. Así cambiar un vértice no borra lo pintado.
    pub fn refrescar_poligono(&mut self, tex_size: usize) {
        if self.tipo != FormaTipo::Poligono {
            return;
        }
        let caras = self.num_caras().max(1);
        if self.pixeles.len() < caras {
            let faltan = caras - self.pixeles.len();
            self.pixeles
                .extend(crear_pixeles(&[128, 128, 128, 255], tex_size, faltan));
        } else {
            self.pixeles.truncate(caras);
        }
        self.cara_sel = self.cara_sel.min(self.pixeles.len().saturating_sub(1));
    }

    /// Crea un polígono a partir de un contorno ya dibujado.
    ///
    /// El contorno se limpia y se deja en sentido antihorario. La posición de
    /// la forma no se toca: la interfaz decide dónde colocarla.
    pub fn nuevo_poligono(
        puntos: Vec<[f32; 2]>,
        profundidad: f32,
        tex_size: usize,
        nombre: String,
    ) -> Self {
        let mut forma = Self::new(FormaTipo::Poligono, tex_size, nombre);
        forma.poligono_puntos = normalizar_contorno(&puntos);
        forma.poligono_profundidad = profundidad;
        forma.refrescar_poligono(tex_size);
        forma
    }

    /// Separa un contorno de su centro.
    ///
    /// Devuelve `(puntos_relativos, centro)`. Guardando los puntos relativos y
    /// usando el centro como posición, el objeto queda donde el usuario lo
    /// dibujó pero gira sobre su propio centro, no sobre el origen del mundo.
    pub fn contorno_centrado(puntos: &[[f32; 2]]) -> (Vec<[f32; 2]>, [f32; 2]) {
        let limpio = normalizar_contorno(puntos);
        let centro = centro_contorno(&limpio);
        let relativos = limpio
            .iter()
            .map(|p| [p[0] - centro[0], p[1] - centro[1]])
            .collect();
        (relativos, centro)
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

/// Una capa de un plano guardada en la papelera.
///
/// `plano` es el nombre del plano al que pertenecía. Al restaurar se vuelve a
/// enlazar con ese plano si todavía existe; si no, queda como polígono plano
/// suelto (visible en la lista de Formas).
#[derive(Clone, Serialize, Deserialize)]
pub struct CapaPapelera {
    pub forma: FormaData,
    pub plano: String,
    pub eliminada: u64,
}

/// Un plano completo guardado en la papelera: su grupo y todas sus capas.
#[derive(Clone, Serialize, Deserialize)]
pub struct PlanoPapelera {
    pub grupo: GrupoData,
    pub capas: Vec<FormaData>,
    pub eliminado: u64,
}

/// Algo que el usuario borró y todavía se puede recuperar.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "tipo")]
pub enum ElementoPapelera {
    Forma(FormaPapelera),
    Grupo(GrupoPapelera),
    Capa(CapaPapelera),
    Plano(PlanoPapelera),
}

impl ElementoPapelera {
    /// Momento en que se borró, en segundos Unix.
    pub fn eliminado(&self) -> u64 {
        match self {
            ElementoPapelera::Forma(f) => f.eliminada,
            ElementoPapelera::Grupo(g) => g.eliminado,
            ElementoPapelera::Capa(c) => c.eliminada,
            ElementoPapelera::Plano(p) => p.eliminado,
        }
    }

    /// Nombre visible para la interfaz.
    pub fn nombre(&self) -> &str {
        match self {
            ElementoPapelera::Forma(f) => &f.forma.nombre,
            ElementoPapelera::Grupo(g) => &g.grupo.nombre,
            ElementoPapelera::Capa(c) => &c.forma.nombre,
            ElementoPapelera::Plano(p) => &p.grupo.nombre,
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
            FormaTipo::Poligono,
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
                for tri in indices.as_chunks::<3>().0 {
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
            for px in cara.as_chunks::<4>().0 {
                assert_eq!(*px, [10, 20, 30, 255]);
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

    #[test]
    fn el_poligono_ajusta_sus_caras_al_contorno() {
        let mut f = FormaData::new(FormaTipo::Poligono, 8, "polígono".into());
        assert_eq!(f.poligono_puntos.len(), 4);
        assert_eq!(f.num_caras(), 6);
        assert_eq!(f.pixeles.len(), 6);

        // Una L de 6 vértices tiene 2 tapas + 6 lados = 8 caras.
        f.poligono_puntos = vec![
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ];
        f.refrescar_poligono(8);
        assert_eq!(f.num_caras(), 8);
        assert_eq!(f.pixeles.len(), 8);

        // Al volver a un cuadrado sobran texturas y se recortan.
        f.poligono_puntos = contorno_cuadrado_por_defecto();
        f.refrescar_poligono(8);
        assert_eq!(f.pixeles.len(), 6);
        assert!(f.cara_sel < f.pixeles.len());
    }

    #[test]
    fn el_poligono_sin_grosor_tiene_una_sola_cara() {
        let mut f =
            FormaData::nuevo_poligono(contorno_cuadrado_por_defecto(), 0.0, 8, "plano".into());
        assert!(f.poligono_plano());
        assert_eq!(f.num_caras(), 1);
        assert_eq!(f.pixeles.len(), 1);
        assert_eq!(mallas_forma(&f).unwrap().len(), 1);

        // Al darle grosor vuelven las 2 tapas y los 4 lados.
        f.poligono_profundidad = 1.0;
        f.refrescar_poligono(8);
        assert!(!f.poligono_plano());
        assert_eq!(f.pixeles.len(), 6);
        assert_eq!(mallas_forma(&f).unwrap().len(), 6);

        // Y al quitarlo otra vez se queda solo la cara del plano.
        f.poligono_profundidad = 0.0;
        f.refrescar_poligono(8);
        assert_eq!(f.pixeles.len(), 1);
        assert_eq!(f.cara_sel, 0);
    }

    #[test]
    fn un_grupo_nuevo_no_es_un_plano() {
        // Los grupos normales siguen siendo grupos: solo la pestaña Planos
        // marca `es_plano` al crear uno.
        assert!(!GrupoData::new().es_plano);
        assert!(GrupoData::new().exportar_como_grupo);
    }

    #[test]
    fn la_papelera_reconoce_capas_y_planos() {
        let grupo = GrupoData {
            nombre: "Plano 1".into(),
            es_plano: true,
            ..GrupoData::default()
        };
        let capa =
            FormaData::nuevo_poligono(contorno_cuadrado_por_defecto(), 0.0, 8, "Base".into());
        let capa_en_papelera = ElementoPapelera::Capa(CapaPapelera {
            forma: capa.clone(),
            plano: grupo.nombre.clone(),
            eliminada: 10,
        });
        let plano_en_papelera = ElementoPapelera::Plano(PlanoPapelera {
            grupo,
            capas: vec![capa],
            eliminado: 20,
        });

        assert_eq!(capa_en_papelera.nombre(), "Base");
        assert_eq!(capa_en_papelera.eliminado(), 10);
        assert_eq!(plano_en_papelera.nombre(), "Plano 1");
        assert_eq!(plano_en_papelera.eliminado(), 20);
    }

    #[test]
    fn la_escala_del_poligono_agranda_la_malla() {
        let mut f = FormaData::new(FormaTipo::Poligono, 8, "polígono".into());
        f.poligono_escala = 2.0;
        let mallas = mallas_forma(&f).expect("malla del polígono");
        let max_x = mallas[0]
            .pos
            .iter()
            .map(|p| p[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!((max_x - 1.0).abs() < 1e-6, "el cuadrado 1×1 pasa a 2×2");
        // El contorno guardado no se toca: la escala es solo de dibujo.
        assert_eq!(
            f.poligono_puntos,
            contorno_cuadrado_por_defecto(),
            "los puntos base se conservan"
        );
    }

    #[test]
    fn el_poligono_conserva_lo_pintado_al_agregar_una_cara() {
        let mut f = FormaData::new(FormaTipo::Poligono, 8, "polígono".into());
        f.pixeles[0][0] = 77;
        f.poligono_puntos.push([2.0, 0.0]);
        f.refrescar_poligono(8);
        assert_eq!(f.pixeles[0][0], 77);
        assert_eq!(f.pixeles.len(), 7);
    }

    #[test]
    fn el_contorno_centrado_deja_el_centro_en_el_origen() {
        let puntos = vec![[2.0, 3.0], [4.0, 3.0], [4.0, 5.0], [2.0, 5.0]];
        let (relativos, centro) = FormaData::contorno_centrado(&puntos);
        assert_eq!(centro, [3.0, 4.0]);
        let centro_relativo = centro_contorno(&relativos);
        assert!(centro_relativo[0].abs() < 1e-6);
        assert!(centro_relativo[1].abs() < 1e-6);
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

    #[test]
    fn el_rig_automatico_cuelga_un_hueso_de_cada_grupo_y_forma_suelta() {
        let mut grupo = GrupoData::new();
        grupo.id = 10;
        grupo.nombre = "Torso".into();
        grupo.posicion = [0.0, 1.0, 0.0];

        let mut dentro = FormaData::new(FormaTipo::Cubo, 8, "Dentro".into());
        dentro.id = 11;
        dentro.grupo = Some(0);

        let mut suelta = FormaData::new(FormaTipo::Cubo, 8, "Suelta".into());
        suelta.id = 12;
        suelta.posicion = [2.0, 0.0, 0.0];

        let rig = RigData::automatico(&[dentro, suelta], &[grupo]);

        assert_eq!(rig.huesos.len(), 3, "raíz + grupo + forma suelta");
        assert_eq!(rig.huesos[0].padre, None);
        assert_eq!(rig.huesos[0].elemento, None);
        assert_eq!(rig.huesos[1].elemento, Some(10));
        assert_eq!(rig.huesos[1].posicion, [0.0, 1.0, 0.0]);
        assert_eq!(rig.huesos[2].elemento, Some(12));
        assert_eq!(rig.huesos[2].padre, Some(rig.huesos[0].id));
        assert_eq!(rig.siguiente_id, 4);
        assert!(rig.huesos.iter().all(|h| h.id != 0));
        assert!(
            rig.huesos
                .iter()
                .all(|h| h.padre.is_none_or(|p| rig.hueso(p).is_some())),
            "todos los padres existen"
        );
        // El rig automático nace sin deformación: su reposo es la pose actual.
        assert_eq!(rig.reposo.len(), rig.huesos.len());
        assert!(rig.huesos.iter().all(|h| rig.reposo_de(h.id).is_some()));
        assert!(!rig.pose_distinta_del_reposo());
    }

    #[test]
    fn volver_al_reposo_restaura_la_pose() {
        let mut grupo = GrupoData::new();
        grupo.id = 10;
        grupo.posicion = [0.0, 1.0, 0.0];
        let rig = RigData::automatico(&[], &[grupo]);
        let mut rig = rig;
        let id = rig.huesos[1].id;

        rig.huesos[1].posicion = [3.0, 4.0, 5.0];
        rig.huesos[1].rotacion = [0.5, 0.0, 0.0];
        assert!(rig.pose_distinta_del_reposo());
        assert!(rig.volver_al_reposo());
        assert_eq!(rig.huesos[1].posicion, [0.0, 1.0, 0.0]);
        assert_eq!(rig.huesos[1].rotacion, [0.0; 3]);
        assert!(!rig.pose_distinta_del_reposo());
        assert_eq!(rig.huesos[1].id, id);
    }

    #[test]
    fn asegurar_reposo_quita_huerfanos_y_completa_los_que_faltan() {
        let mut rig = RigData {
            siguiente_id: 3,
            huesos: vec![HuesoData {
                id: 2,
                posicion: [1.0, 2.0, 3.0],
                ..Default::default()
            }],
            reposo: vec![ReposoHueso {
                id: 99,
                posicion: [9.0; 3],
                rotacion: [9.0; 3],
            }],
        };
        assert!(rig.asegurar_reposo());
        assert_eq!(rig.reposo.len(), 1);
        assert_eq!(rig.reposo[0].id, 2);
        assert_eq!(rig.reposo[0].posicion, [1.0, 2.0, 3.0]);
        // Una segunda pasada no cambia nada.
        assert!(!rig.asegurar_reposo());
    }

    #[test]
    fn los_nombres_de_hueso_no_se_repiten() {
        let mut grupo = GrupoData::new();
        grupo.id = 1;
        grupo.nombre = "Brazo".into();
        let mut forma = FormaData::new(FormaTipo::Cubo, 8, "Brazo".into());
        forma.id = 2;
        let rig = RigData::automatico(&[forma], &[grupo]);
        let nombres: std::collections::HashSet<_> =
            rig.huesos.iter().map(|h| h.nombre.clone()).collect();
        assert_eq!(nombres.len(), rig.huesos.len());
    }

    #[test]
    fn normalizar_el_rig_reparte_ids_unicos() {
        let mut rig = RigData {
            siguiente_id: 0,
            huesos: vec![
                HuesoData {
                    id: 0,
                    ..Default::default()
                },
                HuesoData {
                    id: 5,
                    ..Default::default()
                },
                HuesoData {
                    id: 5,
                    ..Default::default()
                },
            ],
            reposo: Vec::new(),
        };
        assert!(rig.normalizar_ids());
        let ids: std::collections::HashSet<_> = rig.huesos.iter().map(|h| h.id).collect();
        assert_eq!(ids.len(), 3);
        assert!(rig.huesos.iter().all(|h| h.id != 0));
        assert_eq!(rig.siguiente_id, 8);
    }

    #[test]
    fn normalizar_el_rig_remap_la_pose_de_reposo() {
        let mut rig = RigData {
            siguiente_id: 1,
            huesos: vec![HuesoData {
                id: 0,
                posicion: [1.0, 0.0, 0.0],
                ..Default::default()
            }],
            reposo: vec![ReposoHueso {
                id: 0,
                posicion: [2.0, 0.0, 0.0],
                rotacion: [0.0; 3],
            }],
        };
        rig.normalizar_ids();
        let id = rig.huesos[0].id;
        assert_ne!(id, 0);
        assert_eq!(rig.reposo_de(id).map(|r| r.posicion), Some([2.0, 0.0, 0.0]));
    }
}
