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

use simplified_core::{IdHueso, RigData};
use simplified_io::{ProjectData, exportar_glb, importar_glb};
use simplified_render::{CamaraOrbital, Escena, RaizEscena, Renderer, segmentos_rig};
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
    /// Hueso seleccionado en el editor del rig.
    hueso_sel: Option<IdHueso>,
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
            hueso_sel: None,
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
                    self.hueso_sel = proyecto.rig.huesos.first().map(|h| h.id);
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

    /// Sección Rig del editor. Mantiene la selección fuera del préstamo
    /// mutable del proyecto.
    fn ui_rig(&mut self, ui: &mut egui::Ui) {
        let mut seleccion = self.hueso_sel;
        if let Some(proyecto) = self.proyecto.as_mut() {
            Self::ui_rig_proyecto(ui, proyecto, &mut seleccion);
        }
        self.hueso_sel = seleccion;
    }

    /// Contenido de la sección Rig: crear el esqueleto automático a partir de
    /// los grupos/formas y editar el hueso seleccionado.
    ///
    /// Es una función aparte para poder prestar `proyecto` como mutable sin
    /// pelearse con el resto de campos de `AnimadorApp`.
    fn ui_rig_proyecto(
        ui: &mut egui::Ui,
        proyecto: &mut ProjectData,
        seleccion: &mut Option<IdHueso>,
    ) {
        ui.add_space(10.0);
        subencabezado(ui, "Rig");

        if proyecto.rig.huesos.is_empty() {
            ui.label(
                egui::RichText::new(
                    "Todavía no hay huesos. Se crea uno por grupo y otro por cada forma suelta.",
                )
                .small()
                .color(simplified_ui::TEXTO_SUAVE),
            );
            if boton_primario(ui, "Crear rig automático").clicked() {
                proyecto.rig = RigData::automatico(&proyecto.formas, &proyecto.grupos);
                *seleccion = proyecto.rig.huesos.first().map(|h| h.id);
            }
            return;
        }

        ui.label(format!("Huesos: {}", proyecto.rig.huesos.len()));

        // La lista se copia para poder seleccionar y después editar sin
        // mantener dos préstamos del mismo proyecto a la vez.
        let huesos = proyecto.rig.huesos.clone();
        for hueso in &huesos {
            let sangria = "    ".repeat(proyecto.rig.profundidad(hueso.id));
            let texto = format!("{sangria}{}", hueso.nombre);
            if ui
                .selectable_label(*seleccion == Some(hueso.id), texto)
                .clicked()
            {
                *seleccion = Some(hueso.id);
            }
        }

        if !proyecto.rig.huesos.iter().any(|h| Some(h.id) == *seleccion) {
            *seleccion = proyecto.rig.huesos.first().map(|h| h.id);
        }
        let Some(id) = *seleccion else {
            return;
        };

        // Texto que describe qué pieza mueve el hueso (se calcula antes del
        // préstamo mutable del hueso).
        let elemento = proyecto.rig.hueso(id).and_then(|h| h.elemento);
        let etiqueta = match elemento {
            Some(id) => {
                if let Some(grupo) = proyecto.grupos.iter().find(|g| g.id == id) {
                    format!("Mueve el grupo «{}»", grupo.nombre)
                } else if let Some(forma) = proyecto.formas.iter().find(|f| f.id == id) {
                    format!("Mueve la forma «{}»", forma.nombre)
                } else {
                    format!("Mueve el elemento {id} (ya no existe)")
                }
            }
            None => "Raíz: mueve todo el esqueleto".to_string(),
        };

        let Some(hueso) = proyecto.rig.hueso_mut(id) else {
            return;
        };
        ui.add_space(6.0);
        subencabezado(ui, "Hueso seleccionado");
        ui.label(
            egui::RichText::new(etiqueta)
                .small()
                .color(simplified_ui::TEXTO_SUAVE),
        );

        ui.horizontal(|ui| {
            ui.label("Nombre:");
            ui.add(
                egui::TextEdit::singleline(&mut hueso.nombre)
                    .desired_width(170.0)
                    .hint_text("Hueso"),
            );
        });

        subencabezado(ui, "Posición (respecto al padre)");
        ui.horizontal_wrapped(|ui| {
            for (i, eje) in ["X", "Y", "Z"].iter().enumerate() {
                ui.label(*eje);
                ui.add(
                    egui::DragValue::new(&mut hueso.posicion[i])
                        .speed(0.01)
                        .fixed_decimals(2),
                );
            }
        });

        subencabezado(ui, "Rotación de reposo");
        ui.horizontal_wrapped(|ui| {
            for (i, eje) in ["X", "Y", "Z"].iter().enumerate() {
                ui.label(*eje);
                let mut grados = hueso.rotacion[i].to_degrees();
                if ui
                    .add(
                        egui::DragValue::new(&mut grados)
                            .speed(0.5)
                            .suffix("°")
                            .fixed_decimals(1),
                    )
                    .changed()
                {
                    hueso.rotacion[i] = grados.to_radians();
                }
            }
        });

        ui.horizontal(|ui| {
            ui.label("Largo:");
            ui.add(
                egui::DragValue::new(&mut hueso.largo)
                    .speed(0.01)
                    .range(0.01..=100.0)
                    .fixed_decimals(2),
            );
        });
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
                        ui.label(format!("Huesos: {}", proyecto.rig.huesos.len()));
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

                self.ui_rig(ui);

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

        // Segmentos del esqueleto en coordenadas del mundo. El hueso
        // seleccionado se dibuja en otro color para localizarlo.
        let (segmentos, segmento_sel) = match &self.proyecto {
            Some(proyecto) if !proyecto.rig.huesos.is_empty() => {
                let todos = segmentos_rig(&proyecto.rig);
                let mut normales = Vec::new();
                let mut elegido = Vec::new();
                for (i, hueso) in proyecto.rig.huesos.iter().enumerate() {
                    let Some(segmento) = todos.get(i) else {
                        continue;
                    };
                    if Some(hueso.id) == self.hueso_sel {
                        elegido.push(*segmento);
                    } else {
                        normales.push(*segmento);
                    }
                }
                (normales, elegido)
            }
            _ => (Vec::new(), Vec::new()),
        };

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
                    let segmentos = segmentos.clone();
                    let segmento_sel = segmento_sel.clone();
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
                                if !segmentos.is_empty() {
                                    renderer.dibujar_segmentos(
                                        painter.gl(),
                                        [px.width_px, px.height_px],
                                        &camara,
                                        &raiz,
                                        &segmentos,
                                        [0.98, 0.55, 0.12],
                                    );
                                }
                                if !segmento_sel.is_empty() {
                                    renderer.dibujar_segmentos(
                                        painter.gl(),
                                        [px.width_px, px.height_px],
                                        &camara,
                                        &raiz,
                                        &segmento_sel,
                                        [0.0, 0.92, 1.0],
                                    );
                                }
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
