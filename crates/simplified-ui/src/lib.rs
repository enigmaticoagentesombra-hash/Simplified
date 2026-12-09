//! Piezas de interfaz que comparten el modelador y el animador.
//!
//! Aquí vive todo lo visual que no depende de qué se esté editando:
//! - la paleta de colores y el tema oscuro (`configurar_estilo`),
//! - los encabezados y los botones con el mismo aspecto,
//! - el diálogo para abrir y guardar proyectos `.glb`,
//! - y las rutas y el listado de la carpeta de proyectos.
//!
//! Las dos aplicaciones usan este crate para verse igual sin duplicar
//! cientos de líneas. La lógica de abrir y guardar un proyecto concreto
//! sigue viviendo en cada aplicación.

use std::path::{Path, PathBuf};

// ============================================================
// Tema visual
// ============================================================
/// Paleta en un solo sitio: fondo, superficies, textos y acento.
pub const FONDO: egui::Color32 = egui::Color32::from_rgb(0x14, 0x16, 0x1b);
pub const SUPERFICIE: egui::Color32 = egui::Color32::from_rgb(0x23, 0x27, 0x31);
pub const SUPERFICIE_ALT: egui::Color32 = egui::Color32::from_rgb(0x2d, 0x33, 0x3f);
pub const ENTRADA: egui::Color32 = egui::Color32::from_rgb(0x10, 0x12, 0x16);
pub const BORDE: egui::Color32 = egui::Color32::from_rgb(0x33, 0x3a, 0x48);
pub const TEXTO: egui::Color32 = egui::Color32::from_rgb(0xe7, 0xea, 0xf2);
pub const TEXTO_SUAVE: egui::Color32 = egui::Color32::from_rgb(0x9b, 0xa4, 0xb4);
pub const ACENTO: egui::Color32 = egui::Color32::from_rgb(0x35, 0xd0, 0xdc);
pub const ACENTO_OSCURO: egui::Color32 = egui::Color32::from_rgb(0x1d, 0x94, 0x9f);
pub const ACENTO_TEXTO: egui::Color32 = egui::Color32::from_rgb(0x06, 0x17, 0x1a);
pub const PELIGRO: egui::Color32 = egui::Color32::from_rgb(0xf0, 0x5a, 0x5a);
pub const AVISO: egui::Color32 = egui::Color32::from_rgb(0xf5, 0xb0, 0x4b);

/// Aplica el tema oscuro moderno. Se llama una sola vez al arrancar.
pub fn configurar_estilo(ctx: &egui::Context) {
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

// ============================================================
// Encabezados y botones
// ============================================================
/// Título de sección con una pequeña barra de acento a la izquierda.
pub fn encabezado(ui: &mut egui::Ui, texto: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(3.0, 17.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 1.5, ACENTO);
        ui.add_space(2.0);
        ui.label(egui::RichText::new(texto).size(19.0).strong().color(TEXTO));
    });
    ui.add_space(2.0);
}

/// Subencabezado suave para agrupar controles dentro de una sección.
pub fn subencabezado(ui: &mut egui::Ui, texto: &str) {
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(texto)
            .size(13.0)
            .strong()
            .color(TEXTO_SUAVE),
    );
}

/// Botón de acción principal (Guardar, etc.).
pub fn boton_primario(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(texto).color(ACENTO_TEXTO).strong())
            .fill(ACENTO)
            .stroke(egui::Stroke::NONE),
    )
}

/// Botón con forma de pestaña o de opción seleccionable.
pub fn boton_pestana(ui: &mut egui::Ui, activo: bool, texto: &str) -> egui::Response {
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

// ============================================================
// Rutas y proyectos
// ============================================================
/// Raíz del repositorio. `CARGO_MANIFEST_DIR` apunta a
/// `crates/simplified-ui` al compilar, así que dos niveles arriba está la
/// raíz del workspace.
///
/// Se normaliza la ruta (`..` incluidos) para que el diálogo de archivos
/// pueda subir de carpeta sin quedarse atrapado en los `..` del texto.
pub fn raiz_workspace() -> PathBuf {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    std::fs::canonicalize(&base).unwrap_or(base)
}

/// Carpeta donde se guardan los proyectos: `simplified_proyectos`, en la raíz
/// del repositorio. La comparten el modelador y el animador.
pub fn carpeta_proyectos() -> PathBuf {
    raiz_workspace().join("simplified_proyectos")
}

/// Nombres (sin extensión) de los `.glb` que hay en `dir`, ordenados.
fn listar_proyectos_en(dir: &Path) -> Vec<String> {
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut nombres = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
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

/// Lista los proyectos de la carpeta compartida de proyectos.
pub fn listar_proyectos() -> Vec<String> {
    listar_proyectos_en(&carpeta_proyectos())
}

// ============================================================
// Diálogo de archivos
// ============================================================
/// Modo del diálogo de archivos.
#[derive(Clone, Copy, PartialEq)]
pub enum ModoDialogo {
    Abrir,
    Guardar,
}

/// Lo que el usuario eligió en el diálogo, ya fuera de la ventana.
pub enum AccionDialogo {
    Abrir(PathBuf),
    Guardar(PathBuf),
}

/// Una carpeta o un proyecto `.glb` que se puede elegir en el diálogo.
struct EntradaArchivo {
    ruta: PathBuf,
    nombre: String,
    es_dir: bool,
}

/// Los textos que el diálogo necesita, en el idioma de cada aplicación.
pub struct TextosDialogo<'a> {
    pub titulo: &'a str,
    pub subir: &'a str,
    pub carpeta_vacia: &'a str,
    pub archivo: &'a str,
    /// Mensaje de aviso, con `{}` en el sitio del nombre del archivo.
    pub el_archivo_existe: &'a str,
    pub sobrescribir: &'a str,
    pub abrir: &'a str,
    pub guardar: &'a str,
    pub cancelar: &'a str,
}

/// Resultado de dibujar el diálogo: la acción elegida (si la hay) y si la
/// ventana debe seguir abierta.
pub struct RespuestaDialogo {
    pub accion: Option<AccionDialogo>,
    pub abierto: bool,
}

/// Estado del diálogo de archivos: en qué carpeta está, qué hay dentro y qué
/// nombre se va a guardar. Se dibuja con egui, sin depender de programas
/// externos, para que funcione igual en cualquier sistema.
pub struct DialogoArchivo {
    pub modo: ModoDialogo,
    dir: PathBuf,
    entradas: Vec<EntradaArchivo>,
    nombre: String,
    seleccion: Option<PathBuf>,
    confirmar_sobrescritura: bool,
    /// Error que la aplicación puede rellenar si abrir o guardar falla.
    pub error: String,
}

impl DialogoArchivo {
    pub fn nuevo(modo: ModoDialogo, dir: PathBuf, nombre: String) -> Self {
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

    /// Dibuja el diálogo y devuelve lo que hizo el usuario.
    ///
    /// No abre ni guarda nada por su cuenta: solo devuelve la ruta elegida.
    /// La aplicación decide qué hacer con ella y, si falla, puede escribir el
    /// error en `self.error` y volver a mostrarlo.
    pub fn mostrar(&mut self, ctx: &egui::Context, textos: &TextosDialogo<'_>) -> RespuestaDialogo {
        let mut abierto = true;
        let mut cancelado = false;
        let mut accion: Option<AccionDialogo> = None;
        let mut entrar: Option<PathBuf> = None;

        egui::Window::new(textos.titulo)
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_width(360.0)
            .max_width(390.0)
            .open(&mut abierto)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let puede_subir = self.dir.parent().is_some();
                    if ui
                        .add_enabled(puede_subir, egui::Button::new(".."))
                        .on_hover_text(textos.subir)
                        .clicked()
                        && let Some(padre) = self.dir.parent()
                    {
                        entrar = Some(padre.to_path_buf());
                    }
                    ui.label(self.dir.display().to_string());
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .max_height(240.0)
                    .show(ui, |ui| {
                        if self.entradas.is_empty() {
                            ui.label(egui::RichText::new(textos.carpeta_vacia).weak());
                        }
                        for entrada in &self.entradas {
                            // Las carpetas se distinguen por la barra final,
                            // sin depender de iconos que puedan faltar.
                            let etiqueta = if entrada.es_dir {
                                format!("{}/", entrada.nombre)
                            } else {
                                entrada.nombre.clone()
                            };
                            let seleccionada =
                                self.seleccion.as_deref() == Some(entrada.ruta.as_path());
                            let respuesta = ui.selectable_label(seleccionada, etiqueta);
                            if respuesta.clicked() {
                                if entrada.es_dir {
                                    entrar = Some(entrada.ruta.clone());
                                } else {
                                    self.seleccion = Some(entrada.ruta.clone());
                                    self.confirmar_sobrescritura = false;
                                    if self.modo == ModoDialogo::Guardar
                                        && let Some(tallo) =
                                            entrada.ruta.file_stem().and_then(|s| s.to_str())
                                    {
                                        self.nombre = tallo.to_string();
                                    }
                                }
                            }
                            if respuesta.double_clicked()
                                && !entrada.es_dir
                                && self.modo == ModoDialogo::Abrir
                            {
                                accion = Some(AccionDialogo::Abrir(entrada.ruta.clone()));
                            }
                        }
                    });

                if let Some(dir) = entrar.take() {
                    self.entrar(dir);
                }

                if self.modo == ModoDialogo::Guardar {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(textos.archivo);
                        if ui.text_edit_singleline(&mut self.nombre).changed() {
                            // Si cambia el nombre, la pregunta de sobrescribir
                            // vuelve a empezar.
                            self.confirmar_sobrescritura = false;
                        }
                    });
                }

                if !self.error.is_empty() {
                    ui.colored_label(egui::Color32::LIGHT_RED, &self.error);
                }

                if self.modo == ModoDialogo::Guardar && self.confirmar_sobrescritura {
                    let nombre = nombre_archivo_glb(&self.nombre);
                    ui.colored_label(
                        egui::Color32::LIGHT_YELLOW,
                        textos.el_archivo_existe.replace("{}", &nombre),
                    );
                }

                ui.separator();
                ui.horizontal(|ui| {
                    let etiqueta = if self.confirmar_sobrescritura {
                        textos.sobrescribir
                    } else {
                        match self.modo {
                            ModoDialogo::Abrir => textos.abrir,
                            ModoDialogo::Guardar => textos.guardar,
                        }
                    };
                    let puede = match self.modo {
                        ModoDialogo::Abrir => self.seleccion.is_some(),
                        ModoDialogo::Guardar => true,
                    };
                    if ui.add_enabled(puede, egui::Button::new(etiqueta)).clicked() {
                        match self.modo {
                            ModoDialogo::Abrir => {
                                if let Some(ruta) = self.seleccion.clone() {
                                    accion = Some(AccionDialogo::Abrir(ruta));
                                }
                            }
                            ModoDialogo::Guardar => {
                                let ruta = self.dir.join(nombre_archivo_glb(&self.nombre));
                                if ruta.exists() && !self.confirmar_sobrescritura {
                                    self.confirmar_sobrescritura = true;
                                } else {
                                    accion = Some(AccionDialogo::Guardar(ruta));
                                }
                            }
                        }
                    }
                    if ui.button(textos.cancelar).clicked() {
                        cancelado = true;
                    }
                });
            });

        if cancelado {
            abierto = false;
        }
        RespuestaDialogo { accion, abierto }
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
pub fn nombre_archivo_glb(entrada: &str) -> String {
    let texto = entrada.trim();
    let tallo = match texto.rsplit_once('.') {
        Some((tallo, extension)) if extension.eq_ignore_ascii_case("glb") => tallo,
        _ => texto,
    };
    let tallo = simplified_io::sanitize_filename(tallo);
    let tallo = if tallo.is_empty() {
        "mi_proyecto".to_string()
    } else {
        tallo
    };
    format!("{}.glb", tallo)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn la_raiz_del_workspace_esta_normalizada() {
        use std::path::Component;
        let raiz = raiz_workspace();
        assert!(
            !raiz.components().any(|c| matches!(c, Component::ParentDir)),
            "la raíz no debe contener '..': {}",
            raiz.display()
        );
        assert!(carpeta_proyectos().ends_with("simplified_proyectos"));
    }
}
