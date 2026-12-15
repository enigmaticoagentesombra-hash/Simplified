//! Genera un humanoide lowpoly de prueba, con grupos por parte del cuerpo y
//! un rig jerárquico ya montado.
//!
//! Uso:
//!
//! ```sh
//! cargo run --offline --example humanoide -p simplified-animator
//! ```
//!
//! Escribe dos archivos en `ejemplos/` (o en la carpeta que se pase como
//! primer argumento):
//!
//! - `humanoide.glb`: el modelo con un esqueleto listo para probar.
//! - `humanoide_sin_rig.glb`: el mismo modelo sin esqueleto, para crear los
//!   huesos a mano o con **Crear rig automático**.
//!
//! El modelo no usa texturas dibujadas: cada parte es un color plano. Los
//! grupos sirven para que el modelador trate cada parte como una unidad y
//! para que el rig pueda apuntar a ellas con `elemento`.

use simplified_core::{
    FormaData, FormaTipo, GrupoData, HuesoData, IdHueso, MaterialTipo, RigData, crear_pixeles,
    mallas_forma,
};
use simplified_io::{ProjectData, VERSION_PROYECTO, exportar_glb, importar_glb};
use simplified_render::{
    cabeza_hueso, cola_hueso, deformaciones_rigidas, hueso_entre, mover_hueso,
};
use std::path::{Path, PathBuf};

/// Resolución de la textura plana de cada cara.
const TEX: usize = 8;

const PIEL: [u8; 4] = [235, 185, 145, 255];
const CAMISA: [u8; 4] = [60, 140, 220, 255];
const PANTALON: [u8; 4] = [45, 50, 70, 255];
const ZAPATO: [u8; 4] = [70, 45, 30, 255];
const OJO: [u8; 4] = [25, 25, 30, 255];

fn main() {
    let destino = match std::env::args().nth(1) {
        Some(ruta) => PathBuf::from(ruta),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ejemplos"),
    };

    let con_rig = construir(true);
    let sin_rig = construir(false);

    let ruta_rig = destino.join("humanoide.glb");
    let ruta_sin_rig = destino.join("humanoide_sin_rig.glb");
    exportar_glb(&con_rig, &ruta_rig).expect("no se pudo exportar el humanoide con rig");
    exportar_glb(&sin_rig, &ruta_sin_rig).expect("no se pudo exportar el humanoide sin rig");

    // Reabrir lo recién escrito comprueba el viaje completo de ida y vuelta.
    let leido = verificar(&ruta_rig, 16);
    let leido_sin_rig = verificar(&ruta_sin_rig, 0);

    let (min, max) = caja_del_modelo(&leido);
    println!("Humanoide generado:");
    println!(
        "  con rig:   {} ({} huesos)",
        ruta_rig.display(),
        leido.rig.huesos.len()
    );
    println!(
        "  sin rig:   {} ({} huesos)",
        ruta_sin_rig.display(),
        leido_sin_rig.rig.huesos.len()
    );
    println!(
        "  {} formas, {} grupos, caja Y de {:.2} a {:.2}",
        leido.formas.len(),
        leido.grupos.len(),
        min[1],
        max[1]
    );
}

/// Construye el proyecto completo. Con `con_rig = false` deja el esqueleto
/// vacío.
fn construir(con_rig: bool) -> ProjectData {
    let mut formas: Vec<FormaData> = Vec::new();
    let mut grupos: Vec<GrupoData> = Vec::new();
    let mut siguiente = 1u64;

    // --- Cabeza, cuello, torso y cadera ---------------------------------
    let g_cabeza = nuevo_grupo(&mut grupos, &mut siguiente, "Cabeza", [0.0, 1.65, 0.0]);
    let id_cabeza = grupos[g_cabeza].id;
    let i_cabeza = nueva_forma(
        &mut formas,
        &mut siguiente,
        "Cabeza",
        FormaTipo::Esfera,
        g_cabeza,
        [0.0, 0.0, 0.0],
        PIEL,
    );
    formas[i_cabeza].esfera_radio = 0.33;
    formas[i_cabeza].segmentos = 16;

    let i_ojo_izq = nueva_forma(
        &mut formas,
        &mut siguiente,
        "Ojo izq.",
        FormaTipo::Esfera,
        g_cabeza,
        [-0.115, 0.04, 0.29],
        OJO,
    );
    formas[i_ojo_izq].esfera_radio = 0.045;
    formas[i_ojo_izq].segmentos = 8;

    let i_ojo_der = nueva_forma(
        &mut formas,
        &mut siguiente,
        "Ojo der.",
        FormaTipo::Esfera,
        g_cabeza,
        [0.115, 0.04, 0.29],
        OJO,
    );
    formas[i_ojo_der].esfera_radio = 0.045;
    formas[i_ojo_der].segmentos = 8;

    let i_nariz = nueva_forma(
        &mut formas,
        &mut siguiente,
        "Nariz",
        FormaTipo::Cono,
        g_cabeza,
        [0.0, -0.02, 0.31],
        PIEL,
    );
    formas[i_nariz].rotacion = [std::f32::consts::FRAC_PI_2, 0.0, 0.0];
    formas[i_nariz].cono_radio = 0.05;
    formas[i_nariz].cono_alto = 0.13;
    formas[i_nariz].segmentos = 8;

    let g_cuello = nuevo_grupo(&mut grupos, &mut siguiente, "Cuello", [0.0, 1.31, 0.0]);
    let id_cuello = grupos[g_cuello].id;
    let i_cuello = nueva_forma(
        &mut formas,
        &mut siguiente,
        "Cuello",
        FormaTipo::Cilindro,
        g_cuello,
        [0.0, 0.0, 0.0],
        PIEL,
    );
    formas[i_cuello].cilindro_radio = 0.11;
    formas[i_cuello].cilindro_alto = 0.18;
    formas[i_cuello].segmentos = 12;

    let g_torso = nuevo_grupo(&mut grupos, &mut siguiente, "Torso", [0.0, 0.79, 0.0]);
    let id_torso = grupos[g_torso].id;
    let i_torso = nueva_forma(
        &mut formas,
        &mut siguiente,
        "Torso",
        FormaTipo::Cuboide,
        g_torso,
        [0.0, 0.0, 0.0],
        CAMISA,
    );
    cuboide(&mut formas[i_torso], 0.95, 0.90, 0.45);

    let g_cadera = nuevo_grupo(&mut grupos, &mut siguiente, "Cadera", [0.0, 0.16, 0.0]);
    let id_cadera = grupos[g_cadera].id;
    let i_cadera = nueva_forma(
        &mut formas,
        &mut siguiente,
        "Cadera",
        FormaTipo::Cuboide,
        g_cadera,
        [0.0, 0.0, 0.0],
        PANTALON,
    );
    cuboide(&mut formas[i_cadera], 0.78, 0.36, 0.42);

    // --- Brazos y piernas, uno por lado ---------------------------------
    let mut id_brazo = [0u64; 2];
    let mut id_antebrazo = [0u64; 2];
    let mut id_mano = [0u64; 2];
    let mut id_muslo = [0u64; 2];
    let mut id_espinilla = [0u64; 2];
    let mut id_pie = [0u64; 2];

    for (i, signo) in [-1.0f32, 1.0].into_iter().enumerate() {
        let lado = if signo < 0.0 { "izq." } else { "der." };
        let x_brazo = 0.585 * signo;
        let x_pierna = 0.24 * signo;

        let g_brazo = nuevo_grupo(
            &mut grupos,
            &mut siguiente,
            &format!("Brazo {lado}"),
            [x_brazo, 0.87, 0.0],
        );
        id_brazo[i] = grupos[g_brazo].id;
        let i_brazo = nueva_forma(
            &mut formas,
            &mut siguiente,
            &format!("Brazo {lado}"),
            FormaTipo::Capsula,
            g_brazo,
            [0.0, 0.0, 0.0],
            CAMISA,
        );
        capsula(&mut formas[i_brazo], 0.22, 0.62);

        let g_antebrazo = nuevo_grupo(
            &mut grupos,
            &mut siguiente,
            &format!("Antebrazo {lado}"),
            [x_brazo, 0.25, 0.0],
        );
        id_antebrazo[i] = grupos[g_antebrazo].id;
        let i_antebrazo = nueva_forma(
            &mut formas,
            &mut siguiente,
            &format!("Antebrazo {lado}"),
            FormaTipo::Capsula,
            g_antebrazo,
            [0.0, 0.0, 0.0],
            PIEL,
        );
        capsula(&mut formas[i_antebrazo], 0.20, 0.62);

        let g_mano = nuevo_grupo(
            &mut grupos,
            &mut siguiente,
            &format!("Mano {lado}"),
            [x_brazo, -0.19, 0.0],
        );
        id_mano[i] = grupos[g_mano].id;
        let i_mano = nueva_forma(
            &mut formas,
            &mut siguiente,
            &format!("Mano {lado}"),
            FormaTipo::Esfera,
            g_mano,
            [0.0, 0.0, 0.0],
            PIEL,
        );
        formas[i_mano].esfera_radio = 0.135;
        formas[i_mano].segmentos = 12;

        let g_muslo = nuevo_grupo(
            &mut grupos,
            &mut siguiente,
            &format!("Muslo {lado}"),
            [x_pierna, -0.46, 0.0],
        );
        id_muslo[i] = grupos[g_muslo].id;
        let i_muslo = nueva_forma(
            &mut formas,
            &mut siguiente,
            &format!("Muslo {lado}"),
            FormaTipo::Capsula,
            g_muslo,
            [0.0, 0.0, 0.0],
            PANTALON,
        );
        capsula(&mut formas[i_muslo], 0.34, 0.88);

        let g_espinilla = nuevo_grupo(
            &mut grupos,
            &mut siguiente,
            &format!("Espinilla {lado}"),
            [x_pierna, -1.305, 0.0],
        );
        id_espinilla[i] = grupos[g_espinilla].id;
        let i_espinilla = nueva_forma(
            &mut formas,
            &mut siguiente,
            &format!("Espinilla {lado}"),
            FormaTipo::Capsula,
            g_espinilla,
            [0.0, 0.0, 0.0],
            PANTALON,
        );
        capsula(&mut formas[i_espinilla], 0.27, 0.81);

        let g_pie = nuevo_grupo(
            &mut grupos,
            &mut siguiente,
            &format!("Pie {lado}"),
            [x_pierna, -1.79, 0.20],
        );
        id_pie[i] = grupos[g_pie].id;
        let i_pie = nueva_forma(
            &mut formas,
            &mut siguiente,
            &format!("Pie {lado}"),
            FormaTipo::Cuboide,
            g_pie,
            [0.0, 0.0, 0.0],
            ZAPATO,
        );
        cuboide(&mut formas[i_pie], 0.24, 0.16, 0.46);
    }

    // --- Esqueleto -------------------------------------------------------
    let mut rig = RigData::default();
    if con_rig {
        // El corazón es el hueso raíz. Está en la cadera y su largo es 0.
        let raiz = rig.nuevo_id();
        rig.huesos.push(HuesoData {
            id: raiz,
            nombre: "Corazón".into(),
            padre: None,
            elemento: Some(id_cadera),
            posicion: [0.0, 0.16, 0.0],
            rotacion: [0.0; 3],
            largo: 0.0,
        });

        let torso = agregar_hueso(
            &mut rig,
            raiz,
            "Torso",
            [0.0, 0.34, 0.0],
            [0.0, 1.24, 0.0],
            Some(id_torso),
        );
        let cuello = agregar_hueso(
            &mut rig,
            torso,
            "Cuello",
            [0.0, 1.24, 0.0],
            [0.0, 1.38, 0.0],
            Some(id_cuello),
        );
        agregar_hueso(
            &mut rig,
            cuello,
            "Cabeza",
            [0.0, 1.38, 0.0],
            [0.0, 1.95, 0.0],
            Some(id_cabeza),
        );

        for (i, signo) in [-1.0f32, 1.0].into_iter().enumerate() {
            let lado = if signo < 0.0 { "izq." } else { "der." };
            let x_brazo = 0.585 * signo;
            let x_pierna = 0.24 * signo;

            let brazo = agregar_hueso(
                &mut rig,
                torso,
                &format!("Brazo {lado}"),
                [x_brazo, 1.18, 0.0],
                [x_brazo, 0.56, 0.0],
                Some(id_brazo[i]),
            );
            let antebrazo = agregar_hueso(
                &mut rig,
                brazo,
                &format!("Antebrazo {lado}"),
                [x_brazo, 0.56, 0.0],
                [x_brazo, -0.06, 0.0],
                Some(id_antebrazo[i]),
            );
            agregar_hueso(
                &mut rig,
                antebrazo,
                &format!("Mano {lado}"),
                [x_brazo, -0.06, 0.0],
                [x_brazo, -0.33, 0.0],
                Some(id_mano[i]),
            );

            let muslo = agregar_hueso(
                &mut rig,
                raiz,
                &format!("Muslo {lado}"),
                [x_pierna, -0.02, 0.0],
                [x_pierna, -0.90, 0.0],
                Some(id_muslo[i]),
            );
            let espinilla = agregar_hueso(
                &mut rig,
                muslo,
                &format!("Espinilla {lado}"),
                [x_pierna, -0.90, 0.0],
                [x_pierna, -1.71, 0.0],
                Some(id_espinilla[i]),
            );
            agregar_hueso(
                &mut rig,
                espinilla,
                &format!("Pie {lado}"),
                [x_pierna, -1.71, 0.0],
                [x_pierna, -1.83, 0.40],
                Some(id_pie[i]),
            );
        }
        // La pose actual del esqueleto es también la de reposo: al abrir el
        // archivo el modelo se ve tal cual y los huesos empiezan sin deformar.
        rig.capturar_reposo();
    }

    ProjectData {
        formas,
        forma_activa: 0,
        tex_size: TEX,
        paleta: [
            [0, 0, 0, 255],
            [255, 0, 0, 255],
            [0, 200, 0, 255],
            [0, 0, 255, 255],
            [255, 255, 0, 255],
            [255, 0, 255, 255],
            [0, 200, 200, 255],
            [255, 255, 255, 255],
        ],
        fill_color: [128, 128, 128, 255],
        grupos,
        papelera: Vec::new(),
        siguiente_id: siguiente,
        rig,
        animaciones: Vec::new(),
        version_proyecto: VERSION_PROYECTO,
        migrado_desde: None,
    }
}

/// Añade un grupo y devuelve su índice dentro de `grupos`, que es lo que usa
/// `FormaData::grupo`.
fn nuevo_grupo(
    grupos: &mut Vec<GrupoData>,
    siguiente: &mut u64,
    nombre: &str,
    posicion: [f32; 3],
) -> usize {
    let indice = grupos.len();
    grupos.push(GrupoData {
        id: *siguiente,
        nombre: nombre.into(),
        posicion,
        ..Default::default()
    });
    *siguiente += 1;
    indice
}

/// Añade una forma dentro de un grupo y devuelve su índice.
#[allow(clippy::too_many_arguments)]
fn nueva_forma(
    formas: &mut Vec<FormaData>,
    siguiente: &mut u64,
    nombre: &str,
    tipo: FormaTipo,
    grupo: usize,
    posicion: [f32; 3],
    color: [u8; 4],
) -> usize {
    let mut forma = FormaData::new(tipo, TEX, nombre.into());
    forma.id = *siguiente;
    forma.grupo = Some(grupo);
    forma.posicion = posicion;
    forma.material = MaterialTipo::Mate;
    forma.pixeles = crear_pixeles(&color, TEX, forma.pixeles.len());
    *siguiente += 1;
    formas.push(forma);
    formas.len() - 1
}

fn cuboide(forma: &mut FormaData, ancho: f32, alto: f32, profundo: f32) {
    forma.cuboide_ancho = ancho;
    forma.cuboide_alto = alto;
    forma.cuboide_profundo = profundo;
    forma.actualizar_vertices();
}

fn capsula(forma: &mut FormaData, ancho: f32, alto: f32) {
    forma.capsula_ancho = ancho;
    forma.capsula_alto = alto;
    forma.segmentos = 10;
}

/// Crea un hueso que va de `desde` a `hasta` (en el espacio del mundo) y
/// cuelga de `padre`.
fn agregar_hueso(
    rig: &mut RigData,
    padre: IdHueso,
    nombre: &str,
    desde: [f32; 3],
    hasta: [f32; 3],
    elemento: Option<u64>,
) -> IdHueso {
    let mut hueso = hueso_entre(rig, padre, desde, hasta, nombre.to_string())
        .unwrap_or_else(|| panic!("no se pudo calcular el hueso {nombre}"));
    hueso.id = rig.nuevo_id();
    hueso.elemento = elemento;
    let id = hueso.id;
    rig.huesos.push(hueso);
    id
}

/// Reabre un `.glb` y comprueba que el modelo y el rig están completos.
fn verificar(ruta: &Path, huesos_esperados: usize) -> ProjectData {
    let data = importar_glb(ruta).expect("el archivo generado no se puede reabrir");
    assert_eq!(data.formas.len(), 19, "faltan formas en {}", ruta.display());
    assert_eq!(data.grupos.len(), 16, "faltan grupos en {}", ruta.display());
    assert_eq!(
        data.rig.huesos.len(),
        huesos_esperados,
        "faltan huesos en {}",
        ruta.display()
    );
    assert_eq!(data.version_proyecto, VERSION_PROYECTO);
    assert!(data.formas.iter().all(|f| !f.pixeles.is_empty()));
    assert!(
        data.formas
            .iter()
            .all(|f| f.grupo.and_then(|g| data.grupos.get(g)).is_some()),
        "alguna forma apunta a un grupo inexistente"
    );

    if huesos_esperados > 0 {
        let ids: std::collections::HashSet<IdHueso> =
            data.rig.huesos.iter().map(|h| h.id).collect();
        assert_eq!(ids.len(), huesos_esperados, "ids de hueso repetidos");
        let raices = data.rig.huesos.iter().filter(|h| h.padre.is_none()).count();
        assert_eq!(raices, 1, "debe haber un único corazón");

        let grupos: std::collections::HashSet<u64> = data.grupos.iter().map(|g| g.id).collect();
        for hueso in &data.rig.huesos {
            if let Some(padre) = hueso.padre {
                assert!(
                    ids.contains(&padre),
                    "padre inexistente en {}",
                    hueso.nombre
                );
            }
            if let Some(elemento) = hueso.elemento {
                assert!(
                    grupos.contains(&elemento),
                    "el hueso {} apunta a un grupo inexistente",
                    hueso.nombre
                );
            }
            assert!(hueso.largo >= 0.0);
            // Sin ciclos: subir por los padres tiene que terminar.
            let mut actual = hueso.padre;
            let mut visitados = std::collections::HashSet::new();
            while let Some(padre) = actual {
                assert!(visitados.insert(padre), "ciclo en el rig");
                actual = data.rig.hueso(padre).and_then(|h| h.padre);
            }
        }

        // Las articulaciones tienen que caer donde se diseñaron.
        let cabeza_id = data
            .rig
            .huesos
            .iter()
            .find(|h| h.nombre == "Cabeza")
            .map(|h| h.id)
            .expect("hueso Cabeza");
        let cabeza = cabeza_hueso(&data.rig, cabeza_id).expect("cabeza");
        assert!((cabeza[1] - 1.38).abs() < 1e-3, "cabeza en {cabeza:?}");

        let pie_id = data
            .rig
            .huesos
            .iter()
            .find(|h| h.nombre == "Pie izq.")
            .map(|h| h.id)
            .expect("hueso Pie izq.");
        let punta = cola_hueso(&data.rig, pie_id).expect("punta del pie");
        assert!((punta[1] + 1.83).abs() < 1e-3, "pie en {punta:?}");
        assert!((punta[2] - 0.40).abs() < 1e-3, "pie en {punta:?}");

        // Al abrir, la pose de reposo está completa y no deforma nada.
        assert_eq!(data.rig.reposo.len(), data.rig.huesos.len());
        assert!(!data.rig.pose_distinta_del_reposo());
        assert!(
            deformaciones_rigidas(&data.rig).iter().all(|d| {
                (0..3).all(|i| d.matriz[(i, 3)].abs() < 1e-5)
                    && (0..3).all(|i| (d.matriz[(i, i)] - 1.0).abs() < 1e-5)
            }),
            "sin mover los huesos, la matriz debe ser la identidad"
        );

        // Mover un hueso del brazo desplaza su pieza y no la cabeza.
        let mut posado = data.clone();
        let brazo = posado
            .rig
            .huesos
            .iter()
            .find(|h| h.nombre == "Brazo der.")
            .cloned()
            .expect("hueso Brazo der.");
        let origen = cabeza_hueso(&posado.rig, brazo.id).expect("cabeza del brazo");
        assert!(
            mover_hueso(
                &mut posado.rig,
                brazo.id,
                [origen[0], origen[1], origen[2] + 0.2]
            ),
            "el hueso del brazo debería moverse"
        );
        let deformaciones = deformaciones_rigidas(&posado.rig);
        let grupo_brazo = brazo.elemento.expect("el brazo mueve un grupo");
        let matriz_brazo = deformaciones
            .iter()
            .find(|d| d.elemento == grupo_brazo)
            .map(|d| d.matriz)
            .expect("deformación del brazo");
        assert!(
            (matriz_brazo[(2, 3)] - 0.2).abs() < 1e-3,
            "el brazo debería moverse 0.2 en Z"
        );
        let grupo_cabeza = posado
            .rig
            .huesos
            .iter()
            .find(|h| h.nombre == "Cabeza")
            .and_then(|h| h.elemento)
            .expect("el hueso Cabeza mueve un grupo");
        let matriz_cabeza = deformaciones
            .iter()
            .find(|d| d.elemento == grupo_cabeza)
            .map(|d| d.matriz)
            .expect("deformación de la cabeza");
        assert!(
            matriz_cabeza[(2, 3)].abs() < 1e-3,
            "la cabeza no debería moverse con el brazo"
        );
    }

    data
}

/// Caja envolvente aproximada del modelo, para comprobar que es razonable.
fn caja_del_modelo(proyecto: &ProjectData) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for forma in &proyecto.formas {
        let grupo = forma.grupo.and_then(|g| proyecto.grupos.get(g));
        let base = grupo.map(|g| g.posicion).unwrap_or([0.0; 3]);
        let puntos: Vec<[f32; 3]> = match mallas_forma(forma) {
            Some(mallas) => mallas.into_iter().flat_map(|m| m.pos).collect(),
            // Los cubos y cuboides se dibujan con `shape_vertices`.
            None => forma.shape_vertices.clone(),
        };
        for p in puntos {
            for eje in 0..3 {
                let valor = p[eje] + forma.posicion[eje] + base[eje];
                min[eje] = min[eje].min(valor);
                max[eje] = max[eje].max(valor);
            }
        }
    }
    (min, max)
}
