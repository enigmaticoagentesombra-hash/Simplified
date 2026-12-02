//! Simplified 3D — modelador y pintor de assets 3D simples.
//!
//! La aplicación vive en este archivo. Las piezas reutilizables están fuera:
//! - `simplified-core`: formas, grupos y materiales (el modelo de datos).
//! - `simplified-geometry`: generadores de mallas por procedimiento.
//! - `simplified-io`: leer y escribir proyectos `.glb`.
//! - `simplified-materials`: shader PBR del visor.
//!
//! Para orientarse, el orden es:
//!
//! 1. **Estado compartido**: `SharedState` (estado de la app) y guardado.
//! 2. **Interfaz**: `UiApp` (eframe/egui) y traducciones.
//! 3. **Visor 3D**: `usar_kiss3d`.
//! 4. **Tests**.
//!
//! Hilos: la interfaz corre en el hilo principal y el visor 3D en otro;
//! ambos comparten el estado con `Arc<Mutex<SharedState>>`.

use simplified_core::{
    FormaData, FormaTipo, GrupoData, MaterialTipo, mallas_forma, redimensionar_pixeles,
};
use simplified_geometry::{MallaDatos, malla_esfera};
use simplified_io::{ProjectData, exportar_glb, importar_glb, sanitize_filename};
use simplified_materials::material_pbr;
use std::path::PathBuf;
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
        }
    }

    fn forma(&self) -> &FormaData {
        &self.formas[self.forma_activa]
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

fn aplicar_proyecto(state: &mut SharedState, data: ProjectData, nombre: String, path: PathBuf) {
    state.formas = data.formas;
    state.forma_activa = data.forma_activa.min(state.formas.len().saturating_sub(1));
    state.tex_size = data.tex_size;
    state.paleta = data.paleta;
    state.fill_color = data.fill_color;
    state.grupos = data.grupos;
    state.project_name = nombre;
    state.project_path = Some(path);
    state.shape_dirty = true;
    state.dirty = true;
    state.res_dirty = true;
    // Un proyecto se abre siempre con todo visible, aunque el archivo guardado
    // tuviera formas ocultas.
    hacer_visible_todo(state);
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
    let state_3d = state.clone();

    // El hilo 3D vive en segundo plano mientras la app esté abierta.
    // No lo esperamos con join(): al cerrar la ventana de la UI el proceso
    // termina y el hilo muere con él.
    std::thread::spawn(move || usar_kiss3d(state_3d));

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
        prev_dirty: false,
        autosave_activo: false,
        editing_paleta: None,
        show_fill_picker: false,
        proyectos: listar_proyectos(),
        btn_start: 0.0,
        btn_last: 0.0,
        lang: Lang::Es,
    };
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(egui::vec2(400.0, 560.0)),
        ..Default::default()
    };
    eframe::run_native("Simplified 3D", opts, Box::new(|_| Ok(Box::new(app)))).ok();
}

// ============================================================
// UI (egui)
// ============================================================
#[derive(Clone, Copy, PartialEq)]
enum Lang {
    Es,
    En,
    Fr,
}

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
    basico: &'static str,
    agrupaciones: &'static str,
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
        basico: "Básico",
        agrupaciones: "Agrupaciones",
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
        basico: "Basic",
        agrupaciones: "Groups",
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
        basico: "Basique",
        agrupaciones: "Groupes",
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
    },
];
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
    prev_dirty: bool,
    autosave_activo: bool,
    editing_paleta: Option<usize>,
    show_fill_picker: bool,
    proyectos: Vec<String>,
    btn_start: f64,
    btn_last: f64,
    lang: Lang,
}

impl UiApp {
    fn tx(&self) -> &'static Texts {
        &TEXTS[self.lang as usize]
    }
}

impl eframe::App for UiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Autosave: si hay un proyecto ya guardado y hubo cambios, se guarda
        // solo tras un pequeño retraso de "debounce" para no escribir seguido
        let now = ctx.input(|i| i.time);
        {
            let mut st = self.state.lock().unwrap();
            if st.project_path.is_some() && !self.prev_dirty && st.dirty {
                self.autosave_pend = true;
                self.autosave_start = now;
            }
            self.prev_dirty = st.dirty;
            if self.autosave_activo
                && self.autosave_pend
                && !st.dirty
                && now - self.autosave_start >= 1.5
                && let Some(path) = st.project_path.clone()
            {
                hacer_visible_todo(&mut st);
                if exportar_glb(&st.a_proyecto(), &path).is_ok() {
                    self.autosave_pend = false;
                    st.mensaje = "Autoguardado".to_string();
                }
            }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(self.tab == 0, self.tx().lienzo)
                    .clicked()
                {
                    self.tab = 0;
                }
                if ui
                    .selectable_label(self.tab == 1, self.tx().forma)
                    .clicked()
                {
                    self.tab = 1;
                }
                if ui
                    .selectable_label(self.tab == 2, self.tx().avanzado)
                    .clicked()
                {
                    self.tab = 2;
                }
                if ui
                    .selectable_label(self.tab == 3, self.tx().proyecto)
                    .clicked()
                {
                    self.tab = 3;
                }
            });
            ui.separator();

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
        ctx.request_repaint();
    }
}

impl UiApp {
    fn btn_held(&mut self, ui: &egui::Ui, response: &egui::Response) -> bool {
        if response.is_pointer_button_down_on() {
            let now = ui.input(|i| i.time);
            if self.btn_start == 0.0 {
                self.btn_start = now;
                self.btn_last = now;
                return true;
            }
            let held = now - self.btn_start;
            let since_last = now - self.btn_last;
            if (held < 0.5 && since_last >= 0.4) || (held >= 0.5 && since_last >= 0.08) {
                self.btn_last = now;
                return true;
            }
            false
        } else {
            self.btn_start = 0.0;
            self.btn_last = 0.0;
            false
        }
    }

    fn btn_repeat(&mut self, ui: &mut egui::Ui, text: &str) -> bool {
        let btn = ui.add(egui::Button::new(text));
        self.btn_held(ui, &btn)
    }

    /// Una fila de parámetro numérico: etiqueta, botón −, campo editable y
    /// botón +. Devuelve `true` si el valor cambió.
    fn param_f32(&mut self, ui: &mut egui::Ui, etiqueta: &str, valor: &mut f32) -> bool {
        let antes = *valor;
        ui.horizontal(|ui| {
            ui.label(etiqueta);
            if self.btn_repeat(ui, "−") {
                *valor = (*valor - 0.1).max(0.1);
            }
            ui.add(egui::DragValue::new(valor).speed(0.05).range(0.1..=5.0));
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
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(format!("{} {}", self.tx().pintando, state.forma().nombre));
            ui.separator();

            let a = state.forma_activa;
            let bloqueada = state.formas[a].bloqueada;
            let forma = &mut state.formas[a];

            match forma.tipo {
                FormaTipo::Cubo
                | FormaTipo::Cuboide
                | FormaTipo::PirCuadrada
                | FormaTipo::Cilindro
                | FormaTipo::Cono => {
                    ui.horizontal(|ui| {
                        for i in 0..forma.pixeles.len() {
                            let label = format!("{} {}", self.tx().cara, i + 1);
                            if ui.selectable_label(forma.cara_sel == i, &label).clicked() {
                                forma.cara_sel = i;
                                state.dirty = true;
                            }
                        }
                    });
                }
                FormaTipo::Esfera => {
                    ui.label("Textura de la esfera (proyección equirrectangular):");
                }
                _ => {}
            }

            ui.separator();

            let tex_size = state.tex_size;
            let target = 280.0f32;
            let celda = (target / tex_size as f32).clamp(10.0, 35.0);
            let (resp, painter) = ui.allocate_painter(
                egui::Vec2::new(tex_size as f32 * celda, tex_size as f32 * celda),
                egui::Sense::click_and_drag(),
            );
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
                    painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, egui::Color32::GRAY));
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
                            egui::Stroke::new(2.0, egui::Color32::WHITE),
                        );
                    }

                    if is_painting && !bloqueada {
                        let t = state.tam_pincel;
                        let color = state.color;
                        let cs = state.formas[a]
                            .cara_sel
                            .min(state.formas[a].pixeles.len() - 1);
                        for y in py.saturating_sub(t / 2)..(py + t.div_ceil(2)).min(tex_size) {
                            for x in px.saturating_sub(t / 2)..(px + t.div_ceil(2)).min(tex_size) {
                                let i = (y * tex_size + x) * 4;
                                state.formas[a].pixeles[cs][i..i + 4].copy_from_slice(&color);
                            }
                        }
                        state.dirty = true;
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
                        egui::Stroke::new(1.0, egui::Color32::DARK_GRAY),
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
                            egui::Stroke::new(1.0, egui::Color32::DARK_GRAY),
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
                    for px in state.formas[a].pixeles[cs].chunks_exact_mut(4) {
                        px.copy_from_slice(&c);
                    }
                    state.dirty = true;
                }
                if ui
                    .add_enabled(!bloqueada, egui::Button::new(self.tx().llenar_todo))
                    .clicked()
                {
                    let c = state.color;
                    for cara in state.formas[a].pixeles.iter_mut() {
                        for px in cara.chunks_exact_mut(4) {
                            px.copy_from_slice(&c);
                        }
                    }
                    state.dirty = true;
                }
            });

            if !state.mensaje.is_empty() {
                ui.label(&state.mensaje);
            }
        });
    }

    fn ui_forma_tab(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.subtab == 0, self.tx().basico)
                .clicked()
            {
                self.subtab = 0;
            }
            if ui
                .selectable_label(self.subtab == 1, self.tx().agrupaciones)
                .clicked()
            {
                self.subtab = 1;
            }
        });
        ui.separator();
        match self.subtab {
            0 => self.ui_forma(ui, state),
            1 => self.ui_grupos(ui, state),
            _ => {}
        }
    }

    fn ui_forma(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        ui.spacing_mut().interact_size.y = 28.0;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading(self.tx().formas);
            ui.separator();

            let mut borrar: Option<usize> = None;
            for i in 0..state.formas.len() {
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
                    };
                    ui.label(badge);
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
                    }
                });
            }
            if let Some(i) = borrar {
                if i < state.forma_activa {
                    state.forma_activa -= 1;
                } else if i == state.forma_activa {
                    state.forma_activa =
                        state.forma_activa.min(state.formas.len().saturating_sub(2));
                }
                state.formas.remove(i);
                state.shape_dirty = true;
            }

            // Add button at bottom, with dropdown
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
                    },
                );
            });

            ui.separator();
            ui.heading(self.tx().forma_activa);
            ui.separator();

            if state.formas.is_empty() {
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
            ui.label(self.tx().posicion);
            ui.horizontal(|ui| {
                let change = |v: &mut f32, delta: f32| {
                    *v = ((*v + delta) * 10.0).round() / 10.0;
                };
                ui.label(self.tx().x);
                if self.btn_repeat(ui, "−") {
                    change(&mut forma.posicion[0], -0.1);
                }
                ui.add(
                    egui::DragValue::new(&mut forma.posicion[0])
                        .speed(0.05)
                        .range(-10.0..=10.0),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut forma.posicion[0], 0.1);
                }
                ui.label(self.tx().y);
                if self.btn_repeat(ui, "−") {
                    change(&mut forma.posicion[1], -0.1);
                }
                ui.add(
                    egui::DragValue::new(&mut forma.posicion[1])
                        .speed(0.05)
                        .range(-10.0..=10.0),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut forma.posicion[1], 0.1);
                }
                ui.label(self.tx().z);
                if self.btn_repeat(ui, "−") {
                    change(&mut forma.posicion[2], -0.1);
                }
                ui.add(
                    egui::DragValue::new(&mut forma.posicion[2])
                        .speed(0.05)
                        .range(-10.0..=10.0),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut forma.posicion[2], 0.1);
                }
            });

            ui.separator();

            // Rotación (grados en UI, radianes internos)
            ui.label(self.tx().rotacion);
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
                    change(&mut rot_deg[0], -1.0);
                }
                ui.add(
                    egui::DragValue::new(&mut rot_deg[0])
                        .speed(0.5)
                        .range(-180.0..=180.0)
                        .suffix("°"),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut rot_deg[0], 1.0);
                }
                ui.label(self.tx().y);
                if self.btn_repeat(ui, "−") {
                    change(&mut rot_deg[1], -1.0);
                }
                ui.add(
                    egui::DragValue::new(&mut rot_deg[1])
                        .speed(0.5)
                        .range(-180.0..=180.0)
                        .suffix("°"),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut rot_deg[1], 1.0);
                }
                ui.label(self.tx().z);
                if self.btn_repeat(ui, "−") {
                    change(&mut rot_deg[2], -1.0);
                }
                ui.add(
                    egui::DragValue::new(&mut rot_deg[2])
                        .speed(0.5)
                        .range(-180.0..=180.0)
                        .suffix("°"),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut rot_deg[2], 1.0);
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
            }

            ui.separator();
            ui.label(tx.material);
            let mat_old = forma.material;
            ui.horizontal(|ui| {
                for (tipo, texto) in [
                    (MaterialTipo::Plastico, tx.mat_plastico),
                    (MaterialTipo::Metal, tx.mat_metal),
                    (MaterialTipo::Mate, tx.mat_mate),
                    (MaterialTipo::Espejo, tx.mat_espejo),
                ] {
                    if ui.selectable_label(forma.material == tipo, texto).clicked() {
                        forma.material = tipo;
                    }
                }
            });
            if forma.material != mat_old {
                state.shape_dirty = true;
                state.dirty = true;
            }

            ui.label(self.tx().transparencia);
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
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading(self.tx().agrupaciones);
            ui.separator();

            // Lista de grupos
            let mut borrar: Option<usize> = None;
            for i in 0..state.grupos.len() {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(self.grupo_activo == i, &state.grupos[i].nombre)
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
                state.borrar_grupo(i);
                if i < self.grupo_activo {
                    self.grupo_activo -= 1;
                }
                state.shape_dirty = true;
                state.dirty = true;
            }
            if ui.button(self.tx().nuevo_grupo).clicked() {
                self.grupo_activo = state.crear_grupo();
            }

            ui.separator();

            if state.grupos.is_empty() {
                ui.label(self.tx().ninguno);
                return;
            }
            let g = self.grupo_activo.min(state.grupos.len() - 1);
            self.grupo_activo = g;
            let grupo = &mut state.grupos[g];

            ui.heading(&grupo.nombre);
            ui.label(self.tx().nombre);
            ui.text_edit_singleline(&mut grupo.nombre);

            ui.separator();
            ui.label(self.tx().bloquear_direccion);

            // Posición del grupo
            ui.label(self.tx().posicion);
            ui.horizontal(|ui| {
                let change = |v: &mut f32, delta: f32| *v = ((*v + delta) * 10.0).round() / 10.0;
                ui.label(self.tx().x);
                if self.btn_repeat(ui, "−") {
                    change(&mut grupo.posicion[0], -0.1);
                }
                ui.add(
                    egui::DragValue::new(&mut grupo.posicion[0])
                        .speed(0.05)
                        .range(-10.0..=10.0),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut grupo.posicion[0], 0.1);
                }
                ui.label(self.tx().y);
                if self.btn_repeat(ui, "−") {
                    change(&mut grupo.posicion[1], -0.1);
                }
                ui.add(
                    egui::DragValue::new(&mut grupo.posicion[1])
                        .speed(0.05)
                        .range(-10.0..=10.0),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut grupo.posicion[1], 0.1);
                }
                ui.label(self.tx().z);
                if self.btn_repeat(ui, "−") {
                    change(&mut grupo.posicion[2], -0.1);
                }
                ui.add(
                    egui::DragValue::new(&mut grupo.posicion[2])
                        .speed(0.05)
                        .range(-10.0..=10.0),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut grupo.posicion[2], 0.1);
                }
            });

            ui.separator();

            // Rotación del grupo (grados)
            ui.label(self.tx().rotacion);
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
                    change(&mut rot_deg[0], -1.0);
                }
                ui.add(
                    egui::DragValue::new(&mut rot_deg[0])
                        .speed(0.5)
                        .range(-180.0..=180.0)
                        .suffix("°"),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut rot_deg[0], 1.0);
                }
                ui.label(self.tx().y);
                if self.btn_repeat(ui, "−") {
                    change(&mut rot_deg[1], -1.0);
                }
                ui.add(
                    egui::DragValue::new(&mut rot_deg[1])
                        .speed(0.5)
                        .range(-180.0..=180.0)
                        .suffix("°"),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut rot_deg[1], 1.0);
                }
                ui.label(self.tx().z);
                if self.btn_repeat(ui, "−") {
                    change(&mut rot_deg[2], -1.0);
                }
                ui.add(
                    egui::DragValue::new(&mut rot_deg[2])
                        .speed(0.5)
                        .range(-180.0..=180.0)
                        .suffix("°"),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut rot_deg[2], 1.0);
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
            ui.label(self.tx().escala);
            let old_escala = grupo.escala;
            ui.horizontal(|ui| {
                let change = |v: &mut f32, delta: f32| {
                    *v = ((*v + delta) * 100.0).round() / 100.0;
                };
                ui.label(self.tx().x);
                if self.btn_repeat(ui, "−") {
                    change(&mut grupo.escala[0], -0.05);
                }
                ui.add(
                    egui::DragValue::new(&mut grupo.escala[0])
                        .speed(0.01)
                        .range(0.1..=10.0),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut grupo.escala[0], 0.05);
                }
                ui.label(self.tx().y);
                if self.btn_repeat(ui, "−") {
                    change(&mut grupo.escala[1], -0.05);
                }
                ui.add(
                    egui::DragValue::new(&mut grupo.escala[1])
                        .speed(0.01)
                        .range(0.1..=10.0),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut grupo.escala[1], 0.05);
                }
                ui.label(self.tx().z);
                if self.btn_repeat(ui, "−") {
                    change(&mut grupo.escala[2], -0.05);
                }
                ui.add(
                    egui::DragValue::new(&mut grupo.escala[2])
                        .speed(0.01)
                        .range(0.1..=10.0),
                );
                if self.btn_repeat(ui, "+") {
                    change(&mut grupo.escala[2], 0.05);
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
                if state.formas[fi].grupo.is_none() {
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

    fn ui_avanzado(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading(self.tx().lienzo);
            ui.separator();

            ui.label(self.tx().tam_lienzo);
            let old_size = state.tex_size;
            let opciones = [8usize, 16, 32];
            ui.horizontal(|ui| {
                for &op in &opciones {
                    ui.radio_value(&mut state.tex_size, op, format!("{}×{}", op, op));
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

            ui.label(self.tx().colores_paleta);
            let mut edit_idx = None;
            ui.horizontal(|ui| {
                for (i, &c) in state.paleta.iter().enumerate() {
                    let color = egui::Color32::from_rgb(c[0], c[1], c[2]);
                    let (id, rect) = ui.allocate_space(egui::vec2(24.0, 24.0));
                    let resp = ui.interact(rect, id, egui::Sense::click());
                    ui.painter().rect_filled(rect, 2.0, color);
                    ui.painter().rect_stroke(
                        rect,
                        2.0,
                        egui::Stroke::new(1.0, egui::Color32::DARK_GRAY),
                    );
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

            ui.label(self.tx().color_relleno);
            let mut c32 = egui::Color32::from_rgb(
                state.fill_color[0],
                state.fill_color[1],
                state.fill_color[2],
            );
            let (id, rect) = ui.allocate_space(egui::vec2(24.0, 24.0));
            let resp = ui.interact(rect, id, egui::Sense::click());
            ui.painter().rect_filled(rect, 2.0, c32);
            ui.painter()
                .rect_stroke(rect, 2.0, egui::Stroke::new(1.0, egui::Color32::DARK_GRAY));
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
            ui.label("Language:");
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(self.lang == Lang::Es, "Español")
                    .clicked()
                {
                    self.lang = Lang::Es;
                }
                if ui
                    .selectable_label(self.lang == Lang::En, "English")
                    .clicked()
                {
                    self.lang = Lang::En;
                }
                if ui
                    .selectable_label(self.lang == Lang::Fr, "Français")
                    .clicked()
                {
                    self.lang = Lang::Fr;
                }
            });
        });
    }

    fn ui_proyecto(&mut self, ui: &mut egui::Ui, state: &mut SharedState) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading(self.tx().proyecto);
            ui.separator();

            ui.horizontal(|ui| {
                ui.label(format!("{}:", self.tx().nombre));
                ui.text_edit_singleline(&mut state.project_name);
            });

            ui.horizontal(|ui| {
                if ui.button(self.tx().guardar).clicked() {
                    let nombre = if state.project_name.trim().is_empty() {
                        "mi_proyecto".to_string()
                    } else {
                        state.project_name.trim().to_string()
                    };
                    let path = proyectos_dir().join(format!("{}.glb", sanitize_filename(&nombre)));
                    hacer_visible_todo(state);
                    match exportar_glb(&state.a_proyecto(), &path) {
                        Ok(msg) => state.mensaje = msg,
                        Err(e) => state.mensaje = format!("Error: {}", e),
                    }
                    state.project_path = Some(path);
                    self.proyectos = listar_proyectos();
                }
                if ui.button(self.tx().guardar_cambios).clicked() {
                    if let Some(path) = state.project_path.clone() {
                        hacer_visible_todo(state);
                        match exportar_glb(&state.a_proyecto(), &path) {
                            Ok(msg) => state.mensaje = msg,
                            Err(e) => state.mensaje = format!("Error: {}", e),
                        }
                    } else {
                        state.mensaje = format!("Primero usa \"{}\".", self.tx().guardar);
                    }
                }
                if ui.button(self.tx().cargar).clicked() {
                    self.proyectos = listar_proyectos();
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(self.tx().autoguardado);
                if ui.selectable_label(self.autosave_activo, "ON").clicked() {
                    self.autosave_activo = true;
                    self.autosave_pend = false;
                }
                if ui.selectable_label(!self.autosave_activo, "OFF").clicked() {
                    self.autosave_activo = false;
                    self.autosave_pend = false;
                }
            });

            ui.separator();
            ui.label(self.tx().proyectos_guardados);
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
                                        let nombre = nombre.clone();
                                        state.mensaje =
                                            format!("Proyecto cargado: {}", path.display());
                                        aplicar_proyecto(state, data, nombre, path);
                                    }
                                    Err(e) => state.mensaje = e,
                                }
                            }
                        }
                    });
            }

            ui.separator();
            if !state.mensaje.is_empty() {
                ui.label(&state.mensaje);
            }
        });
    }
}

// ============================================================
// 3D (kiss3d)
// ============================================================
fn usar_kiss3d(state: Arc<Mutex<SharedState>>) {
    use image::RgbaImage;
    use kiss3d::camera::ArcBall;
    use kiss3d::context::Context;
    use kiss3d::event::{Action, Key};
    use kiss3d::light::Light;
    use kiss3d::nalgebra as na;
    use kiss3d::resource::vertex_index::VertexIndex;
    use kiss3d::resource::{Mesh, TextureManager};
    use kiss3d::scene::SceneNode;
    use kiss3d::window::Window;
    use std::cell::RefCell;
    use std::rc::Rc;

    let mut window = Window::new("Simplified 3D");
    window.set_light(Light::StickToCamera);
    let mut camara = ArcBall::new(
        na::Point3::new(3.0, 2.5, 3.0),
        na::Point3::new(0.0, 0.0, 0.0),
    );

    let mut root = window.add_group();

    // Sky dome background
    {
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

    struct ShapeGroup {
        group: SceneNode,
        nodes: Vec<SceneNode>,
        textures: Vec<Rc<kiss3d::context::Texture>>,
    }

    let mut shape_groups: Vec<ShapeGroup> = vec![];
    let mut grupo_nodes: Vec<SceneNode> = vec![];
    fn tex_id() -> String {
        static C: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        format!("t_{}", C.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }

    fn crear_textura(pixeles: &[u8], tex_size: usize) -> Rc<kiss3d::context::Texture> {
        let mut img =
            RgbaImage::from_raw(tex_size as u32, tex_size as u32, pixeles.to_vec()).unwrap();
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

    fn subir_textura(tex: &kiss3d::context::Texture, pixeles: &[u8], tex_size: usize) {
        let mut img =
            RgbaImage::from_raw(tex_size as u32, tex_size as u32, pixeles.to_vec()).unwrap();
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

    fn mesh_desde_datos(m: &MallaDatos) -> Rc<RefCell<Mesh>> {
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

    fn crear_mesh_cara(verts: &[[f32; 3]], face: &[usize]) -> Rc<RefCell<Mesh>> {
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

    fn rebuild_shapes(
        state: &SharedState,
        root: &mut SceneNode,
    ) -> (Vec<ShapeGroup>, Vec<SceneNode>) {
        let mut grupo_nodes = Vec::new();
        for g in &state.grupos {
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
        for forma in &state.formas {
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
                        let tex = crear_textura(&forma.pixeles[_i], state.tex_size);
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
                            let tex = crear_textura(
                                &forma.pixeles[i.min(forma.pixeles.len() - 1)],
                                state.tex_size,
                            );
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
            });
        }
        (groups, grupo_nodes)
    }

    let (sg0, gn0) = rebuild_shapes(&state.lock().unwrap(), &mut root);
    shape_groups = sg0;
    grupo_nodes = gn0;

    let mut prev_count = state.lock().unwrap().formas.len();
    let mut prev_grupos = state.lock().unwrap().grupos.len();

    while window.render_with_camera(&mut camara) {
        let mut state_ = state.lock().unwrap();

        if state_.shape_dirty
            || state_.formas.len() != prev_count
            || state_.grupos.len() != prev_grupos
        {
            for mut sg in shape_groups.drain(..) {
                sg.group.unlink();
            }
            for mut gn in grupo_nodes.drain(..) {
                gn.unlink();
            }
            let (sg, gn) = rebuild_shapes(&state_, &mut root);
            shape_groups = sg;
            grupo_nodes = gn;
            state_.shape_dirty = false;
            prev_count = state_.formas.len();
            prev_grupos = state_.grupos.len();
        }

        // Update group transforms each frame
        for (gi, g) in state_.grupos.iter().enumerate() {
            if gi < grupo_nodes.len() {
                grupo_nodes[gi].set_local_translation(na::Translation3::new(
                    g.posicion[0],
                    g.posicion[1],
                    g.posicion[2],
                ));
                grupo_nodes[gi].set_local_rotation(na::UnitQuaternion::from_euler_angles(
                    g.rotacion[0],
                    g.rotacion[1],
                    g.rotacion[2],
                ));
                grupo_nodes[gi].set_local_scale(g.escala[0], g.escala[1], g.escala[2]);
            }
        }

        // Update positions and rotations each frame
        for (i, forma) in state_.formas.iter().enumerate() {
            if i < shape_groups.len() {
                shape_groups[i]
                    .group
                    .set_local_translation(na::Translation3::new(
                        forma.posicion[0],
                        forma.posicion[1],
                        forma.posicion[2],
                    ));
                shape_groups[i]
                    .group
                    .set_local_rotation(na::UnitQuaternion::from_euler_angles(
                        forma.rotacion[0],
                        forma.rotacion[1],
                        forma.rotacion[2],
                    ));
                shape_groups[i].group.set_visible(!forma.oculta);
            }
        }

        // Cambio de resolución (8/16/32): las imágenes de TODAS las formas
        // cambiaron de tamaño, así que hay que recrear sus texturas en la GPU.
        // Si solo se hiciera la de la forma activa, las demás quedarían con una
        // textura de tamaño antiguo y se corromperían al pintarlas luego.
        if state_.res_dirty {
            for (i, sg) in shape_groups.iter_mut().enumerate() {
                let f = &state_.formas[i];
                sg.textures.clear();
                for j in 0..sg.nodes.len() {
                    let idx = j.min(f.pixeles.len() - 1);
                    let tex = crear_textura(&f.pixeles[idx], state_.tex_size);
                    sg.nodes[j].set_texture(tex.clone());
                    sg.nodes[j].set_lines_color(Some(na::Point3::new(0.0, 0.0, 0.0)));
                    sg.textures.push(tex);
                }
            }
            state_.res_dirty = false;
        }

        // Pintar: se sube la imagen de la forma activa a su textura ya creada
        // (todas las formas tienen textura, sea cual sea su tipo).
        let a = state_.forma_activa;
        if state_.dirty && a < shape_groups.len() {
            let f = &state_.formas[a];
            let sg = &mut shape_groups[a];
            for j in 0..sg.textures.len() {
                let idx = j.min(f.pixeles.len() - 1);
                subir_textura(&sg.textures[j], &f.pixeles[idx], state_.tex_size);
            }
            state_.dirty = false;
        }

        // Highlight active shape (cyan edges) and selected face (white edges)
        for (i, sg) in shape_groups.iter_mut().enumerate() {
            let is_active = i == a;
            let f = &state_.formas[i];
            for (j, node) in sg.nodes.iter_mut().enumerate() {
                let color = if is_active && j == f.cara_sel {
                    na::Point3::new(1.0, 1.0, 1.0) // white = selected face
                } else if is_active {
                    na::Point3::new(0.0, 1.0, 1.0) // cyan = active shape
                } else {
                    na::Point3::new(0.0, 0.0, 0.0) // black = inactive
                };
                node.set_lines_color(Some(color));
            }
        }

        drop(state_);

        // Movement/rotation controls (affects all shapes as a group)
        let v = 0.05;
        for (k, d) in [
            (Key::Left, [-v, 0.0, 0.0]),
            (Key::Right, [v, 0.0, 0.0]),
            (Key::Up, [0.0, v, 0.0]),
            (Key::Down, [0.0, -v, 0.0]),
            (Key::W, [0.0, 0.0, -v]),
            (Key::S, [0.0, 0.0, v]),
        ] {
            if window.get_key(k) == Action::Press {
                root.append_translation(&na::Translation3::new(d[0], d[1], d[2]));
            }
        }

        let mut rr = [0.0; 3];
        for (k, i, s) in [
            (Key::Q, 1, -0.03),
            (Key::E, 1, 0.03),
            (Key::R, 0, -0.03),
            (Key::T, 0, 0.03),
            (Key::Y, 2, 0.03),
            (Key::U, 2, -0.03),
        ] {
            if window.get_key(k) == Action::Press {
                rr[i] += s;
            }
        }
        if rr[0] != 0.0 || rr[1] != 0.0 || rr[2] != 0.0 {
            root.prepend_to_local_rotation(&na::UnitQuaternion::from_euler_angles(
                rr[0], rr[1], rr[2],
            ));
        }

        if window.get_key(Key::Equals) == Action::Press {
            let s = root.data().local_scale();
            root.set_local_scale(s.x * 1.01, s.y * 1.01, s.z * 1.01);
        }
        if window.get_key(Key::Minus) == Action::Press {
            let s = root.data().local_scale();
            let n = (s.x * 0.99).max(0.1);
            root.set_local_scale(n, n, n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
