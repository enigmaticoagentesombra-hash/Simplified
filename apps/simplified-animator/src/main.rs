//! Simplified Animator — el futuro editor de huesos y animaciones.
//!
//! Esta primera versión es un «esqueleto que camina»: ya abre la ventana, el
//! visor 3D y el editor flotante, y sabe abrir un proyecto `.glb` del
//! modelador y exportar una copia. Todavía no tiene huesos ni claves; esas
//! piezas se irán añadiendo por hitos.
//!
//! El visor, el tema y el diálogo de archivos son compartidos:
//! - `simplified-render`: cámara y dibujo 3D.
//! - `simplified-ui`: colores, botones y diálogo de archivos.
//! - `simplified-io`: lectura y escritura del `.glb`.

use simplified_io::{ProjectData, exportar_glb, importar_glb};
use simplified_render::{CamaraOrbital, Escena, RaizEscena, Renderer};
use simplified_ui::{
    AccionDialogo, DialogoArchivo, ModoDialogo, TextosDialogo, boton_primario, configurar_estilo,
    encabezado, subencabezado,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Estado de la aplicación. Es pequeño a propósito: el animador todavía no
/// modifica el proyecto, solo lo abre, lo muestra y exporta una copia.
struct AnimadorApp {
    proyecto: Option<ProjectData>,
    proyecto_path: Option<PathBuf>,
    proyecto_nombre: String,
    mensaje: String,
    dialogo: Option<DialogoArchivo>,
    camara: CamaraOrbital,
    raiz: RaizEscena,
    visor: Option<Arc<Mutex<Renderer>>>,
    gl: Option<Arc<glow::Context>>,
    error_visor: Option<String>,
    editor_visible: bool,
    /// Fuerza a subir de nuevo mallas y texturas a la GPU tras abrir un
    /// archivo.
    reconstruir: bool,
}

impl Default for AnimadorApp {
    fn default() -> Self {
        Self {
            proyecto: None,
            proyecto_path: None,
            proyecto_nombre: String::from("sin_proyecto"),
            mensaje: String::new(),
            dialogo: None,
            camara: CamaraOrbital::default(),
            raiz: RaizEscena::default(),
            visor: None,
            gl: None,
            error_visor: None,
            editor_visible: true,
            reconstruir: true,
        }
    }
}

impl AnimadorApp {
    /// Carpeta donde abrir o guardar: la del proyecto actual o la carpeta
    /// compartida de proyectos.
    fn carpeta_inicial(&self) -> PathBuf {
        self.proyecto_path
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(simplified_ui::carpeta_proyectos)
    }

    fn abrir_dialogo(&mut self, modo: ModoDialogo) {
        let nombre = match modo {
            ModoDialogo::Abrir => self.proyecto_nombre.clone(),
            ModoDialogo::Guardar => format!("{}_copia", self.proyecto_nombre),
        };
        self.dialogo = Some(DialogoArchivo::nuevo(modo, self.carpeta_inicial(), nombre));
    }

    /// Dibuja el diálogo y aplica lo elegido. Abrir carga el proyecto en
    /// memoria; exportar escribe una copia sin tocar el archivo original.
    fn mostrar_dialogo(&mut self, ctx: &egui::Context) {
        let Some(mut dialogo) = self.dialogo.take() else {
            return;
        };
        let textos = TextosDialogo {
            titulo: match dialogo.modo {
                ModoDialogo::Abrir => "Abrir proyecto",
                ModoDialogo::Guardar => "Exportar copia",
            },
            subir: "Subir una carpeta",
            carpeta_vacia: "Carpeta vacía",
            archivo: "Archivo",
            el_archivo_existe: "Ya existe {}. Pulsa de nuevo para sobrescribirlo.",
            sobrescribir: "Sobrescribir",
            abrir: "Abrir",
            guardar: "Guardar",
            cancelar: "Cancelar",
        };

        let respuesta = dialogo.mostrar(ctx, &textos);
        if !respuesta.abierto {
            return;
        }

        match respuesta.accion {
            Some(AccionDialogo::Abrir(ruta)) => match importar_glb(&ruta) {
                Ok(proyecto) => {
                    let migrado = proyecto.migrado_desde.is_some();
                    self.proyecto_nombre = ruta
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("proyecto")
                        .to_string();
                    self.proyecto = Some(proyecto);
                    self.proyecto_path = Some(ruta.clone());
                    self.mensaje = if migrado {
                        format!(
                            "Proyecto abierto y migrado: {}. Al exportar se guardará en la versión actual.",
                            ruta.display()
                        )
                    } else {
                        format!("Proyecto abierto: {}", ruta.display())
                    };
                    self.reconstruir = true;
                }
                Err(e) => {
                    dialogo.error = e;
                    self.dialogo = Some(dialogo);
                }
            },
            Some(AccionDialogo::Guardar(ruta)) => {
                let Some(proyecto) = &self.proyecto else {
                    dialogo.error = "Todavía no hay ningún proyecto abierto.".to_string();
                    self.dialogo = Some(dialogo);
                    return;
                };
                match exportar_glb(proyecto, &ruta) {
                    Ok(msg) => {
                        self.mensaje = msg;
                    }
                    Err(e) => {
                        dialogo.error = e;
                        self.dialogo = Some(dialogo);
                    }
                }
            }
            None => {
                self.dialogo = Some(dialogo);
            }
        }
    }

    /// Sube a la GPU lo que haya cambiado. Cuando no hay proyecto se dibuja
    /// una escena vacía (solo cielo y ejes).
    fn sincronizar_visor(&mut self) {
        let (Some(visor), Some(gl)) = (self.visor.clone(), self.gl.clone()) else {
            return;
        };
        let reconstruir = self.reconstruir;
        let resultado = {
            let escena = match &self.proyecto {
                Some(proyecto) => Escena {
                    formas: &proyecto.formas,
                    grupos: &proyecto.grupos,
                    tex_size: proyecto.tex_size,
                    activa: proyecto.forma_activa,
                },
                None => Escena {
                    formas: &[],
                    grupos: &[],
                    tex_size: 8,
                    activa: 0,
                },
            };
            match visor.lock() {
                Ok(mut renderer) => renderer.sincronizar(&gl, escena, reconstruir),
                Err(_) => Ok(()),
            }
        };
        if let Err(error) = resultado {
            self.error_visor = Some(error);
        }
        self.reconstruir = false;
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

    /// Panel flotante con la sección Proyecto. Es el sitio donde irán
    /// apareciendo Rig y Animación en los siguientes hitos.
    fn ui_editor(&mut self, ctx: &egui::Context) {
        let mut abierto = self.editor_visible;
        egui::Window::new("Editor")
            .id(egui::Id::new("editor_flotante"))
            .open(&mut abierto)
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-8.0, 8.0))
            .default_width(360.0)
            .min_width(300.0)
            .resizable(true)
            .collapsible(false)
            .constrain(true)
            .show(ctx, |ui| {
                encabezado(ui, "Proyecto");

                match &self.proyecto {
                    Some(proyecto) => {
                        ui.label(format!("Nombre: {}", self.proyecto_nombre));
                        ui.label(format!("Formas: {}", proyecto.formas.len()));
                        ui.label(format!("Grupos: {}", proyecto.grupos.len()));
                        ui.label(format!(
                            "Textura: {} × {} px",
                            proyecto.tex_size, proyecto.tex_size
                        ));
                        if let Some(path) = &self.proyecto_path {
                            ui.label(
                                egui::RichText::new(path.display().to_string())
                                    .small()
                                    .weak(),
                            );
                        }
                    }
                    None => {
                        ui.label(
                            egui::RichText::new(
                                "Abre un proyecto .glb del modelador para empezar.",
                            )
                            .weak(),
                        );
                    }
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if boton_primario(ui, "Abrir…").clicked() {
                        self.abrir_dialogo(ModoDialogo::Abrir);
                    }
                    if ui
                        .add_enabled(
                            self.proyecto.is_some(),
                            egui::Button::new("Exportar copia…"),
                        )
                        .clicked()
                    {
                        self.abrir_dialogo(ModoDialogo::Guardar);
                    }
                });

                if !self.mensaje.is_empty() {
                    ui.add_space(6.0);
                    subencabezado(ui, "Mensaje");
                    ui.label(
                        egui::RichText::new(&self.mensaje)
                            .small()
                            .color(simplified_ui::TEXTO_SUAVE),
                    );
                }
            });
        self.editor_visible = abierto;
    }
}

impl eframe::App for AnimadorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sincronizar_visor();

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
                    ui.colored_label(simplified_ui::PELIGRO, format!("Visor 3D: {error}"));
                }
            });

        if !self.editor_visible {
            egui::Area::new(egui::Id::new("abrir_editor"))
                .fixed_pos(egui::pos2(12.0, 12.0))
                .show(ctx, |ui| {
                    if boton_primario(ui, "Editor").clicked() {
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
                    egui::RichText::new(
                        "Arrastra para girar · clic derecho para desplazar · rueda para acercar",
                    )
                    .color(egui::Color32::from_rgb(48, 58, 74)),
                );
            });

        // Si no hay proyecto, un aviso en el visor deja claro qué hacer.
        if self.proyecto.is_none() {
            egui::Area::new(egui::Id::new("sin_proyecto"))
                .fixed_pos(egui::pos2(12.0, 12.0))
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new("Simplified Animator")
                            .size(20.0)
                            .strong()
                            .color(egui::Color32::from_rgb(48, 58, 74)),
                    );
                    ui.label(
                        egui::RichText::new("Abre un proyecto .glb para empezar.")
                            .color(egui::Color32::from_rgb(60, 72, 90)),
                    );
                });
        }

        self.ui_editor(ctx);
        self.mostrar_dialogo(ctx);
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

fn main() {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(egui::vec2(1200.0, 720.0))
            .with_min_inner_size(egui::vec2(800.0, 520.0)),
        depth_buffer: 24,
        multisampling: 4,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Simplified Animator",
        opts,
        Box::new(|cc| {
            configurar_estilo(&cc.egui_ctx);
            let mut app = AnimadorApp::default();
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
