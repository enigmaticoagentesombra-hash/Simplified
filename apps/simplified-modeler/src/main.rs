//! Simplified 3D — modelador y pintor de assets 3D simples.
//!
//! La aplicación vive en este archivo. Las piezas reutilizables están fuera:
//! - `simplified-core`: formas, grupos y materiales (el modelo de datos).
//! - `simplified-geometry`: generadores de mallas por procedimiento.
//! - `simplified-io`: leer y escribir proyectos `.glb`.
//! - `simplified-materials`: shader PBR del visor.
//! - `simplified-render`: texturas, mallas, grupos y cielo del visor.
//!
//! Para orientarse, el orden es:
//!
//! 1. **Estado compartido**: `SharedState` (estado de la app) y guardado.
//! 2. **Interfaz**: `UiApp` (eframe/egui) y traducciones.
//! 3. **Visor 3D**: el renderer de `simplified-render` dibuja dentro de la
//!    misma ventana de egui; la cámara y los atajos viven en `UiApp`.
//! 4. **Tests**.
//!
//! Todo corre en el hilo principal: no hay una segunda ventana nativa ni un
//! hilo de render aparte. El estado compartido sigue detrás de `Arc<Mutex<_>>`
//! porque el callback de dibujo de egui lo necesita.

use simplified_core::{
    CapaPapelera, ElementoPapelera, ErrorContorno, FormaData, FormaPapelera, FormaTipo, GrupoData,
    GrupoPapelera, MaterialTipo, PlanoPapelera, ahora_unix, contorno_valido, limpiar_papelera,
    normalizar_contorno, redimensionar_pixeles,
};
use simplified_io::{
    Ajustes, ProjectData, VERSION_PROYECTO, cargar_ajustes, copia_de_seguridad, exportar_glb,
    guardar_ajustes, importar_glb, sanitize_filename,
};
use simplified_render::{CamaraOrbital, Escena, RaizEscena, Renderer};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

struct SharedState {
    formas: Vec<FormaData>,
    forma_activa: usize,
    color: [u8; 4],
    tam_pincel: usize,
    dirty: bool,
    mensaje: String,
    tex_size: usize,
    res_dirty: bool,
    paleta: [[u8; 4]; 8],
    fill_color: [u8; 4],
    project_name: String,
    project_path: Option<PathBuf>,
    shape_dirty: bool,
    grupos: Vec<GrupoData>,
    /// Formas y grupos borrados que aún se pueden recuperar durante 48 h.
    papelera: Vec<ElementoPapelera>,
    /// El proyecto se abrió de una versión antigua y todavía no se ha
    /// sobrescrito con el formato nuevo. La primera vez que se guarde se
    /// creará una copia `.glb.bak` del original.
    migrado_sin_convertir: bool,
}

impl SharedState {
    fn new(tex_size: usize, paleta: [[u8; 4]; 8]) -> Self {
        let forma = FormaData::new(FormaTipo::Cubo, tex_size, "Forma 1".into());
        Self {
            formas: vec![forma],
            forma_activa: 0,
            color: [0, 0, 0, 255],
            tam_pincel: 1,
            dirty: true,
            mensaje: String::new(),
            tex_size,
            res_dirty: false,
            paleta,
            fill_color: [128, 128, 128, 255],
            project_name: String::from("mi_proyecto"),
            project_path: None,
            shape_dirty: true,
            grupos: Vec::new(),
            papelera: Vec::new(),
            migrado_sin_convertir: false,
        }
    }

    /// Empaqueta el estado actual en el formato que se guarda en el `.glb`.
    fn a_proyecto(&self) -> ProjectData {
        ProjectData {
            formas: self.formas.clone(),
            forma_activa: self.forma_activa,
            tex_size: self.tex_size,
            paleta: self.paleta,
            fill_color: self.fill_color,
            grupos: self.grupos.clone(),
            papelera: self.papelera.clone(),
            version_proyecto: VERSION_PROYECTO,
            migrado_desde: None,
        }
    }

    fn forma(&self) -> &FormaData {
        &self.formas[self.forma_activa]
    }

    /// Avisa de que los píxeles de la forma activa cambiaron.
    ///
    /// Sube su `revision` para que el visor sepa que la textura de la GPU se
    /// quedó atrás, y marca el proyecto como modificado para el autoguardado.
    fn marcar_pixeles(&mut self) {
        self.dirty = true;
        let a = self.forma_activa;
        if let Some(f) = self.formas.get_mut(a) {
            f.revision = f.revision.wrapping_add(1);
        }
    }

    /// Huella barata del documento editable para saber si cambió.
    ///
    /// No recorre los píxeles: para eso está `FormaData::revision`, que sube
    /// cada vez que se pintan. El resto de campos sí se resume aquí.
    fn huella(&self) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};

        fn f32s(v: &[f32], h: &mut impl Hasher) {
            for x in v {
                x.to_bits().hash(h);
            }
        }

        let mut h = DefaultHasher::new();
        self.tex_size.hash(&mut h);
        self.paleta.hash(&mut h);
        self.fill_color.hash(&mut h);
        self.formas.len().hash(&mut h);
        for f in &self.formas {
            f.nombre.hash(&mut h);
            (f.tipo as u8).hash(&mut h);
            f32s(&f.posicion, &mut h);
            f32s(&f.rotacion, &mut h);
            f32s(
                &[
                    f.cubo_escala,
                    f.cuboide_ancho,
                    f.cuboide_alto,
                    f.cuboide_profundo,
                    f.esfera_radio,
                    f.cilindro_radio,
                    f.cilindro_alto,
                    f.cono_radio,
                    f.cono_alto,
                    f.capsula_ancho,
                    f.capsula_alto,
                    f.plano_ancho,
                    f.plano_alto,
                    f.pyramid_scale,
                    f.transparencia,
                ],
                &mut h,
            );
            f.segmentos.hash(&mut h);
            for p in &f.poligono_puntos {
                f32s(p, &mut h);
            }
            f.poligono_profundidad.to_bits().hash(&mut h);
            f.poligono_escala.to_bits().hash(&mut h);
            for v in &f.shape_vertices {
                f32s(v, &mut h);
            }
            f.shape_faces.hash(&mut h);
            f.pixeles.len().hash(&mut h);
            for cara in &f.pixeles {
                cara.len().hash(&mut h);
            }
            (f.material as u8).hash(&mut h);
            f.bloqueada.hash(&mut h);
            f.oculta.hash(&mut h);
            f.grupo.hash(&mut h);
            f.revision.hash(&mut h);
        }
        self.grupos.len().hash(&mut h);
        for g in &self.grupos {
            g.nombre.hash(&mut h);
            f32s(&g.posicion, &mut h);
            f32s(&g.rotacion, &mut h);
            f32s(&g.escala, &mut h);
            g.exportar_como_grupo.hash(&mut h);
            g.es_plano.hash(&mut h);
        }
        // La papelera también forma parte del documento: borrar o restaurar
        // debe crear un paso de deshacer.
        self.papelera.len().hash(&mut h);
        for e in &self.papelera {
            e.nombre().hash(&mut h);
            e.eliminado().hash(&mut h);
        }
        h.finish()
    }

    fn crear_grupo(&mut self) -> usize {
        let n = self.grupos.len() + 1;
        let mut g = GrupoData::new();
        g.nombre = format!("Grupo {}", n);
        self.grupos.push(g);
        self.grupos.len() - 1
    }

    fn borrar_grupo(&mut self, idx: usize) {
        if idx >= self.grupos.len() {
            return;
        }
        self.grupos.remove(idx);
        for f in self.formas.iter_mut() {
            f.grupo = match f.grupo {
                Some(g) if g == idx => None,
                Some(g) if g > idx => Some(g - 1),
                other => other,
            };
        }
    }

    fn asignar_grupo(&mut self, forma_idx: usize, grupo: Option<usize>) {
        if let Some(f) = self.formas.get_mut(forma_idx) {
            f.grupo = grupo;
        }
    }

    /// ¿El grupo `idx` es un plano 2D con capas?
    fn es_plano(&self, idx: usize) -> bool {
        self.grupos.get(idx).is_some_and(|g| g.es_plano)
    }

    /// Si la forma `i` es una capa, devuelve el índice de su plano.
    fn plano_de_forma(&self, i: usize) -> Option<usize> {
        self.formas
            .get(i)
            .and_then(|f| f.grupo)
            .filter(|&g| self.es_plano(g))
    }

    /// Crea un plano vacío (sin capas todavía) y devuelve su índice.
    fn crear_plano(&mut self) -> usize {
        let n = self.grupos.iter().filter(|g| g.es_plano).count() + 1;
        let mut grupo = GrupoData::new();
        grupo.nombre = format!("Plano {}", n);
        grupo.es_plano = true;
        self.grupos.push(grupo);
        self.grupos.len() - 1
    }

    /// Z local que le toca a la próxima capa: encima de la última.
    fn siguiente_z_capa(&self, g: usize) -> f32 {
        let max = self
            .formas
            .iter()
            .filter(|f| f.grupo == Some(g))
            .map(|f| f.posicion[2])
            .fold(f32::NEG_INFINITY, f32::max);
        if max.is_finite() {
            max + self.paso_capa(g)
        } else {
            0.0
        }
    }

    /// Separación en Z local entre dos capas del plano `g`.
    ///
    /// Se divide por la escala Z del plano para que la separación en el mundo
    /// siga siendo `PASO_CAPA`: si el plano se encoge, las capas se separan más
    /// en local y no se solapan; si se agranda, se acercan en local sin
    /// amontonarse en el mundo. Así el visor no parpadea (*z-fighting*).
    fn paso_capa(&self, g: usize) -> f32 {
        let escala_z = self
            .grupos
            .get(g)
            .map(|grupo| grupo.escala[2].abs())
            .unwrap_or(1.0)
            .max(0.01);
        PASO_CAPA / escala_z
    }

    /// Índices de las capas de un plano, de abajo (fondo) a arriba (frente).
    ///
    /// El orden visual lo marca la Z local: no se reordena el vector de formas
    /// porque los grupos guardan índices y se romperían todas las referencias.
    fn capas_ordenadas(&self, g: usize) -> Vec<usize> {
        let mut capas: Vec<usize> = self
            .formas
            .iter()
            .enumerate()
            .filter(|(_, f)| f.grupo == Some(g))
            .map(|(i, _)| i)
            .collect();
        // `sort_by` es estable: con la misma Z se respeta el orden de creación.
        capas.sort_by(|&a, &b| {
            self.formas[a].posicion[2]
                .partial_cmp(&self.formas[b].posicion[2])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        capas
    }

    /// Vuelve a repartir las capas del plano `g` con una separación uniforme.
    ///
    /// Se llama al añadir, borrar, restaurar, duplicar o mover capas. Conserva
    /// el orden actual (el de la Z) y deja la capa del fondo en Z = 0.
    fn reapilar_capas(&mut self, g: usize) {
        let capas = self.capas_ordenadas(g);
        let paso = self.paso_capa(g);
        for (orden, &i) in capas.iter().enumerate() {
            let z = orden as f32 * paso;
            if (self.formas[i].posicion[2] - z).abs() > 1e-6 {
                self.formas[i].posicion[2] = z;
            }
        }
        self.dirty = true;
    }

    /// Sube o baja una capa dentro de su plano.
    ///
    /// `hacia_arriba` la acerca al frente (más Z) y `false` la manda al fondo.
    /// Devuelve `false` si ya estaba en el extremo.
    fn mover_capa(&mut self, i: usize, hacia_arriba: bool) -> bool {
        let Some(g) = self.plano_de_forma(i) else {
            return false;
        };
        let mut capas = self.capas_ordenadas(g);
        let Some(pos) = capas.iter().position(|&capa| capa == i) else {
            return false;
        };
        let destino = if hacia_arriba {
            if pos + 1 >= capas.len() {
                return false;
            }
            pos + 1
        } else {
            if pos == 0 {
                return false;
            }
            pos - 1
        };
        capas.swap(pos, destino);
        let paso = self.paso_capa(g);
        for (orden, &capa) in capas.iter().enumerate() {
            self.formas[capa].posicion[2] = orden as f32 * paso;
        }
        self.shape_dirty = true;
        self.dirty = true;
        true
    }

    /// Muestra u oculta una capa sin borrarla. El visor ya respeta `oculta`.
    fn alternar_oculta(&mut self, i: usize) -> bool {
        let Some(forma) = self.formas.get_mut(i) else {
            return false;
        };
        forma.oculta = !forma.oculta;
        self.shape_dirty = true;
        self.dirty = true;
        true
    }

    /// Rellena todas las caras de una forma con un color (lo que hace el
    /// botón «Rellenar» de las capas). Sube la revisión para que el visor y el
    /// historial se enteren.
    fn rellenar_forma(&mut self, i: usize, color: [u8; 4]) -> bool {
        let Some(forma) = self.formas.get_mut(i) else {
            return false;
        };
        for cara in &mut forma.pixeles {
            for px in cara.as_chunks_mut::<4>().0 {
                px.copy_from_slice(&color);
            }
        }
        forma.revision = forma.revision.wrapping_add(1);
        self.shape_dirty = true;
        self.dirty = true;
        true
    }

    /// Mueve una capa a la papelera sin destruirla.
    ///
    /// Se conserva al menos una forma en la escena, porque la app necesita
    /// siempre una forma activa para pintar.
    fn mover_capa_a_papelera(&mut self, idx: usize) -> bool {
        if idx >= self.formas.len() || self.formas.len() <= 1 {
            return false;
        }
        let forma = self.formas.remove(idx);
        let plano_idx = forma.grupo.filter(|&g| self.es_plano(g));
        let plano = forma
            .grupo
            .and_then(|g| self.grupos.get(g))
            .map(|g| g.nombre.clone())
            .unwrap_or_default();
        self.papelera.push(ElementoPapelera::Capa(CapaPapelera {
            forma,
            plano,
            eliminada: ahora_unix(),
        }));

        if idx < self.forma_activa {
            self.forma_activa -= 1;
        } else if idx == self.forma_activa {
            self.forma_activa = self.forma_activa.min(self.formas.len().saturating_sub(1));
        }
        if let Some(g) = plano_idx {
            // Al quitar una capa intermedia las de arriba bajan para que no
            // queden huecos ni se junten dos en la misma Z.
            self.reapilar_capas(g);
        }
        self.shape_dirty = true;
        self.dirty = true;
        true
    }

    /// Mueve un plano entero (grupo y capas) a la papelera.
    ///
    /// Devuelve `false` si al quitarlo la escena se quedaría vacía, porque la
    /// app no sabe dibujar un proyecto sin ninguna forma.
    fn mover_plano_a_papelera(&mut self, g: usize) -> bool {
        if !self.es_plano(g) {
            return false;
        }
        let indices: Vec<usize> = self
            .formas
            .iter()
            .enumerate()
            .filter(|(_, f)| f.grupo == Some(g))
            .map(|(i, _)| i)
            .collect();
        if self.formas.len() <= indices.len() {
            return false;
        }

        let grupo = self.grupos[g].clone();
        let mut capas = Vec::new();
        for i in indices.into_iter().rev() {
            capas.push(self.formas.remove(i));
        }
        capas.reverse();
        self.borrar_grupo(g);
        self.papelera.push(ElementoPapelera::Plano(PlanoPapelera {
            grupo,
            capas,
            eliminado: ahora_unix(),
        }));
        if self.forma_activa >= self.formas.len() {
            self.forma_activa = self.formas.len().saturating_sub(1);
        }
        self.shape_dirty = true;
        self.dirty = true;
        true
    }

    /// Mueve una forma a la papelera (no la destruye). Se conserva al menos
    /// una forma en la escena, porque la app siempre necesita una activa.
    fn mover_forma_a_papelera(&mut self, idx: usize) {
        if idx >= self.formas.len() || self.formas.len() <= 1 {
            return;
        }
        let forma = self.formas.remove(idx);
        self.papelera.push(ElementoPapelera::Forma(FormaPapelera {
            forma,
            eliminada: ahora_unix(),
        }));

        if idx < self.forma_activa {
            self.forma_activa -= 1;
        } else if idx == self.forma_activa {
            self.forma_activa = self.forma_activa.min(self.formas.len().saturating_sub(1));
        }
        self.shape_dirty = true;
        self.dirty = true;
    }

    /// Mueve un grupo a la papelera. Las formas que contenía siguen en la
    /// escena, pero quedan sin grupo; al restaurar se vuelven a enlazar por
    /// nombre.
    fn mover_grupo_a_papelera(&mut self, idx: usize) {
        if idx >= self.grupos.len() {
            return;
        }
        let grupo = self.grupos[idx].clone();
        let miembros = self
            .formas
            .iter()
            .filter(|f| f.grupo == Some(idx))
            .map(|f| f.nombre.clone())
            .collect();
        self.borrar_grupo(idx);
        self.papelera.push(ElementoPapelera::Grupo(GrupoPapelera {
            grupo,
            miembros,
            eliminado: ahora_unix(),
        }));
        self.shape_dirty = true;
        self.dirty = true;
    }

    /// Borra de verdad lo que ya cumplió 48 horas en la papelera.
    fn limpiar_papelera(&mut self) -> usize {
        limpiar_papelera(&mut self.papelera, ahora_unix())
    }
}

/// Carpeta donde se guardan los proyectos: `simplified_proyectos`, en la raíz
/// del repositorio.
///
/// `env!("CARGO_MANIFEST_DIR")` se resuelve al compilar y deja escrita la ruta
/// del crate (`apps/simplified-modeler`). Subiendo dos niveles (`../..`) se
/// llega a la raíz del workspace, donde vive la carpeta de proyectos.
fn proyectos_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("simplified_proyectos")
}

/// "Ocultar" es solo una ayuda temporal mientras se edita: nunca se guarda.
/// Al guardar (o al abrir un proyecto) todas las formas vuelven a verse.
fn hacer_visible_todo(state: &mut SharedState) {
    for forma in &mut state.formas {
        forma.oculta = false;
    }
}

/// Copia del proyecto lista para guardar: las formas ocultas se exportan
/// visibles, pero **sin** tocar el estado vivo. Así guardar no ensucia el
/// historial de deshacer ni cambia lo que el usuario está viendo.
fn proyecto_para_guardar(state: &SharedState) -> ProjectData {
    let mut proyecto = state.a_proyecto();
    for forma in &mut proyecto.formas {
        forma.oculta = false;
    }
    // Lo caducado no llega al archivo aunque la app lleve mucho tiempo abierta.
    limpiar_papelera(&mut proyecto.papelera, ahora_unix());
    proyecto
}

/// Pasa un punto del mundo a coordenadas locales del plano `g`.
///
/// El lienzo de Planos trabaja en coordenadas del mundo, pero las capas se
/// guardan relativas a su grupo (el visor aplica `grupo * forma`). Se deshace
/// la traslación, la rotación en Z y la escala X/Y del plano. Las rotaciones
/// en X/Y no se representan en el lienzo 2D.
fn plano_a_local(g: &GrupoData, p: [f32; 2]) -> [f32; 2] {
    let dx = p[0] - g.posicion[0];
    let dy = p[1] - g.posicion[1];
    let (s, c) = (-g.rotacion[2]).sin_cos();
    let rx = dx * c - dy * s;
    let ry = dx * s + dy * c;
    [
        rx / g.escala[0].abs().max(0.001),
        ry / g.escala[1].abs().max(0.001),
    ]
}

/// Pasa un punto local del plano `g` a coordenadas del mundo (lo contrario de
/// `plano_a_local`).
fn plano_a_mundo(g: &GrupoData, p: [f32; 2]) -> [f32; 2] {
    let x = p[0] * g.escala[0];
    let y = p[1] * g.escala[1];
    let (s, c) = g.rotacion[2].sin_cos();
    [g.posicion[0] + x * c - y * s, g.posicion[1] + x * s + y * c]
}

/// Guarda el proyecto en `path`.
///
/// Si el proyecto se abrió de una versión antigua, antes de sobrescribirlo
/// crea una copia `<archivo>.bak` (solo la primera vez). Así el archivo
/// original queda a salvo aunque la migración no sea perfecta.
fn guardar_proyecto(state: &mut SharedState, path: &Path) -> Result<String, String> {
    if state.migrado_sin_convertir {
        copia_de_seguridad(path)?;
        state.migrado_sin_convertir = false;
    }
    exportar_glb(&proyecto_para_guardar(state), path)
}

fn aplicar_proyecto(state: &mut SharedState, data: ProjectData, nombre: String, path: PathBuf) {
    let migrado = data.migrado_desde.is_some();
    state.formas = data.formas;
    state.forma_activa = data.forma_activa.min(state.formas.len().saturating_sub(1));
    state.tex_size = data.tex_size;
    state.paleta = data.paleta;
    state.fill_color = data.fill_color;
    state.grupos = data.grupos;
    state.papelera = data.papelera;
    state.limpiar_papelera();
    state.project_name = nombre;
    state.project_path = Some(path);
    state.shape_dirty = true;
    state.res_dirty = true;
    state.migrado_sin_convertir = migrado;
    // Abrir no es editar: no marcamos `dirty` para que el autoguardado no
    // reescriba el archivo recién abierto sin que el usuario toque nada. La
    // escena se reconstruye igual porque `shape_dirty` y `res_dirty` siguen
    // activos.
    state.dirty = false;
    // Un proyecto se abre siempre con todo visible, aunque el archivo guardado
    // tuviera formas ocultas.
    hacer_visible_todo(state);
}

/// Saca un elemento de la papelera y lo devuelve a la escena.
///
/// Una forma restaurada se añade al final y sin grupo (los índices de grupo
/// pueden haber cambiado). Un grupo se recrea al final y se vuelven a enlazar
/// las formas cuyo nombre coincide con el que tenían al borrarlo.
fn restaurar_de_papelera(state: &mut SharedState, idx: usize) {
    if idx >= state.papelera.len() {
        return;
    }
    match state.papelera.remove(idx) {
        ElementoPapelera::Forma(p) => {
            let mut forma = p.forma;
            forma.grupo = None;
            state.formas.push(forma);
            state.forma_activa = state.formas.len() - 1;
        }
        ElementoPapelera::Grupo(p) => {
            let grupo_idx = state.grupos.len();
            for forma in &mut state.formas {
                // Solo se enlazan formas sin grupo, para no robarle miembros
                // a otro grupo que se llamara igual.
                if forma.grupo.is_none() && p.miembros.iter().any(|nombre| nombre == &forma.nombre)
                {
                    forma.grupo = Some(grupo_idx);
                }
            }
            state.grupos.push(p.grupo);
        }
        ElementoPapelera::Capa(p) => {
            // La capa vuelve a su plano si todavía existe (se busca por
            // nombre, porque los índices pueden haber cambiado); si no, queda
            // como polígono plano suelto.
            let mut forma = p.forma;
            forma.grupo = state
                .grupos
                .iter()
                .position(|g| g.es_plano && g.nombre == p.plano);
            let plano_idx = forma.grupo;
            state.formas.push(forma);
            state.forma_activa = state.formas.len() - 1;
            if let Some(g) = plano_idx {
                // Puede volver con una Z ya ocupada: se reparte de nuevo.
                state.reapilar_capas(g);
            }
        }
        ElementoPapelera::Plano(p) => {
            let grupo_idx = state.grupos.len();
            let primera = state.formas.len();
            for mut capa in p.capas {
                capa.grupo = Some(grupo_idx);
                state.formas.push(capa);
            }
            state.grupos.push(p.grupo);
            state.reapilar_capas(grupo_idx);
            if state.formas.len() > primera {
                state.forma_activa = primera;
            }
        }
    }
    state.shape_dirty = true;
    state.dirty = true;
}

/// Carga en `state` un proyecto ya leído y devuelve el mensaje para mostrar.
///
/// Se usa tanto al elegir un proyecto de la lista como desde el diálogo de
/// archivos, para que ambos caminos se comporten igual.
fn cargar_proyecto(state: &mut SharedState, data: ProjectData, path: &Path) -> String {
    let migrado = data.migrado_desde.is_some();
    let nombre = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("proyecto")
        .to_string();
    let mensaje = if migrado {
        format!(
            "Proyecto cargado y migrado: {}. Antes de sobrescribirlo se guardará una copia .bak.",
            path.display()
        )
    } else {
        format!("Proyecto cargado: {}", path.display())
    };
    aplicar_proyecto(state, data, nombre, path.to_path_buf());
    mensaje
}

/// Archivo donde viven las preferencias de la app (`ajustes.json`), junto a
/// los proyectos.
fn ajustes_path() -> PathBuf {
    proyectos_dir().join("ajustes.json")
}

fn listar_proyectos() -> Vec<String> {
    let dir = proyectos_dir();
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut nombres = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e == "glb")
                && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
            {
                nombres.push(stem.to_string());
            }
        }
    }
    nombres.sort();
    nombres
}

fn main() {
    let paleta_ini: [[u8; 4]; 8] = [
        [0, 0, 0, 255],
        [255, 0, 0, 255],
        [0, 200, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 0, 255],
        [255, 0, 255, 255],
        [0, 200, 200, 255],
        [255, 255, 255, 255],
    ];

    let state = Arc::new(Mutex::new(SharedState::new(8, paleta_ini)));

    let app = UiApp {
        state,
        show_color_picker: false,
        picker_color: [0, 0, 0],
        custom_colors: Vec::new(),
        tab: 0,
        subtab: 0,
        grupo_activo: 0,
        autosave_pend: false,
        autosave_start: 0.0,
        autosave_activo: false,
        editing_paleta: None,
        show_fill_picker: false,
        proyectos: listar_proyectos(),
        btn_activo: None,
        btn_inicio: 0.0,
        btn_ultimo: 0.0,
        lang: Lang::Es,
        borrado_pendiente: None,
        historial: Vec::new(),
        historial_pos: 0,
        huella_vista: 0,
        cambio_pendiente: false,
        ultimo_cambio: 0.0,
        dialogo: None,
        ajustes: cargar_ajustes(&ajustes_path()),
        vaciar_pendiente: false,
        gl: None,
        visor: None,
        error_visor: None,
        camara: CamaraOrbital::default(),
        raiz: RaizEscena::default(),
        editor_visible: true,
        poligono_editando: None,
        poligono_borrador: None,
        poligono_ajuste: 0.25,
        poligono_vista: 2.5,
        poligono_centro: [0.0, 0.0],
        poligono_vertice: None,
        plano_sel: None,
    };
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(egui::vec2(1200.0, 720.0))
            .with_min_inner_size(egui::vec2(800.0, 520.0)),
        // egui no necesita profundidad, pero el visor 3D sí. El
        // multisampling suaviza los bordes de las formas.
        depth_buffer: 24,
        multisampling: 4,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Simplified 3D",
        opts,
        Box::new(|cc| {
            configurar_estilo(&cc.egui_ctx);
            let mut app = app;
            match cc.gl.clone() {
                Some(gl) => match Renderer::new(&gl) {
                    Ok(renderer) => {
                        app.visor = Some(Arc::new(Mutex::new(renderer)));
                        app.gl = Some(gl);
                    }
                    Err(e) => app.error_visor = Some(e),
                },
                None => {
                    app.error_visor = Some("eframe no pudo crear el contexto OpenGL.".to_string())
                }
            }
            Ok(Box::new(app))
        }),
    )
    .ok();
}

// ============================================================
// UI (egui)
// ============================================================
/// Cuántas "fotos" del proyecto se guardan para deshacer. Cada foto incluye
/// los píxeles de todas las formas, así que no conviene hacerlo infinito.
const LIMITE_HISTORIAL: usize = 50;

#[derive(Clone, Copy, PartialEq)]
enum Lang {
    Es,
    En,
    Fr,
}

/// Qué se está a punto de borrar, mientras el usuario confirma.
#[derive(Clone, Copy, PartialEq)]
enum BorradoPendiente {
    Forma(usize),
    Grupo(usize),
    Capa(usize),
    Plano(usize),
}

/// Modo del diálogo de archivos.
#[derive(Clone, Copy, PartialEq)]
enum ModoDialogo {
    Abrir,
    Guardar,
}

/// Lo que el usuario eligió en el diálogo, ya fuera de la ventana.
enum AccionDialogo {
    Abrir(PathBuf),
    Guardar(PathBuf),
}

/// Una carpeta o un proyecto `.glb` que se puede elegir en el diálogo.
struct EntradaArchivo {
    ruta: PathBuf,
    nombre: String,
    es_dir: bool,
}

/// Estado del diálogo de archivos: en qué carpeta está, qué hay dentro y qué
/// nombre se va a guardar. Se dibuja con egui, sin depender de programas
/// externos, para que funcione igual en cualquier sistema.
struct DialogoArchivo {
    modo: ModoDialogo,
    dir: PathBuf,
    entradas: Vec<EntradaArchivo>,
    nombre: String,
    seleccion: Option<PathBuf>,
    confirmar_sobrescritura: bool,
    error: String,
}

impl DialogoArchivo {
    fn nuevo(modo: ModoDialogo, dir: PathBuf, nombre: String) -> Self {
        let mut dialogo = Self {
            modo,
            dir,
            entradas: Vec::new(),
            nombre,
            seleccion: None,
            confirmar_sobrescritura: false,
            error: String::new(),
        };
        dialogo.recargar();
        dialogo
    }

    /// Vuelve a leer la carpeta actual.
    fn recargar(&mut self) {
        match listar_para_dialogo(&self.dir) {
            Ok(entradas) => {
                self.entradas = entradas;
                self.error.clear();
            }
            Err(e) => {
                self.entradas.clear();
                self.error = e;
            }
        }
        self.seleccion = None;
        self.confirmar_sobrescritura = false;
    }

    fn entrar(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.dir = dir;
            self.recargar();
        }
    }
}

/// Lista las carpetas y los archivos `.glb` de `dir`.
///
/// Las carpetas van primero y todo se ordena alfabéticamente, para que el
/// diálogo sea predecible. Se ocultan los archivos que empiezan por punto.
fn listar_para_dialogo(dir: &Path) -> Result<Vec<EntradaArchivo>, String> {
    let lectura =
        std::fs::read_dir(dir).map_err(|e| format!("No se pudo abrir {}: {}", dir.display(), e))?;
    let mut entradas = Vec::new();
    for item in lectura.flatten() {
        let nombre = item.file_name().to_string_lossy().into_owned();
        if nombre.starts_with('.') {
            continue;
        }
        let ruta = item.path();
        let Ok(meta) = item.metadata() else {
            continue;
        };
        if meta.is_dir() {
            entradas.push(EntradaArchivo {
                ruta,
                nombre,
                es_dir: true,
            });
        } else if ruta
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
        {
            entradas.push(EntradaArchivo {
                ruta,
                nombre,
                es_dir: false,
            });
        }
    }
    entradas.sort_by(|a, b| {
        b.es_dir
            .cmp(&a.es_dir)
            .then_with(|| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()))
    });
    Ok(entradas)
}

/// Convierte lo que escribe el usuario en un nombre de archivo `.glb` seguro.
///
/// Si ya termina en `.glb` (en cualquier combinación de mayúsculas) no lo
/// duplica; si está vacío usa `mi_proyecto`.
fn nombre_archivo_glb(entrada: &str) -> String {
    let texto = entrada.trim();
    let tallo = match texto.rsplit_once('.') {
        Some((tallo, extension)) if extension.eq_ignore_ascii_case("glb") => tallo,
        _ => texto,
    };
    let tallo = sanitize_filename(tallo);
    let tallo = if tallo.is_empty() {
        "mi_proyecto".to_string()
    } else {
        tallo
    };
    format!("{}.glb", tallo)
}

#[derive(Clone, Copy)]
struct Texts {
    lienzo: &'static str,
    forma: &'static str,
    avanzado: &'static str,
    proyecto: &'static str,
    pintando: &'static str,
    cara: &'static str,
    pixel: &'static str,
    color: &'static str,
    selector_color: &'static str,
    colores_guardados: &'static str,
    pincel: &'static str,
    limpiar_cara: &'static str,
    llenar_todo: &'static str,
    bloquear: &'static str,
    desbloquear: &'static str,
    ocultar: &'static str,
    mostrar: &'static str,
    bloqueada: &'static str,
    formas: &'static str,
    cubo: &'static str,
    cuboide: &'static str,
    piramide: &'static str,
    esfera: &'static str,
    cilindro: &'static str,
    cono: &'static str,
    capsula: &'static str,
    plano: &'static str,
    poligono: &'static str,
    agregar: &'static str,
    forma_activa: &'static str,
    nombre: &'static str,
    posicion: &'static str,
    rotacion: &'static str,
    x: &'static str,
    y: &'static str,
    z: &'static str,
    escala: &'static str,
    ancho: &'static str,
    alto: &'static str,
    profundo: &'static str,
    radio: &'static str,
    radio_base: &'static str,
    segmentos: &'static str,
    material: &'static str,
    mat_plastico: &'static str,
    mat_metal: &'static str,
    mat_mate: &'static str,
    mat_espejo: &'static str,
    transparencia: &'static str,
    agrupaciones: &'static str,
    exportar_grupo: &'static str,
    nuevo_grupo: &'static str,
    anadir_a_grupo: &'static str,
    quitar_del_grupo: &'static str,
    miembros: &'static str,
    bloquear_direccion: &'static str,
    tam_lienzo: &'static str,
    colores_paleta: &'static str,
    color_relleno: &'static str,
    guardar: &'static str,
    guardar_cambios: &'static str,
    cargar: &'static str,
    proyectos_guardados: &'static str,
    ninguno: &'static str,
    autoguardado: &'static str,
    idioma: &'static str,
    confirmar_borrado: &'static str,
    seguro_borrar: &'static str,
    borrar: &'static str,
    cancelar: &'static str,
    abrir: &'static str,
    abrir_proyecto: &'static str,
    guardar_proyecto: &'static str,
    archivo: &'static str,
    subir: &'static str,
    bajar: &'static str,
    duplicar: &'static str,
    carpeta_vacia: &'static str,
    el_archivo_existe: &'static str,
    sobrescribir: &'static str,
    papelera: &'static str,
    confirmar_antes_borrar: &'static str,
    restaurar: &'static str,
    vaciar_papelera: &'static str,
    papelera_vacia: &'static str,
    horas_restantes: &'static str,
    borrado_a_papelera: &'static str,
    editor: &'static str,
    ayuda_camara: &'static str,
    extrusion: &'static str,
    poligonos: &'static str,
    crear_poligono: &'static str,
    nuevo_poligono: &'static str,
    editar_poligono: &'static str,
    volver_poligonos: &'static str,
    grosor: &'static str,
    puntos: &'static str,
    lados: &'static str,
    ajuste: &'static str,
    cerrar_contorno: &'static str,
    deshacer_punto: &'static str,
    listo: &'static str,
    dibuja_poligono: &'static str,
    contorno_invalido: &'static str,
    borrador: &'static str,
    planos: &'static str,
    nuevo_plano: &'static str,
    planos_ayuda: &'static str,
    dibuja_plano: &'static str,
    capa: &'static str,
    capas: &'static str,
    anadir_capa: &'static str,
    rellenar: &'static str,
    capas_en_planos: &'static str,
    no_se_puede_borrar_ultima: &'static str,
    volver_planos: &'static str,
    dibuja_capa: &'static str,
}

const TEXTS: [Texts; 3] = [
    Texts {
        lienzo: "Lienzo",
        forma: "Forma",
        avanzado: "Avanzado",
        proyecto: "Proyecto",
        pintando: "Pintando:",
        cara: "Cara",
        pixel: "Pixel:",
        color: "Color:",
        selector_color: "Selector de color",
        colores_guardados: "Colores guardados (clic para usar, clic derecho para quitar):",
        pincel: "Pincel",
        limpiar_cara: "Limpiar cara",
        llenar_todo: "Llenar todo",
        bloquear: "Bloquear",
        desbloquear: "Desbloquear",
        ocultar: "Ocultar",
        mostrar: "Mostrar",
        bloqueada: "Forma bloqueada (desbloquéala para editarla)",
        formas: "Formas",
        cubo: "Cubo",
        cuboide: "Cuboide",
        piramide: "Pirámide",
        esfera: "Esfera",
        cilindro: "Cilindro",
        cono: "Cono",
        capsula: "Cápsula",
        plano: "Plano",
        poligono: "Polígono",
        agregar: "Agregar",
        forma_activa: "Forma activa",
        nombre: "Nombre:",
        posicion: "Posición:",
        rotacion: "Rotación (grados):",
        x: "X:",
        y: "Y:",
        z: "Z:",
        escala: "Escala:",
        ancho: "Ancho (X):",
        alto: "Alto (Y):",
        profundo: "Profundo (Z):",
        radio: "Radio:",
        radio_base: "Radio base:",
        segmentos: "Segmentos:",
        tam_lienzo: "Tamaño del lienzo:",
        material: "Material:",
        mat_plastico: "Plástico",
        mat_metal: "Metal",
        mat_mate: "Mate",
        mat_espejo: "Espejo",
        transparencia: "Transparencia:",
        agrupaciones: "Agrupaciones",
        exportar_grupo: "Exportar como agrupación",
        nuevo_grupo: "Nuevo grupo",
        anadir_a_grupo: "Agregar forma al grupo",
        quitar_del_grupo: "Quitar",
        miembros: "Miembros:",
        bloquear_direccion: "El grupo mueve todas sus formas juntas",
        colores_paleta: "Colores por defecto (clic para editar):",
        color_relleno: "Color de relleno (Limpiar cara):",
        guardar: "Guardar proyecto",
        guardar_cambios: "Guardar cambios",
        cargar: "Cargar proyecto",
        proyectos_guardados: "Proyectos guardados:",
        ninguno: "(ninguno)",
        autoguardado: "Autoguardado:",
        idioma: "Idioma:",
        confirmar_borrado: "Confirmar borrado",
        seguro_borrar: "¿Seguro que quieres borrar «{}»?",
        borrar: "Borrar",
        cancelar: "Cancelar",
        abrir: "Abrir",
        abrir_proyecto: "Abrir proyecto",
        guardar_proyecto: "Guardar proyecto",
        archivo: "Archivo:",
        subir: "Subir",
        bajar: "Bajar",
        duplicar: "Duplicar",
        carpeta_vacia: "(No hay proyectos .glb en esta carpeta)",
        el_archivo_existe: "«{}» ya existe. ¿Quieres reemplazarlo?",
        sobrescribir: "Reemplazar",
        papelera: "Papelera",
        confirmar_antes_borrar: "Confirmar antes de borrar",
        restaurar: "Restaurar",
        vaciar_papelera: "Vaciar papelera",
        papelera_vacia: "La papelera está vacía.",
        horas_restantes: "Se borra en {} h",
        borrado_a_papelera: "«{}» se movió a la papelera. Se borrará para siempre en 48 h.",
        editor: "Editor",
        ayuda_camara: "Arrastra para girar · botón derecho para mover · rueda para acercar",
        extrusion: "Extrusión",
        poligonos: "Polígonos",
        crear_poligono: "Crear polígono",
        nuevo_poligono: "Nuevo polígono",
        editar_poligono: "Editar",
        volver_poligonos: "Volver a polígonos",
        grosor: "Grosor (Z):",
        puntos: "Puntos:",
        lados: "lados",
        ajuste: "Ajuste:",
        cerrar_contorno: "Cerrar contorno",
        deshacer_punto: "Deshacer punto",
        listo: "Listo",
        dibuja_poligono: "Dibuja una silueta. Con grosor 0 se queda como plano; con grosor se vuelve 3D.",
        contorno_invalido: "El contorno no es válido",
        borrador: "borrador",
        planos: "Planos",
        nuevo_plano: "Nuevo plano",
        planos_ayuda: "Arte 2D por capas: dibuja la base y añade capas encima.",
        dibuja_plano: "Todavía no hay planos. Crea uno y dibuja su primera capa.",
        capa: "Capa",
        capas: "capas",
        anadir_capa: "Añadir capa",
        rellenar: "Rellenar",
        capas_en_planos: "Las capas se editan en la subpestaña Planos.",
        no_se_puede_borrar_ultima: "No se puede dejar la escena sin ninguna forma.",
        volver_planos: "Volver a planos",
        dibuja_capa: "Dibuja el contorno de esta capa. Siempre es plana (sin grosor).",
    },
    Texts {
        lienzo: "Canvas",
        forma: "Shape",
        avanzado: "Advanced",
        proyecto: "Project",
        pintando: "Painting:",
        cara: "Face",
        pixel: "Pixel:",
        color: "Color:",
        selector_color: "Color picker",
        colores_guardados: "Saved colors (click to use, right-click to remove):",
        pincel: "Brush",
        limpiar_cara: "Clear face",
        llenar_todo: "Fill all",
        bloquear: "Lock",
        desbloquear: "Unlock",
        ocultar: "Hide",
        mostrar: "Show",
        bloqueada: "Shape locked (unlock it to edit)",
        formas: "Shapes",
        cubo: "Cube",
        cuboide: "Cuboid",
        piramide: "Pyramid",
        esfera: "Sphere",
        cilindro: "Cylinder",
        cono: "Cone",
        capsula: "Capsule",
        plano: "Plane",
        poligono: "Polygon",
        agregar: "Add",
        forma_activa: "Active shape",
        nombre: "Name:",
        posicion: "Position:",
        rotacion: "Rotation (degrees):",
        x: "X:",
        y: "Y:",
        z: "Z:",
        escala: "Scale:",
        ancho: "Width (X):",
        alto: "Height (Y):",
        profundo: "Depth (Z):",
        radio: "Radius:",
        radio_base: "Base radius:",
        segmentos: "Segments:",
        tam_lienzo: "Canvas size:",
        material: "Material:",
        mat_plastico: "Plastic",
        mat_metal: "Metal",
        mat_mate: "Matte",
        mat_espejo: "Mirror",
        transparencia: "Transparency:",
        agrupaciones: "Groups",
        exportar_grupo: "Export as group",
        nuevo_grupo: "New group",
        anadir_a_grupo: "Add shape to group",
        quitar_del_grupo: "Remove",
        miembros: "Members:",
        bloquear_direccion: "The group moves all its shapes together",
        colores_paleta: "Default colors (click to edit):",
        color_relleno: "Fill color (Clear face):",
        guardar: "Save project",
        guardar_cambios: "Save changes",
        cargar: "Load project",
        proyectos_guardados: "Saved projects:",
        ninguno: "(none)",
        autoguardado: "Autosave:",
        idioma: "Language:",
        confirmar_borrado: "Confirm deletion",
        seguro_borrar: "Delete «{}»?",
        borrar: "Delete",
        cancelar: "Cancel",
        abrir: "Open",
        abrir_proyecto: "Open project",
        guardar_proyecto: "Save project",
        archivo: "File:",
        subir: "Up",
        bajar: "Down",
        duplicar: "Duplicate",
        carpeta_vacia: "(No .glb projects in this folder)",
        el_archivo_existe: "«{}» already exists. Replace it?",
        sobrescribir: "Replace",
        papelera: "Trash",
        confirmar_antes_borrar: "Confirm before deleting",
        restaurar: "Restore",
        vaciar_papelera: "Empty trash",
        papelera_vacia: "The trash is empty.",
        horas_restantes: "Deleted in {} h",
        borrado_a_papelera: "«{}» moved to the trash. It will be permanently deleted in 48 h.",
        editor: "Editor",
        ayuda_camara: "Drag to orbit · right button to pan · wheel to zoom",
        extrusion: "Extrusion",
        poligonos: "Polygons",
        crear_poligono: "Create polygon",
        nuevo_poligono: "New polygon",
        editar_poligono: "Edit",
        volver_poligonos: "Back to polygons",
        grosor: "Thickness (Z):",
        puntos: "Points:",
        lados: "sides",
        ajuste: "Snap:",
        cerrar_contorno: "Close outline",
        deshacer_punto: "Undo point",
        listo: "Done",
        dibuja_poligono: "Draw a silhouette. Thickness 0 keeps it flat; add thickness to make it 3D.",
        contorno_invalido: "The outline is not valid",
        borrador: "draft",
        planos: "Planes",
        nuevo_plano: "New plane",
        planos_ayuda: "2D art by layers: draw the base and add layers on top.",
        dibuja_plano: "No planes yet. Create one and draw its first layer.",
        capa: "Layer",
        capas: "layers",
        anadir_capa: "Add layer",
        rellenar: "Fill",
        capas_en_planos: "Layers are edited in the Planes tab.",
        no_se_puede_borrar_ultima: "The scene cannot be left with no shapes.",
        volver_planos: "Back to planes",
        dibuja_capa: "Draw this layer's outline. It is always flat (no thickness).",
    },
    Texts {
        lienzo: "Toile",
        forma: "Forme",
        avanzado: "Avancé",
        proyecto: "Projet",
        pintando: "Peinture:",
        cara: "Face",
        pixel: "Pixel:",
        color: "Couleur:",
        selector_color: "Sélecteur de couleur",
        colores_guardados: "Couleurs sauvegardées (clic pour utiliser, clic droit pour retirer):",
        pincel: "Pinceau",
        limpiar_cara: "Effacer la face",
        llenar_todo: "Remplir tout",
        bloquear: "Verrouiller",
        desbloquear: "Déverrouiller",
        ocultar: "Masquer",
        mostrar: "Afficher",
        bloqueada: "Forme verrouillée (déverrouillez-la pour éditer)",
        formas: "Formes",
        cubo: "Cube",
        cuboide: "Cuboïde",
        piramide: "Pyramide",
        esfera: "Sphère",
        cilindro: "Cylindre",
        cono: "Cône",
        capsula: "Capsule",
        plano: "Plan",
        poligono: "Polygone",
        agregar: "Ajouter",
        forma_activa: "Forme active",
        nombre: "Nom:",
        posicion: "Position:",
        rotacion: "Rotation (degrés):",
        x: "X:",
        y: "Y:",
        z: "Z:",
        escala: "Échelle:",
        ancho: "Largeur (X):",
        alto: "Hauteur (Y):",
        profundo: "Profondeur (Z):",
        radio: "Rayon:",
        radio_base: "Rayon de base:",
        segmentos: "Segments:",
        tam_lienzo: "Taille de la toile:",
        material: "Matériau:",
        mat_plastico: "Plastique",
        mat_metal: "Métal",
        mat_mate: "Mat",
        mat_espejo: "Miroir",
        transparencia: "Transparence:",
        agrupaciones: "Groupes",
        exportar_grupo: "Exporter comme groupe",
        nuevo_grupo: "Nouveau groupe",
        anadir_a_grupo: "Ajouter la forme au groupe",
        quitar_del_grupo: "Retirer",
        miembros: "Membres:",
        bloquear_direccion: "Le groupe déplace toutes ses formes ensemble",
        colores_paleta: "Couleurs par défaut (clic pour éditer):",
        color_relleno: "Couleur de remplissage (Effacer la face):",
        guardar: "Sauvegarder le projet",
        guardar_cambios: "Sauvegarder les modifications",
        cargar: "Charger le projet",
        proyectos_guardados: "Projets sauvegardés:",
        ninguno: "(aucun)",
        autoguardado: "Autosave :",
        idioma: "Langue :",
        confirmar_borrado: "Confirmer la suppression",
        seguro_borrar: "Supprimer «{}» ?",
        borrar: "Supprimer",
        cancelar: "Annuler",
        abrir: "Ouvrir",
        abrir_proyecto: "Ouvrir un projet",
        guardar_proyecto: "Enregistrer le projet",
        archivo: "Fichier :",
        subir: "Monter",
        bajar: "Descendre",
        duplicar: "Dupliquer",
        carpeta_vacia: "(Aucun projet .glb dans ce dossier)",
        el_archivo_existe: "«{}» existe déjà. Le remplacer ?",
        sobrescribir: "Remplacer",
        papelera: "Corbeille",
        confirmar_antes_borrar: "Confirmer avant de supprimer",
        restaurar: "Restaurer",
        vaciar_papelera: "Vider la corbeille",
        papelera_vacia: "La corbeille est vide.",
        horas_restantes: "Supprimé dans {} h",
        borrado_a_papelera: "«{}» déplacé dans la corbeille. Il sera supprimé définitivement dans 48 h.",
        editor: "Éditeur",
        ayuda_camara: "Glisser pour tourner · bouton droit pour déplacer · molette pour zoomer",
        extrusion: "Extrusion",
        poligonos: "Polygones",
        crear_poligono: "Créer un polygone",
        nuevo_poligono: "Nouveau polygone",
        editar_poligono: "Éditer",
        volver_poligonos: "Retour aux polygones",
        grosor: "Épaisseur (Z) :",
        puntos: "Points :",
        lados: "côtés",
        ajuste: "Grille :",
        cerrar_contorno: "Fermer le contour",
        deshacer_punto: "Annuler le point",
        listo: "Terminé",
        dibuja_poligono: "Dessinez une silhouette. Une épaisseur de 0 la laisse plate ; ajoutez de l'épaisseur pour la passer en 3D.",
        contorno_invalido: "Le contour n'est pas valide",
        borrador: "brouillon",
        planos: "Plans",
        nuevo_plano: "Nouveau plan",
        planos_ayuda: "Art 2D par calques : dessinez la base et ajoutez des calques.",
        dibuja_plano: "Aucun plan pour l'instant. Créez-en un et dessinez son premier calque.",
        capa: "Calque",
        capas: "calques",
        anadir_capa: "Ajouter un calque",
        rellenar: "Remplir",
        capas_en_planos: "Les calques s'éditent dans l'onglet Plans.",
        no_se_puede_borrar_ultima: "La scène ne peut pas rester sans aucune forme.",
        volver_planos: "Retour aux plans",
        dibuja_capa: "Dessinez le contour de ce calque. Il est toujours plat (sans épaisseur).",
    },
];

// ============================================================
// Tema visual
// ============================================================
// Paleta en un solo sitio: fondo, superficies, textos y acento.
const FONDO: egui::Color32 = egui::Color32::from_rgb(0x14, 0x16, 0x1b);
const SUPERFICIE: egui::Color32 = egui::Color32::from_rgb(0x23, 0x27, 0x31);
const SUPERFICIE_ALT: egui::Color32 = egui::Color32::from_rgb(0x2d, 0x33, 0x3f);
const ENTRADA: egui::Color32 = egui::Color32::from_rgb(0x10, 0x12, 0x16);
const BORDE: egui::Color32 = egui::Color32::from_rgb(0x33, 0x3a, 0x48);
const TEXTO: egui::Color32 = egui::Color32::from_rgb(0xe7, 0xea, 0xf2);
const TEXTO_SUAVE: egui::Color32 = egui::Color32::from_rgb(0x9b, 0xa4, 0xb4);
const ACENTO: egui::Color32 = egui::Color32::from_rgb(0x35, 0xd0, 0xdc);
const ACENTO_OSCURO: egui::Color32 = egui::Color32::from_rgb(0x1d, 0x94, 0x9f);
const ACENTO_TEXTO: egui::Color32 = egui::Color32::from_rgb(0x06, 0x17, 0x1a);
const PELIGRO: egui::Color32 = egui::Color32::from_rgb(0xf0, 0x5a, 0x5a);
const AVISO: egui::Color32 = egui::Color32::from_rgb(0xf5, 0xb0, 0x4b);

/// Aplica el tema oscuro moderno. Se llama una sola vez al arrancar.
fn configurar_estilo(ctx: &egui::Context) {
    use egui::style::WidgetVisuals;
    use egui::{FontFamily, FontId, Margin, Rounding, Shadow, Stroke, TextStyle, Vec2};

    // Inter para el texto normal; si falta algún glifo, egui cae a las
    // fuentes de siempre. La licencia está en assets/Inter-LICENSE.txt.
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "inter".to_owned(),
        egui::FontData::from_static(include_bytes!("../assets/InterVariable.ttf")),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter".to_owned());
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    let mut visuals = egui::Visuals::dark();

    visuals.panel_fill = FONDO;
    visuals.window_fill = SUPERFICIE;
    visuals.extreme_bg_color = ENTRADA;
    visuals.faint_bg_color = SUPERFICIE;
    visuals.code_bg_color = ENTRADA;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDE);
    visuals.window_rounding = Rounding::same(12.0);
    visuals.menu_rounding = Rounding::same(8.0);
    visuals.window_shadow = Shadow {
        offset: Vec2::new(0.0, 10.0),
        blur: 28.0,
        spread: 0.0,
        color: egui::Color32::from_black_alpha(150),
    };
    visuals.popup_shadow = Shadow {
        offset: Vec2::new(0.0, 6.0),
        blur: 18.0,
        spread: 0.0,
        color: egui::Color32::from_black_alpha(120),
    };
    visuals.selection.bg_fill = ACENTO;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACENTO_TEXTO);
    visuals.hyperlink_color = ACENTO;
    visuals.warn_fg_color = AVISO;
    visuals.error_fg_color = PELIGRO;
    visuals.slider_trailing_fill = true;
    visuals.striped = false;
    visuals.window_highlight_topmost = false;
    visuals.button_frame = true;
    visuals.indent_has_left_vline = true;

    let radio = Rounding::same(8.0);
    visuals.widgets.noninteractive = WidgetVisuals {
        bg_fill: SUPERFICIE,
        weak_bg_fill: SUPERFICIE,
        bg_stroke: Stroke::new(1.0_f32, BORDE),
        rounding: radio,
        fg_stroke: Stroke::new(1.0_f32, TEXTO),
        expansion: 0.0,
    };
    visuals.widgets.inactive = WidgetVisuals {
        bg_fill: SUPERFICIE,
        weak_bg_fill: SUPERFICIE,
        bg_stroke: Stroke::new(1.0_f32, BORDE),
        rounding: radio,
        fg_stroke: Stroke::new(1.0_f32, TEXTO),
        expansion: 0.0,
    };
    visuals.widgets.hovered = WidgetVisuals {
        bg_fill: SUPERFICIE_ALT,
        weak_bg_fill: SUPERFICIE_ALT,
        bg_stroke: Stroke::new(1.0_f32, ACENTO_OSCURO),
        rounding: radio,
        fg_stroke: Stroke::new(1.0_f32, egui::Color32::WHITE),
        expansion: 0.0,
    };
    visuals.widgets.active = WidgetVisuals {
        bg_fill: ACENTO_OSCURO,
        weak_bg_fill: ACENTO_OSCURO,
        bg_stroke: Stroke::new(1.0_f32, ACENTO),
        rounding: radio,
        fg_stroke: Stroke::new(1.0_f32, egui::Color32::WHITE),
        expansion: 0.0,
    };
    visuals.widgets.open = visuals.widgets.active;
    style.visuals = visuals;

    style.spacing.item_spacing = Vec2::new(7.0, 7.0);
    style.spacing.button_padding = Vec2::new(9.0, 6.0);
    style.spacing.interact_size = Vec2::new(32.0, 30.0);
    style.spacing.window_margin = Margin::same(14.0);
    style.spacing.menu_margin = Margin::same(8.0);
    style.spacing.indent = 16.0;
    style.spacing.slider_width = 140.0;
    style.spacing.combo_width = 120.0;
    style.spacing.text_edit_width = 150.0;
    style.spacing.icon_width = 16.0;
    style.spacing.icon_width_inner = 9.0;
    style.spacing.icon_spacing = 6.0;
    style.animation_time = 0.12;

    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(21.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(14.5, FontFamily::Proportional)),
        (
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        ),
        (
            TextStyle::Button,
            FontId::new(14.5, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        ),
    ]
    .into();

    ctx.set_style(style);
}

/// Título de sección con una pequeña barra de acento a la izquierda.
fn encabezado(ui: &mut egui::Ui, texto: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(3.0, 17.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 1.5, ACENTO);
        ui.add_space(2.0);
        ui.label(egui::RichText::new(texto).size(19.0).strong().color(TEXTO));
    });
    ui.add_space(2.0);
}

/// Subencabezado suave para agrupar controles dentro de una sección.
fn subencabezado(ui: &mut egui::Ui, texto: &str) {
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(texto)
            .size(13.0)
            .strong()
            .color(TEXTO_SUAVE),
    );
}

/// Botón de acción principal (Guardar, etc.).
fn boton_primario(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(texto).color(ACENTO_TEXTO).strong())
            .fill(ACENTO)
            .stroke(egui::Stroke::NONE),
    )
}

/// Botón con forma de pestaña o de opción seleccionable.
fn boton_pestana(ui: &mut egui::Ui, activo: bool, texto: &str) -> egui::Response {
    let boton = if activo {
        egui::Button::new(egui::RichText::new(texto).color(ACENTO_TEXTO).strong())
            .fill(ACENTO)
            .stroke(egui::Stroke::NONE)
    } else {
        egui::Button::new(egui::RichText::new(texto).color(TEXTO_SUAVE))
    };
    ui.add(
        boton
            .rounding(egui::Rounding::same(8.0))
            .min_size(egui::vec2(0.0, 30.0)),
    )
}

/// Cuánto suma o resta un clic en los botones − / + de la interfaz.
/// La repetición al mantener pulsado usa estos mismos pasos.
const PASO_POSICION: f32 = 0.10;
const PASO_ROTACION: f32 = 0.10;
const PASO_ESCALA: f32 = 0.10;
/// Separación en Z entre capas de un mismo plano. Un valor pequeño evita que
/// se vean como una sola imagen, pero deja sitio a muchas capas.
const PASO_CAPA: f32 = 0.02;

/// Polígono que se está dibujando. Todavía no forma parte del proyecto: si el
/// usuario cancela, desaparece sin dejar rastro en el historial.
#[derive(Clone)]
struct BorradorPoligono {
    nombre: String,
    puntos: Vec<[f32; 2]>,
    profundidad: f32,
    cerrado: bool,
    error: Option<String>,
    /// Si es `Some(g)`, el borrador es una **capa** del plano `g`: al
    /// confirmar se crea un polígono plano dentro de ese grupo. Si es `None`
    /// es un polígono normal de la subpestaña Extrusión.
    destino_plano: Option<usize>,
}

/// Acciones del lienzo 2D que no son un simple cambio de puntos.
#[derive(Default)]
struct AccionesEditor {
    /// El usuario pidió cerrar el contorno.
    cerrar: bool,
    /// Al borrar vértices el contorno volvió a tener menos de 3: se reabre.
    reabrir: bool,
}

struct UiApp {
    state: Arc<Mutex<SharedState>>,
    show_color_picker: bool,
    picker_color: [u8; 3],
    custom_colors: Vec<[u8; 4]>,
    tab: usize,
    subtab: usize,
    grupo_activo: usize,
    autosave_pend: bool,
    autosave_start: f64,
    autosave_activo: bool,
    editing_paleta: Option<usize>,
    show_fill_picker: bool,
    proyectos: Vec<String>,
    /// Botón que está siendo mantenido, para que la repetición de − y + no se
    /// mezcle entre botones distintos.
    btn_activo: Option<egui::Id>,
    btn_inicio: f64,
    btn_ultimo: f64,
    lang: Lang,
    borrado_pendiente: Option<BorradoPendiente>,
    /// Fotos del documento para deshacer/rehacer.
    historial: Vec<ProjectData>,
    historial_pos: usize,
    /// Huella del documento en el frame anterior (para detectar cambios).
    huella_vista: u64,
    /// Hay una acción en curso que todavía no se ha cerrado.
    cambio_pendiente: bool,
    ultimo_cambio: f64,
    /// Diálogo de archivos abierto (abrir o guardar), si hay alguno.
    dialogo: Option<DialogoArchivo>,
    /// Preferencias de la app (hoy: si hay que confirmar antes de borrar).
    ajustes: Ajustes,
    /// El usuario pidió vaciar la papelera y falta confirmar.
    vaciar_pendiente: bool,
    /// Contexto GL, para sincronizar mallas y texturas desde `update`.
    gl: Option<Arc<glow::Context>>,
    /// Renderer GL compartido con el callback de dibujo de egui.
    visor: Option<Arc<Mutex<Renderer>>>,
    /// Si el contexto OpenGL no se pudo preparar, se muestra aquí el motivo.
    error_visor: Option<String>,
    camara: CamaraOrbital,
    raiz: RaizEscena,
    /// El panel del editor se puede ocultar para ver la escena entera.
    editor_visible: bool,
    /// Polígono que se está editando en la subpestaña Extrusión.
    poligono_editando: Option<usize>,
    /// Polígono en borrador; no entra en el proyecto hasta confirmarlo.
    poligono_borrador: Option<BorradorPoligono>,
    /// Imán de la cuadrícula del editor de polígonos (en unidades).
    poligono_ajuste: f32,
    /// Unidades visibles a cada lado del centro del lienzo.
    poligono_vista: f32,
    /// Centro del lienzo en coordenadas del mundo. La cuadrícula se dibuja
    /// siempre sobre los múltiplos del mundo, así que al confirmar un polígono
    /// los vértices no se desalinean aunque la vista cambie de centro.
    poligono_centro: [f32; 2],
    /// Vértice que se está arrastrando en el lienzo.
    poligono_vertice: Option<usize>,
    /// Plano seleccionado en la subpestaña Planos.
    plano_sel: Option<usize>,
}

impl UiApp {
    fn tx(&self) -> &'static Texts {
        &TEXTS[self.lang as usize]
    }

    /// Sube a la GPU los cambios de geometría y texturas y prepara el plan de
    /// dibujo que usará el callback de egui.
    fn sincronizar_visor(&mut self) {
        let Some(visor) = self.visor.clone() else {
            return;
        };
        let Some(gl) = self.gl.clone() else {
            return;
        };
        let mut st = self.state.lock().unwrap();
        let reconstruir = st.shape_dirty || st.res_dirty;
        let resultado = {
            let escena = Escena {
                formas: &st.formas,
                grupos: &st.grupos,
                tex_size: st.tex_size,
                activa: st.forma_activa,
            };
            match visor.lock() {
                Ok(mut renderer) => renderer.sincronizar(&gl, escena, reconstruir),
                Err(_) => Ok(()),
            }
        };
        if let Err(error) = resultado {
            self.error_visor = Some(error);
        }
        st.shape_dirty = false;
        st.res_dirty = false;
    }

    /// Cámara orbital con el ratón: izquierdo gira, derecho/central desplaza,
    /// rueda acerca y doble clic vuelve a la vista inicial.
    fn procesar_camara(&mut self, ctx: &egui::Context, respuesta: &egui::Response) {
        if respuesta.dragged_by(egui::PointerButton::Primary) {
            let d = respuesta.drag_delta();
            self.camara.girar(d.x, d.y);
        }
        if respuesta.dragged_by(egui::PointerButton::Secondary)
            || respuesta.dragged_by(egui::PointerButton::Middle)
        {
            let d = respuesta.drag_delta();
            self.camara.desplazar(d.x, d.y);
        }
        if respuesta.hovered() {
            let rueda = ctx.input(|i| i.smooth_scroll_delta.y);
            if rueda != 0.0 {
                self.camara.acercar(rueda);
            }
        }
        if respuesta.double_clicked() {
            self.camara = CamaraOrbital::default();
        }
    }

    /// Atajos de escena, solo cuando ningún campo de texto está escribiendo.
    fn procesar_atajos_escena(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let paso = 0.05;
        ctx.input(|i| {
            let mut mover = [0.0f32; 3];
            if i.key_down(egui::Key::ArrowLeft) {
                mover[0] -= paso;
            }
            if i.key_down(egui::Key::ArrowRight) {
                mover[0] += paso;
            }
            if i.key_down(egui::Key::ArrowUp) {
                mover[1] += paso;
            }
            if i.key_down(egui::Key::ArrowDown) {
                mover[1] -= paso;
            }
            if i.key_down(egui::Key::W) {
                mover[2] -= paso;
            }
            if i.key_down(egui::Key::S) {
                mover[2] += paso;
            }
            if mover != [0.0; 3] {
                self.raiz.mover_ejes(mover[0], mover[1], mover[2]);
            }

            let mut rot = [0.0f32; 3];
            if i.key_down(egui::Key::Q) {
                rot[1] -= 0.03;
            }
            if i.key_down(egui::Key::E) {
                rot[1] += 0.03;
            }
            if i.key_down(egui::Key::R) {
                rot[0] -= 0.03;
            }
            if i.key_down(egui::Key::T) {
                rot[0] += 0.03;
            }
            if i.key_down(egui::Key::Y) {
                rot[2] += 0.03;
            }
            if i.key_down(egui::Key::U) {
                rot[2] -= 0.03;
            }
            if rot != [0.0; 3] {
                self.raiz.rotar(rot[0], rot[1], rot[2]);
            }

            if i.key_down(egui::Key::Equals) || i.key_down(egui::Key::Plus) {
                self.raiz.escalar(1.01);
            }
            if i.key_down(egui::Key::Minus) {
                self.raiz.escalar(0.99);
            }
        });
    }

    /// Olvida el historial (al abrir otro proyecto, por ejemplo). La primera
    /// foto se toma sola en el siguiente frame con el estado ya cargado.
    fn reiniciar_historial(&mut self) {
        self.historial.clear();
        self.historial_pos = 0;
        self.cambio_pendiente = false;
    }

    /// Detecta cambios y cierra una acción cuando el usuario lleva 0,5 s sin
    /// tocar nada. Así un trazo de pincel entero es un solo paso de deshacer,
    /// no cientos.
    fn actualizar_historial(&mut self, now: f64) {
        let huella = self.state.lock().unwrap().huella();

        if self.historial.is_empty() {
            let inicial = self.state.lock().unwrap().a_proyecto();
            self.historial.push(inicial);
            self.historial_pos = 0;
            self.huella_vista = huella;
            self.cambio_pendiente = false;
            return;
        }

        if huella != self.huella_vista {
            self.huella_vista = huella;
            self.cambio_pendiente = true;
            self.ultimo_cambio = now;
        } else if self.cambio_pendiente && now - self.ultimo_cambio >= 0.5 {
            self.cerrar_accion(huella);
        }
    }

    /// Guarda el estado actual como final de la acción en curso.
    fn cerrar_accion(&mut self, huella: u64) {
        let foto = self.state.lock().unwrap().a_proyecto();
        self.historial.truncate(self.historial_pos + 1);
        self.historial.push(foto);
        self.historial_pos = self.historial.len() - 1;

        if self.historial.len() > LIMITE_HISTORIAL {
            let sobra = self.historial.len() - LIMITE_HISTORIAL;
            self.historial.drain(0..sobra);
            self.historial_pos = self.historial_pos.saturating_sub(sobra);
        }

        self.huella_vista = huella;
        self.cambio_pendiente = false;
    }

    /// Devuelve al estado guardado en `pos`.
    fn restaurar(&mut self, pos: usize) {
        let foto = self.historial[pos].clone();
        let n_grupos = foto.grupos.len();
        {
            let mut st = self.state.lock().unwrap();
            st.formas = foto.formas;
            st.forma_activa = foto.forma_activa.min(st.formas.len().saturating_sub(1));
            st.tex_size = foto.tex_size;
            st.paleta = foto.paleta;
            st.fill_color = foto.fill_color;
            st.grupos = foto.grupos;
            st.shape_dirty = true;
            st.res_dirty = true;
            st.dirty = true;
        }
        self.grupo_activo = self.grupo_activo.min(n_grupos.saturating_sub(1));
        self.huella_vista = self.state.lock().unwrap().huella();
        self.cambio_pendiente = false;
    }

    fn deshacer(&mut self) {
        if self.historial.is_empty() {
            return;
        }
        // Si hay una acción a medias, primero la cerramos para no perderla.
        if self.cambio_pendiente {
            let huella = self.state.lock().unwrap().huella();
            self.cerrar_accion(huella);
        }
        if self.historial_pos == 0 {
            return;
        }
        self.historial_pos -= 1;
        self.restaurar(self.historial_pos);
    }

    fn rehacer(&mut self) {
        if self.historial.is_empty() {
            return;
        }
        // Una edición nueva invalida la rama de rehacer.
        if self.cambio_pendiente {
            let huella = self.state.lock().unwrap().huella();
            self.cerrar_accion(huella);
            return;
        }
        if self.historial_pos + 1 >= self.historial.len() {
            return;
        }
        self.historial_pos += 1;
        self.restaurar(self.historial_pos);
    }

    /// Mueve a la papelera lo que el usuario pidió borrar y ajusta la
    /// selección activa.
    fn borrar_elemento(&mut self, pendiente: BorradoPendiente) {
        let mut st = self.state.lock().unwrap();
        match pendiente {
            BorradoPendiente::Forma(i) => {
                let nombre = st.formas.get(i).map(|f| f.nombre.clone());
                st.mover_forma_a_papelera(i);
                if let Some(nombre) = nombre {
                    st.mensaje = self.tx().borrado_a_papelera.replace("{}", &nombre);
                }
            }
            BorradoPendiente::Grupo(i) => {
                if i < st.grupos.len() {
                    let nombre = st.grupos[i].nombre.clone();
                    st.mover_grupo_a_papelera(i);
                    if i < self.grupo_activo {
                        self.grupo_activo -= 1;
                    } else if self.grupo_activo >= st.grupos.len() {
                        self.grupo_activo = st.grupos.len().saturating_sub(1);
                    }
                    st.mensaje = self.tx().borrado_a_papelera.replace("{}", &nombre);
                }
            }
            BorradoPendiente::Capa(i) => {
                let nombre = st.formas.get(i).map(|f| f.nombre.clone());
                if st.mover_capa_a_papelera(i) {
                    if let Some(nombre) = nombre {
                        st.mensaje = self.tx().borrado_a_papelera.replace("{}", &nombre);
                    }
                } else {
                    st.mensaje = self.tx().no_se_puede_borrar_ultima.to_string();
                }
            }
            BorradoPendiente::Plano(i) => {
                if st.es_plano(i) {
                    let nombre = st.grupos[i].nombre.clone();
                    if st.mover_plano_a_papelera(i) {
                        st.mensaje = self.tx().borrado_a_papelera.replace("{}", &nombre);
                    } else {
                        st.mensaje = self.tx().no_se_puede_borrar_ultima.to_string();
                    }
                }
            }
        }
    }

    /// Si el usuario pidió borrar algo, lo confirma (o lo hace directo si la
    /// confirmación está desactivada). En ambos casos acaba en la papelera.
    fn resolver_borrado_pendiente(&mut self, ctx: &egui::Context) {
        let Some(pendiente) = self.borrado_pendiente else {
            return;
        };

        if !self.ajustes.confirmar_borrado {
            self.borrar_elemento(pendiente);
            self.borrado_pendiente = None;
            return;
        }

        let nombre = {
            let st = self.state.lock().unwrap();
            match pendiente {
                BorradoPendiente::Forma(i) => st
                    .formas
                    .get(i)
                    .map(|f| f.nombre.clone())
                    .unwrap_or_default(),
                BorradoPendiente::Grupo(i) | BorradoPendiente::Plano(i) => st
                    .grupos
                    .get(i)
                    .map(|g| g.nombre.clone())
                    .unwrap_or_default(),
                BorradoPendiente::Capa(i) => st
                    .formas
                    .get(i)
                    .map(|f| f.nombre.clone())
                    .unwrap_or_default(),
            }
        };
        let mut confirmar = false;
        let mut cancelar = false;
        egui::Window::new(self.tx().confirmar_borrado)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(self.tx().seguro_borrar.replace("{}", &nombre));
                ui.horizontal(|ui| {
                    if ui.button(self.tx().borrar).clicked() {
                        confirmar = true;
                    }
                    if ui.button(self.tx().cancelar).clicked() {
                        cancelar = true;
                    }
                });
            });

        if confirmar {
            self.borrar_elemento(pendiente);
        }
        if confirmar || cancelar {
            self.borrado_pendiente = None;
        }
    }

    /// Abre el diálogo de archivos en la carpeta del proyecto actual (o en la
    /// carpeta de proyectos si todavía no se ha guardado).
    fn abrir_dialogo(&mut self, modo: ModoDialogo, state: &SharedState) {
        let dir = state
            .project_path
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(proyectos_dir);
        self.dialogo = Some(DialogoArchivo::nuevo(modo, dir, state.project_name.clone()));
    }

    /// Dibuja el diálogo de archivos y ejecuta la acción elegida.
    fn mostrar_dialogo(&mut self, ctx: &egui::Context) {
        let Some(mut dialogo) = self.dialogo.take() else {
            return;
        };
        let tx = *self.tx();
        let titulo = match dialogo.modo {
            ModoDialogo::Abrir => tx.abrir_proyecto,
            ModoDialogo::Guardar => tx.guardar_proyecto,
        };

        let mut abierto = true;
        let mut cancelado = false;
        let mut accion: Option<AccionDialogo> = None;
        let mut entrar: Option<PathBuf> = None;

        egui::Window::new(titulo)
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_width(360.0)
            .max_width(390.0)
            .open(&mut abierto)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let puede_subir = dialogo.dir.parent().is_some();
                    if ui
                        .add_enabled(puede_subir, egui::Button::new(".."))
                        .on_hover_text(tx.subir)
                        .clicked()
                        && let Some(padre) = dialogo.dir.parent()
                    {
                        entrar = Some(padre.to_path_buf());
                    }
                    ui.label(dialogo.dir.display().to_string());
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        if dialogo.entradas.is_empty() {
                            ui.label(egui::RichText::new(tx.carpeta_vacia).weak());
                        }
                        for entrada in &dialogo.entradas {
                            // Las carpetas se distinguen por la barra final,
                            // sin depender de iconos que puedan faltar.
                            let etiqueta = if entrada.es_dir {
                                format!("{}/", entrada.nombre)
                            } else {
                                entrada.nombre.clone()
                            };
                            let seleccionada =
                                dialogo.seleccion.as_deref() == Some(entrada.ruta.as_path());
                            let respuesta = ui.selectable_label(seleccionada, etiqueta);
                            if respuesta.clicked() {
                                if entrada.es_dir {
                                    entrar = Some(entrada.ruta.clone());
                                } else {
                                    dialogo.seleccion = Some(entrada.ruta.clone());
                                    dialogo.confirmar_sobrescritura = false;
                                    if dialogo.modo == ModoDialogo::Guardar
                                        && let Some(tallo) =
                                            entrada.ruta.file_stem().and_then(|s| s.to_str())
                                    {
                                        dialogo.nombre = tallo.to_string();
                                    }
                                }
                            }
                            if respuesta.double_clicked()
                                && !entrada.es_dir
                                && dialogo.modo == ModoDialogo::Abrir
                            {
                                accion = Some(AccionDialogo::Abrir(entrada.ruta.clone()));
                            }
                        }
                    });

                if let Some(dir) = entrar.take() {
                    dialogo.entrar(dir);
                }

                if dialogo.modo == ModoDialogo::Guardar {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(tx.archivo);
                        if ui.text_edit_singleline(&mut dialogo.nombre).changed() {
                            // Si cambia el nombre, la pregunta de sobrescribir
                            // vuelve a empezar.
                            dialogo.confirmar_sobrescritura = false;
                        }
                    });
                }

                if !dialogo.error.is_empty() {
                    ui.colored_label(egui::Color32::LIGHT_RED, &dialogo.error);
                }

                if dialogo.modo == ModoDialogo::Guardar && dialogo.confirmar_sobrescritura {
                    let nombre = nombre_archivo_glb(&dialogo.nombre);
                    ui.colored_label(
                        egui::Color32::LIGHT_YELLOW,
                        tx.el_archivo_existe.replace("{}", &nombre),
                    );
                }

                ui.separator();
                ui.horizontal(|ui| {
                    let etiqueta = if dialogo.confirmar_sobrescritura {
                        tx.sobrescribir
                    } else {
                        match dialogo.modo {
                            ModoDialogo::Abrir => tx.abrir,
                            ModoDialogo::Guardar => tx.guardar,
                        }
                    };
                    let puede = match dialogo.modo {
                        ModoDialogo::Abrir => dialogo.seleccion.is_some(),
                        ModoDialogo::Guardar => true,
                    };
                    if ui.add_enabled(puede, egui::Button::new(etiqueta)).clicked() {
                        match dialogo.modo {
                            ModoDialogo::Abrir => {
                                if let Some(ruta) = dialogo.seleccion.clone() {
                                    accion = Some(AccionDialogo::Abrir(ruta));
                                }
                            }
                            ModoDialogo::Guardar => {
                                let ruta = dialogo.dir.join(nombre_archivo_glb(&dialogo.nombre));
                                if ruta.exists() && !dialogo.confirmar_sobrescritura {
                                    dialogo.confirmar_sobrescritura = true;
                                } else {
                                    accion = Some(AccionDialogo::Guardar(ruta));
                                }
                            }
                        }
                    }
                    if ui.button(tx.cancelar).clicked() {
                        cancelado = true;
                    }
                });
            });

        if cancelado {
            abierto = false;
        }

        let mut cerrar = !abierto;
        match accion {
            Some(AccionDialogo::Abrir(ruta)) => match importar_glb(&ruta) {
                Ok(data) => {
                    let mut st = self.state.lock().unwrap();
                    st.mensaje = cargar_proyecto(&mut st, data, &ruta);
                    drop(st);
                    self.reiniciar_historial();
                    self.proyectos = listar_proyectos();
                    cerrar = true;
                }
                Err(e) => dialogo.error = e,
            },
            Some(AccionDialogo::Guardar(ruta)) => {
                let mut st = self.state.lock().unwrap();
                match guardar_proyecto(&mut st, &ruta) {
                    Ok(msg) => {
                        st.mensaje = msg;
                        st.project_path = Some(ruta.clone());
                        if let Some(tallo) = ruta.file_stem().and_then(|s| s.to_str()) {
                            st.project_name = tallo.to_string();
                        }
                        drop(st);
                        self.proyectos = listar_proyectos();
                        cerrar = true;
                    }
                    Err(e) => dialogo.error = e,
                }
            }
            None => {}
        }

        if !cerrar {
            self.dialogo = Some(dialogo);
        }
    }
}

impl eframe::App for UiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Atajos: Ctrl+Z deshace; Ctrl+X, Ctrl+Y o Ctrl+Shift+Z rehacen. Se
        // acepta Ctrl+X porque lo pidió el usuario, aunque lo habitual es
        // Ctrl+Y (Ctrl+X suele ser "cortar"). Se ignoran mientras un campo de
        // texto tiene el foco, para no pisar su propio deshacer interno.
        let (pedir_deshacer, pedir_rehacer) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                cmd && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                cmd && (i.key_pressed(egui::Key::Y)
                    || i.key_pressed(egui::Key::X)
                    || (i.modifiers.shift && i.key_pressed(egui::Key::Z))),
            )
        });
        if !ctx.wants_keyboard_input() {
            if pedir_deshacer {
                self.deshacer();
            } else if pedir_rehacer {
                self.rehacer();
            }
        }

        // Autosave: si hay un proyecto ya guardado y hubo cambios, se guarda
        // solo tras un pequeño retraso de "debounce" para no escribir seguido
        let now = ctx.input(|i| i.time);
        {
            let mut st = self.state.lock().unwrap();
            // `dirty` es un aviso de "hubo cambios". Lo consumimos aquí para
            // que el temporizador pueda avanzar; cada cambio nuevo lo vuelve a
            // poner a true y reinicia la espera.
            if st.project_path.is_some() && st.dirty {
                self.autosave_pend = true;
                self.autosave_start = now;
            }
            st.dirty = false;
            if self.autosave_activo
                && self.autosave_pend
                && now - self.autosave_start >= 1.5
                && let Some(path) = st.project_path.clone()
                && guardar_proyecto(&mut st, &path).is_ok()
            {
                self.autosave_pend = false;
                st.mensaje = "Autoguardado".to_string();
            }
        }

        self.sincronizar_visor();
        self.procesar_atajos_escena(ctx);

        // Visor 3D a pantalla completa, detrás del editor flotante.
        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let respuesta = ui.allocate_rect(rect, egui::Sense::click_and_drag());
                self.procesar_camara(ctx, &respuesta);

                if let Some(visor) = &self.visor {
                    let visor = visor.clone();
                    let camara = self.camara;
                    let raiz = self.raiz;
                    ui.painter().add(egui::PaintCallback {
                        rect,
                        callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                            let px = info.viewport_in_pixels();
                            if px.width_px <= 0 || px.height_px <= 0 {
                                return;
                            }
                            if let Ok(renderer) = visor.lock() {
                                renderer.dibujar(
                                    painter.gl(),
                                    px.width_px,
                                    px.height_px,
                                    &camara,
                                    &raiz,
                                );
                            }
                        })),
                    });
                }

                if let Some(error) = &self.error_visor {
                    ui.colored_label(PELIGRO, format!("Visor 3D: {error}"));
                }
            });

        // Si el editor está oculto, un botón pequeño permite recuperarlo.
        if !self.editor_visible {
            egui::Area::new(egui::Id::new("abrir_editor"))
                .fixed_pos(egui::pos2(12.0, 12.0))
                .show(ctx, |ui| {
                    if boton_primario(ui, self.tx().editor).clicked() {
                        self.editor_visible = true;
                    }
                });
        }

        // Ayuda de cámara discreta, sobre el fondo claro del visor.
        egui::Area::new(egui::Id::new("ayuda_camara"))
            .fixed_pos(egui::pos2(
                12.0,
                (ctx.screen_rect().bottom() - 34.0).max(12.0),
            ))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(self.tx().ayuda_camara)
                        .color(egui::Color32::from_rgb(48, 58, 74)),
                );
            });

        // El editor flota sobre el visor y nunca sale de esta ventana.
        let mut editor_abierto = self.editor_visible;
        egui::Window::new(self.tx().editor)
            .id(egui::Id::new("editor_flotante"))
            .open(&mut editor_abierto)
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0))
            .default_width(420.0)
            .default_height((ctx.screen_rect().height() - 30.0).clamp(420.0, 640.0))
            .min_width(360.0)
            .max_height((ctx.screen_rect().height() - 20.0).max(200.0))
            .resizable(true)
            .collapsible(false)
            .constrain(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let pestanas = [
                        (0, self.tx().lienzo),
                        (1, self.tx().formas),
                        (2, self.tx().avanzado),
                        (3, self.tx().proyecto),
                    ];
                    for (i, texto) in pestanas {
                        if boton_pestana(ui, self.tab == i, texto).clicked() {
                            self.tab = i;
                        }
                    }
                });
                ui.add_space(4.0);

                let state_arc = self.state.clone();
                let mut state = state_arc.lock().unwrap();

                let num_keys = [
                    egui::Key::Num1,
                    egui::Key::Num2,
                    egui::Key::Num3,
                    egui::Key::Num4,
                    egui::Key::Num5,
                    egui::Key::Num6,
                    egui::Key::Num7,
                    egui::Key::Num8,
                ];
                for (i, key) in num_keys.iter().enumerate() {
                    if ui.input(|input| input.key_pressed(*key)) {
                        state.color = state.paleta[i];
                    }
                }

                match self.tab {
                    0 => self.ui_lienzo(ui, &mut state),
                    1 => self.ui_forma_tab(ui, &mut state),
                    2 => self.ui_avanzado(ui, &mut state),
                    3 => self.ui_proyecto(ui, &mut state),
                    _ => {}
                }
            });
        self.editor_visible = editor_abierto;

        // Borrar ya no destruye: mueve a la papelera, con o sin confirmación.
        self.resolver_borrado_pendiente(ctx);
        self.mostrar_dialogo(ctx);
        self.actualizar_historial(now);
        ctx.request_repaint();
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        if let (Some(gl), Some(visor)) = (gl, &self.visor)
            && let Ok(mut renderer) = visor.lock()
        {
            renderer.destruir(gl);
        }
    }
}

impl UiApp {
    fn btn_held(&mut self, ui: &egui::Ui, response: &egui::Response) -> bool {
        let id = response.id;
        if response.is_pointer_button_down_on() {
            let now = ui.input(|i| i.time);
            // Solo el botón que empezó la pulsación lleva el temporizador.
            // Antes el estado era compartido y los botones que no estaban
            // pulsados lo reiniciaban, así que un clic podía sumar varias
            // veces (por ejemplo, 0,40 en vez de 0,10).
            if self.btn_activo != Some(id) {
                self.btn_activo = Some(id);
                self.btn_inicio = now;
                self.btn_ultimo = now;
                return true;
            }
            let held = now - self.btn_inicio;
            let since_last = now - self.btn_ultimo;
            if (held < 0.5 && since_last >= 0.4) || (held >= 0.5 && since_last >= 0.08) {
                self.btn_ultimo = now;
                return true;
            }
            false
        } else {
            if self.btn_activo == Some(id) {
                self.btn_activo = None;
                self.btn_inicio = 0.0;
                self.btn_ultimo = 0.0;
            }
            false
        }
    }

    fn btn_repeat(&mut self, ui: &mut egui::Ui, text: &str) -> bool {
        // Los botones de − y + son de un solo carácter: no necesitan el mismo
        // ancho que un botón normal. Así las filas de posición y rotación
        // caben enteras en la ventana.
        let compacto = text.chars().count() <= 1;
        if compacto {
            ui.spacing_mut().interact_size.x = 26.0;
            ui.spacing_mut().button_padding.x = 6.0;
        }
        let btn = ui.add(egui::Button::new(text));
        self.btn_held(ui, &btn)
    }

    /// Una fila de parámetro numérico: etiqueta, botón −, campo editable y
    /// botón +. Devuelve `true` si el valor cambió.
    fn param_f32(&mut self, ui: &mut egui::Ui, etiqueta: &str, valor: &mut f32) -> bool {
        self.param_f32_rango(ui, etiqueta, valor, 0.1)
    }

    /// Igual que [`Self::param_f32`], pero con un mínimo distinto de `0.1`.
    ///
    /// El grosor del polígono usa mínimo `0.0`: con 0 el contorno queda plano.
    fn param_f32_rango(
        &mut self,
        ui: &mut egui::Ui,
        etiqueta: &str,
        valor: &mut f32,
        minimo: f32,
    ) -> bool {
        let antes = *valor;
        ui.horizontal(|ui| {
            ui.label(etiqueta);
            if self.btn_repeat(ui, "−") {
                *valor = (*valor - 0.1).max(minimo);
            }
            ui.add(egui::DragValue::new(valor).speed(0.05).range(minimo..=5.0));
            if self.btn_repeat(ui, "+") {
                *valor = (*valor + 0.1).min(5.0);
            }
        });
        *valor != antes
    }

    /// Fila del deslizador de segmentos (8..=64). Devuelve `true` si cambió.
    fn param_segmentos(&mut self, ui: &mut egui::Ui, valor: &mut usize) -> bool {
        let antes = *valor;
        ui.horizontal(|ui| {
            ui.label(self.tx().segmentos);
            ui.add(egui::Slider::new(valor, 8..=64).text(""));
        });
        *valor != antes
    }

    fn ui_lienzo(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().screen_rect().height() - 220.0).max(160.0))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("{} {}", self.tx().pintando, state.forma().nombre))
                        .color(TEXTO_SUAVE),
                );
                ui.separator();

                let a = state.forma_activa;
                let bloqueada = state.formas[a].bloqueada;
                let forma = &mut state.formas[a];

                match forma.tipo {
                    FormaTipo::Cubo
                    | FormaTipo::Cuboide
                    | FormaTipo::PirCuadrada
                    | FormaTipo::Cilindro
                    | FormaTipo::Cono
                    | FormaTipo::Poligono => {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.spacing_mut().button_padding.x = 7.0;
                            for i in 0..forma.pixeles.len() {
                                let label = format!("{} {}", self.tx().cara, i + 1);
                                if boton_pestana(ui, forma.cara_sel == i, &label).clicked() {
                                    forma.cara_sel = i;
                                    state.dirty = true;
                                }
                            }
                        });
                    }
                    FormaTipo::Esfera => {
                        subencabezado(ui, "Textura de la esfera (proyección equirrectangular):");
                    }
                    _ => {}
                }

                ui.separator();

                let tex_size = state.tex_size;
                let target = 280.0f32;
                let celda = (target / tex_size as f32).clamp(10.0, 35.0);
                let lado = tex_size as f32 * celda;
                // Centrado: deja el mismo aire a los dos lados del lienzo.
                let (resp, painter) = ui
                    .horizontal(|ui| {
                        ui.add_space(((ui.available_width() - lado) * 0.5).max(0.0));
                        ui.allocate_painter(
                            egui::Vec2::new(lado, lado),
                            egui::Sense::click_and_drag(),
                        )
                    })
                    .inner;
                let pixeles = &state.formas[a].pixeles[state.formas[a]
                    .cara_sel
                    .min(state.formas[a].pixeles.len() - 1)];
                for y in 0..tex_size {
                    for x in 0..tex_size {
                        let i = (y * tex_size + x) * 4;
                        let min = egui::pos2(
                            resp.rect.min.x + x as f32 * celda,
                            resp.rect.min.y + y as f32 * celda,
                        );
                        let rect =
                            egui::Rect::from_min_max(min, egui::pos2(min.x + celda, min.y + celda));
                        let c = egui::Color32::from_rgb(pixeles[i], pixeles[i + 1], pixeles[i + 2]);
                        painter.rect_filled(rect, 0.0, c);
                        painter.rect_stroke(
                            rect,
                            0.0,
                            egui::Stroke::new(1.0_f32, egui::Color32::GRAY),
                        );
                    }
                }

                if let Some(pos) = resp.hover_pos() {
                    let px = ((pos.x - resp.rect.min.x) / celda) as usize;
                    let py = ((pos.y - resp.rect.min.y) / celda) as usize;
                    if px < tex_size && py < tex_size {
                        // Pintar solo con el botón IZQUIERDO. Con el derecho se
                        // usa el gotero, y no debe pintar por el camino.
                        let is_painting = ui.input(|i| i.pointer.primary_down());
                        ui.label(format!("{} ({}, {})", self.tx().pixel, px, py));

                        let center = egui::pos2(
                            resp.rect.min.x + (px as f32 + 0.5) * celda,
                            resp.rect.min.y + (py as f32 + 0.5) * celda,
                        );
                        let r = state.tam_pincel as f32 * celda / 2.0;
                        if r > 0.0 {
                            painter.circle_stroke(
                                center,
                                r,
                                egui::Stroke::new(2.0_f32, egui::Color32::WHITE),
                            );
                        }

                        if is_painting && !bloqueada {
                            let t = state.tam_pincel;
                            let color = state.color;
                            let cs = state.formas[a]
                                .cara_sel
                                .min(state.formas[a].pixeles.len() - 1);
                            for y in py.saturating_sub(t / 2)..(py + t.div_ceil(2)).min(tex_size) {
                                for x in
                                    px.saturating_sub(t / 2)..(px + t.div_ceil(2)).min(tex_size)
                                {
                                    let i = (y * tex_size + x) * 4;
                                    state.formas[a].pixeles[cs][i..i + 4].copy_from_slice(&color);
                                }
                            }
                            state.marcar_pixeles();
                        }

                        if resp.secondary_clicked() {
                            let i = (py * tex_size + px) * 4;
                            let cs = state.formas[a]
                                .cara_sel
                                .min(state.formas[a].pixeles.len() - 1);
                            state.color = [
                                state.formas[a].pixeles[cs][i],
                                state.formas[a].pixeles[cs][i + 1],
                                state.formas[a].pixeles[cs][i + 2],
                                255,
                            ];
                        }
                    }
                }

                ui.separator();

                ui.label(self.tx().color);
                let paleta = state.paleta;
                ui.horizontal(|ui| {
                    for &c in &paleta {
                        let color = egui::Color32::from_rgb(c[0], c[1], c[2]);
                        let (id, rect) = ui.allocate_space(egui::vec2(24.0, 24.0));
                        let resp = ui.interact(rect, id, egui::Sense::click());
                        ui.painter().rect_filled(rect, 2.0, color);
                        ui.painter().rect_stroke(
                            rect,
                            2.0,
                            egui::Stroke::new(1.0_f32, egui::Color32::DARK_GRAY),
                        );
                        if resp.clicked() {
                            state.color = c;
                        }
                    }
                    if ui.button("+").clicked() {
                        self.show_color_picker = true;
                        self.picker_color = [state.color[0], state.color[1], state.color[2]];
                    }
                });

                if self.show_color_picker {
                    let mut open = true;
                    egui::Window::new(self.tx().selector_color)
                        .open(&mut open)
                        .default_width(300.0)
                        .show(ui.ctx(), |ui| {
                            ui.spacing_mut().slider_width = ui.available_width() - 10.0;
                            let mut c32 = egui::Color32::from_rgb(
                                self.picker_color[0],
                                self.picker_color[1],
                                self.picker_color[2],
                            );
                            if egui::color_picker::color_picker_color32(
                                ui,
                                &mut c32,
                                egui::color_picker::Alpha::Opaque,
                            ) {
                                self.picker_color = [c32[0], c32[1], c32[2]];
                                state.color = [c32[0], c32[1], c32[2], 255];
                            }
                        });
                    if !open {
                        self.show_color_picker = false;
                        let color = state.color;
                        if !self.custom_colors.contains(&color) {
                            self.custom_colors.push(color);
                        }
                    }
                }

                if !self.custom_colors.is_empty() {
                    ui.label(self.tx().colores_guardados);
                    ui.horizontal(|ui| {
                        let mut quitar = None;
                        for (i, &c) in self.custom_colors.iter().enumerate() {
                            let color = egui::Color32::from_rgb(c[0], c[1], c[2]);
                            let (id, rect) = ui.allocate_space(egui::vec2(24.0, 24.0));
                            let resp = ui.interact(rect, id, egui::Sense::click());
                            ui.painter().rect_filled(rect, 2.0, color);
                            ui.painter().rect_stroke(
                                rect,
                                2.0,
                                egui::Stroke::new(1.0_f32, egui::Color32::DARK_GRAY),
                            );
                            if resp.clicked() {
                                state.color = c;
                            }
                            if resp.secondary_clicked() {
                                quitar = Some(i);
                            }
                        }
                        if let Some(i) = quitar {
                            self.custom_colors.remove(i);
                        }
                    });
                }

                ui.separator();
                ui.add(egui::Slider::new(&mut state.tam_pincel, 0..=8).text(self.tx().pincel));

                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!bloqueada, egui::Button::new(self.tx().limpiar_cara))
                        .clicked()
                    {
                        let c = state.fill_color;
                        let cs = state.formas[a]
                            .cara_sel
                            .min(state.formas[a].pixeles.len() - 1);
                        for px in state.formas[a].pixeles[cs].as_chunks_mut::<4>().0 {
                            px.copy_from_slice(&c);
                        }
                        state.marcar_pixeles();
                    }
                    if ui
                        .add_enabled(!bloqueada, egui::Button::new(self.tx().llenar_todo))
                        .clicked()
                    {
                        let c = state.color;
                        for cara in state.formas[a].pixeles.iter_mut() {
                            for px in cara.as_chunks_mut::<4>().0 {
                                px.copy_from_slice(&c);
                            }
                        }
                        state.marcar_pixeles();
                    }
                });

                if !state.mensaje.is_empty() {
                    ui.label(&state.mensaje);
                }
            });
    }

    fn ui_forma_tab(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if boton_pestana(ui, self.subtab == 0, self.tx().formas).clicked() {
                self.subtab = 0;
            }
            if boton_pestana(ui, self.subtab == 1, self.tx().agrupaciones).clicked() {
                self.subtab = 1;
            }
            if boton_pestana(ui, self.subtab == 2, self.tx().extrusion).clicked() {
                self.subtab = 2;
            }
            if boton_pestana(ui, self.subtab == 3, self.tx().planos).clicked() {
                self.subtab = 3;
            }
        });
        ui.add_space(4.0);
        match self.subtab {
            0 => self.ui_forma(ui, state),
            1 => self.ui_grupos(ui, state),
            2 => self.ui_extrusion(ui, state),
            3 => self.ui_planos(ui, state),
            _ => {}
        }
    }

    fn ui_forma(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        ui.spacing_mut().interact_size.y = 28.0;
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().screen_rect().height() - 220.0).max(160.0))
            .show(ui, |ui| {
                encabezado(ui, self.tx().formas);
                ui.separator();

                // Las capas de un plano no aparecen en la lista de Formas: se
                // gestionan desde la subpestaña Planos.
                let indices: Vec<usize> = (0..state.formas.len())
                    .filter(|&i| state.plano_de_forma(i).is_none())
                    .collect();
                if state.plano_de_forma(state.forma_activa).is_some()
                    && let Some(&i) = indices.first()
                {
                    state.forma_activa = i;
                }

                let mut borrar: Option<usize> = None;
                let mut editar_poligono: Option<usize> = None;
                for &i in &indices {
                    let activa = state.forma_activa == i;
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(activa, &state.formas[i].nombre)
                            .clicked()
                        {
                            state.forma_activa = i;
                        }
                        let badge = match state.formas[i].tipo {
                            FormaTipo::Cubo => self.tx().cubo,
                            FormaTipo::Cuboide => self.tx().cuboide,
                            FormaTipo::PirCuadrada => self.tx().piramide,
                            FormaTipo::Esfera => self.tx().esfera,
                            FormaTipo::Cilindro => self.tx().cilindro,
                            FormaTipo::Cono => self.tx().cono,
                            FormaTipo::Capsula => self.tx().capsula,
                            FormaTipo::Plano => self.tx().plano,
                            FormaTipo::Poligono => self.tx().poligono,
                        };
                        ui.label(badge);
                        if state.formas[i].tipo == FormaTipo::Poligono && ui.button("✎").clicked()
                        {
                            editar_poligono = Some(i);
                        }
                        if ui.button("X").clicked() && state.formas.len() > 1 {
                            borrar = Some(i);
                        }
                        if ui.button("+").clicked() {
                            let mut f = state.formas[i].clone();
                            f.nombre = format!("{} (copia)", f.nombre);
                            f.posicion[0] += 1.5;
                            state.formas.insert(i + 1, f);
                            state.forma_activa = i + 1;
                            state.shape_dirty = true;
                            state.dirty = true;
                        }
                    });
                }
                if let Some(i) = borrar {
                    self.borrado_pendiente = Some(BorradoPendiente::Forma(i));
                }
                if let Some(i) = editar_poligono {
                    // Editar un polígono existente abandona cualquier borrador
                    // que estuviera en curso y ajusta la vista a su tamaño.
                    self.abrir_editor_poligono(state, i);
                    self.subtab = 2;
                }

                if let Some(borrador) = &self.poligono_borrador
                    && borrador.destino_plano.is_none()
                {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {}",
                                borrador.nombre,
                                self.tx().borrador
                            ))
                            .color(TEXTO_SUAVE),
                        );
                    });
                }

                // Add button at bottom, with dropdown
                let mut crear_poligono = false;
                let mut crear_plano = false;
                ui.horizontal(|ui| {
                    egui::menu::menu_button(
                        ui,
                        egui::RichText::new(self.tx().agregar).size(18.0),
                        |ui| {
                            fn add_forma(state: &mut SharedState, tipo: FormaTipo) {
                                let n = state.formas.len() + 1;
                                let mut f =
                                    FormaData::new(tipo, state.tex_size, format!("Forma {}", n));
                                f.posicion[0] = state.formas.len() as f32 * 1.5;
                                state.formas.push(f);
                                state.forma_activa = state.formas.len() - 1;
                                state.shape_dirty = true;
                                state.dirty = true;
                            }
                            if ui.button(self.tx().cubo).clicked() {
                                add_forma(state, FormaTipo::Cubo);
                                ui.close_menu();
                            }
                            if ui.button(self.tx().cuboide).clicked() {
                                add_forma(state, FormaTipo::Cuboide);
                                ui.close_menu();
                            }
                            if ui.button(self.tx().piramide).clicked() {
                                add_forma(state, FormaTipo::PirCuadrada);
                                ui.close_menu();
                            }
                            if ui.button(self.tx().esfera).clicked() {
                                add_forma(state, FormaTipo::Esfera);
                                ui.close_menu();
                            }
                            if ui.button(self.tx().cilindro).clicked() {
                                add_forma(state, FormaTipo::Cilindro);
                                ui.close_menu();
                            }
                            if ui.button(self.tx().cono).clicked() {
                                add_forma(state, FormaTipo::Cono);
                                ui.close_menu();
                            }
                            if ui.button(self.tx().capsula).clicked() {
                                add_forma(state, FormaTipo::Capsula);
                                ui.close_menu();
                            }
                            if ui.button(self.tx().plano).clicked() {
                                add_forma(state, FormaTipo::Plano);
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button(self.tx().poligono).clicked() {
                                crear_poligono = true;
                                ui.close_menu();
                            }
                            if ui.button(self.tx().nuevo_plano).clicked() {
                                crear_plano = true;
                                ui.close_menu();
                            }
                        },
                    );
                });
                if crear_poligono {
                    self.crear_borrador_poligono(state);
                }
                if crear_plano {
                    self.crear_plano_con_capa(state);
                }

                ui.separator();
                encabezado(ui, self.tx().forma_activa);
                ui.separator();

                if state.formas.is_empty() {
                    return;
                }
                if state.plano_de_forma(state.forma_activa).is_some() {
                    ui.label(egui::RichText::new(self.tx().capas_en_planos).color(TEXTO_SUAVE));
                    return;
                }
                let a = state.forma_activa;
                let forma = &mut state.formas[a];
                let mut changed = false;

                ui.horizontal(|ui| {
                    if ui
                        .button(if forma.bloqueada {
                            self.tx().desbloquear
                        } else {
                            self.tx().bloquear
                        })
                        .clicked()
                    {
                        forma.bloqueada = !forma.bloqueada;
                    }
                    if ui
                        .button(if forma.oculta {
                            self.tx().mostrar
                        } else {
                            self.tx().ocultar
                        })
                        .clicked()
                    {
                        forma.oculta = !forma.oculta;
                    }
                });
                ui.separator();

                if forma.bloqueada {
                    ui.label(self.tx().bloqueada);
                    return;
                }

                ui.horizontal(|ui| {
                    ui.label(self.tx().nombre);
                    ui.text_edit_singleline(&mut forma.nombre);
                });

                ui.separator();

                // Posición
                subencabezado(ui, self.tx().posicion);
                ui.horizontal(|ui| {
                    let change = |v: &mut f32, delta: f32| {
                        *v = ((*v + delta) * 10.0).round() / 10.0;
                    };
                    ui.label(self.tx().x);
                    if self.btn_repeat(ui, "−") {
                        change(&mut forma.posicion[0], -PASO_POSICION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut forma.posicion[0])
                            .speed(0.05)
                            .range(-10.0..=10.0),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut forma.posicion[0], PASO_POSICION);
                    }
                    ui.label(self.tx().y);
                    if self.btn_repeat(ui, "−") {
                        change(&mut forma.posicion[1], -PASO_POSICION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut forma.posicion[1])
                            .speed(0.05)
                            .range(-10.0..=10.0),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut forma.posicion[1], PASO_POSICION);
                    }
                    ui.label(self.tx().z);
                    if self.btn_repeat(ui, "−") {
                        change(&mut forma.posicion[2], -PASO_POSICION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut forma.posicion[2])
                            .speed(0.05)
                            .range(-10.0..=10.0),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut forma.posicion[2], PASO_POSICION);
                    }
                });

                ui.separator();

                // Rotación (grados en UI, radianes internos)
                subencabezado(ui, self.tx().rotacion);
                let mut rot_deg = [
                    forma.rotacion[0].to_degrees(),
                    forma.rotacion[1].to_degrees(),
                    forma.rotacion[2].to_degrees(),
                ];
                let old_rot = rot_deg;
                ui.horizontal(|ui| {
                    let change = |v: &mut f32, delta: f32| {
                        *v = ((*v + delta) * 10.0).round() / 10.0;
                    };
                    ui.label(self.tx().x);
                    if self.btn_repeat(ui, "−") {
                        change(&mut rot_deg[0], -PASO_ROTACION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut rot_deg[0])
                            .speed(0.5)
                            .range(-180.0..=180.0)
                            .suffix("°"),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut rot_deg[0], PASO_ROTACION);
                    }
                    ui.label(self.tx().y);
                    if self.btn_repeat(ui, "−") {
                        change(&mut rot_deg[1], -PASO_ROTACION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut rot_deg[1])
                            .speed(0.5)
                            .range(-180.0..=180.0)
                            .suffix("°"),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut rot_deg[1], PASO_ROTACION);
                    }
                    ui.label(self.tx().z);
                    if self.btn_repeat(ui, "−") {
                        change(&mut rot_deg[2], -PASO_ROTACION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut rot_deg[2])
                            .speed(0.5)
                            .range(-180.0..=180.0)
                            .suffix("°"),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut rot_deg[2], PASO_ROTACION);
                    }
                });
                if rot_deg != old_rot {
                    forma.rotacion = [
                        rot_deg[0].to_radians(),
                        rot_deg[1].to_radians(),
                        rot_deg[2].to_radians(),
                    ];
                }

                ui.separator();

                let tx = self.tx();

                // Parámetros según tipo. Cada fila es la misma pieza de interfaz,
                // así que vive en `param_f32` / `param_segmentos` en vez de estar
                // copiada para cada forma.
                match forma.tipo {
                    FormaTipo::Cubo => {
                        if self.param_f32(ui, tx.escala, &mut forma.cubo_escala) {
                            forma.actualizar_vertices();
                            changed = true;
                        }
                    }
                    FormaTipo::Cuboide => {
                        let mut c = self.param_f32(ui, tx.ancho, &mut forma.cuboide_ancho);
                        c |= self.param_f32(ui, tx.alto, &mut forma.cuboide_alto);
                        c |= self.param_f32(ui, tx.profundo, &mut forma.cuboide_profundo);
                        if c {
                            forma.actualizar_vertices();
                            changed = true;
                        }
                    }
                    FormaTipo::PirCuadrada => {
                        if self.param_f32(ui, tx.escala, &mut forma.pyramid_scale) {
                            forma.actualizar_vertices();
                            changed = true;
                        }
                    }
                    FormaTipo::Esfera => {
                        let mut c = self.param_f32(ui, tx.radio, &mut forma.esfera_radio);
                        c |= self.param_segmentos(ui, &mut forma.segmentos);
                        changed |= c;
                    }
                    FormaTipo::Cilindro => {
                        let mut c = self.param_f32(ui, tx.radio, &mut forma.cilindro_radio);
                        c |= self.param_f32(ui, tx.alto, &mut forma.cilindro_alto);
                        c |= self.param_segmentos(ui, &mut forma.segmentos);
                        changed |= c;
                    }
                    FormaTipo::Cono => {
                        let mut c = self.param_f32(ui, tx.radio_base, &mut forma.cono_radio);
                        c |= self.param_f32(ui, tx.alto, &mut forma.cono_alto);
                        c |= self.param_segmentos(ui, &mut forma.segmentos);
                        changed |= c;
                    }
                    FormaTipo::Capsula => {
                        let mut c = self.param_f32(ui, tx.ancho, &mut forma.capsula_ancho);
                        c |= self.param_f32(ui, tx.alto, &mut forma.capsula_alto);
                        c |= self.param_segmentos(ui, &mut forma.segmentos);
                        changed |= c;
                    }
                    FormaTipo::Plano => {
                        let mut c = self.param_f32(ui, tx.ancho, &mut forma.plano_ancho);
                        c |= self.param_f32(ui, tx.alto, &mut forma.plano_alto);
                        changed |= c;
                    }
                    FormaTipo::Poligono => {
                        // El contorno se edita en la subpestaña Extrusión; aquí
                        // queda el tamaño, que es lo que más se toca al final.
                        changed |= self.param_f32(ui, tx.escala, &mut forma.poligono_escala);
                    }
                }

                ui.separator();
                subencabezado(ui, tx.material);
                let mat_old = forma.material;
                ui.horizontal(|ui| {
                    for (tipo, texto) in [
                        (MaterialTipo::Plastico, tx.mat_plastico),
                        (MaterialTipo::Metal, tx.mat_metal),
                        (MaterialTipo::Mate, tx.mat_mate),
                        (MaterialTipo::Espejo, tx.mat_espejo),
                    ] {
                        if boton_pestana(ui, forma.material == tipo, texto).clicked() {
                            forma.material = tipo;
                        }
                    }
                });
                if forma.material != mat_old {
                    state.shape_dirty = true;
                    state.dirty = true;
                }

                subencabezado(ui, self.tx().transparencia);
                if ui
                    .add(egui::Slider::new(&mut forma.transparencia, 0.0..=1.0).show_value(true))
                    .changed()
                {
                    state.shape_dirty = true;
                    state.dirty = true;
                }

                if changed {
                    state.shape_dirty = true;
                    state.dirty = true;
                }
            });
    }

    fn ui_grupos(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().screen_rect().height() - 220.0).max(160.0))
            .show(ui, |ui| {
                encabezado(ui, self.tx().agrupaciones);
                ui.separator();

                // Lista de grupos normales. Los planos viven en su propia
                // subpestaña y no deben aparecer aquí.
                let indices: Vec<usize> = (0..state.grupos.len())
                    .filter(|&i| !state.grupos[i].es_plano)
                    .collect();
                if !indices.contains(&self.grupo_activo)
                    && let Some(&i) = indices.first()
                {
                    self.grupo_activo = i;
                }

                let mut borrar: Option<usize> = None;
                for &i in &indices {
                    let grupo = &state.grupos[i];
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(self.grupo_activo == i, &grupo.nombre)
                            .clicked()
                        {
                            self.grupo_activo = i;
                        }
                        if ui.button("X").clicked() {
                            borrar = Some(i);
                        }
                    });
                }
                if let Some(i) = borrar {
                    self.borrado_pendiente = Some(BorradoPendiente::Grupo(i));
                }
                if ui.button(self.tx().nuevo_grupo).clicked() {
                    self.grupo_activo = state.crear_grupo();
                }

                ui.separator();

                if indices.is_empty() {
                    ui.label(self.tx().ninguno);
                    return;
                }
                let g = if indices.contains(&self.grupo_activo) {
                    self.grupo_activo
                } else {
                    indices[0]
                };
                self.grupo_activo = g;
                let grupo = &mut state.grupos[g];

                encabezado(ui, &grupo.nombre);
                ui.label(self.tx().nombre);
                ui.text_edit_singleline(&mut grupo.nombre);
                if ui
                    .checkbox(&mut grupo.exportar_como_grupo, self.tx().exportar_grupo)
                    .changed()
                {
                    state.dirty = true;
                }

                ui.separator();
                ui.label(self.tx().bloquear_direccion);

                // Posición del grupo
                subencabezado(ui, self.tx().posicion);
                ui.horizontal(|ui| {
                    let change =
                        |v: &mut f32, delta: f32| *v = ((*v + delta) * 10.0).round() / 10.0;
                    ui.label(self.tx().x);
                    if self.btn_repeat(ui, "−") {
                        change(&mut grupo.posicion[0], -PASO_POSICION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut grupo.posicion[0])
                            .speed(0.05)
                            .range(-10.0..=10.0),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut grupo.posicion[0], PASO_POSICION);
                    }
                    ui.label(self.tx().y);
                    if self.btn_repeat(ui, "−") {
                        change(&mut grupo.posicion[1], -PASO_POSICION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut grupo.posicion[1])
                            .speed(0.05)
                            .range(-10.0..=10.0),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut grupo.posicion[1], PASO_POSICION);
                    }
                    ui.label(self.tx().z);
                    if self.btn_repeat(ui, "−") {
                        change(&mut grupo.posicion[2], -PASO_POSICION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut grupo.posicion[2])
                            .speed(0.05)
                            .range(-10.0..=10.0),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut grupo.posicion[2], PASO_POSICION);
                    }
                });

                ui.separator();

                // Rotación del grupo (grados)
                subencabezado(ui, self.tx().rotacion);
                let mut rot_deg = [
                    grupo.rotacion[0].to_degrees(),
                    grupo.rotacion[1].to_degrees(),
                    grupo.rotacion[2].to_degrees(),
                ];
                let old_rot = rot_deg;
                ui.horizontal(|ui| {
                    let change = |v: &mut f32, delta: f32| {
                        *v = ((*v + delta) * 10.0).round() / 10.0;
                    };
                    ui.label(self.tx().x);
                    if self.btn_repeat(ui, "−") {
                        change(&mut rot_deg[0], -PASO_ROTACION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut rot_deg[0])
                            .speed(0.5)
                            .range(-180.0..=180.0)
                            .suffix("°"),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut rot_deg[0], PASO_ROTACION);
                    }
                    ui.label(self.tx().y);
                    if self.btn_repeat(ui, "−") {
                        change(&mut rot_deg[1], -PASO_ROTACION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut rot_deg[1])
                            .speed(0.5)
                            .range(-180.0..=180.0)
                            .suffix("°"),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut rot_deg[1], PASO_ROTACION);
                    }
                    ui.label(self.tx().z);
                    if self.btn_repeat(ui, "−") {
                        change(&mut rot_deg[2], -PASO_ROTACION);
                    }
                    ui.add(
                        egui::DragValue::new(&mut rot_deg[2])
                            .speed(0.5)
                            .range(-180.0..=180.0)
                            .suffix("°"),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut rot_deg[2], PASO_ROTACION);
                    }
                });
                if rot_deg != old_rot {
                    grupo.rotacion = [
                        rot_deg[0].to_radians(),
                        rot_deg[1].to_radians(),
                        rot_deg[2].to_radians(),
                    ];
                    state.dirty = true;
                }

                ui.separator();

                // Escala del grupo
                subencabezado(ui, self.tx().escala);
                let old_escala = grupo.escala;
                ui.horizontal(|ui| {
                    let change = |v: &mut f32, delta: f32| {
                        *v = ((*v + delta) * 100.0).round() / 100.0;
                    };
                    ui.label(self.tx().x);
                    if self.btn_repeat(ui, "−") {
                        change(&mut grupo.escala[0], -PASO_ESCALA);
                    }
                    ui.add(
                        egui::DragValue::new(&mut grupo.escala[0])
                            .speed(0.01)
                            .range(0.1..=10.0),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut grupo.escala[0], PASO_ESCALA);
                    }
                    ui.label(self.tx().y);
                    if self.btn_repeat(ui, "−") {
                        change(&mut grupo.escala[1], -PASO_ESCALA);
                    }
                    ui.add(
                        egui::DragValue::new(&mut grupo.escala[1])
                            .speed(0.01)
                            .range(0.1..=10.0),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut grupo.escala[1], PASO_ESCALA);
                    }
                    ui.label(self.tx().z);
                    if self.btn_repeat(ui, "−") {
                        change(&mut grupo.escala[2], -PASO_ESCALA);
                    }
                    ui.add(
                        egui::DragValue::new(&mut grupo.escala[2])
                            .speed(0.01)
                            .range(0.1..=10.0),
                    );
                    if self.btn_repeat(ui, "+") {
                        change(&mut grupo.escala[2], PASO_ESCALA);
                    }
                });
                if grupo.escala != old_escala {
                    state.dirty = true;
                }

                ui.separator();

                // Miembros del grupo
                ui.label(self.tx().miembros);
                let miembro_count = state.formas.iter().filter(|f| f.grupo == Some(g)).count();
                if miembro_count == 0 {
                    ui.label(self.tx().ninguno);
                }
                for fi in 0..state.formas.len() {
                    if state.formas[fi].grupo == Some(g) {
                        ui.horizontal(|ui| {
                            ui.label(&state.formas[fi].nombre);
                            if ui.button(self.tx().quitar_del_grupo).clicked() {
                                state.asignar_grupo(fi, None);
                                state.shape_dirty = true;
                                state.dirty = true;
                            }
                        });
                    }
                }

                ui.separator();

                // Añadir formas del grupo (las que no tienen grupo)
                ui.label(self.tx().anadir_a_grupo);
                for fi in 0..state.formas.len() {
                    // Las capas de un plano no se meten en grupos normales.
                    if state.formas[fi].grupo.is_none() && state.plano_de_forma(fi).is_none() {
                        ui.horizontal(|ui| {
                            ui.label(&state.formas[fi].nombre);
                            if ui.button("+").clicked() {
                                state.asignar_grupo(fi, Some(g));
                                state.shape_dirty = true;
                                state.dirty = true;
                            }
                        });
                    }
                }

                ui.separator();
                ui.separator();
            });
    }

    // -- Planos: grupos con capas de polígonos planos -----------------------

    /// Pantalla de la subpestaña Planos.
    fn ui_planos(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        ui.spacing_mut().interact_size.y = 28.0;
        if let Some(borrador) = self.poligono_borrador.clone()
            && borrador.destino_plano.is_some()
        {
            self.ui_borrador_poligono(ui, state, borrador);
            return;
        }
        if let Some(i) = self.poligono_editando
            && i < state.formas.len()
            && state.plano_de_forma(i).is_some()
        {
            self.ui_editar_poligono(ui, state, i);
            return;
        }
        self.ui_lista_planos(ui, state);
    }

    fn ui_lista_planos(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().screen_rect().height() - 220.0).max(160.0))
            .show(ui, |ui| {
                encabezado(ui, self.tx().planos);
                ui.label(egui::RichText::new(self.tx().planos_ayuda).color(TEXTO_SUAVE));
                ui.separator();

                let planos: Vec<usize> = (0..state.grupos.len())
                    .filter(|&g| state.grupos[g].es_plano)
                    .collect();

                let mut borrar_plano: Option<usize> = None;
                for &g in &planos {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(self.plano_sel == Some(g), &state.grupos[g].nombre)
                            .clicked()
                        {
                            self.plano_sel = Some(g);
                        }
                        let n = state.formas.iter().filter(|f| f.grupo == Some(g)).count();
                        let etiqueta = if n == 1 {
                            self.tx().capa
                        } else {
                            self.tx().capas
                        };
                        ui.label(
                            egui::RichText::new(format!("{} {}", n, etiqueta)).color(TEXTO_SUAVE),
                        );
                        if ui.button("X").clicked() {
                            borrar_plano = Some(g);
                        }
                    });
                }
                if let Some(g) = borrar_plano {
                    self.borrado_pendiente = Some(BorradoPendiente::Plano(g));
                }
                if ui.button(self.tx().nuevo_plano).clicked() {
                    self.crear_plano_con_capa(state);
                }

                ui.separator();

                if planos.is_empty() {
                    ui.add_space(16.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new(self.tx().dibuja_plano).color(TEXTO_SUAVE));
                    });
                    return;
                }
                if self.plano_sel.is_none_or(|g| !state.es_plano(g)) {
                    self.plano_sel = Some(planos[0]);
                }
                let g = self.plano_sel.unwrap_or(planos[0]);
                if !state.es_plano(g) {
                    return;
                }

                // Nombre y transformación del plano (se aplica a sus capas).
                encabezado(ui, &state.grupos[g].nombre.clone());
                ui.horizontal(|ui| {
                    ui.label(self.tx().nombre);
                    ui.text_edit_singleline(&mut state.grupos[g].nombre);
                });

                subencabezado(ui, self.tx().posicion);
                ui.horizontal(|ui| {
                    let change =
                        |v: &mut f32, delta: f32| *v = ((*v + delta) * 10.0).round() / 10.0;
                    let etiquetas = [self.tx().x, self.tx().y, self.tx().z];
                    for (eje, valor) in state.grupos[g].posicion.iter_mut().enumerate() {
                        ui.label(etiquetas[eje]);
                        if self.btn_repeat(ui, "−") {
                            change(valor, -PASO_POSICION);
                        }
                        ui.add(egui::DragValue::new(valor).speed(0.05).range(-10.0..=10.0));
                        if self.btn_repeat(ui, "+") {
                            change(valor, PASO_POSICION);
                        }
                    }
                });

                subencabezado(ui, self.tx().rotacion);
                let mut rot_deg = [
                    state.grupos[g].rotacion[0].to_degrees(),
                    state.grupos[g].rotacion[1].to_degrees(),
                    state.grupos[g].rotacion[2].to_degrees(),
                ];
                let old_rot = rot_deg;
                ui.horizontal(|ui| {
                    let change =
                        |v: &mut f32, delta: f32| *v = ((*v + delta) * 10.0).round() / 10.0;
                    let etiquetas = [self.tx().x, self.tx().y, self.tx().z];
                    for (eje, valor) in rot_deg.iter_mut().enumerate() {
                        ui.label(etiquetas[eje]);
                        if self.btn_repeat(ui, "−") {
                            change(valor, -PASO_ROTACION);
                        }
                        ui.add(
                            egui::DragValue::new(valor)
                                .speed(0.5)
                                .range(-180.0..=180.0)
                                .suffix("°"),
                        );
                        if self.btn_repeat(ui, "+") {
                            change(valor, PASO_ROTACION);
                        }
                    }
                });
                if rot_deg != old_rot {
                    state.grupos[g].rotacion = [
                        rot_deg[0].to_radians(),
                        rot_deg[1].to_radians(),
                        rot_deg[2].to_radians(),
                    ];
                    state.dirty = true;
                }

                subencabezado(ui, self.tx().escala);
                let old_escala = state.grupos[g].escala;
                ui.horizontal(|ui| {
                    let change =
                        |v: &mut f32, delta: f32| *v = ((*v + delta) * 100.0).round() / 100.0;
                    let etiquetas = [self.tx().x, self.tx().y, self.tx().z];
                    for (eje, valor) in state.grupos[g].escala.iter_mut().enumerate() {
                        ui.label(etiquetas[eje]);
                        if self.btn_repeat(ui, "−") {
                            change(valor, -PASO_ESCALA);
                        }
                        ui.add(egui::DragValue::new(valor).speed(0.01).range(0.1..=10.0));
                        if self.btn_repeat(ui, "+") {
                            change(valor, PASO_ESCALA);
                        }
                    }
                });
                if state.grupos[g].escala[2] != old_escala[2] {
                    // La separación se mide en el mundo: al cambiar la escala
                    // Z hay que repartir las capas otra vez.
                    state.reapilar_capas(g);
                }
                if state.grupos[g].escala != old_escala {
                    state.dirty = true;
                }

                ui.separator();
                subencabezado(ui, self.tx().color);
                ui.horizontal_wrapped(|ui| {
                    // Muestra grande del color actual, para saber con qué se
                    // van a rellenar las capas.
                    let (_, rect) = ui.allocate_space(egui::vec2(22.0, 22.0));
                    ui.painter().rect_filled(
                        rect,
                        2.0,
                        egui::Color32::from_rgb(state.color[0], state.color[1], state.color[2]),
                    );
                    ui.painter()
                        .rect_stroke(rect, 2.0, egui::Stroke::new(2.0_f32, ACENTO));
                    for &c in &state.paleta {
                        let color = egui::Color32::from_rgb(c[0], c[1], c[2]);
                        let (id, rect) = ui.allocate_space(egui::vec2(22.0, 22.0));
                        let resp = ui.interact(rect, id, egui::Sense::click());
                        ui.painter().rect_filled(rect, 2.0, color);
                        let borde = if state.color == c { ACENTO } else { BORDE };
                        ui.painter()
                            .rect_stroke(rect, 2.0, egui::Stroke::new(1.0_f32, borde));
                        if resp.clicked() {
                            state.color = c;
                        }
                    }
                });

                ui.separator();
                subencabezado(ui, self.tx().capas);
                // Se muestran de arriba (frente) a abajo (fondo), como en un
                // programa de dibujo por capas.
                let mut capas = state.capas_ordenadas(g);
                capas.reverse();
                if capas.is_empty() {
                    ui.label(self.tx().ninguno);
                }
                let mut editar: Option<usize> = None;
                let mut borrar_capa: Option<usize> = None;
                let mut rellenar: Option<usize> = None;
                let mut duplicar: Option<usize> = None;
                let mut subir: Option<usize> = None;
                let mut bajar: Option<usize> = None;
                let mut alternar: Option<usize> = None;
                for &i in &capas {
                    let es_frente = capas.first() == Some(&i);
                    let es_fondo = capas.last() == Some(&i);
                    ui.horizontal(|ui| {
                        let c = state.formas[i]
                            .pixeles
                            .first()
                            .and_then(|p| p.get(0..4))
                            .map(|p| [p[0], p[1], p[2], 255])
                            .unwrap_or([255, 255, 255, 255]);
                        let (id, rect) = ui.allocate_space(egui::vec2(18.0, 18.0));
                        let resp = ui.interact(rect, id, egui::Sense::click());
                        ui.painter().rect_filled(
                            rect,
                            2.0,
                            egui::Color32::from_rgb(c[0], c[1], c[2]),
                        );
                        ui.painter()
                            .rect_stroke(rect, 2.0, egui::Stroke::new(1.0_f32, BORDE));
                        if resp.clicked() {
                            state.color = c;
                        }
                        let nombre = if state.formas[i].oculta {
                            egui::RichText::new(state.formas[i].nombre.clone()).weak()
                        } else {
                            egui::RichText::new(state.formas[i].nombre.clone())
                        };
                        if ui
                            .selectable_label(state.forma_activa == i, nombre)
                            .clicked()
                        {
                            state.forma_activa = i;
                        }
                        if ui
                            .add_enabled(!es_frente, egui::Button::new("↑"))
                            .on_hover_text(self.tx().subir)
                            .clicked()
                        {
                            subir = Some(i);
                        }
                        if ui
                            .add_enabled(!es_fondo, egui::Button::new("↓"))
                            .on_hover_text(self.tx().bajar)
                            .clicked()
                        {
                            bajar = Some(i);
                        }
                        let visibilidad = if state.formas[i].oculta {
                            self.tx().mostrar
                        } else {
                            self.tx().ocultar
                        };
                        if ui.button(visibilidad).clicked() {
                            alternar = Some(i);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        if ui.button(self.tx().editar_poligono).clicked() {
                            editar = Some(i);
                        }
                        if ui.button(self.tx().rellenar).clicked() {
                            rellenar = Some(i);
                        }
                        if ui.button(self.tx().duplicar).clicked() {
                            duplicar = Some(i);
                        }
                        if ui.button("X").clicked() {
                            borrar_capa = Some(i);
                        }
                    });
                    ui.add_space(4.0);
                }
                if let Some(i) = subir {
                    state.mover_capa(i, true);
                }
                if let Some(i) = bajar {
                    state.mover_capa(i, false);
                }
                if let Some(i) = alternar {
                    state.alternar_oculta(i);
                }
                if let Some(i) = duplicar {
                    self.duplicar_capa(state, i);
                }
                if let Some(i) = rellenar {
                    let color = state.color;
                    state.rellenar_forma(i, color);
                }
                if let Some(i) = borrar_capa {
                    self.borrado_pendiente = Some(BorradoPendiente::Capa(i));
                }
                if let Some(i) = editar {
                    self.abrir_editor_poligono(state, i);
                    self.plano_sel = Some(g);
                    self.subtab = 3;
                }

                ui.add_space(8.0);
                if boton_primario(ui, self.tx().anadir_capa).clicked() {
                    self.crear_borrador_capa(state, g);
                }
            });
    }

    // -- Extrusión: lista y editor de polígonos -----------------------------

    /// Nombre libre para el próximo polígono: «Polígono 1», «Polígono 2»…
    ///
    /// Se buscan nombres ya usados para que borrar uno y crear otro no repita
    /// el mismo nombre.
    fn siguiente_nombre_poligono(&self, state: &SharedState) -> String {
        let base = self.tx().poligono;
        let mut n = 1;
        loop {
            let candidato = format!("{} {}", base, n);
            if !state.formas.iter().any(|f| f.nombre == candidato) {
                return candidato;
            }
            n += 1;
        }
    }

    /// Empieza un polígono nuevo. Todavía no toca el proyecto: vive en
    /// `poligono_borrador` hasta que el usuario pulsa «Listo».
    fn crear_borrador_poligono(&mut self, state: &mut SharedState) {
        let nombre = self.siguiente_nombre_poligono(state);
        self.poligono_editando = None;
        self.poligono_borrador = Some(BorradorPoligono {
            nombre,
            puntos: Vec::new(),
            profundidad: 1.0,
            cerrado: false,
            error: None,
            destino_plano: None,
        });
        self.poligono_vista = 2.5;
        self.poligono_centro = [0.0, 0.0];
        self.poligono_ajuste = 0.25;
        self.poligono_vertice = None;
        self.subtab = 2;
    }

    /// Convierte el borrador en una forma real del proyecto.
    fn confirmar_poligono(&mut self, state: &mut SharedState) {
        let Some(borrador) = self.poligono_borrador.clone() else {
            return;
        };
        if let Err(e) = contorno_valido(&borrador.puntos) {
            let texto = format!("{}: {}", self.tx().contorno_invalido, e);
            if let Some(b) = &mut self.poligono_borrador {
                b.error = Some(texto);
            }
            return;
        }

        // Se guardan los puntos relativos a su centro y el centro pasa a ser
        // la posición de la forma: queda donde se dibujó, pero gira sobre sí
        // misma.
        let (relativos, centro) = FormaData::contorno_centrado(&borrador.puntos);

        // Si el borrador era una capa, la forma nace plana (grosor 0), dentro
        // del grupo del plano y con su Z de apilado.
        if let Some(g) = borrador
            .destino_plano
            .filter(|&g| state.grupos.get(g).is_some_and(|gr| gr.es_plano))
        {
            let grupo = state.grupos[g].clone();
            let local_centro = plano_a_local(&grupo, centro);
            let mut forma =
                FormaData::nuevo_poligono(relativos, 0.0, state.tex_size, borrador.nombre);
            forma.grupo = Some(g);
            forma.posicion = [local_centro[0], local_centro[1], state.siguiente_z_capa(g)];
            // Cada capa nace rellena con el color elegido en el lienzo.
            let color = state.color;
            if let Some(cara) = forma.pixeles.first_mut() {
                for px in cara.as_chunks_mut::<4>().0 {
                    px.copy_from_slice(&color);
                }
            }
            state.formas.push(forma);
            state.forma_activa = state.formas.len() - 1;
            state.reapilar_capas(g);
            state.shape_dirty = true;
            state.dirty = true;

            self.poligono_borrador = None;
            self.poligono_editando = Some(state.forma_activa);
            self.plano_sel = Some(g);
            return;
        }

        let mut forma = FormaData::nuevo_poligono(
            relativos,
            borrador.profundidad,
            state.tex_size,
            borrador.nombre,
        );
        forma.posicion = [centro[0], centro[1], 0.0];
        state.formas.push(forma);
        state.forma_activa = state.formas.len() - 1;
        state.shape_dirty = true;
        state.dirty = true;

        self.poligono_borrador = None;
        self.poligono_editando = Some(state.forma_activa);
    }

    /// Nombre libre para una capa: «Capa 1», «Capa 2»… dentro de un plano.
    fn siguiente_nombre_capa(&self, state: &SharedState, g: usize) -> String {
        let base = self.tx().capa;
        let mut n = 1;
        loop {
            let candidato = format!("{} {}", base, n);
            let usado = state
                .formas
                .iter()
                .any(|f| f.grupo == Some(g) && f.nombre == candidato);
            if !usado {
                return candidato;
            }
            n += 1;
        }
    }

    /// Crea un plano vacío y abre el borrador de su capa base.
    fn crear_plano_con_capa(&mut self, state: &mut SharedState) {
        let g = state.crear_plano();
        self.plano_sel = Some(g);
        self.crear_borrador_capa(state, g);
        state.dirty = true;
    }

    /// Empieza a dibujar una capa nueva para el plano `g`.
    fn crear_borrador_capa(&mut self, state: &mut SharedState, g: usize) {
        if !state.es_plano(g) {
            return;
        }
        let nombre = self.siguiente_nombre_capa(state, g);
        self.poligono_editando = None;
        self.poligono_borrador = Some(BorradorPoligono {
            nombre,
            puntos: Vec::new(),
            profundidad: 0.0,
            cerrado: false,
            error: None,
            destino_plano: Some(g),
        });
        self.poligono_vista = 2.5;
        self.poligono_centro = [state.grupos[g].posicion[0], state.grupos[g].posicion[1]];
        self.poligono_ajuste = 0.25;
        self.poligono_vertice = None;
        self.subtab = 3;
    }

    /// Duplica una capa existente justo encima de ella.
    ///
    /// La copia conserva contorno, escala, color y textura; solo cambia el
    /// nombre y la Z. Se apila en su hueco para no tapar a la capa siguiente.
    fn duplicar_capa(&mut self, state: &mut SharedState, i: usize) -> Option<usize> {
        let g = state.plano_de_forma(i)?;
        let mut copia = state.formas.get(i)?.clone();
        copia.nombre = self.siguiente_nombre_capa(state, g);
        // La copia nace visible: si el original estaba oculto, el usuario
        // necesita ver que la duplicación ha funcionado.
        copia.oculta = false;
        copia.posicion[2] += state.paso_capa(g) * 0.5;
        copia.revision = copia.revision.wrapping_add(1);
        state.formas.push(copia);
        let nuevo = state.formas.len() - 1;
        state.reapilar_capas(g);
        state.forma_activa = nuevo;
        state.shape_dirty = true;
        state.dirty = true;
        self.plano_sel = Some(g);
        Some(nuevo)
    }

    /// Abre el editor de un polígono que ya existe y ajusta la vista a su
    /// tamaño para que quepa entero en el lienzo.
    fn abrir_editor_poligono(&mut self, state: &mut SharedState, i: usize) {
        self.poligono_borrador = None;
        self.poligono_editando = Some(i);
        state.forma_activa = i;
        let forma = &state.formas[i];
        let escala = forma.poligono_escala.max(0.01);
        let centro_local = [forma.posicion[0], forma.posicion[1]];
        // Las capas viven en coordenadas locales del plano, pero el lienzo
        // trabaja en coordenadas del mundo.
        let grupo = state.plano_de_forma(i).map(|g| state.grupos[g].clone());
        let a_mundo = |p: [f32; 2]| match &grupo {
            Some(g) => plano_a_mundo(g, p),
            None => p,
        };
        let centro_mundo = a_mundo(centro_local);
        let extension = forma.poligono_puntos.iter().fold(0.0f32, |m, p| {
            let mundo = a_mundo([
                centro_local[0] + p[0] * escala,
                centro_local[1] + p[1] * escala,
            ]);
            m.max((mundo[0] - centro_mundo[0]).abs())
                .max((mundo[1] - centro_mundo[1]).abs())
        });
        self.poligono_vista = (extension * 1.2).max(1.0);
        // El lienzo muestra coordenadas del mundo; se centra en el polígono
        // para que se vea entero aunque se dibujara lejos del origen.
        self.poligono_centro = centro_mundo;
        self.poligono_vertice = None;
    }

    /// Pantalla de la subpestaña Extrusión.
    fn ui_extrusion(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        ui.spacing_mut().interact_size.y = 28.0;
        if let Some(borrador) = self.poligono_borrador.clone() {
            self.ui_borrador_poligono(ui, state, borrador);
            return;
        }
        if let Some(i) = self.poligono_editando {
            // Las capas se editan en su propia subpestaña, no aquí.
            if i < state.formas.len()
                && state.formas[i].tipo == FormaTipo::Poligono
                && state.plano_de_forma(i).is_none()
            {
                self.ui_editar_poligono(ui, state, i);
                return;
            }
            self.poligono_editando = None;
        }
        self.ui_lista_poligonos(ui, state);
    }

    fn ui_lista_poligonos(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().screen_rect().height() - 220.0).max(160.0))
            .show(ui, |ui| {
                encabezado(ui, self.tx().extrusion);
                ui.separator();

                let indices: Vec<usize> = (0..state.formas.len())
                    .filter(|&i| {
                        state.formas[i].tipo == FormaTipo::Poligono
                            && state.plano_de_forma(i).is_none()
                    })
                    .collect();

                if indices.is_empty() {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new(self.tx().dibuja_poligono).color(TEXTO_SUAVE));
                        ui.add_space(12.0);
                        if boton_primario(ui, self.tx().crear_poligono).clicked() {
                            self.crear_borrador_poligono(state);
                        }
                    });
                    return;
                }

                subencabezado(ui, self.tx().poligonos);
                let mut editar: Option<usize> = None;
                for &i in &indices {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(state.forma_activa == i, &state.formas[i].nombre)
                            .clicked()
                        {
                            state.forma_activa = i;
                        }
                        ui.label(
                            egui::RichText::new(format!(
                                "{} {}",
                                state.formas[i].poligono_puntos.len(),
                                self.tx().lados
                            ))
                            .color(TEXTO_SUAVE),
                        );
                        if ui.button(self.tx().editar_poligono).clicked() {
                            editar = Some(i);
                        }
                    });
                }
                if let Some(i) = editar {
                    self.abrir_editor_poligono(state, i);
                }

                ui.add_space(8.0);
                if boton_primario(ui, self.tx().nuevo_poligono).clicked() {
                    self.crear_borrador_poligono(state);
                }
            });
    }

    /// Cabecera común de los dos lienzos de polígono (borrador y edición).
    fn cabecera_poligono(&self, ui: &mut egui::Ui, nombre: &str, es_capa: bool) {
        encabezado(ui, nombre);
        let ayuda = if es_capa {
            self.tx().dibuja_capa
        } else {
            self.tx().dibuja_poligono
        };
        ui.label(egui::RichText::new(ayuda).color(TEXTO_SUAVE));
        ui.add_space(4.0);
    }

    /// Fila con el número de puntos y de lados del contorno.
    fn resumen_contorno(&self, ui: &mut egui::Ui, puntos: usize) {
        ui.horizontal_wrapped(|ui| {
            ui.label(self.tx().puntos);
            ui.label(format!("{puntos}"));
            ui.separator();
            ui.label(format!("{puntos} {}", self.tx().lados));
        });
    }

    /// Fila del imán de la cuadrícula.
    fn fila_ajuste(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(self.tx().ajuste);
            ui.add(
                egui::DragValue::new(&mut self.poligono_ajuste)
                    .speed(0.05)
                    .range(0.05..=1.0),
            );
        });
    }

    fn ui_borrador_poligono(
        &mut self,
        ui: &mut egui::Ui,
        state: &mut SharedState,
        mut borrador: BorradorPoligono,
    ) {
        let mut cancelar = false;
        let mut confirmar = false;
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().screen_rect().height() - 220.0).max(160.0))
            .show(ui, |ui| {
                self.cabecera_poligono(ui, &borrador.nombre, borrador.destino_plano.is_some());

                let mut puntos = borrador.puntos.clone();
                let acciones = self.editor_contorno(ui, &mut puntos, borrador.cerrado, true);
                borrador.puntos = puntos;
                if acciones.cerrar {
                    borrador.cerrado = true;
                    borrador.error = None;
                }
                if acciones.reabrir {
                    borrador.cerrado = false;
                }
                if borrador.cerrado && borrador.puntos.len() < 3 {
                    borrador.cerrado = false;
                }

                ui.add_space(4.0);
                self.resumen_contorno(ui, borrador.puntos.len());

                // Una capa siempre es plana (grosor 0): no se ofrece grosor.
                if borrador.destino_plano.is_none() {
                    self.param_f32_rango(ui, self.tx().grosor, &mut borrador.profundidad, 0.0);
                }

                self.fila_ajuste(ui);

                if let Some(err) = &borrador.error {
                    ui.colored_label(PELIGRO, err);
                }

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if !borrador.cerrado {
                        let puede = borrador.puntos.len() >= 3;
                        if ui
                            .add_enabled(puede, egui::Button::new(self.tx().cerrar_contorno))
                            .clicked()
                        {
                            borrador.cerrado = true;
                            borrador.error = None;
                        }
                    } else if boton_primario(ui, self.tx().listo).clicked() {
                        confirmar = true;
                    }
                    if ui.button(self.tx().deshacer_punto).clicked() && !borrador.puntos.is_empty()
                    {
                        borrador.puntos.pop();
                        if borrador.puntos.len() < 3 {
                            borrador.cerrado = false;
                        }
                        borrador.error = None;
                    }
                    if ui.button(self.tx().cancelar).clicked() {
                        cancelar = true;
                    }
                });
            });

        if confirmar {
            self.poligono_borrador = Some(borrador);
            self.confirmar_poligono(state);
        } else if cancelar {
            self.poligono_borrador = None;
            self.poligono_editando = None;
        } else {
            self.poligono_borrador = Some(borrador);
        }
    }

    fn ui_editar_poligono(&mut self, ui: &mut egui::Ui, state: &mut SharedState, i: usize) {
        let nombre = state.formas[i].nombre.clone();
        let mut puntos = state.formas[i].poligono_puntos.clone();
        let mut profundidad = state.formas[i].poligono_profundidad;
        let mut escala = state.formas[i].poligono_escala.max(0.01);
        // Centro del contorno en coordenadas locales (del mundo para un
        // polígono suelto, del plano para una capa).
        let posicion = [state.formas[i].posicion[0], state.formas[i].posicion[1]];
        let es_capa = state.plano_de_forma(i).is_some();
        let grupo = state.plano_de_forma(i).map(|g| state.grupos[g].clone());
        let a_mundo = |p: [f32; 2]| match &grupo {
            Some(g) => plano_a_mundo(g, p),
            None => p,
        };
        // El lienzo trabaja en coordenadas del mundo: muestra exactamente lo
        // que se dibujó antes de confirmar. Así la cuadrícula no cambia de
        // sitio ni los vértices se salen de sus líneas.
        let mut visibles: Vec<[f32; 2]> = puntos
            .iter()
            .map(|p| a_mundo([posicion[0] + p[0] * escala, posicion[1] + p[1] * escala]))
            .collect();
        let antes = visibles.clone();
        let mut salir = false;
        let mut error_contorno: Option<ErrorContorno> = None;
        let mut cambio = false;

        egui::ScrollArea::vertical()
            .max_height((ui.ctx().screen_rect().height() - 220.0).max(160.0))
            .show(ui, |ui| {
                let volver = if es_capa {
                    self.tx().volver_planos
                } else {
                    self.tx().volver_poligonos
                };
                if ui.button(format!("← {}", volver)).clicked() {
                    salir = true;
                }
                self.cabecera_poligono(ui, &nombre, es_capa);

                // Un polígono existente siempre está cerrado; se puede seguir
                // editando (arrastrar, añadir y borrar vértices).
                let _ = self.editor_contorno(ui, &mut visibles, true, false);
                error_contorno = contorno_valido(&visibles).err();
                if let Some(e) = &error_contorno {
                    ui.colored_label(PELIGRO, format!("{}: {e}", self.tx().contorno_invalido));
                }

                ui.add_space(4.0);
                self.resumen_contorno(ui, visibles.len());

                // Una capa siempre es plana: su grosor no se edita aquí.
                if !es_capa && self.param_f32_rango(ui, self.tx().grosor, &mut profundidad, 0.0) {
                    cambio = true;
                }
                if self.param_f32(ui, self.tx().escala, &mut escala) {
                    cambio = true;
                    // Al cambiar el tamaño, la vista se ajusta para que el
                    // contorno siga entrando entero en el lienzo.
                    let factor_plano = grupo
                        .as_ref()
                        .map(|g| g.escala[0].abs().max(g.escala[1].abs()))
                        .unwrap_or(1.0);
                    let extension = puntos
                        .iter()
                        .fold(0.0f32, |m, p| m.max(p[0].abs()).max(p[1].abs()))
                        * escala
                        * factor_plano;
                    self.poligono_vista = (extension * 1.2).max(1.0);
                }

                self.fila_ajuste(ui);

                ui.add_space(6.0);
                if boton_primario(ui, self.tx().listo).clicked() {
                    salir = true;
                }
            });

        let valido = error_contorno.is_none();
        let contorno_cambiado = visibles != antes && valido;
        if contorno_cambiado {
            // Del mundo a la silueta base: primero al espacio local del plano
            // (si es una capa) y después al centro/escala del contorno.
            let base: Vec<[f32; 2]> = visibles
                .iter()
                .map(|p| {
                    let local = match &grupo {
                        Some(g) => plano_a_local(g, *p),
                        None => *p,
                    };
                    [
                        (local[0] - posicion[0]) / escala,
                        (local[1] - posicion[1]) / escala,
                    ]
                })
                .collect();
            puntos = normalizar_contorno(&base);
            cambio = true;
        }

        if cambio {
            // Si el contorno quedó inválido solo se aplica el cambio de
            // grosor o de escala; el contorno anterior se conserva.
            if contorno_cambiado {
                // Se vuelve a centrar el contorno en su posición: así el eje
                // de rotación sigue pasando por el centro aunque se muevan
                // vértices. La forma no se mueve en pantalla porque el centro
                // se suma a la posición (en unidades del mundo, ya escalado).
                let (relativos, centro) = FormaData::contorno_centrado(&puntos);
                state.formas[i].poligono_puntos = relativos;
                state.formas[i].posicion[0] = posicion[0] + centro[0] * escala;
                state.formas[i].posicion[1] = posicion[1] + centro[1] * escala;
            }
            // Las capas no pierden su grosor 0 aunque el código pase por aquí.
            state.formas[i].poligono_profundidad = if es_capa { 0.0 } else { profundidad };
            state.formas[i].poligono_escala = escala.clamp(0.05, 5.0);
            state.formas[i].refrescar_poligono(state.tex_size);
            state.formas[i].revision = state.formas[i].revision.wrapping_add(1);
            state.shape_dirty = true;
            state.dirty = true;
        }
        if salir {
            self.poligono_editando = None;
            self.poligono_vertice = None;
        }
    }

    /// Lienzo 2D del contorno. Devuelve las acciones que no son simples
    /// cambios de puntos (cerrar el contorno o reabrirlo).
    ///
    /// - Clic en vacío: añade un vértice en la cuadrícula.
    /// - Clic en el primer vértice: cierra el contorno (solo en borradores).
    /// - Arrastrar un vértice: lo mueve por la cuadrícula.
    /// - Clic derecho: borra el último vértice.
    fn editor_contorno(
        &mut self,
        ui: &mut egui::Ui,
        puntos: &mut Vec<[f32; 2]>,
        cerrado: bool,
        es_borrador: bool,
    ) -> AccionesEditor {
        let lado = ui.available_width().clamp(200.0, 320.0);
        let (resp, painter) = ui
            .horizontal(|ui| {
                ui.add_space(((ui.available_width() - lado) * 0.5).max(0.0));
                ui.allocate_painter(egui::Vec2::splat(lado), egui::Sense::click_and_drag())
            })
            .inner;

        let rect = resp.rect;
        let vista = self.poligono_vista.max(0.5);
        let mitad = lado * 0.5;
        // El lienzo enseña coordenadas del mundo. `poligono_centro` solo mueve
        // la vista (para centrar la forma); la cuadrícula y el imán siguen
        // anclados a los múltiplos del mundo.
        let centro = self.poligono_centro;
        let a_pantalla = |p: [f32; 2]| -> egui::Pos2 {
            egui::pos2(
                rect.center().x + (p[0] - centro[0]) / vista * mitad,
                rect.center().y - (p[1] - centro[1]) / vista * mitad,
            )
        };
        let del_raton = |pos: egui::Pos2| -> [f32; 2] {
            [
                (pos.x - rect.center().x) / mitad * vista + centro[0],
                -(pos.y - rect.center().y) / mitad * vista + centro[1],
            ]
        };
        let paso = self.poligono_ajuste.max(0.01);
        let ajustar = |v: f32| -> f32 { (v / paso).round() * paso };

        painter.rect_filled(rect, 6.0, ENTRADA);
        painter.rect_stroke(rect, 6.0, egui::Stroke::new(1.0_f32, BORDE));

        // Cuadrícula. Se dibuja como máximo una línea cada `vista/16` para que
        // no se convierta en una mancha cuando el ajuste es muy fino. Las
        // líneas van sobre múltiplos del mundo, no sobre el centro de la
        // vista, así que la cuadrícula no se mueve al cambiar de forma.
        let rejilla = paso.max(vista / 16.0);
        let desde_x = ((centro[0] - vista) / rejilla).ceil() as i32;
        let hasta_x = ((centro[0] + vista) / rejilla).floor() as i32;
        for k in desde_x..=hasta_x {
            let t = k as f32 * rejilla;
            let color = if k == 0 { BORDE } else { SUPERFICIE_ALT };
            let x = a_pantalla([t, 0.0]).x;
            painter.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                egui::Stroke::new(1.0_f32, color),
            );
        }
        let desde_y = ((centro[1] - vista) / rejilla).ceil() as i32;
        let hasta_y = ((centro[1] + vista) / rejilla).floor() as i32;
        for k in desde_y..=hasta_y {
            let t = k as f32 * rejilla;
            let color = if k == 0 { BORDE } else { SUPERFICIE_ALT };
            let y = a_pantalla([0.0, t]).y;
            painter.line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                egui::Stroke::new(1.0_f32, color),
            );
        }

        // Vértice más cercano al puntero, si lo hay a menos de 14 px.
        let cerca_de = |puntos: &[[f32; 2]], pos: egui::Pos2| -> Option<usize> {
            let mut mejor = 14.0f32;
            let mut cual = None;
            for (idx, p) in puntos.iter().enumerate() {
                let d = a_pantalla(*p).distance(pos);
                if d < mejor {
                    mejor = d;
                    cual = Some(idx);
                }
            }
            cual
        };

        if resp.drag_started() {
            self.poligono_vertice = resp
                .interact_pointer_pos()
                .and_then(|pos| cerca_de(puntos, pos));
        }
        if resp.dragged()
            && let (Some(v), Some(pos)) = (self.poligono_vertice, resp.interact_pointer_pos())
            && v < puntos.len()
        {
            let w = del_raton(pos);
            puntos[v] = [ajustar(w[0]), ajustar(w[1])];
        }
        if resp.drag_stopped() {
            self.poligono_vertice = None;
        }

        let mut acciones = AccionesEditor::default();

        if resp.clicked()
            && let Some(pos) = resp.interact_pointer_pos()
        {
            match cerca_de(puntos, pos) {
                Some(0) if es_borrador && !cerrado && puntos.len() >= 3 => {
                    acciones.cerrar = true;
                }
                Some(_) => {}
                None => {
                    // En un borrador cerrado, un clic en vacío no añade nada:
                    // primero hay que reabrirlo borrando un punto.
                    if !(es_borrador && cerrado) {
                        let w = del_raton(pos);
                        let p = [ajustar(w[0]), ajustar(w[1])];
                        let repetido = puntos.last().is_some_and(|q| {
                            (q[0] - p[0]).abs() < 1e-5 && (q[1] - p[1]).abs() < 1e-5
                        });
                        if !repetido {
                            puntos.push(p);
                        }
                    }
                }
            }
        }

        if resp.secondary_clicked() {
            // En un polígono que ya existe nunca se baja de 3 vértices.
            let minimo = if es_borrador { 1 } else { 4 };
            if puntos.len() >= minimo {
                puntos.pop();
                if es_borrador && puntos.len() < 3 {
                    acciones.reabrir = true;
                }
            }
        }

        // Aristas.
        let n = puntos.len();
        for i in 0..n {
            let j = (i + 1) % n;
            if j == 0 && es_borrador && !cerrado && n >= 3 {
                continue; // el lado de cierre todavía no existe
            }
            painter.line_segment(
                [a_pantalla(puntos[i]), a_pantalla(puntos[j])],
                egui::Stroke::new(2.0_f32, ACENTO),
            );
        }
        // Pista del lado que falta por cerrar.
        if es_borrador && !cerrado && n >= 3 {
            painter.line_segment(
                [a_pantalla(puntos[n - 1]), a_pantalla(puntos[0])],
                egui::Stroke::new(1.0_f32, TEXTO_SUAVE),
            );
        }

        // Vértices.
        for (i, p) in puntos.iter().enumerate() {
            let s = a_pantalla(*p);
            let primero = i == 0 && es_borrador && !cerrado && n >= 3;
            let arrastrando = self.poligono_vertice == Some(i);
            let radio = if primero { 7.0 } else { 5.0 };
            let relleno = if arrastrando {
                TEXTO
            } else if primero {
                AVISO
            } else {
                ACENTO
            };
            painter.circle_filled(s, radio, relleno);
            painter.circle_stroke(s, radio, egui::Stroke::new(1.5_f32, ENTRADA));
        }

        // Punto fantasma bajo el cursor para ver dónde caerá el vértice.
        if let Some(pos) = resp.hover_pos()
            && cerca_de(puntos, pos).is_none()
            && !(es_borrador && cerrado)
        {
            let w = del_raton(pos);
            let p = [ajustar(w[0]), ajustar(w[1])];
            painter.circle_stroke(a_pantalla(p), 4.0, egui::Stroke::new(1.0_f32, TEXTO_SUAVE));
        }

        acciones
    }

    fn ui_avanzado(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().screen_rect().height() - 220.0).max(160.0))
            .show(ui, |ui| {
                encabezado(ui, self.tx().lienzo);
                ui.separator();

                subencabezado(ui, self.tx().tam_lienzo);
                let old_size = state.tex_size;
                let opciones = [8usize, 16, 32];
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for &op in &opciones {
                        let texto = format!("{}×{}", op, op);
                        if boton_pestana(ui, state.tex_size == op, &texto).clicked() {
                            state.tex_size = op;
                        }
                    }
                });
                if state.tex_size != old_size {
                    for forma in &mut state.formas {
                        redimensionar_pixeles(&mut forma.pixeles, old_size, state.tex_size);
                    }
                    state.res_dirty = true;
                    state.dirty = true;
                }

                ui.separator();

                subencabezado(ui, self.tx().colores_paleta);
                let mut edit_idx = None;
                ui.horizontal(|ui| {
                    for (i, &c) in state.paleta.iter().enumerate() {
                        let color = egui::Color32::from_rgb(c[0], c[1], c[2]);
                        let (id, rect) = ui.allocate_space(egui::vec2(28.0, 28.0));
                        let resp = ui.interact(rect, id, egui::Sense::click());
                        let editando = self.editing_paleta == Some(i);
                        ui.painter().rect_filled(rect, 6.0, color);
                        let borde = if editando {
                            egui::Stroke::new(2.0_f32, ACENTO)
                        } else if resp.hovered() {
                            egui::Stroke::new(1.5_f32, TEXTO_SUAVE)
                        } else {
                            egui::Stroke::new(1.0_f32, BORDE)
                        };
                        ui.painter().rect_stroke(rect, 6.0, borde);
                        if resp.clicked() {
                            edit_idx = Some(i);
                        }
                    }
                });
                if let Some(idx) = edit_idx {
                    self.editing_paleta = Some(idx);
                }

                if let Some(idx) = self.editing_paleta {
                    let mut open = true;
                    let mut c32 = egui::Color32::from_rgb(
                        state.paleta[idx][0],
                        state.paleta[idx][1],
                        state.paleta[idx][2],
                    );
                    egui::Window::new(format!("{} #{}", self.tx().selector_color, idx + 1))
                        .open(&mut open)
                        .default_width(300.0)
                        .show(ui.ctx(), |ui| {
                            ui.spacing_mut().slider_width = ui.available_width() - 10.0;
                            if egui::color_picker::color_picker_color32(
                                ui,
                                &mut c32,
                                egui::color_picker::Alpha::Opaque,
                            ) {
                                state.paleta[idx] = [c32[0], c32[1], c32[2], 255];
                            }
                        });
                    if !open {
                        self.editing_paleta = None;
                    }
                }

                ui.separator();

                subencabezado(ui, self.tx().color_relleno);
                let mut c32 = egui::Color32::from_rgb(
                    state.fill_color[0],
                    state.fill_color[1],
                    state.fill_color[2],
                );
                let (id, rect) = ui.allocate_space(egui::vec2(34.0, 30.0));
                let resp = ui.interact(rect, id, egui::Sense::click());
                ui.painter().rect_filled(rect, 6.0, c32);
                let borde = if resp.hovered() {
                    egui::Stroke::new(1.5_f32, TEXTO_SUAVE)
                } else {
                    egui::Stroke::new(1.0_f32, BORDE)
                };
                ui.painter().rect_stroke(rect, 6.0, borde);
                if resp.clicked() {
                    self.show_fill_picker = true;
                }

                if self.show_fill_picker {
                    let mut win_open = true;
                    egui::Window::new(self.tx().color_relleno)
                        .open(&mut win_open)
                        .default_width(300.0)
                        .show(ui.ctx(), |ui| {
                            ui.spacing_mut().slider_width = ui.available_width() - 10.0;
                            if egui::color_picker::color_picker_color32(
                                ui,
                                &mut c32,
                                egui::color_picker::Alpha::Opaque,
                            ) {
                                state.fill_color = [c32[0], c32[1], c32[2], 255];
                            }
                        });
                    if !win_open {
                        self.show_fill_picker = false;
                    }
                }

                ui.separator();
                subencabezado(ui, self.tx().idioma);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if boton_pestana(ui, self.lang == Lang::Es, "Español").clicked() {
                        self.lang = Lang::Es;
                    }
                    if boton_pestana(ui, self.lang == Lang::En, "English").clicked() {
                        self.lang = Lang::En;
                    }
                    if boton_pestana(ui, self.lang == Lang::Fr, "Français").clicked() {
                        self.lang = Lang::Fr;
                    }
                });
            });
    }

    fn ui_proyecto(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().screen_rect().height() - 220.0).max(160.0))
            .show(ui, |ui| {
                encabezado(ui, self.tx().proyecto);
                ui.separator();

                ui.horizontal(|ui| {
                    ui.label(format!("{}:", self.tx().nombre));
                    ui.text_edit_singleline(&mut state.project_name);
                });

                ui.horizontal_wrapped(|ui| {
                    if boton_primario(ui, self.tx().guardar).clicked() {
                        self.abrir_dialogo(ModoDialogo::Guardar, state);
                    }
                    if ui.button(self.tx().guardar_cambios).clicked() {
                        if let Some(path) = state.project_path.clone() {
                            match guardar_proyecto(state, &path) {
                                Ok(msg) => state.mensaje = msg,
                                Err(e) => state.mensaje = format!("Error: {}", e),
                            }
                        } else {
                            state.mensaje = format!("Primero usa \"{}\".", self.tx().guardar);
                        }
                    }
                    if ui.button(self.tx().cargar).clicked() {
                        self.abrir_dialogo(ModoDialogo::Abrir, state);
                    }
                });

                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(self.tx().autoguardado);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if boton_pestana(ui, self.autosave_activo, "ON").clicked() {
                        self.autosave_activo = true;
                        self.autosave_pend = false;
                    }
                    if boton_pestana(ui, !self.autosave_activo, "OFF").clicked() {
                        self.autosave_activo = false;
                        self.autosave_pend = false;
                    }
                });

                ui.separator();
                subencabezado(ui, self.tx().proyectos_guardados);
                let proyectos = self.proyectos.clone();
                if proyectos.is_empty() {
                    ui.label(self.tx().ninguno);
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(200.0)
                        .show(ui, |ui| {
                            for nombre in &proyectos {
                                if ui.selectable_label(false, nombre).clicked() {
                                    let path = proyectos_dir().join(format!("{}.glb", nombre));
                                    match importar_glb(&path) {
                                        Ok(data) => {
                                            state.mensaje = cargar_proyecto(state, data, &path);
                                            self.reiniciar_historial();
                                        }
                                        Err(e) => state.mensaje = e,
                                    }
                                }
                            }
                        });
                }

                ui.separator();
                let mut confirmar = self.ajustes.confirmar_borrado;
                if ui
                    .checkbox(&mut confirmar, self.tx().confirmar_antes_borrar)
                    .changed()
                {
                    self.ajustes.confirmar_borrado = confirmar;
                    if let Err(e) = guardar_ajustes(&ajustes_path(), &self.ajustes) {
                        state.mensaje = format!("No se pudieron guardar los ajustes: {}", e);
                    }
                }

                ui.separator();
                encabezado(ui, self.tx().papelera);
                // Lo que ya cumplió 48 h desaparece de la vista aunque la app
                // lleve horas abierta.
                state.limpiar_papelera();
                let ahora = ahora_unix();
                let mut restaurar: Option<usize> = None;

                if state.papelera.is_empty() {
                    ui.label(egui::RichText::new(self.tx().papelera_vacia).weak());
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(150.0)
                        .show(ui, |ui| {
                            for (i, elem) in state.papelera.iter().enumerate() {
                                let tipo = match elem {
                                    ElementoPapelera::Forma(_) => self.tx().forma,
                                    ElementoPapelera::Grupo(_) => self.tx().agrupaciones,
                                    ElementoPapelera::Capa(_) => self.tx().capa,
                                    ElementoPapelera::Plano(_) => self.tx().planos,
                                };
                                ui.horizontal(|ui| {
                                    ui.label(format!("{}: {}", tipo, elem.nombre()));
                                    ui.label(
                                        egui::RichText::new(self.tx().horas_restantes.replace(
                                            "{}",
                                            &elem.horas_restantes(ahora).to_string(),
                                        ))
                                        .weak(),
                                    );
                                    if ui.button(self.tx().restaurar).clicked() {
                                        restaurar = Some(i);
                                    }
                                });
                            }
                        });

                    if let Some(i) = restaurar {
                        let nombre = state
                            .papelera
                            .get(i)
                            .map(|e| e.nombre().to_string())
                            .unwrap_or_default();
                        restaurar_de_papelera(state, i);
                        state.mensaje = format!("{}: {}", self.tx().restaurar, nombre);
                    }

                    if self.vaciar_pendiente {
                        ui.horizontal(|ui| {
                            ui.label(self.tx().seguro_borrar.replace("{}", self.tx().papelera));
                            if ui.button(self.tx().borrar).clicked() {
                                state.papelera.clear();
                                state.dirty = true;
                                self.vaciar_pendiente = false;
                            }
                            if ui.button(self.tx().cancelar).clicked() {
                                self.vaciar_pendiente = false;
                            }
                        });
                    } else if ui.button(self.tx().vaciar_papelera).clicked() {
                        self.vaciar_pendiente = true;
                    }
                }

                ui.separator();
                if !state.mensaje.is_empty() {
                    ui.label(&state.mensaje);
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_de_prueba() -> UiApp {
        UiApp {
            state: Arc::new(Mutex::new(SharedState::new(8, [[0, 0, 0, 255]; 8]))),
            show_color_picker: false,
            picker_color: [0, 0, 0],
            custom_colors: Vec::new(),
            tab: 0,
            subtab: 0,
            grupo_activo: 0,
            autosave_pend: false,
            autosave_start: 0.0,
            autosave_activo: false,
            editing_paleta: None,
            show_fill_picker: false,
            proyectos: Vec::new(),
            btn_activo: None,
            btn_inicio: 0.0,
            btn_ultimo: 0.0,
            lang: Lang::Es,
            borrado_pendiente: None,
            historial: Vec::new(),
            historial_pos: 0,
            huella_vista: 0,
            cambio_pendiente: false,
            ultimo_cambio: 0.0,
            dialogo: None,
            ajustes: Ajustes::default(),
            vaciar_pendiente: false,
            gl: None,
            visor: None,
            error_visor: None,
            camara: CamaraOrbital::default(),
            raiz: RaizEscena::default(),
            editor_visible: true,
            poligono_editando: None,
            poligono_borrador: None,
            poligono_ajuste: 0.25,
            poligono_vista: 2.5,
            poligono_centro: [0.0, 0.0],
            poligono_vertice: None,
            plano_sel: None,
        }
    }

    #[test]
    fn el_nombre_de_archivo_siempre_termina_en_glb() {
        assert_eq!(nombre_archivo_glb("mi cubo"), "mi_cubo.glb");
        assert_eq!(nombre_archivo_glb("Proyecto.glb"), "Proyecto.glb");
        assert_eq!(nombre_archivo_glb("otro.GLB"), "otro.glb");
        assert_eq!(nombre_archivo_glb("   "), "mi_proyecto.glb");
        assert_eq!(nombre_archivo_glb("../fuera"), "___fuera.glb");
    }

    #[test]
    fn el_dialogo_lista_carpetas_y_solo_glb() {
        let dir = std::env::temp_dir().join("simplified3d_dialogo_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Zeta")).unwrap();
        std::fs::write(dir.join("b.glb"), b"x").unwrap();
        std::fs::write(dir.join("a.GLB"), b"x").unwrap();
        std::fs::write(dir.join("nota.txt"), b"x").unwrap();
        std::fs::write(dir.join(".oculto.glb"), b"x").unwrap();

        let entradas = listar_para_dialogo(&dir).unwrap();
        let nombres: Vec<&str> = entradas.iter().map(|e| e.nombre.as_str()).collect();
        // Carpetas primero y, dentro de cada grupo, orden alfabético sin
        // distinguir mayúsculas. Se ignora lo que no sea .glb o empiece por punto.
        assert_eq!(nombres, vec!["Zeta", "a.GLB", "b.glb"]);
        assert!(entradas[0].es_dir);
        assert!(!entradas[1].es_dir);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn borrar_mueve_a_la_papelera_y_restaurar_devuelve() {
        let mut app = app_de_prueba();
        {
            let mut st = app.state.lock().unwrap();
            st.formas
                .push(FormaData::new(FormaTipo::Esfera, 8, "bola".into()));
            st.formas[1].posicion = [5.0, 0.0, 0.0];
        }

        app.borrar_elemento(BorradoPendiente::Forma(1));
        {
            let st = app.state.lock().unwrap();
            assert_eq!(st.formas.len(), 1);
            assert_eq!(st.papelera.len(), 1);
            assert_eq!(st.papelera[0].nombre(), "bola");
            assert!(st.dirty);
        }

        {
            let mut st = app.state.lock().unwrap();
            restaurar_de_papelera(&mut st, 0);
            assert_eq!(st.formas.len(), 2);
            assert_eq!(st.formas[1].nombre, "bola");
            assert_eq!(st.formas[1].posicion[0], 5.0);
            assert!(st.papelera.is_empty());
        }
    }

    #[test]
    fn restaurar_un_grupo_vuelve_a_enlazar_sus_miembros() {
        let mut app = app_de_prueba();
        {
            let mut st = app.state.lock().unwrap();
            st.formas
                .push(FormaData::new(FormaTipo::Cubo, 8, "otra".into()));
            let g = st.crear_grupo();
            st.asignar_grupo(0, Some(g));
            st.asignar_grupo(1, Some(g));
        }

        app.borrar_elemento(BorradoPendiente::Grupo(0));
        {
            let st = app.state.lock().unwrap();
            assert!(st.grupos.is_empty());
            assert_eq!(st.papelera.len(), 1);
            assert!(st.formas.iter().all(|f| f.grupo.is_none()));
        }

        {
            let mut st = app.state.lock().unwrap();
            restaurar_de_papelera(&mut st, 0);
            assert_eq!(st.grupos.len(), 1);
            assert!(st.formas.iter().all(|f| f.grupo == Some(0)));
        }
    }

    #[test]
    fn sin_confirmacion_el_borrado_va_directo_a_la_papelera() {
        let mut app = app_de_prueba();
        app.ajustes.confirmar_borrado = false;
        {
            let mut st = app.state.lock().unwrap();
            st.formas
                .push(FormaData::new(FormaTipo::Cubo, 8, "otra".into()));
        }
        app.borrado_pendiente = Some(BorradoPendiente::Forma(1));

        // No hace falta dibujar nada: sin confirmación se resuelve solo.
        app.resolver_borrado_pendiente(&egui::Context::default());

        let st = app.state.lock().unwrap();
        assert!(app.borrado_pendiente.is_none());
        assert_eq!(st.formas.len(), 1);
        assert_eq!(st.papelera.len(), 1);
    }

    #[test]
    fn la_pestana_proyecto_se_dibuja_con_papelera() {
        let mut app = app_de_prueba();
        {
            let mut st = app.state.lock().unwrap();
            st.papelera.push(ElementoPapelera::Forma(FormaPapelera {
                forma: FormaData::new(FormaTipo::Cubo, 8, "vieja".into()),
                eliminada: ahora_unix(),
            }));
        }
        let state = app.state.clone();
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut st = state.lock().unwrap();
                app.ui_proyecto(ui, &mut st);
            });
        });
    }

    #[test]
    fn el_dialogo_de_archivos_se_dibuja_sin_panicos() {
        for modo in [ModoDialogo::Abrir, ModoDialogo::Guardar] {
            let mut app = app_de_prueba();
            app.dialogo = Some(DialogoArchivo::nuevo(
                modo,
                std::env::temp_dir(),
                "proyecto".into(),
            ));
            let ctx = egui::Context::default();
            // egui puede dibujar sin ventana real; así comprobamos que el
            // diálogo no tiene identificadores duplicados ni pánicos.
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.mostrar_dialogo(ctx));
            assert!(app.dialogo.is_some(), "el diálogo debe seguir abierto");
        }
    }

    #[test]
    fn deshacer_y_rehacer_recuperan_posicion_y_pixeles() {
        let mut app = app_de_prueba();
        app.actualizar_historial(0.0); // foto inicial
        {
            let mut st = app.state.lock().unwrap();
            st.formas[0].posicion[0] = 5.0;
            st.formas[0].pixeles[0][0] = 99;
            st.marcar_pixeles();
        }
        app.actualizar_historial(1.0); // detecta el cambio
        app.actualizar_historial(1.6); // cierra la acción
        assert_eq!(app.historial.len(), 2);

        app.deshacer();
        {
            let st = app.state.lock().unwrap();
            assert_eq!(st.formas[0].posicion[0], 0.0);
            assert_eq!(st.formas[0].pixeles[0][0], 128);
        }

        app.rehacer();
        {
            let st = app.state.lock().unwrap();
            assert_eq!(st.formas[0].posicion[0], 5.0);
            assert_eq!(st.formas[0].pixeles[0][0], 99);
        }
    }

    #[test]
    fn deshacer_cierra_la_accion_pendiente() {
        let mut app = app_de_prueba();
        app.actualizar_historial(0.0);
        app.state.lock().unwrap().formas[0].posicion[0] = 3.0;
        app.actualizar_historial(0.1); // aún no han pasado 0,5 s

        app.deshacer(); // debe cerrarla y volver al estado inicial
        assert_eq!(app.state.lock().unwrap().formas[0].posicion[0], 0.0);

        app.rehacer();
        assert_eq!(app.state.lock().unwrap().formas[0].posicion[0], 3.0);
    }

    #[test]
    fn guardar_no_cambia_la_visibilidad_en_vivo() {
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);
        state.formas[0].oculta = true;

        let proyecto = proyecto_para_guardar(&state);
        assert!(!proyecto.formas[0].oculta, "el archivo se guarda visible");
        assert!(
            state.formas[0].oculta,
            "pero la app sigue ocultando la forma"
        );
    }

    #[test]
    fn pintar_sube_la_revision_de_la_forma_activa() {
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);
        let antes = state.formas[0].revision;
        state.marcar_pixeles();
        assert_eq!(state.formas[0].revision, antes + 1);
        assert!(state.dirty);
    }

    #[test]
    fn proyecto_se_abre_todo_visible() {
        let paleta: [[u8; 4]; 8] = [[0, 0, 0, 255]; 8];
        let mut state = SharedState::new(8, paleta);
        state.formas[0].oculta = true;

        let dir = std::env::temp_dir().join("simplified3d_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ocultas.glb");
        exportar_glb(&state.a_proyecto(), &path).expect("exportar_glb");

        let data = importar_glb(&path).expect("importar_glb");
        assert!(data.formas[0].oculta, "el archivo conserva el dato");

        aplicar_proyecto(&mut state, data, "x".into(), path);
        assert!(!state.formas[0].oculta, "al abrir todo debe verse");
    }

    #[test]
    fn confirmar_un_poligono_lo_coloca_en_su_centro() {
        let mut app = app_de_prueba();
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);

        app.crear_borrador_poligono(&mut state);
        {
            let b = app.poligono_borrador.as_mut().unwrap();
            b.puntos = vec![[2.0, 3.0], [4.0, 3.0], [4.0, 5.0], [2.0, 5.0]];
            b.cerrado = true;
        }
        app.confirmar_poligono(&mut state);

        assert!(app.poligono_borrador.is_none());
        assert_eq!(state.formas.len(), 2);
        let forma = state.formas.last().unwrap();
        assert_eq!(forma.tipo, FormaTipo::Poligono);
        assert_eq!(forma.nombre, "Polígono 1");
        // Queda en el sitio donde se dibujó: el centro del cuadrado.
        assert_eq!(forma.posicion, [3.0, 4.0, 0.0]);
        // Pero los puntos se guardan alrededor del origen para girar sobre sí.
        assert_eq!(forma.poligono_puntos.len(), 4);
        assert!(
            forma
                .poligono_puntos
                .iter()
                .all(|p| p[0].abs() <= 1.0 && p[1].abs() <= 1.0)
        );
        assert_eq!(forma.pixeles.len(), 6, "2 tapas + 4 lados");
        assert_eq!(app.poligono_editando, Some(1));
    }

    #[test]
    fn confirmar_no_mueve_los_vertices_ni_la_cuadricula() {
        let mut app = app_de_prueba();
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);
        let dibujados = vec![[0.25, 0.25], [1.0, 0.25], [1.0, 1.0], [0.25, 1.0]];

        app.crear_borrador_poligono(&mut state);
        {
            let b = app.poligono_borrador.as_mut().unwrap();
            b.puntos = dibujados.clone();
            b.cerrado = true;
        }
        // La vista del borrador está centrada en el origen del mundo.
        assert_eq!(app.poligono_centro, [0.0, 0.0]);
        app.confirmar_poligono(&mut state);

        // Confirmar no recentra el lienzo: si el centro cambiara, la
        // cuadrícula parecería moverse aunque los vértices no se tocaran.
        assert_eq!(app.poligono_centro, [0.0, 0.0]);

        let forma = state.formas.last().unwrap();
        // El centro del rectángulo (0.625) no cae en la rejilla de 0.25, pero
        // los vértices del mundo sí: son los mismos que se dibujaron.
        assert!((forma.posicion[0] - 0.625).abs() < 1e-6);
        for (dib, rel) in dibujados.iter().zip(&forma.poligono_puntos) {
            let mundo = [forma.posicion[0] + rel[0], forma.posicion[1] + rel[1]];
            assert!((mundo[0] - dib[0]).abs() < 1e-6);
            assert!((mundo[1] - dib[1]).abs() < 1e-6);
            for c in mundo {
                let multiples = c / 0.25;
                assert!(
                    (multiples - multiples.round()).abs() < 1e-5,
                    "el vértice {mundo:?} debe seguir en la cuadrícula"
                );
            }
        }

        // Al reabrir desde la lista, la vista se centra en el polígono.
        let idx = state.formas.len() - 1;
        app.abrir_editor_poligono(&mut state, idx);
        assert_eq!(app.poligono_centro, [0.625, 0.625]);
    }

    #[test]
    fn un_contorno_invalido_no_crea_poligono() {
        let mut app = app_de_prueba();
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);

        app.crear_borrador_poligono(&mut state);
        app.poligono_borrador.as_mut().unwrap().puntos = vec![[0.0, 0.0], [1.0, 0.0]];
        app.confirmar_poligono(&mut state);

        assert_eq!(state.formas.len(), 1, "no debe entrar nada en la escena");
        assert!(app.poligono_borrador.as_ref().unwrap().error.is_some());
    }

    #[test]
    fn la_subpestana_extrusion_se_dibuja_sin_panicos() {
        let ctx = egui::Context::default();
        let mut app = app_de_prueba();
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);

        let dibujar = |app: &mut UiApp, state: &mut SharedState| {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.ui_extrusion(ui, state));
            });
        };

        // Lista vacía.
        dibujar(&mut app, &mut state);

        // Borrador a medio dibujar.
        app.crear_borrador_poligono(&mut state);
        app.poligono_borrador.as_mut().unwrap().puntos =
            vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0]];
        dibujar(&mut app, &mut state);

        // Polígono ya confirmado, en modo edición.
        {
            let b = app.poligono_borrador.as_mut().unwrap();
            b.puntos = vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
            b.cerrado = true;
        }
        app.confirmar_poligono(&mut state);
        dibujar(&mut app, &mut state);
        assert_eq!(state.formas.len(), 2);

        // Grosor 0: el editor debe seguir dibujándose y quedar una sola cara.
        let ultima = state.formas.len() - 1;
        state.formas[ultima].poligono_profundidad = 0.0;
        state.formas[ultima].refrescar_poligono(8);
        dibujar(&mut app, &mut state);
        assert_eq!(state.formas[ultima].pixeles.len(), 1);
    }

    #[test]
    fn un_poligono_sin_grosor_se_confirma_como_plano() {
        let mut app = app_de_prueba();
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);

        app.crear_borrador_poligono(&mut state);
        {
            let b = app.poligono_borrador.as_mut().unwrap();
            b.puntos = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            b.profundidad = 0.0;
            b.cerrado = true;
        }
        app.confirmar_poligono(&mut state);

        let forma = state.formas.last().unwrap();
        assert!(forma.poligono_plano());
        assert_eq!(forma.num_caras(), 1);
        assert_eq!(forma.pixeles.len(), 1);
        assert_eq!(
            simplified_core::mallas_forma(forma).unwrap().len(),
            1,
            "un plano no tiene lados"
        );
    }

    #[test]
    fn una_capa_nace_plana_dentro_de_su_plano() {
        let mut app = app_de_prueba();
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);
        state.color = [10, 200, 30, 255];

        app.crear_plano_con_capa(&mut state);
        let g = app.plano_sel.expect("el plano debe quedar seleccionado");
        assert!(state.grupos[g].es_plano);
        assert!(app.poligono_borrador.as_ref().unwrap().destino_plano == Some(g));
        {
            let b = app.poligono_borrador.as_mut().unwrap();
            b.puntos = vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
            b.cerrado = true;
        }
        app.confirmar_poligono(&mut state);

        let capa = state.formas.last().unwrap();
        assert!(capa.poligono_plano());
        assert_eq!(capa.grupo, Some(g));
        assert_eq!(capa.posicion[2], 0.0);
        assert_eq!(capa.pixeles.len(), 1);
        assert_eq!(&capa.pixeles[0][0..4], &[10, 200, 30, 255]);
        assert_eq!(state.plano_de_forma(state.formas.len() - 1), Some(g));

        // La segunda capa se apila encima y recibe otro nombre.
        app.crear_borrador_capa(&mut state, g);
        {
            let b = app.poligono_borrador.as_mut().unwrap();
            b.puntos = vec![[0.0, 0.0], [0.5, 0.0], [0.5, 0.5]];
            b.cerrado = true;
        }
        app.confirmar_poligono(&mut state);
        let segunda = state.formas.last().unwrap();
        assert_eq!(segunda.nombre, "Capa 2");
        assert_eq!(segunda.grupo, Some(g));
        assert!((segunda.posicion[2] - PASO_CAPA).abs() < 1e-6);
    }

    #[test]
    fn borrar_y_restaurar_un_plano_conserva_sus_capas() {
        let mut app = app_de_prueba();
        {
            let mut state = app.state.lock().unwrap();
            state
                .formas
                .push(FormaData::new(FormaTipo::Cubo, 8, "suelta".into()));
            let g = state.crear_plano();
            for extremo in [1.0f32, 2.0] {
                let mut capa = FormaData::nuevo_poligono(
                    simplified_core::contorno_cuadrado_por_defecto(),
                    0.0,
                    8,
                    format!("Capa {extremo}"),
                );
                capa.grupo = Some(g);
                capa.posicion = [0.0, 0.0, state.siguiente_z_capa(g)];
                state.formas.push(capa);
            }
        }

        app.borrar_elemento(BorradoPendiente::Plano(0));
        {
            let st = app.state.lock().unwrap();
            assert_eq!(st.grupos.len(), 0, "el plano sale de la escena");
            assert_eq!(st.formas.len(), 2, "solo quedan las formas sueltas");
            assert_eq!(st.papelera.len(), 1);
            assert_eq!(st.papelera[0].nombre(), "Plano 1");
        }

        let mut st = app.state.lock().unwrap();
        restaurar_de_papelera(&mut st, 0);
        assert_eq!(st.grupos.len(), 1);
        assert!(st.grupos[0].es_plano);
        let capas: Vec<&FormaData> = st.formas.iter().filter(|f| f.grupo == Some(0)).collect();
        assert_eq!(capas.len(), 2);
        assert!(capas.iter().all(|f| f.poligono_plano()));
    }

    #[test]
    fn rellenar_una_capa_cambia_su_color_y_su_revision() {
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);
        let antes = state.formas[0].revision;
        assert!(state.rellenar_forma(0, [5, 6, 7, 255]));
        assert_eq!(&state.formas[0].pixeles[0][0..4], &[5, 6, 7, 255]);
        assert_eq!(state.formas[0].revision, antes + 1);
        assert!(state.dirty);
        assert!(!state.rellenar_forma(99, [0, 0, 0, 255]));
    }

    #[test]
    fn la_subpestana_planos_se_dibuja_sin_panicos() {
        let ctx = egui::Context::default();
        let mut app = app_de_prueba();
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);

        let dibujar = |app: &mut UiApp, state: &mut SharedState| {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.ui_planos(ui, state));
            });
        };

        // Sin planos.
        dibujar(&mut app, &mut state);

        // Plano vacío seleccionado.
        let g = state.crear_plano();
        app.plano_sel = Some(g);
        dibujar(&mut app, &mut state);

        // Borrador de capa y capa ya creada.
        app.crear_borrador_capa(&mut state, g);
        app.poligono_borrador.as_mut().unwrap().puntos =
            vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0]];
        dibujar(&mut app, &mut state);
        {
            let b = app.poligono_borrador.as_mut().unwrap();
            b.puntos = vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
            b.cerrado = true;
        }
        app.confirmar_poligono(&mut state);
        // Una capa oculta debe seguir dibujándose en la lista (con su botón
        // para volver a mostrarla), sin pánicos.
        state.formas[0].oculta = true;
        dibujar(&mut app, &mut state);
        assert_eq!(state.formas.len(), 2);
    }

    /// Añade una capa plana al plano `g` para los tests de la fase 3.
    fn anadir_capa_de_prueba(state: &mut SharedState, g: usize, nombre: &str) -> usize {
        let mut capa = FormaData::nuevo_poligono(
            simplified_core::contorno_cuadrado_por_defecto(),
            0.0,
            8,
            nombre.to_string(),
        );
        capa.grupo = Some(g);
        capa.posicion = [0.0, 0.0, state.siguiente_z_capa(g)];
        state.formas.push(capa);
        state.formas.len() - 1
    }

    #[test]
    fn reapilar_capas_las_separa_y_ordena() {
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);
        let g = state.crear_plano();
        let a = anadir_capa_de_prueba(&mut state, g, "Capa 1");
        let b = anadir_capa_de_prueba(&mut state, g, "Capa 2");
        let c = anadir_capa_de_prueba(&mut state, g, "Capa 3");
        // Se descolocan a propósito: el orden lo manda la Z, no el índice.
        state.formas[a].posicion[2] = 5.0;
        state.formas[b].posicion[2] = 0.01;
        state.formas[c].posicion[2] = 2.0;

        state.reapilar_capas(g);

        let orden = state.capas_ordenadas(g);
        assert_eq!(orden, vec![b, c, a]);
        let paso = state.paso_capa(g);
        for (posicion, &i) in orden.iter().enumerate() {
            let esperado = posicion as f32 * paso;
            assert!(
                (state.formas[i].posicion[2] - esperado).abs() < 1e-6,
                "cada capa debe quedar a un paso exacto"
            );
        }
        assert!(state.formas[b].posicion[2].abs() < 1e-6, "el fondo va en 0");
    }

    #[test]
    fn la_separacion_entre_capas_se_mide_en_el_mundo() {
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);
        let g = state.crear_plano();
        let _a = anadir_capa_de_prueba(&mut state, g, "Capa 1");
        let _b = anadir_capa_de_prueba(&mut state, g, "Capa 2");

        let paso_normal = state.paso_capa(g);
        state.grupos[g].escala[2] = 0.5;
        let paso_encogido = state.paso_capa(g);
        assert!(
            (paso_encogido - paso_normal * 2.0).abs() < 1e-6,
            "al encoger el plano en Z las capas se separan más en local"
        );

        state.reapilar_capas(g);
        let orden = state.capas_ordenadas(g);
        let z0 = state.formas[orden[0]].posicion[2];
        let z1 = state.formas[orden[1]].posicion[2];
        let mundo = (z1 - z0) * state.grupos[g].escala[2];
        assert!(
            (mundo - PASO_CAPA).abs() < 1e-6,
            "la separación visible debe seguir siendo PASO_CAPA"
        );
    }

    #[test]
    fn mover_capa_cambia_el_orden_y_respeta_los_extremos() {
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);
        let g = state.crear_plano();
        let a = anadir_capa_de_prueba(&mut state, g, "Capa 1");
        let b = anadir_capa_de_prueba(&mut state, g, "Capa 2");
        let c = anadir_capa_de_prueba(&mut state, g, "Capa 3");
        state.reapilar_capas(g);

        assert!(state.mover_capa(b, true), "la capa del medio puede subir");
        assert_eq!(state.capas_ordenadas(g), vec![a, c, b]);
        assert!(!state.mover_capa(b, true), "ya está en el frente");

        assert!(state.mover_capa(b, false), "puede volver a bajar");
        assert_eq!(state.capas_ordenadas(g), vec![a, b, c]);
        assert!(!state.mover_capa(a, false), "ya está en el fondo");
    }

    #[test]
    fn duplicar_una_capa_la_copia_encima_y_visible() {
        let mut app = app_de_prueba();
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);
        let g = state.crear_plano();
        let original = anadir_capa_de_prueba(&mut state, g, "Capa 1");
        state.rellenar_forma(original, [1, 2, 3, 255]);
        state.formas[original].oculta = true;

        let copia = app.duplicar_capa(&mut state, original).unwrap();

        assert_ne!(copia, original);
        assert_eq!(state.formas[copia].grupo, Some(g));
        assert_eq!(state.formas[copia].pixeles, state.formas[original].pixeles);
        assert_eq!(state.formas[copia].nombre, "Capa 2");
        assert!(
            !state.formas[copia].oculta,
            "la copia nace visible aunque el original esté oculto"
        );
        assert!(state.formas[copia].posicion[2] > state.formas[original].posicion[2]);
        assert_eq!(state.forma_activa, copia);
    }

    #[test]
    fn ocultar_una_capa_no_la_borra() {
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);
        let g = state.crear_plano();
        let a = anadir_capa_de_prueba(&mut state, g, "Capa 1");

        assert!(state.alternar_oculta(a));
        assert!(state.formas[a].oculta);
        assert_eq!(state.formas.len(), 2, "seguimos teniendo cubo y capa");

        assert!(state.alternar_oculta(a));
        assert!(!state.formas[a].oculta);
        assert!(!state.alternar_oculta(99));
    }

    #[test]
    fn borrar_y_restaurar_una_capa_reapila_las_demas() {
        let mut state = SharedState::new(8, [[0, 0, 0, 255]; 8]);
        let g = state.crear_plano();
        let _a = anadir_capa_de_prueba(&mut state, g, "Capa 1");
        let b = anadir_capa_de_prueba(&mut state, g, "Capa 2");
        let _c = anadir_capa_de_prueba(&mut state, g, "Capa 3");
        state.reapilar_capas(g);

        assert!(state.mover_capa_a_papelera(b));
        let orden = state.capas_ordenadas(g);
        assert_eq!(orden.len(), 2);
        let paso = state.paso_capa(g);
        assert!(
            (state.formas[orden[1]].posicion[2] - paso).abs() < 1e-6,
            "al borrar la del medio no queda un hueco"
        );

        restaurar_de_papelera(&mut state, 0);
        let orden = state.capas_ordenadas(g);
        assert_eq!(orden.len(), 3);
        for (posicion, &i) in orden.iter().enumerate() {
            let esperado = posicion as f32 * paso;
            assert!((state.formas[i].posicion[2] - esperado).abs() < 1e-6);
        }
    }
}
