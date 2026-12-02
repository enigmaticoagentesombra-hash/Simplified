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
//! 4 lados) y el cono 5 (base y 4 lados).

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
        for tri in m.indices.chunks_exact(3) {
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
}
