//! Simplified Animator — el futuro editor de huesos y animaciones.
//!
//! Abre los proyectos `.glb` del modelador, muestra la escena en el visor
//! compartido y permite crear y editar un rig rígido: corazón, huesos,
//! puntas, coordenadas y deshacer/rehacer. Los huesos mueven las piezas que
//! controlan de forma rígida (cada forma o grupo se mueve entero). Las claves
//! de animación y la línea de tiempo llegarán en los siguientes hitos.
//!
//! El visor, el tema y el diálogo de archivos son compartidos:
//! - `simplified-render`: cámara y dibujo 3D.
//! - `simplified-ui`: colores, botones y diálogo de archivos.
//! - `simplified-io`: lectura y escritura del `.glb`.

use simplified_core::{HuesoData, IdHueso, RigData};
use simplified_io::{ProjectData, exportar_glb, importar_glb};
use simplified_render::{
    CamaraOrbital, Escena, RaizEscena, Renderer, cabeza_hueso, cola_hueso, hueso_entre,
    mover_hueso, orientar_hueso, proyectar_ndc, punto_en_plano_camara, reposo_desde_actual,
    segmentos_rig,
};
use simplified_ui::{
    AccionDialogo, DialogoArchivo, ModoDialogo, TextosDialogo, boton_primario, configurar_estilo,
    encabezado, subencabezado,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Parte de un hueso que se está arrastrando.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParteHueso {
    /// La cabeza: mueve el hueso y sus hijos.
    Cabeza,
    /// La cola: gira el hueso, cambia su largo y arrastra a sus hijos.
    Cola,
}

/// Arrastre de un hueso (o del corazón) con el botón izquierdo.
///
/// `plano` es el punto fijo del plano de cámara (la cabeza o la cola al
/// empezar) y `offset` evita que el hueso salte al píxel exacto del ratón.
#[derive(Clone, Copy, Debug)]
struct ArrastreHueso {
    hueso: IdHueso,
    parte: ParteHueso,
    plano: [f32; 3],
    offset: [f32; 3],
}

/// Historial de deshacer/rehacer del rig.
///
/// Guarda copias del esqueleto, no del proyecto entero: los huesos son
/// pequeños y así deshacer no toca las formas ni la textura.
#[derive(Default)]
struct HistorialRig {
    deshacer: Vec<RigData>,
    rehacer: Vec<RigData>,
}

impl HistorialRig {
    /// Cuántos pasos se guardan como máximo.
    const LIMITE: usize = 100;

    fn limpiar(&mut self) {
        self.deshacer.clear();
        self.rehacer.clear();
    }

    /// Guarda una copia antes de un cambio. Si es idéntica a la última, no
    /// duplica el paso (por ejemplo, al enfocar un campo sin editarlo).
    fn registrar(&mut self, rig: &RigData) {
        if self.deshacer.last() == Some(rig) {
            return;
        }
        self.deshacer.push(rig.clone());
        if self.deshacer.len() > Self::LIMITE {
            self.deshacer.remove(0);
        }
        // Cualquier cambio nuevo invalida los pasos que había para rehacer.
        self.rehacer.clear();
    }

    fn deshacer(&mut self, rig: &mut RigData) -> bool {
        // Saltar copias idénticas al estado actual (enfocar un campo sin
        // cambiarlo también deja una; no debe gastar un paso de deshacer).
        while let Some(anterior) = self.deshacer.pop() {
            if &anterior == rig {
                continue;
            }
            self.rehacer.push(std::mem::replace(rig, anterior));
            return true;
        }
        false
    }

    fn rehacer(&mut self, rig: &mut RigData) -> bool {
        while let Some(siguiente) = self.rehacer.pop() {
            if &siguiente == rig {
                continue;
            }
            self.deshacer.push(std::mem::replace(rig, siguiente));
            return true;
        }
        false
    }

    fn puede_deshacer(&self) -> bool {
        !self.deshacer.is_empty()
    }

    fn puede_rehacer(&self) -> bool {
        !self.rehacer.is_empty()
    }
}

/// Primer punto de un hueso que se está creando con dos clics derechos.
#[derive(Clone, Copy, Debug)]
struct CreandoHueso {
    /// Hueso del que cuelga el nuevo (el corazón o la punta de otro hueso).
    padre: IdHueso,
    /// `true` si el hueso sale de la cola del padre; `false` si sale de su
    /// cabeza (el corazón).
    desde_cola: bool,
}

/// Corazón ya proyectado a la pantalla, para dibujarlo y detectar el ratón.
struct CorazonDibujo {
    id: IdHueso,
    centro: egui::Pos2,
    seleccionado: bool,
    hover: bool,
}

/// Punta de un hueso proyectada a la pantalla. Sirve para empezar un hueso
/// nuevo desde ahí con el botón derecho.
struct PuntaDibujo {
    id: IdHueso,
    centro: egui::Pos2,
    hover: bool,
}

/// Todo lo que hay que dibujar del rig en un fotograma.
#[derive(Default)]
struct DibujoRig {
    /// Segmentos ya proyectados a la pantalla.
    segmentos: Vec<[egui::Pos2; 2]>,
    segmento_sel: Vec<[egui::Pos2; 2]>,
    corazones: Vec<CorazonDibujo>,
    puntas: Vec<PuntaDibujo>,
    /// Línea provisional mientras se elige el destino de un hueso nuevo.
    preview: Option<[egui::Pos2; 2]>,
}

/// Estado de la aplicación: el proyecto abierto, la cámara, el visor y el
/// estado de edición del rig (selección, arrastre, historial).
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
    /// Hueso que se está arrastrando en el visor (el corazón es uno más).
    arrastrando_hueso: Option<ArrastreHueso>,
    /// Pasos para deshacer y rehacer los cambios del rig.
    historial: HistorialRig,
    /// Esperando el segundo clic derecho para crear un hueso.
    creando: Option<CreandoHueso>,
    /// Aviso breve de la sección Rig (por ejemplo, si el clic no cayó en un
    /// punto válido).
    aviso_rig: String,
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
            arrastrando_hueso: None,
            historial: HistorialRig::default(),
            creando: None,
            aviso_rig: String::new(),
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
                    self.arrastrando_hueso = None;
                    self.creando = None;
                    self.aviso_rig.clear();
                    self.historial.limpiar();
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
                    rig: Some(&proyecto.rig),
                },
                None => Escena {
                    formas: &[],
                    grupos: &[],
                    tex_size: 8,
                    activa: 0,
                    rig: None,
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
    ///
    /// Mientras se arrastra un hueso, el botón izquierdo mueve el hueso y
    /// no la cámara. Se comprueba ya en el fotograma en que empieza el
    /// arrastre para que la vista no dé un salto.
    fn procesar_camara(
        &mut self,
        ctx: &egui::Context,
        rect: egui::Rect,
        respuesta: &egui::Response,
    ) {
        let empieza_sobre_hueso = respuesta.drag_started_by(egui::PointerButton::Primary)
            && self.raton_sobre_hueso(ctx, rect);
        if self.arrastrando_hueso.is_none()
            && !empieza_sobre_hueso
            && respuesta.dragged_by(egui::PointerButton::Primary)
        {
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
        if respuesta.double_clicked() && !self.raton_sobre_hueso(ctx, rect) {
            self.camara = CamaraOrbital::default();
        }
    }

    /// ¿Está el ratón sobre el corazón o sobre cualquier hueso? Se usa antes
    /// de girar la cámara para que arrastrar un hueso no mueva la vista.
    fn raton_sobre_hueso(&self, ctx: &egui::Context, rect: egui::Rect) -> bool {
        let Some(proyecto) = &self.proyecto else {
            return false;
        };
        let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) else {
            return false;
        };
        let aspecto = rect.width().max(1.0) / rect.height().max(1.0);
        let a_pantalla = |p: [f32; 3]| -> Option<egui::Pos2> {
            let ndc = proyectar_ndc(&self.camara, aspecto, &self.raiz, p)?;
            Some(egui::pos2(
                rect.left() + (ndc[0] * 0.5 + 0.5) * rect.width(),
                rect.top() + (0.5 - ndc[1] * 0.5) * rect.height(),
            ))
        };
        let segmentos = segmentos_rig(&proyecto.rig);
        proyecto.rig.huesos.iter().zip(segmentos).any(|(hueso, s)| {
            let (Some(a), Some(b)) = (
                a_pantalla([s[0], s[1], s[2]]),
                a_pantalla([s[3], s[4], s[5]]),
            ) else {
                return false;
            };
            if hueso.padre.is_none() {
                (pos - a).length() <= 16.0
            } else {
                distancia_a_segmento(pos, a, b) <= 12.0
            }
        })
    }

    /// Lee el ratón sobre el visor, actualiza el rig y devuelve lo que hay
    /// que dibujar.
    ///
    /// - Botón izquierdo sobre un hueso: lo selecciona.
    /// - Arrastrar un hueso (o el corazón): lo mueve sobre el plano de la
    ///   cámara y sus hijos lo siguen.
    /// - Clic derecho en el corazón (o en la punta de un hueso) y otro clic
    ///   derecho en el destino: crea un hueso entre los dos puntos.
    fn procesar_rig(
        &mut self,
        ctx: &egui::Context,
        rect: egui::Rect,
        respuesta: &egui::Response,
    ) -> DibujoRig {
        let mut dibujo = DibujoRig::default();
        let Some(proyecto) = self.proyecto.as_mut() else {
            return dibujo;
        };
        let aspecto = rect.width().max(1.0) / rect.height().max(1.0);
        let camara = self.camara;
        let raiz = self.raiz;
        let puntero = ctx.input(|i| i.pointer.latest_pos());

        // Pasar de coordenadas de escena a píxeles de la pantalla.
        let a_pantalla = |p: [f32; 3]| -> Option<egui::Pos2> {
            let ndc = proyectar_ndc(&camara, aspecto, &raiz, p)?;
            Some(egui::pos2(
                rect.left() + (ndc[0] * 0.5 + 0.5) * rect.width(),
                rect.top() + (0.5 - ndc[1] * 0.5) * rect.height(),
            ))
        };
        // Pasar de un píxel al plano de cámara que pasa por `plano`.
        let a_escena = |pos: egui::Pos2, plano: [f32; 3]| -> Option<[f32; 3]> {
            let ndc = [
                (pos.x - rect.left()) / rect.width().max(1.0) * 2.0 - 1.0,
                1.0 - (pos.y - rect.top()) / rect.height().max(1.0) * 2.0,
            ];
            punto_en_plano_camara(&camara, aspecto, &raiz, ndc, plano)
        };

        let segmentos = segmentos_rig(&proyecto.rig);
        let mut corazones = Vec::new();
        let mut puntas = Vec::new();
        let mut huesos_pantalla = Vec::new();

        for (i, hueso) in proyecto.rig.huesos.iter().enumerate() {
            let Some(segmento) = segmentos.get(i) else {
                continue;
            };
            let cabeza = a_pantalla([segmento[0], segmento[1], segmento[2]]);
            let cola = a_pantalla([segmento[3], segmento[4], segmento[5]]);
            if let (Some(cabeza), Some(cola)) = (cabeza, cola) {
                huesos_pantalla.push((hueso.id, [cabeza, cola]));
            }
            if hueso.padre.is_none()
                && let Some(centro) = cabeza
            {
                corazones.push(CorazonDibujo {
                    id: hueso.id,
                    centro,
                    seleccionado: Some(hueso.id) == self.hueso_sel,
                    hover: false,
                });
            }
            if hueso.largo > 1e-4
                && let Some(centro) = cola
            {
                puntas.push(PuntaDibujo {
                    id: hueso.id,
                    centro,
                    hover: false,
                });
            }
        }

        let mas_cercano = |pos: egui::Pos2, centros: &[egui::Pos2], radio: f32| {
            centros
                .iter()
                .enumerate()
                .filter(|(_, centro)| (pos - **centro).length() <= radio)
                .min_by(|(_, a), (_, b)| (pos - **a).length().total_cmp(&(pos - **b).length()))
                .map(|(i, _)| i)
        };
        let centros_corazon: Vec<_> = corazones.iter().map(|c| c.centro).collect();
        let centros_punta: Vec<_> = puntas.iter().map(|p| p.centro).collect();
        let hover_corazon = puntero.and_then(|p| mas_cercano(p, &centros_corazon, 16.0));
        let hover_punta = puntero.and_then(|p| mas_cercano(p, &centros_punta, 12.0));
        if let Some(i) = hover_corazon {
            corazones[i].hover = true;
        }
        if let Some(i) = hover_punta {
            puntas[i].hover = true;
        }

        // Clic derecho: empezar o terminar un hueso.
        if respuesta.clicked_by(egui::PointerButton::Secondary)
            && let Some(pos) = puntero
        {
            if proyecto.rig.huesos.is_empty() {
                // Sin rig todavía: el primer clic derecho crea el corazón.
                if let Some(punto) = a_escena(pos, [0.0; 3]) {
                    self.historial.registrar(&proyecto.rig);
                    let id = proyecto.rig.nuevo_id();
                    proyecto.rig.huesos.push(HuesoData {
                        id,
                        nombre: "Corazón".into(),
                        padre: None,
                        elemento: None,
                        posicion: punto,
                        rotacion: [0.0; 3],
                        largo: 0.0,
                    });
                    // El hueso nuevo nace sin deformar: su reposo es su pose.
                    asegurar_reposo_nuevo(&mut proyecto.rig, id);
                    self.hueso_sel = Some(id);
                    self.aviso_rig.clear();
                }
            } else if let Some(creando) = self.creando {
                let origen = proyecto
                    .rig
                    .huesos
                    .iter()
                    .position(|h| h.id == creando.padre)
                    .and_then(|i| segmentos.get(i))
                    .map(|s| {
                        if creando.desde_cola {
                            [s[3], s[4], s[5]]
                        } else {
                            [s[0], s[1], s[2]]
                        }
                    });
                if let Some(origen) = origen
                    && let Some(destino) = a_escena(pos, origen)
                {
                    let nombre = nombre_nuevo_hueso(&proyecto.rig);
                    match hueso_entre(&proyecto.rig, creando.padre, origen, destino, nombre) {
                        Some(mut nuevo) => {
                            self.historial.registrar(&proyecto.rig);
                            nuevo.id = proyecto.rig.nuevo_id();
                            let id = nuevo.id;
                            proyecto.rig.huesos.push(nuevo);
                            asegurar_reposo_nuevo(&mut proyecto.rig, id);
                            self.hueso_sel = Some(id);
                            self.creando = None;
                            self.aviso_rig.clear();
                        }
                        None => {
                            self.aviso_rig = "El destino está demasiado cerca del origen.".into();
                        }
                    }
                }
            } else if let Some(i) = hover_corazon {
                self.creando = Some(CreandoHueso {
                    padre: corazones[i].id,
                    desde_cola: false,
                });
                self.hueso_sel = Some(corazones[i].id);
                self.aviso_rig.clear();
            } else if let Some(i) = hover_punta {
                self.creando = Some(CreandoHueso {
                    padre: puntas[i].id,
                    desde_cola: true,
                });
                self.hueso_sel = Some(puntas[i].id);
                self.aviso_rig.clear();
            } else {
                self.aviso_rig = "Haz clic derecho en el corazón o en la punta de un hueso.".into();
            }
        }

        // Qué parte de qué hueso hay justo debajo del ratón. La punta manda
        // sobre el cuerpo para poder girar el hueso con precisión.
        let hueso_bajo_el_raton = |pos: egui::Pos2| -> Option<(IdHueso, ParteHueso)> {
            if let Some(i) = mas_cercano(pos, &centros_punta, 14.0) {
                return Some((puntas[i].id, ParteHueso::Cola));
            }
            if let Some(i) = mas_cercano(pos, &centros_corazon, 16.0) {
                return Some((corazones[i].id, ParteHueso::Cabeza));
            }
            huesos_pantalla
                .iter()
                .map(|(id, [a, b])| (*id, distancia_a_segmento(pos, *a, *b)))
                .filter(|(_, d)| *d <= 12.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(id, _)| (id, ParteHueso::Cabeza))
        };

        // Arrastrar un hueso (el corazón incluido): la cabeza lo traslada y
        // la punta lo gira y cambia su largo. Los hijos siguen al hueso.
        if respuesta.drag_started_by(egui::PointerButton::Primary)
            && let Some(pos) = puntero
            && let Some((id, parte)) = hueso_bajo_el_raton(pos)
        {
            let plano = match parte {
                ParteHueso::Cabeza => cabeza_hueso(&proyecto.rig, id),
                ParteHueso::Cola => cola_hueso(&proyecto.rig, id),
            };
            if let Some(plano) = plano {
                let offset = a_escena(pos, plano)
                    .map(|p| [plano[0] - p[0], plano[1] - p[1], plano[2] - p[2]])
                    .unwrap_or([0.0; 3]);
                self.historial.registrar(&proyecto.rig);
                self.arrastrando_hueso = Some(ArrastreHueso {
                    hueso: id,
                    parte,
                    plano,
                    offset,
                });
                self.hueso_sel = Some(id);
            }
        }
        if respuesta.dragged_by(egui::PointerButton::Primary)
            && let Some(arrastre) = self.arrastrando_hueso
            && let Some(pos) = puntero
            && let Some(escena) = a_escena(pos, arrastre.plano)
        {
            let destino = [
                escena[0] + arrastre.offset[0],
                escena[1] + arrastre.offset[1],
                escena[2] + arrastre.offset[2],
            ];
            match arrastre.parte {
                ParteHueso::Cabeza => {
                    mover_hueso(&mut proyecto.rig, arrastre.hueso, destino);
                }
                ParteHueso::Cola => {
                    orientar_hueso(&mut proyecto.rig, arrastre.hueso, destino);
                }
            }
        }
        if respuesta.drag_stopped_by(egui::PointerButton::Primary) {
            self.arrastrando_hueso = None;
        }

        // Pista visual del ratón según lo que haya debajo.
        if self.arrastrando_hueso.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if self.creando.is_some() || hover_punta.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        } else if let Some(pos) = puntero
            && hueso_bajo_el_raton(pos).is_some()
        {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }

        // Clic izquierdo: seleccionar el hueso más cercano.
        if respuesta.clicked_by(egui::PointerButton::Primary)
            && let Some(pos) = puntero
            && let Some(id) = huesos_pantalla
                .iter()
                .map(|(id, [a, b])| (*id, distancia_a_segmento(pos, *a, *b)))
                .filter(|(_, d)| *d <= 12.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(id, _)| id)
        {
            self.hueso_sel = Some(id);
        }

        // Preparar el dibujo: el hueso elegido va aparte y la línea
        // provisional muestra adónde irá el hueso nuevo.
        for (id, par) in &huesos_pantalla {
            if Some(*id) == self.hueso_sel {
                dibujo.segmento_sel.push(*par);
            } else {
                dibujo.segmentos.push(*par);
            }
        }
        dibujo.corazones = corazones;
        dibujo.puntas = puntas;

        if let Some(creando) = self.creando
            && let Some(puntero) = puntero
            && let Some(i) = proyecto
                .rig
                .huesos
                .iter()
                .position(|h| h.id == creando.padre)
            && let Some(s) = segmentos.get(i)
        {
            let origen = if creando.desde_cola {
                [s[3], s[4], s[5]]
            } else {
                [s[0], s[1], s[2]]
            };
            if let Some(origen_pantalla) = a_pantalla(origen) {
                dibujo.preview = Some([origen_pantalla, puntero]);
            }
        }

        dibujo
    }

    /// Aplica el último paso de deshacer, si hay.
    fn deshacer(&mut self) {
        let Some(proyecto) = self.proyecto.as_mut() else {
            return;
        };
        if self.historial.deshacer(&mut proyecto.rig) {
            self.hueso_sel = proyecto.rig.huesos.first().map(|h| h.id);
            self.arrastrando_hueso = None;
            self.creando = None;
            self.aviso_rig.clear();
        }
    }

    /// Vuelve a aplicar el último paso deshecho, si hay.
    fn rehacer(&mut self) {
        let Some(proyecto) = self.proyecto.as_mut() else {
            return;
        };
        if self.historial.rehacer(&mut proyecto.rig) {
            self.hueso_sel = proyecto.rig.huesos.first().map(|h| h.id);
            self.arrastrando_hueso = None;
            self.creando = None;
            self.aviso_rig.clear();
        }
    }

    /// Sección Rig del editor. Mantiene la selección fuera del préstamo
    /// mutable del proyecto.
    fn ui_rig(&mut self, ui: &mut egui::Ui) {
        let mut seleccion = self.hueso_sel;
        let mut creando = self.creando;
        let aviso = self.aviso_rig.clone();
        if let Some(proyecto) = self.proyecto.as_mut() {
            Self::ui_rig_proyecto(
                ui,
                proyecto,
                &mut seleccion,
                &mut creando,
                &aviso,
                &mut self.historial,
            );
        }
        self.hueso_sel = seleccion;
        self.creando = creando;
    }

    /// Contenido de la sección Rig: crear el esqueleto, elegir el hueso y
    /// editar sus datos.
    ///
    /// Es una función aparte para poder prestar `proyecto` como mutable sin
    /// pelearse con el resto de campos de `AnimadorApp`.
    fn ui_rig_proyecto(
        ui: &mut egui::Ui,
        proyecto: &mut ProjectData,
        seleccion: &mut Option<IdHueso>,
        creando: &mut Option<CreandoHueso>,
        aviso: &str,
        historial: &mut HistorialRig,
    ) {
        ui.add_space(10.0);
        subencabezado(ui, "Rig");

        if proyecto.rig.huesos.is_empty() {
            ui.label(
                egui::RichText::new(
                    "Todavía no hay huesos. Crea un corazón para empezar de cero o un rig \
                     automático con un hueso por grupo.",
                )
                .small()
                .color(simplified_ui::TEXTO_SUAVE),
            );
            ui.horizontal_wrapped(|ui| {
                if boton_primario(ui, "Crear corazón").clicked() {
                    historial.registrar(&proyecto.rig);
                    let id = proyecto.rig.nuevo_id();
                    proyecto.rig.huesos.push(HuesoData {
                        id,
                        nombre: "Corazón".into(),
                        padre: None,
                        elemento: None,
                        posicion: [0.0; 3],
                        rotacion: [0.0; 3],
                        largo: 0.0,
                    });
                    asegurar_reposo_nuevo(&mut proyecto.rig, id);
                    *seleccion = Some(id);
                }
                if ui.button("Crear rig automático").clicked() {
                    historial.registrar(&proyecto.rig);
                    proyecto.rig = RigData::automatico(&proyecto.formas, &proyecto.grupos);
                    *seleccion = proyecto.rig.huesos.first().map(|h| h.id);
                }
            });
            ui.label(
                egui::RichText::new(
                    "El corazón es la raíz: al moverlo se mueve todo el esqueleto, también \
                     los huesos que cuelgan de otros huesos.",
                )
                .small()
                .color(simplified_ui::TEXTO_SUAVE),
            );
            return;
        }

        ui.label(format!("Huesos: {}", proyecto.rig.huesos.len()));
        ui.label(
            egui::RichText::new(
                "Arrastra el cuerpo de un hueso para moverlo y su punta para girarlo y \
                 cambiar el largo (el corazón mueve todo). Clic derecho en el corazón o en una \
                 punta y luego en el destino: crea un hueso.",
            )
            .small()
            .color(simplified_ui::TEXTO_SUAVE),
        );
        // La malla se deforma con la diferencia entre la pose actual y la de
        // reposo. Volver al reposo deja el modelo como se guardó.
        let pose_movida = proyecto.rig.pose_distinta_del_reposo();
        if ui
            .add_enabled(pose_movida, egui::Button::new("Volver al reposo"))
            .on_hover_text("Devuelve los huesos a su pose de reposo y la malla a su forma original")
            .clicked()
        {
            historial.registrar(&proyecto.rig);
            proyecto.rig.volver_al_reposo();
        }
        if creando.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("Haz clic derecho en el destino…")
                        .small()
                        .color(simplified_ui::ACENTO),
                );
                if ui.button("Cancelar").clicked() {
                    *creando = None;
                }
            });
        }
        if !aviso.is_empty() {
            ui.colored_label(simplified_ui::AVISO, aviso);
        }

        // La lista se copia para poder seleccionar y después editar sin
        // mantener dos préstamos del mismo proyecto a la vez.
        let huesos = proyecto.rig.huesos.clone();
        for hueso in &huesos {
            let sangria = "    ".repeat(proyecto.rig.profundidad(hueso.id));
            let icono = if hueso.padre.is_none() { "♥ " } else { "" };
            let texto = format!("{sangria}{icono}{}", hueso.nombre);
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

        // Estos datos se calculan antes del préstamo mutable del hueso.
        let Some(actual) = proyecto.rig.hueso(id) else {
            return;
        };
        let es_raiz = actual.padre.is_none();
        let padre_id = actual.padre;
        let mueve_pieza = actual.elemento.is_some();
        let padre_nombre = actual
            .padre
            .and_then(|padre| proyecto.rig.hueso(padre))
            .map(|padre| padre.nombre.clone());
        let etiqueta = if es_raiz {
            "Corazón (raíz): mueve todo el esqueleto.".to_string()
        } else {
            match actual.elemento {
                Some(elemento) => {
                    if let Some(grupo) = proyecto.grupos.iter().find(|g| g.id == elemento) {
                        format!("Mueve el grupo «{}»", grupo.nombre)
                    } else if let Some(forma) = proyecto.formas.iter().find(|f| f.id == elemento) {
                        format!("Mueve la forma «{}»", forma.nombre)
                    } else {
                        format!("Mueve el elemento {elemento} (ya no existe)")
                    }
                }
                None => "Hueso estructural: todavía no mueve ninguna pieza.".to_string(),
            }
        };

        ui.add_space(6.0);
        subencabezado(ui, "Hueso seleccionado");
        ui.label(
            egui::RichText::new(etiqueta)
                .small()
                .color(simplified_ui::TEXTO_SUAVE),
        );
        if let Some(nombre) = &padre_nombre {
            ui.label(
                egui::RichText::new(format!("Padre: {nombre}"))
                    .small()
                    .color(simplified_ui::TEXTO_SUAVE),
            );
        }

        // El corazón con hijos no se puede borrar: dejaría ramas sin raíz.
        let tiene_hijos = proyecto.rig.huesos.iter().any(|h| h.padre == Some(id));
        let puede_borrar = !(es_raiz && tiene_hijos);
        let borrar = ui.add_enabled(puede_borrar, egui::Button::new("Borrar hueso"));
        let borrar = if puede_borrar {
            borrar
        } else {
            borrar.on_disabled_hover_text(
                "El corazón con hijos no se puede borrar: mueve o borra antes sus hijos.",
            )
        };
        let borrar = if mueve_pieza {
            borrar.on_hover_text(
                "Este hueso mueve una pieza: si lo borras, esa pieza dejará de estar controlada.",
            )
        } else {
            borrar
        };
        if borrar.clicked() {
            historial.registrar(&proyecto.rig);
            // Los hijos pasan al padre del hueso borrado.
            for hueso in &mut proyecto.rig.huesos {
                if hueso.padre == Some(id) {
                    hueso.padre = padre_id;
                }
            }
            proyecto.rig.huesos.retain(|h| h.id != id);
            proyecto.rig.asegurar_reposo();
            *seleccion = padre_id
                .filter(|padre| proyecto.rig.huesos.iter().any(|h| h.id == *padre))
                .or_else(|| proyecto.rig.huesos.first().map(|h| h.id));
            return;
        }

        // Posición en el mundo: escribir coordenadas exactas sin tener que
        // pensar en el padre.
        let mut mundo = cabeza_hueso(&proyecto.rig, id).unwrap_or([0.0; 3]);
        let mut empieza_mundo = false;
        let mut mueve_mundo = false;
        let mut al_origen = false;
        subencabezado(ui, "Posición en el mundo");
        ui.horizontal_wrapped(|ui| {
            for (i, eje) in ["X", "Y", "Z"].iter().enumerate() {
                ui.label(*eje);
                let respuesta = ui.add(
                    egui::DragValue::new(&mut mundo[i])
                        .speed(0.01)
                        .fixed_decimals(3),
                );
                empieza_mundo |= respuesta.gained_focus() || respuesta.drag_started();
                mueve_mundo |= respuesta.changed();
            }
            al_origen = ui
                .small_button("Al origen")
                .on_hover_text("Lleva la cabeza del hueso al origen del mundo")
                .clicked();
        });
        if empieza_mundo || al_origen {
            historial.registrar(&proyecto.rig);
        }
        if mueve_mundo || al_origen {
            if al_origen {
                mundo = [0.0; 3];
            }
            mover_hueso(&mut proyecto.rig, id, mundo);
        }
        if proyecto.rig.hueso(id).is_some_and(|h| h.largo > 1e-4)
            && let Some(cola) = cola_hueso(&proyecto.rig, id)
        {
            ui.label(
                egui::RichText::new(format!(
                    "Punta en el mundo: {:.3}, {:.3}, {:.3}",
                    cola[0], cola[1], cola[2]
                ))
                .small()
                .color(simplified_ui::TEXTO_SUAVE),
            );
        }

        let mut enfoca_nombre = false;
        ui.horizontal(|ui| {
            ui.label("Nombre:");
            let Some(hueso) = proyecto.rig.hueso_mut(id) else {
                return;
            };
            let respuesta = ui.add(
                egui::TextEdit::singleline(&mut hueso.nombre)
                    .desired_width(170.0)
                    .hint_text("Hueso"),
            );
            enfoca_nombre = respuesta.gained_focus();
        });
        if enfoca_nombre {
            historial.registrar(&proyecto.rig);
        }

        let mut enfoca_posicion = false;
        subencabezado(ui, "Posición (respecto al padre)");
        ui.horizontal_wrapped(|ui| {
            for (i, eje) in ["X", "Y", "Z"].iter().enumerate() {
                ui.label(*eje);
                let Some(hueso) = proyecto.rig.hueso_mut(id) else {
                    return;
                };
                let respuesta = ui.add(
                    egui::DragValue::new(&mut hueso.posicion[i])
                        .speed(0.01)
                        .fixed_decimals(3),
                );
                enfoca_posicion |= respuesta.gained_focus() || respuesta.drag_started();
            }
        });
        if enfoca_posicion {
            historial.registrar(&proyecto.rig);
        }

        let mut enfoca_rotacion = false;
        subencabezado(ui, "Rotación (pose)");
        ui.horizontal_wrapped(|ui| {
            for (i, eje) in ["X", "Y", "Z"].iter().enumerate() {
                ui.label(*eje);
                let Some(hueso) = proyecto.rig.hueso_mut(id) else {
                    return;
                };
                let mut grados = hueso.rotacion[i].to_degrees();
                let respuesta = ui.add(
                    egui::DragValue::new(&mut grados)
                        .speed(0.5)
                        .suffix("°")
                        .fixed_decimals(2),
                );
                enfoca_rotacion |= respuesta.gained_focus() || respuesta.drag_started();
                if respuesta.changed()
                    && let Some(hueso) = proyecto.rig.hueso_mut(id)
                {
                    hueso.rotacion[i] = grados.to_radians();
                }
            }
        });
        if enfoca_rotacion {
            historial.registrar(&proyecto.rig);
        }

        if proyecto.rig.hueso(id).is_some_and(|h| h.padre.is_some()) {
            let mut enfoca_largo = false;
            ui.horizontal(|ui| {
                ui.label("Largo:");
                let Some(hueso) = proyecto.rig.hueso_mut(id) else {
                    return;
                };
                let respuesta = ui.add(
                    egui::DragValue::new(&mut hueso.largo)
                        .speed(0.01)
                        .range(0.01..=100.0)
                        .fixed_decimals(3),
                );
                enfoca_largo = respuesta.gained_focus() || respuesta.drag_started();
            });
            if enfoca_largo {
                historial.registrar(&proyecto.rig);
            }
        }
    }

    /// Panel flotante con la sección Proyecto. Es el sitio donde irán
    /// apareciendo Rig y Animación en los siguientes hitos.
    fn ui_editor(&mut self, ctx: &egui::Context) {
        let mut abierto = self.editor_visible;
        let mut accion_deshacer = false;
        let mut accion_rehacer = false;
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
                // La ventana puede ser más alta que la pantalla; el área
                // desplazable deja llegar siempre al final del formulario.
                let alto_max = (ctx.screen_rect().height() - 96.0).max(200.0);
                egui::ScrollArea::vertical()
                    .max_height(alto_max)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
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

                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    self.historial.puede_deshacer(),
                                    egui::Button::new("Deshacer"),
                                )
                                .on_hover_text("Deshacer el último cambio del rig (Ctrl+Z)")
                                .clicked()
                            {
                                accion_deshacer = true;
                            }
                            if ui
                                .add_enabled(
                                    self.historial.puede_rehacer(),
                                    egui::Button::new("Rehacer"),
                                )
                                .on_hover_text("Volver a aplicar el cambio deshecho (Ctrl+Mayús+Z)")
                                .clicked()
                            {
                                accion_rehacer = true;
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
            });
        self.editor_visible = abierto;
        if accion_deshacer {
            self.deshacer();
        }
        if accion_rehacer {
            self.rehacer();
        }
    }
}

/// Añade la entrada de reposo de un hueso recién creado sin moverlo.
///
/// Si el padre ya estaba posado, el reposo se recalcula contra el reposo del
/// padre; así «Volver al reposo» deja el hueso nuevo donde se dibujó.
fn asegurar_reposo_nuevo(rig: &mut RigData, id: IdHueso) {
    rig.asegurar_reposo();
    if let Some(actual) = reposo_desde_actual(rig, id)
        && let Some(entrada) = rig.reposo.iter_mut().find(|r| r.id == id)
    {
        *entrada = actual;
    }
}

/// Nombre libre para un hueso nuevo.
fn nombre_nuevo_hueso(rig: &RigData) -> String {
    let mut n = rig.siguiente_id.max(1);
    loop {
        let nombre = format!("Hueso {n}");
        if !rig.huesos.iter().any(|h| h.nombre == nombre) {
            return nombre;
        }
        n += 1;
    }
}

/// Distancia de un punto de pantalla al segmento `a`-`b`.
fn distancia_a_segmento(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let ab = b - a;
    let largo2 = ab.length_sq();
    if largo2 <= 1e-6 {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / largo2).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// Dibuja encima del visor el corazón, las puntas y la línea provisional.
fn pintar_rig(ui: &egui::Ui, dibujo: &DibujoRig) {
    let painter = ui.painter();
    let naranja = egui::Color32::from_rgb(250, 140, 31);
    let naranja_oscuro = egui::Color32::from_rgb(120, 60, 10);
    let cian = simplified_ui::ACENTO;

    // Los huesos se dibujan en 2D para que su grosor sea el mismo en todas
    // las tarjetas gráficas (OpenGL suele limitar las líneas a 1 píxel).
    for par in &dibujo.segmentos {
        painter.line_segment(*par, egui::Stroke::new(5.0_f32, naranja_oscuro));
        painter.line_segment(*par, egui::Stroke::new(3.0_f32, naranja));
    }
    for par in &dibujo.segmento_sel {
        painter.line_segment(*par, egui::Stroke::new(6.0_f32, naranja_oscuro));
        painter.line_segment(*par, egui::Stroke::new(3.5_f32, cian));
    }

    if let Some([origen, destino]) = dibujo.preview {
        painter.line_segment([origen, destino], egui::Stroke::new(2.0_f32, cian));
        painter.circle_stroke(origen, 6.0, egui::Stroke::new(2.0_f32, cian));
        painter.circle_filled(destino, 4.0, cian);
    }

    for punta in &dibujo.puntas {
        let radio = if punta.hover { 6.0 } else { 3.5 };
        painter.circle_filled(punta.centro, radio, naranja);
        painter.circle_stroke(
            punta.centro,
            radio,
            egui::Stroke::new(1.0_f32, naranja_oscuro),
        );
    }

    for corazon in &dibujo.corazones {
        let radio = if corazon.hover { 11.0 } else { 8.0 };
        let color = if corazon.seleccionado { cian } else { naranja };
        let c = corazon.centro;
        let rombo = vec![
            c + egui::vec2(0.0, -radio),
            c + egui::vec2(radio, 0.0),
            c + egui::vec2(0.0, radio),
            c + egui::vec2(-radio, 0.0),
        ];
        painter.add(egui::Shape::convex_polygon(
            rombo,
            color,
            egui::Stroke::new(1.5_f32, naranja_oscuro),
        ));
        painter.circle_filled(c, 2.0, naranja_oscuro);
        if corazon.seleccionado {
            painter.circle_stroke(c, radio + 4.0, egui::Stroke::new(2.0_f32, cian));
        }
    }
}

impl eframe::App for AnimadorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Deshacer/rehacer con teclado. Se ignora si un campo de texto tiene
        // el foco, para no pisar el deshacer propio de TextEdit.
        if !ctx.wants_keyboard_input() {
            let rehacer_z = ctx.input_mut(|i| {
                i.consume_key(
                    egui::Modifiers {
                        shift: true,
                        ..egui::Modifiers::COMMAND
                    },
                    egui::Key::Z,
                )
            });
            let deshacer_z = !rehacer_z
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
            let rehacer_y =
                ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y));
            if rehacer_z || rehacer_y {
                self.rehacer();
            } else if deshacer_z {
                self.deshacer();
            }
        }

        // Visor 3D a pantalla completa, detrás del editor flotante.
        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let respuesta = ui.allocate_rect(rect, egui::Sense::click_and_drag());
                self.procesar_camara(ctx, rect, &respuesta);
                // Aquí se lee el ratón y se actualiza el rig: corazón,
                // selección y creación de huesos.
                let dibujo = self.procesar_rig(ctx, rect, &respuesta);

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

                // Corazones, puntas y línea provisional encima del 3D.
                pintar_rig(ui, &dibujo);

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
                (ctx.screen_rect().bottom() - 52.0).max(12.0),
            ))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(
                        "Arrastra para girar · clic derecho arrastra para desplazar · rueda para acercar\n\
                         Arrastra un hueso para moverlo y su pieza · arrastra su punta para girarlo · clic derecho en el corazón y luego en el destino: crea un hueso",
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
        // La escena se sube a la GPU al final del fotograma, cuando ya se ha
        // aplicado el arrastre o el botón de este fotograma. Así la malla no
        // va un fotograma por detrás del esqueleto.
        self.sincronizar_visor();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_nombre_nuevo_no_se_repite() {
        let mut rig = RigData::default();
        rig.huesos.push(HuesoData {
            id: 1,
            nombre: "Hueso 1".into(),
            ..Default::default()
        });
        rig.siguiente_id = 1;
        assert_eq!(nombre_nuevo_hueso(&rig), "Hueso 2");
        rig.siguiente_id = 5;
        assert_eq!(nombre_nuevo_hueso(&rig), "Hueso 5");
    }

    #[test]
    fn la_distancia_al_segmento_usa_el_punto_mas_cercano() {
        let a = egui::pos2(0.0, 0.0);
        let b = egui::pos2(10.0, 0.0);
        assert!((distancia_a_segmento(egui::pos2(5.0, 3.0), a, b) - 3.0).abs() < 1e-4);
        // Fuera del segmento se mide al extremo.
        assert!((distancia_a_segmento(egui::pos2(-4.0, 0.0), a, b) - 4.0).abs() < 1e-4);
        // Un segmento de longitud cero es un punto.
        assert!((distancia_a_segmento(egui::pos2(3.0, 4.0), a, a) - 5.0).abs() < 1e-4);
    }

    fn rig_de_prueba() -> RigData {
        RigData {
            huesos: vec![HuesoData {
                id: 1,
                nombre: "Corazón".into(),
                ..Default::default()
            }],
            siguiente_id: 2,
            reposo: Vec::new(),
        }
    }

    #[test]
    fn el_historial_deshace_y_rehace_los_cambios() {
        let original = rig_de_prueba();
        let mut rig = original.clone();
        let mut historial = HistorialRig::default();

        historial.registrar(&rig);
        rig.huesos[0].posicion = [1.0, 2.0, 3.0];
        assert_eq!(rig.huesos[0].posicion, [1.0, 2.0, 3.0]);

        assert!(historial.deshacer(&mut rig));
        assert_eq!(rig, original);
        assert!(!historial.puede_deshacer());

        assert!(historial.rehacer(&mut rig));
        assert_eq!(rig.huesos[0].posicion, [1.0, 2.0, 3.0]);
        assert!(!historial.puede_rehacer());
    }

    #[test]
    fn un_cambio_nuevo_borra_la_lista_de_rehacer() {
        let mut rig = rig_de_prueba();
        let mut historial = HistorialRig::default();

        historial.registrar(&rig);
        rig.huesos[0].posicion = [1.0, 0.0, 0.0];
        assert!(historial.deshacer(&mut rig));
        assert!(historial.puede_rehacer());

        // Editar después de deshacer invalida el «rehacer» antiguo.
        historial.registrar(&rig);
        rig.huesos[0].posicion = [5.0, 0.0, 0.0];
        assert!(!historial.puede_rehacer());
    }

    #[test]
    fn deshacer_salta_los_pasos_sin_cambios() {
        let original = rig_de_prueba();
        let mut rig = original.clone();
        let mut historial = HistorialRig::default();

        historial.registrar(&rig);
        rig.huesos[0].posicion = [1.0, 0.0, 0.0];
        // Como si el usuario enfocara otro campo sin cambiar nada.
        historial.registrar(&rig);

        assert!(historial.deshacer(&mut rig));
        assert_eq!(rig, original);
    }

    #[test]
    fn registrar_el_mismo_estado_dos_veces_no_duplica_el_paso() {
        let original = rig_de_prueba();
        let mut rig = original.clone();
        let mut historial = HistorialRig::default();
        historial.registrar(&rig);
        historial.registrar(&rig);

        rig.huesos[0].posicion = [1.0, 0.0, 0.0];
        historial.registrar(&rig);

        assert!(historial.deshacer(&mut rig));
        assert_eq!(rig, original);
        // Solo existía un paso distinto del estado actual.
        assert!(!historial.deshacer(&mut rig));
    }
}
