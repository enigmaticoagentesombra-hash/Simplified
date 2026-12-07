//! Geometría de Simplified: generadores de mallas por procedimiento.
//!
//! Este crate solo hace **matemáticas**: recibe números (radio, alto,
//! segmentos) y devuelve vértices, UVs, normales e índices. No sabe nada de
//! ventanas, botones, texturas de GPU ni del formato `.glb`, así que lo pueden
//! usar tanto el modelador como el futuro animador.
//!
//! Convenciones:
//! - Eje Y hacia arriba; el centro de la forma está en el origen.
//! - UVs con `v = 0` abajo y `v = 1` arriba (las tapas usan proyección
//!   circular `[0.5 + 0.5·cos, 0.5 + 0.5·sin]`).
//! - Triángulos con winding hacia afuera (CCW visto desde fuera), listos para
//!   el backface culling.
//!
//! Cada generador devuelve una [`MallaDatos`] por cara pintable: la esfera, la
//! cápsula y el plano tienen una sola; el cilindro devuelve 6 (tapa, base y
//! 4 lados) y el cono 5 (base y 4 lados). El polígono extruido devuelve 2
//! tapas + un lado por arista, y se genera a partir de un contorno 2D.

/// Una malla lista para subir a la tarjeta gráfica.
///
/// Los cuatro vectores deben tener la misma longitud (un UV y una normal por
/// vértice) y `indices.len()` debe ser múltiplo de 3 (triángulos).
#[derive(Clone, Debug, Default)]
pub struct MallaDatos {
    pub pos: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl MallaDatos {
    fn vacia() -> Self {
        Self::default()
    }
}

/// Añade un cuadrilátero como dos triángulos: `(a, c, b)` y `(c, d, b)`.
///
/// La diagonal va de `c` a `b` (no de `a` a `c`) para que el resultado quede
/// con el winding correcto hacia afuera con el orden de vértices que usan los
/// generadores.
fn push_cuad(indices: &mut Vec<u32>, a: u32, b: u32, c: u32, d: u32) {
    indices.extend_from_slice(&[a, c, b, c, d, b]);
}

/// Esfera con un polo arriba, otro abajo y anillos de latitud.
///
/// `seg` es el número de divisiones tanto en latitud como en longitud
/// (mínimo 3). Devuelve una sola malla.
pub fn malla_esfera(radio: f32, seg: usize) -> MallaDatos {
    let seg = seg.max(3);
    let mut m = MallaDatos::vacia();
    m.pos.push([0.0, radio, 0.0]);
    m.uvs.push([0.5, 1.0]);
    m.normals.push([0.0, 1.0, 0.0]);
    let mut ring_start = Vec::new();
    for lat in 1..seg {
        let theta = lat as f32 * std::f32::consts::PI / seg as f32;
        let (sin_t, cos_t) = theta.sin_cos();
        ring_start.push(m.pos.len() as u32);
        for lon in 0..=seg {
            let phi = lon as f32 * 2.0 * std::f32::consts::PI / seg as f32;
            let (sin_p, cos_p) = phi.sin_cos();
            let p = [cos_p * sin_t * radio, cos_t * radio, sin_p * sin_t * radio];
            m.pos.push(p);
            m.uvs
                .push([lon as f32 / seg as f32, 1.0 - lat as f32 / seg as f32]);
            let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-12);
            m.normals.push([p[0] / l, p[1] / l, p[2] / l]);
        }
    }
    let south = m.pos.len() as u32;
    m.pos.push([0.0, -radio, 0.0]);
    m.uvs.push([0.5, 0.0]);
    m.normals.push([0.0, -1.0, 0.0]);
    let first = ring_start[0];
    for lon in 0..seg {
        let l = lon as u32;
        m.indices.extend_from_slice(&[0, first + l + 1, first + l]);
    }
    for lat in 0..ring_start.len() - 1 {
        let r0 = ring_start[lat];
        let r1 = ring_start[lat + 1];
        for lon in 0..seg {
            let l = lon as u32;
            push_cuad(&mut m.indices, r0 + l, r1 + l, r0 + l + 1, r1 + l + 1);
        }
    }
    let last = *ring_start.last().unwrap();
    for lon in 0..seg {
        let l = lon as u32;
        m.indices
            .extend_from_slice(&[south, last + l, last + l + 1]);
    }
    m
}

/// Cilindro: devuelve 6 mallas (tapa, base y 4 lados).
///
/// Los 4 lados corresponden a los 4 cuadrantes de 90°, cada uno con su propia
/// textura pintable. `seg` se redondea a un múltiplo de 4 (mínimo 8 en la
/// práctica, porque `q = seg/4` es al menos 2).
pub fn mallas_cilindro(radio: f32, alto: f32, seg: usize) -> Vec<MallaDatos> {
    let seg = seg.max(4);
    let q = (seg / 4).max(2);
    let n = q * 4;
    let pi = std::f32::consts::PI;
    let y_top = alto / 2.0;
    let y_bot = -alto / 2.0;
    let mut out = Vec::with_capacity(6);
    for (sign, y) in [(1.0f32, y_top), (-1.0, y_bot)] {
        let mut m = MallaDatos::vacia();
        m.pos.push([0.0, y, 0.0]);
        m.uvs.push([0.5, 0.5]);
        m.normals.push([0.0, sign, 0.0]);
        for lon in 0..=n {
            let phi = lon as f32 / n as f32 * 2.0 * pi;
            let (sin_p, cos_p) = phi.sin_cos();
            m.pos.push([cos_p * radio, y, sin_p * radio]);
            m.uvs.push([0.5 + 0.5 * cos_p, 0.5 + 0.5 * sin_p]);
            m.normals.push([0.0, sign, 0.0]);
        }
        for lon in 0..n {
            let a = (1 + lon) as u32;
            if sign > 0.0 {
                m.indices.extend_from_slice(&[0, a + 1, a]);
            } else {
                m.indices.extend_from_slice(&[0, a, a + 1]);
            }
        }
        out.push(m);
    }
    for k in 0..4 {
        let phi0 = k as f32 * 0.5 * pi;
        let mut m = MallaDatos::vacia();
        for lon in 0..=q {
            let phi = phi0 + lon as f32 / q as f32 * 0.5 * pi;
            let (sin_p, cos_p) = phi.sin_cos();
            m.pos.push([cos_p * radio, y_top, sin_p * radio]);
            m.uvs.push([lon as f32 / q as f32, 1.0]);
            m.normals.push([cos_p, 0.0, sin_p]);
        }
        for lon in 0..=q {
            let phi = phi0 + lon as f32 / q as f32 * 0.5 * pi;
            let (sin_p, cos_p) = phi.sin_cos();
            m.pos.push([cos_p * radio, y_bot, sin_p * radio]);
            m.uvs.push([lon as f32 / q as f32, 0.0]);
            m.normals.push([cos_p, 0.0, sin_p]);
        }
        let q32 = (q + 1) as u32;
        for lon in 0..q {
            let l = lon as u32;
            push_cuad(&mut m.indices, l, l + q32, l + 1, l + q32 + 1);
        }
        out.push(m);
    }
    out
}

/// Cono: devuelve 5 mallas (base y 4 lados).
///
/// Cada uno de los 4 lados cubre 90° y tiene su propia textura. Las normales
/// laterales se inclinan según la pendiente (`alto/slant`, `radio/slant`).
pub fn mallas_cono(radio: f32, alto: f32, seg: usize) -> Vec<MallaDatos> {
    let seg = seg.max(4);
    let q = (seg / 4).max(2);
    let n = q * 4;
    let pi = std::f32::consts::PI;
    let y_top = alto / 2.0;
    let y_bot = -alto / 2.0;
    let slant = (radio * radio + alto * alto).sqrt().max(1e-12);
    let nx = alto / slant;
    let ny = radio / slant;
    let mut out = Vec::with_capacity(5);
    let mut m = MallaDatos::vacia();
    m.pos.push([0.0, y_bot, 0.0]);
    m.uvs.push([0.5, 0.5]);
    m.normals.push([0.0, -1.0, 0.0]);
    for lon in 0..=n {
        let phi = lon as f32 / n as f32 * 2.0 * pi;
        let (sin_p, cos_p) = phi.sin_cos();
        m.pos.push([cos_p * radio, y_bot, sin_p * radio]);
        m.uvs.push([0.5 + 0.5 * cos_p, 0.5 + 0.5 * sin_p]);
        m.normals.push([0.0, -1.0, 0.0]);
    }
    for lon in 0..n {
        let a = (1 + lon) as u32;
        m.indices.extend_from_slice(&[0, a, a + 1]);
    }
    out.push(m);
    for k in 0..4 {
        let phi0 = k as f32 * 0.5 * pi;
        let mut m = MallaDatos::vacia();
        m.pos.push([0.0, y_top, 0.0]);
        m.uvs.push([0.5, 1.0]);
        m.normals.push([0.0, 1.0, 0.0]);
        for lon in 0..=q {
            let phi = phi0 + lon as f32 / q as f32 * 0.5 * pi;
            let (sin_p, cos_p) = phi.sin_cos();
            m.pos.push([cos_p * radio, y_bot, sin_p * radio]);
            m.uvs.push([lon as f32 / q as f32, 0.0]);
            m.normals.push([nx * cos_p, ny, nx * sin_p]);
        }
        for lon in 0..q {
            let a = (1 + lon) as u32;
            m.indices.extend_from_slice(&[0, a + 1, a]);
        }
        out.push(m);
    }
    out
}

/// Cápsula: cuerpo cilíndrico con dos cúpulas semiesféricas.
///
/// El radio se limita a la mitad del alto para que las cúpulas no se solapen;
/// si `alto` es menor que el ancho, el cuerpo central mide 0. Devuelve una
/// sola malla.
pub fn malla_capsula(ancho: f32, alto: f32, seg: usize) -> MallaDatos {
    let seg = seg.max(3);
    let mut m = MallaDatos::vacia();
    let radio = (ancho / 2.0).min(alto / 2.0);
    let mid = (alto - 2.0 * radio).max(0.0);
    let y_mid_top = mid / 2.0;
    let y_mid_bot = -mid / 2.0;
    let dome_seg = (seg / 2).max(2);
    let mut rings: Vec<(f32, f32, f32)> = Vec::new();
    rings.push((y_mid_top + radio, 0.0, 1.0));
    for j in 1..dome_seg {
        let t = j as f32 / dome_seg as f32 * std::f32::consts::FRAC_PI_2;
        rings.push((
            y_mid_top + radio * t.cos(),
            radio * t.sin(),
            1.0 - 0.5 * j as f32 / dome_seg as f32,
        ));
    }
    rings.push((y_mid_top, radio, 0.5));
    if mid > 0.0 {
        rings.push((y_mid_bot, radio, 0.5));
    }
    for j in 1..dome_seg {
        let t = (dome_seg - j) as f32 / dome_seg as f32 * std::f32::consts::FRAC_PI_2;
        rings.push((
            y_mid_bot - radio * t.cos(),
            radio * t.sin(),
            0.5 - 0.5 * j as f32 / dome_seg as f32,
        ));
    }
    rings.push((y_mid_bot - radio, 0.0, 0.0));
    let mut ring_start = Vec::new();
    for &(y, r, v) in rings.iter() {
        ring_start.push(m.pos.len() as u32);
        let (n_r, n_y) = if r <= 1e-6 {
            if y > 0.0 { (0.0, 1.0) } else { (0.0, -1.0) }
        } else if y >= y_mid_top - 1e-6 {
            (
                (r / radio).min(1.0),
                ((y - y_mid_top) / radio).clamp(-1.0, 1.0),
            )
        } else if y <= y_mid_bot + 1e-6 {
            (
                (r / radio).min(1.0),
                ((y - y_mid_bot) / radio).clamp(-1.0, 1.0),
            )
        } else {
            (1.0, 0.0)
        };
        for lon in 0..=seg {
            let phi = lon as f32 * 2.0 * std::f32::consts::PI / seg as f32;
            let (sin_p, cos_p) = phi.sin_cos();
            m.pos.push([cos_p * r, y, sin_p * r]);
            m.uvs.push([lon as f32 / seg as f32, v]);
            m.normals.push([n_r * cos_p, n_y, n_r * sin_p]);
        }
    }
    for i in 0..rings.len() - 1 {
        let a = ring_start[i];
        let b = ring_start[i + 1];
        let top_pole = rings[i].1 <= 1e-6;
        let bot_pole = rings[i + 1].1 <= 1e-6;
        if top_pole {
            for lon in 0..seg {
                let l = lon as u32;
                m.indices.extend_from_slice(&[a, b + l + 1, b + l]);
            }
        } else if bot_pole {
            for lon in 0..seg {
                let l = lon as u32;
                m.indices.extend_from_slice(&[b, a + l, a + l + 1]);
            }
        } else {
            for lon in 0..seg {
                let l = lon as u32;
                push_cuad(&mut m.indices, a + l, b + l, a + l + 1, b + l + 1);
            }
        }
    }
    m
}

/// Plano vertical de `ancho` × `alto` en el plano XY, mirando hacia +Z.
pub fn malla_plano(ancho: f32, alto: f32) -> MallaDatos {
    let w = ancho / 2.0;
    let h = alto / 2.0;
    MallaDatos {
        pos: vec![[-w, -h, 0.0], [w, -h, 0.0], [w, h, 0.0], [-w, h, 0.0]],
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        normals: vec![[0.0, 0.0, 1.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}

// ---------------------------------------------------------------------------
// Polígonos extruidos
// ---------------------------------------------------------------------------

/// Tolerancia para comparar puntos y detectar líneas casi rectas.
const EPS: f32 = 1e-6;

/// Por qué un contorno 2D no se puede convertir en un polígono.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorContorno {
    /// Hacen falta al menos tres vértices distintos.
    MuyPocosPuntos,
    /// El contorno no encierra superficie (todos los puntos están en línea).
    AreaCero,
    /// Dos lados se cruzan; el contorno no es una silueta válida.
    Autointersectado,
    /// El grosor no puede ser negativo (0 crea un plano sin volumen).
    ProfundidadInvalida,
    /// El contorno es válido pero la triangulación no encontró una oreja.
    NoTriangulable,
}

impl std::fmt::Display for ErrorContorno {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let texto = match self {
            ErrorContorno::MuyPocosPuntos => "El contorno necesita al menos 3 puntos distintos",
            ErrorContorno::AreaCero => "El contorno no tiene superficie",
            ErrorContorno::Autointersectado => "El contorno se cruza a sí mismo",
            ErrorContorno::ProfundidadInvalida => "El grosor no puede ser negativo",
            ErrorContorno::NoTriangulable => "El contorno no se pudo triangular",
        };
        f.write_str(texto)
    }
}

impl std::error::Error for ErrorContorno {}

fn casi_igual(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() <= EPS && (a[1] - b[1]).abs() <= EPS
}

/// Producto cruz de `(b - a)` y `(c - a)`.
///
/// Positivo si `a → b → c` gira a la izquierda (sentido antihorario), negativo
/// si gira a la derecha y cero si los tres puntos están alineados.
fn orientacion(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Área con signo del contorno.
///
/// Positiva si los puntos van en sentido antihorario (CCW) y negativa si van
/// en sentido horario. Su valor absoluto es la superficie real.
pub fn area_firmada(contorno: &[[f32; 2]]) -> f32 {
    if contorno.len() < 3 {
        return 0.0;
    }
    let mut suma = 0.0;
    for i in 0..contorno.len() {
        let a = contorno[i];
        let b = contorno[(i + 1) % contorno.len()];
        suma += a[0] * b[1] - b[0] * a[1];
    }
    suma * 0.5
}

/// Quita puntos repetidos y puntos que no cambian la forma (colineales).
///
/// Así la triangulación y el número de caras son estables: un punto en medio
/// de una línea recta no crea una cara nueva que no aporta nada.
pub fn limpiar_contorno(contorno: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut limpio: Vec<[f32; 2]> = Vec::with_capacity(contorno.len());
    for &p in contorno {
        if limpio.last().is_none_or(|q| !casi_igual(*q, p)) {
            limpio.push(p);
        }
    }
    if limpio.len() > 1 && casi_igual(limpio[0], *limpio.last().unwrap()) {
        limpio.pop();
    }

    // Quitar colineales de una en una: al quitar una, sus vecinos pueden
    // quedar alineados y también deben salir.
    loop {
        if limpio.len() < 3 {
            break;
        }
        let n = limpio.len();
        let mut quitar = None;
        for i in 0..n {
            let a = limpio[(i + n - 1) % n];
            let b = limpio[i];
            let c = limpio[(i + 1) % n];
            if orientacion(a, b, c).abs() <= EPS {
                quitar = Some(i);
                break;
            }
        }
        match quitar {
            Some(i) => {
                limpio.remove(i);
            }
            None => break,
        }
    }
    limpio
}

/// Limpia el contorno y lo deja en sentido antihorario.
///
/// Trabajar siempre en CCW simplifica la triangulación y hace que las normales
/// de las tapas apunten hacia fuera sin casos especiales.
pub fn normalizar_contorno(contorno: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut limpio = limpiar_contorno(contorno);
    if limpio.len() >= 3 && area_firmada(&limpio) < 0.0 {
        limpio.reverse();
    }
    limpio
}

/// Centro del rectángulo que envuelve al contorno.
///
/// Se usa para que el objeto gire sobre su propio centro aunque el usuario lo
/// haya dibujado lejos del origen.
pub fn centro_contorno(contorno: &[[f32; 2]]) -> [f32; 2] {
    if contorno.is_empty() {
        return [0.0, 0.0];
    }
    let (min, max) = limites_contorno(contorno);
    [(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5]
}

/// Esquinas `(mínimo, máximo)` del rectángulo que envuelve al contorno.
fn limites_contorno(contorno: &[[f32; 2]]) -> ([f32; 2], [f32; 2]) {
    let mut min = [f32::INFINITY, f32::INFINITY];
    let mut max = [f32::NEG_INFINITY, f32::NEG_INFINITY];
    for p in contorno {
        min[0] = min[0].min(p[0]);
        min[1] = min[1].min(p[1]);
        max[0] = max[0].max(p[0]);
        max[1] = max[1].max(p[1]);
    }
    (min, max)
}

fn punto_en_segmento(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> bool {
    p[0] >= a[0].min(b[0]) - EPS
        && p[0] <= a[0].max(b[0]) + EPS
        && p[1] >= a[1].min(b[1]) - EPS
        && p[1] <= a[1].max(b[1]) + EPS
}

fn segmentos_se_cruzan(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
    let o1 = orientacion(a, b, c);
    let o2 = orientacion(a, b, d);
    let o3 = orientacion(c, d, a);
    let o4 = orientacion(c, d, b);

    let cruce_propio = ((o1 > EPS && o2 < -EPS) || (o1 < -EPS && o2 > EPS))
        && ((o3 > EPS && o4 < -EPS) || (o3 < -EPS && o4 > EPS));
    if cruce_propio {
        return true;
    }

    // Casos en los que un extremo toca el otro segmento (incluye solaparse).
    (o1.abs() <= EPS && punto_en_segmento(a, b, c))
        || (o2.abs() <= EPS && punto_en_segmento(a, b, d))
        || (o3.abs() <= EPS && punto_en_segmento(c, d, a))
        || (o4.abs() <= EPS && punto_en_segmento(c, d, b))
}

/// Comprueba que el contorno se puede extruir.
///
/// No exige un sentido de giro concreto: [`normalizar_contorno`] se encarga de
/// dejarlo en CCW. Lo que sí rechaza es un contorno cruzado, con menos de tres
/// puntos o sin superficie.
pub fn contorno_valido(contorno: &[[f32; 2]]) -> Result<(), ErrorContorno> {
    let limpio = normalizar_contorno(contorno);
    if limpio.len() < 3 {
        return Err(ErrorContorno::MuyPocosPuntos);
    }
    if area_firmada(&limpio).abs() <= EPS {
        return Err(ErrorContorno::AreaCero);
    }

    let n = limpio.len();
    for i in 0..n {
        let a = limpio[i];
        let b = limpio[(i + 1) % n];
        for j in (i + 1)..n {
            // Los lados vecinos comparten un vértice: no cuentan como cruce.
            if (i + 1) % n == j || (j + 1) % n == i {
                continue;
            }
            let c = limpio[j];
            let d = limpio[(j + 1) % n];
            if segmentos_se_cruzan(a, b, c, d) {
                return Err(ErrorContorno::Autointersectado);
            }
        }
    }
    Ok(())
}

fn punto_en_triangulo(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let d1 = orientacion(a, b, p);
    let d2 = orientacion(b, c, p);
    let d3 = orientacion(c, a, p);
    (d1 >= -EPS && d2 >= -EPS && d3 >= -EPS) || (d1 <= EPS && d2 <= EPS && d3 <= EPS)
}

/// Parte un contorno en triángulos con el método de "cortar orejas".
///
/// Una oreja es una esquina convexa cuyo triángulo no contiene ningún otro
/// vértice. Se corta, se repite con el resto y al final queda un triángulo.
/// Devuelve índices sobre el contorno **normalizado** (limpio y en CCW), en el
/// mismo orden que devuelve [`normalizar_contorno`].
pub fn triangular_contorno(contorno: &[[f32; 2]]) -> Result<Vec<[usize; 3]>, ErrorContorno> {
    contorno_valido(contorno)?;
    triangular_normalizado(&normalizar_contorno(contorno))
}

/// Igual que [`triangular_contorno`], pero recibe un contorno ya validado,
/// limpio y en sentido antihorario. Evita repetir la validación y la limpieza
/// cuando quien llama ya las hizo (por ejemplo, `mallas_poligono`).
fn triangular_normalizado(puntos: &[[f32; 2]]) -> Result<Vec<[usize; 3]>, ErrorContorno> {
    let mut indices: Vec<usize> = (0..puntos.len()).collect();
    let mut triangulos = Vec::with_capacity(puntos.len().saturating_sub(2));

    while indices.len() > 3 {
        let m = indices.len();
        let mut oreja = None;
        for k in 0..m {
            let ip = indices[(k + m - 1) % m];
            let ic = indices[k];
            let inx = indices[(k + 1) % m];
            let (a, b, c) = (puntos[ip], puntos[ic], puntos[inx]);
            if orientacion(a, b, c) <= EPS {
                continue; // esquina cóncava o recta: no puede ser oreja
            }
            let mut contiene_otro = false;
            for &otro in &indices {
                if otro == ip || otro == ic || otro == inx {
                    continue;
                }
                if punto_en_triangulo(puntos[otro], a, b, c) {
                    contiene_otro = true;
                    break;
                }
            }
            if !contiene_otro {
                oreja = Some(k);
                break;
            }
        }
        let k = oreja.ok_or(ErrorContorno::NoTriangulable)?;
        let m = indices.len();
        triangulos.push([indices[(k + m - 1) % m], indices[k], indices[(k + 1) % m]]);
        indices.remove(k);
    }
    triangulos.push([indices[0], indices[1], indices[2]]);
    Ok(triangulos)
}

/// Convierte un contorno 2D (plano X/Y) en un sólido extruido en Z.
///
/// Devuelve una malla por cara pintable en este orden:
/// `[tapa frontal, tapa trasera, lado 0, lado 1, ...]`.
/// El grosor se reparte simétrico: de `-profundidad/2` a `+profundidad/2`.
/// Con grosor `0.0` no hay volumen: devuelve solo la tapa frontal como plano.
pub fn mallas_poligono(
    contorno: &[[f32; 2]],
    profundidad: f32,
) -> Result<Vec<MallaDatos>, ErrorContorno> {
    if !profundidad.is_finite() || profundidad < 0.0 {
        return Err(ErrorContorno::ProfundidadInvalida);
    }
    contorno_valido(contorno)?;

    let puntos = normalizar_contorno(contorno);
    let triangulos = triangular_normalizado(&puntos)?;
    let z_frente = profundidad * 0.5;

    let (min, max) = limites_contorno(&puntos);
    let ancho = (max[0] - min[0]).max(EPS);
    let alto = (max[1] - min[1]).max(EPS);
    let uv = |p: [f32; 2]| [(p[0] - min[0]) / ancho, (p[1] - min[1]) / alto];

    // Tapa frontal: mira hacia +Z.
    let mut frente = MallaDatos::vacia();
    for p in &puntos {
        frente.pos.push([p[0], p[1], z_frente]);
        frente.uvs.push(uv(*p));
        frente.normals.push([0.0, 0.0, 1.0]);
    }
    for t in &triangulos {
        frente
            .indices
            .extend_from_slice(&[t[0] as u32, t[1] as u32, t[2] as u32]);
    }

    // Sin grosor la tapa frontal es todo el objeto: un plano. El visor lo
    // dibuja por ambos lados y el GLB lo marca como `doubleSided`.
    if profundidad == 0.0 {
        return Ok(vec![frente]);
    }

    let z_atras = -z_frente;

    // Tapa trasera: mismo contorno, triángulos al revés para mirar a -Z.
    let mut atras = MallaDatos::vacia();
    for p in &puntos {
        atras.pos.push([p[0], p[1], z_atras]);
        atras.uvs.push(uv(*p));
        atras.normals.push([0.0, 0.0, -1.0]);
    }
    for t in &triangulos {
        atras
            .indices
            .extend_from_slice(&[t[0] as u32, t[2] as u32, t[1] as u32]);
    }

    let mut mallas = vec![frente, atras];

    // Un lado por arista. En un contorno CCW, la normal exterior de la arista
    // `a → b` es `(dy, -dx)` normalizado.
    for i in 0..puntos.len() {
        let j = (i + 1) % puntos.len();
        let a = puntos[i];
        let b = puntos[j];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let largo = (dx * dx + dy * dy).sqrt().max(EPS);
        let normal = [dy / largo, -dx / largo, 0.0];
        mallas.push(MallaDatos {
            pos: vec![
                [a[0], a[1], z_frente],
                [a[0], a[1], z_atras],
                [b[0], b[1], z_atras],
                [b[0], b[1], z_frente],
            ],
            uvs: vec![[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
            normals: vec![normal; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
        });
    }

    Ok(mallas)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Comprueba lo que debe cumplir toda malla antes de subirse a la GPU.
    fn validar(m: &MallaDatos, etiqueta: &str) {
        assert!(!m.pos.is_empty(), "{etiqueta}: sin posiciones");
        assert_eq!(m.pos.len(), m.uvs.len(), "{etiqueta}: uvs");
        assert_eq!(m.pos.len(), m.normals.len(), "{etiqueta}: normales");
        assert_eq!(m.indices.len() % 3, 0, "{etiqueta}: indices");

        let max_idx = *m.indices.iter().max().unwrap() as usize;
        assert!(max_idx < m.pos.len(), "{etiqueta}: índice fuera de rango");

        for n in &m.normals {
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!(
                (l - 1.0).abs() < 1e-4,
                "{etiqueta}: normal no unitaria {n:?}"
            );
        }
        for uv in &m.uvs {
            assert!(
                (-1e-4..=1.0 + 1e-4).contains(&uv[0]) && (-1e-4..=1.0 + 1e-4).contains(&uv[1]),
                "{etiqueta}: uv fuera de [0,1] {uv:?}"
            );
        }
        for tri in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = [
                m.pos[tri[0] as usize],
                m.pos[tri[1] as usize],
                m.pos[tri[2] as usize],
            ];
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let area2 = (u[1] * v[2] - u[2] * v[1]).abs()
                + (u[2] * v[0] - u[0] * v[2]).abs()
                + (u[0] * v[1] - u[1] * v[0]).abs();
            assert!(area2 > 1e-9, "{etiqueta}: triángulo degenerado {tri:?}");
        }
    }

    #[test]
    fn todas_las_mallas_son_validas() {
        for seg in [3, 4, 8, 24, 64] {
            validar(&malla_esfera(1.0, seg), &format!("esfera seg={seg}"));
            validar(&malla_capsula(0.6, 1.0, seg), &format!("cápsula seg={seg}"));
            for (i, m) in mallas_cilindro(0.5, 1.0, seg).iter().enumerate() {
                validar(m, &format!("cilindro seg={seg} cara={i}"));
            }
            for (i, m) in mallas_cono(0.5, 1.0, seg).iter().enumerate() {
                validar(m, &format!("cono seg={seg} cara={i}"));
            }
        }
        validar(&malla_plano(2.0, 2.0), "plano");
        validar(&malla_plano(0.1, 5.0), "plano estrecho");
    }

    #[test]
    fn numero_de_caras_por_tipo() {
        assert_eq!(mallas_cilindro(0.5, 1.0, 24).len(), 6);
        assert_eq!(mallas_cono(0.5, 1.0, 24).len(), 5);
    }

    #[test]
    fn la_esfera_respeta_el_radio() {
        let m = malla_esfera(2.0, 16);
        for p in &m.pos {
            let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            assert!((r - 2.0).abs() < 1e-4, "vértice fuera de la esfera: {p:?}");
        }
    }

    #[test]
    fn el_plano_va_de_menos_a_mas() {
        let m = malla_plano(4.0, 2.0);
        assert_eq!(m.pos[0], [-2.0, -1.0, 0.0]);
        assert_eq!(m.pos[2], [2.0, 1.0, 0.0]);
        assert_eq!(m.normals, vec![[0.0, 0.0, 1.0]; 4]);
    }

    // -- Polígonos extruidos ------------------------------------------------

    fn cuadrado() -> Vec<[f32; 2]> {
        vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
    }

    /// Forma de "L": cóncava, pero sin lados cruzados.
    fn ele() -> Vec<[f32; 2]> {
        vec![
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ]
    }

    #[test]
    fn el_contorno_cuadrado_es_valido_y_tiene_area() {
        assert_eq!(contorno_valido(&cuadrado()), Ok(()));
        assert!((area_firmada(&cuadrado()) - 4.0).abs() < 1e-5);
    }

    #[test]
    fn limpiar_quita_repetidos_y_colineales() {
        let limpio = limpiar_contorno(&[
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 0.0],
            [2.0, 0.0],
            [2.0, 2.0],
            [0.0, 2.0],
        ]);
        assert_eq!(limpio, vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]]);
    }

    #[test]
    fn normalizar_deja_el_contorno_en_sentido_antihorario() {
        let mut al_reves = cuadrado();
        al_reves.reverse();
        assert!(area_firmada(&al_reves) < 0.0);
        assert!(area_firmada(&normalizar_contorno(&al_reves)) > 0.0);
    }

    #[test]
    fn rechaza_contornos_invalidos() {
        assert_eq!(
            contorno_valido(&[[0.0, 0.0], [1.0, 0.0]]),
            Err(ErrorContorno::MuyPocosPuntos)
        );
        assert_eq!(
            contorno_valido(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]),
            Err(ErrorContorno::MuyPocosPuntos)
        );
        // Este contorno tiene área, pero un lado cruza a otro.
        let cruzado = [[0.0, 0.0], [3.0, 0.0], [3.0, 2.0], [1.0, -1.0], [1.0, 2.0]];
        assert_eq!(
            contorno_valido(&cruzado),
            Err(ErrorContorno::Autointersectado)
        );
    }

    #[test]
    fn el_cuadrado_se_triangula_en_dos_triangulos() {
        assert_eq!(triangular_contorno(&cuadrado()).unwrap().len(), 2);
    }

    #[test]
    fn la_ele_se_triangula_en_cuatro_triangulos() {
        assert_eq!(triangular_contorno(&ele()).unwrap().len(), 4);
    }

    #[test]
    fn el_poligono_tiene_dos_tapas_y_un_lado_por_arista() {
        let mallas = mallas_poligono(&ele(), 1.0).unwrap();
        assert_eq!(mallas.len(), 2 + 6);
        for m in &mallas {
            validar(m, "polígono en L");
        }
    }

    #[test]
    fn las_normales_del_poligono_apuntan_hacia_afuera() {
        let mallas = mallas_poligono(&cuadrado(), 1.0).unwrap();
        assert_eq!(mallas[0].normals[0], [0.0, 0.0, 1.0]);
        assert_eq!(mallas[1].normals[0], [0.0, 0.0, -1.0]);
        // Primer lado (abajo, de izquierda a derecha): debe mirar a -Y.
        assert_eq!(mallas[2].normals[0], [0.0, -1.0, 0.0]);
    }

    #[test]
    fn el_grosor_reparte_la_profundidad_alrededor_del_plano() {
        let mallas = mallas_poligono(&cuadrado(), 2.0).unwrap();
        for z in mallas[0].pos.iter().map(|p| p[2]) {
            assert!((z - 1.0).abs() < 1e-6);
        }
        for z in mallas[1].pos.iter().map(|p| p[2]) {
            assert!((z + 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn el_poligono_sin_grosor_es_un_plano_de_una_sola_cara() {
        let mallas = mallas_poligono(&ele(), 0.0).unwrap();
        assert_eq!(mallas.len(), 1);
        validar(&mallas[0], "plano en L");
        // Sin grosor, todos los vértices quedan en Z = 0.
        assert!(mallas[0].pos.iter().all(|p| p[2] == 0.0));
        assert_eq!(mallas[0].indices.len() / 3, 4, "la L son 4 triángulos");
    }

    #[test]
    fn rechaza_grosor_negativo() {
        assert_eq!(
            mallas_poligono(&cuadrado(), -1.0).unwrap_err(),
            ErrorContorno::ProfundidadInvalida
        );
    }

    #[test]
    fn el_centro_es_el_centro_del_rectangulo_que_envuelve() {
        assert_eq!(centro_contorno(&ele()), [1.0, 1.0]);
    }
}
