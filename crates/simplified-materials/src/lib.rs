//! Aspecto de los materiales de Simplified para el visor 3D.
//!
//! Este crate **no depende de ninguna biblioteca de ventanas**: solo guarda los parámetros de cada
//! material (`Plastico`, `Metal`, `Mate`, `Espejo`) y el código GLSL que usa
//! el visor. El dibujo real (programas, mallas y texturas) vive en
//! `simplified-render`, que habla directamente con OpenGL mediante `glow`.
//!
//! Separar los números y el shader del renderer permite que el modelador y el
//! futuro animador compartan exactamente el mismo aspecto sin arrastrar una
//! biblioteca de ventanas.

use simplified_core::MaterialTipo;

/// Código del vertex shader PBR (OpenGL 3.3 core).
pub const PBR_VERTEX_SRC: &str = r###"#version 330 core
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec2 a_uv;

uniform mat4 u_mvp;
uniform mat4 u_model;
uniform mat3 u_normal_mat;

out vec3 v_pos;
out vec3 v_normal;
out vec2 v_uv;

void main() {
    vec4 mundial = u_model * vec4(a_pos, 1.0);
    v_pos = mundial.xyz;
    v_normal = normalize(u_normal_mat * a_normal);
    v_uv = a_uv;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"###;

/// Código del fragment shader PBR. Con `u_lineas = 1` pinta un color plano
/// (se usa para los bordes de selección) y así no hace falta otro programa.
pub const PBR_FRAGMENT_SRC: &str = r###"#version 330 core
in vec3 v_pos;
in vec3 v_normal;
in vec2 v_uv;

uniform sampler2D u_tex;
uniform vec3 u_camara;
uniform vec3 u_color;
uniform float u_spec;
uniform float u_shine;
uniform float u_mirror;
uniform float u_alpha;
uniform int u_lineas;

out vec4 f_color;

void main() {
    if (u_lineas == 1) {
        f_color = vec4(u_color, 1.0);
        return;
    }

    vec3 n = normalize(v_normal);
    // Los planos (y el polígono sin grosor) se ven por los dos lados. Al mirar
    // la cara trasera se invierte la normal para que la luz no la deje negra.
    if (!gl_FrontFacing) {
        n = -n;
    }
    vec3 hacia_luz = normalize(u_camara - v_pos);
    float lambert = clamp(dot(hacia_luz, n), 0.0, 1.0);

    vec3 hacia_vista = normalize(u_camara - v_pos);
    vec3 mitad = normalize(hacia_luz + hacia_vista);
    float especular = pow(max(dot(mitad, n), 0.0), u_shine);

    float ndv = clamp(dot(hacia_vista, n), 0.0, 1.0);
    vec3 cielo_bajo = vec3(0.05, 0.06, 0.09);
    vec3 cielo_alto = vec3(0.66, 0.75, 0.95);
    vec3 cielo = mix(cielo_bajo, cielo_alto, clamp(n.y * 0.5 + 0.5, 0.0, 1.0));

    float fresnel = pow(1.0 - ndv, 3.0) * u_mirror;
    vec3 albedo = texture(u_tex, v_uv).rgb;
    vec3 iluminado = albedo * (0.45 + 0.95 * lambert);
    vec3 color = mix(iluminado, cielo, fresnel) + vec3(u_spec) * especular;

    f_color = vec4(color, u_alpha);
}
"###;

/// Vertex shader del fondo: un triángulo grande que cubre toda la ventana.
pub const CIELO_VERTEX_SRC: &str = r###"#version 330 core
out vec2 v_uv;

void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = p;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"###;

/// Fragment shader del fondo: degradado vertical azul muy suave.
pub const CIELO_FRAGMENT_SRC: &str = r###"#version 330 core
in vec2 v_uv;
out vec4 f_color;

void main() {
    float t = clamp(v_uv.y, 0.0, 1.0);
    vec3 abajo = vec3(0.91, 0.94, 0.98);
    vec3 arriba = vec3(0.67, 0.77, 0.92);
    f_color = vec4(mix(abajo, arriba, t), 1.0);
}
"###;

/// Vertex shader de los ejes del origen: posición y color por vértice.
pub const EJES_VERTEX_SRC: &str = r###"#version 330 core
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_color;

uniform mat4 u_mvp;

out vec3 v_color;

void main() {
    v_color = a_color;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"###;

/// Fragment shader de los ejes: color plano por vértice.
pub const EJES_FRAGMENT_SRC: &str = r###"#version 330 core
in vec3 v_color;
out vec4 f_color;

void main() {
    f_color = vec4(v_color, 1.0);
}
"###;

/// Números que necesita el shader para un tipo de material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParametrosMaterial {
    /// Cuánto brilla la luz especular.
    pub especular: f32,
    /// Exponente del brillo (más alto = reflejo más pequeño y duro).
    pub brillo: f32,
    /// Fuerza del reflejo falso de cielo (fresnel).
    pub espejo: f32,
    /// Opacidad final en pantalla (1 = opaco).
    pub alfa: f32,
}

/// Devuelve los parámetros de un material.
///
/// La transparencia se guarda como 0 (opaco) a 1 (transparente), igual que en
/// la interfaz, y aquí se convierte en alfa. Se limita a 0.15 para que una
/// forma totalmente transparente siga viéndose y se pueda seguir editando.
pub fn parametros(tipo: MaterialTipo, transparencia: f32) -> ParametrosMaterial {
    let (especular, brillo, espejo) = match tipo {
        MaterialTipo::Plastico => (0.35, 24.0, 0.08),
        MaterialTipo::Metal => (0.42, 90.0, 0.5),
        MaterialTipo::Mate => (0.04, 2.0, 0.0),
        MaterialTipo::Espejo => (0.35, 300.0, 0.85),
    };
    ParametrosMaterial {
        especular,
        brillo,
        espejo,
        alfa: (1.0 - transparencia).clamp(0.15, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_orden_de_brillo_es_mate_plastico_metal_espejo() {
        let mate = parametros(MaterialTipo::Mate, 0.0);
        let plastico = parametros(MaterialTipo::Plastico, 0.0);
        let metal = parametros(MaterialTipo::Metal, 0.0);
        let espejo = parametros(MaterialTipo::Espejo, 0.0);

        assert!(mate.espejo < plastico.espejo);
        assert!(plastico.espejo < metal.espejo);
        assert!(metal.espejo < espejo.espejo);
        assert!(mate.brillo < plastico.brillo);
        assert!(plastico.brillo < metal.brillo);
        assert!(metal.brillo < espejo.brillo);
    }

    #[test]
    fn la_transparencia_nunca_deja_la_forma_invisible() {
        assert_eq!(parametros(MaterialTipo::Plastico, 0.0).alfa, 1.0);
        assert_eq!(parametros(MaterialTipo::Plastico, 1.0).alfa, 0.15);
        assert_eq!(parametros(MaterialTipo::Plastico, 0.5).alfa, 0.5);
    }
}
