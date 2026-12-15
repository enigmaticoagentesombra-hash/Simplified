//! Dibujo de la escena de Simplified sobre OpenGL (`glow`).
//!
//! Este crate **no abre ventanas**: recibe un contexto de
//! OpenGL (el de eframe/egui) y dibuja dentro del rectángulo que le diga la
//! aplicación. Así el modelador y el futuro animador pueden tener el visor 3D
//! dentro de su propia ventana, con los controles flotando encima.
//!
//! Aquí viven:
//! - la cámara orbital (girar, desplazar y acercar),
//! - la transformación de toda la escena (los atajos de teclado),
//! - las mallas y texturas subidas a la GPU,
//! - y el dibujo de superficies, bordes de selección, ejes del origen y fondo.
//!
//! La interfaz y los atajos concretos son responsabilidad de cada app. Este
//! crate solo sabe dibujar un `Escena` y una `CamaraOrbital`.

use glow::HasContext;
use nalgebra::{
    Matrix3, Matrix4, Perspective3, Point3, Rotation3, Translation3, UnitQuaternion, Vector3,
    Vector4,
};
use simplified_core::{
    FormaData, FormaTipo, GrupoData, HuesoData, IdElemento, IdHueso, ReposoHueso, RigData,
    mallas_forma,
};
use simplified_geometry::MallaDatos;
use simplified_materials::{
    CIELO_FRAGMENT_SRC, CIELO_VERTEX_SRC, EJES_FRAGMENT_SRC, EJES_VERTEX_SRC, PBR_FRAGMENT_SRC,
    PBR_VERTEX_SRC, ParametrosMaterial, parametros,
};
use std::collections::HashSet;

/// Cuánto mide cada eje desde el origen hacia cada lado. El cubo por defecto
/// mide 1, así que los ejes sobresalen un poco para verse siempre.
pub const LARGO_EJES: f32 = 1.5;

const COLOR_EJE_X: [f32; 3] = [0.92, 0.18, 0.20];
const COLOR_EJE_Y: [f32; 3] = [0.16, 0.80, 0.28];
const COLOR_EJE_Z: [f32; 3] = [0.20, 0.45, 0.95];

/// Vértices de los tres ejes del origen, en el formato `[x,y,z, r,g,b]`.
///
/// Cada eje es una sola línea que va del lado negativo al positivo, con su
/// color en los dos extremos: X rojo, Y verde y Z azul.
fn vertices_ejes() -> Vec<f32> {
    let ejes = [
        ([1.0, 0.0, 0.0], COLOR_EJE_X),
        ([0.0, 1.0, 0.0], COLOR_EJE_Y),
        ([0.0, 0.0, 1.0], COLOR_EJE_Z),
    ];
    let mut vertices = Vec::with_capacity(ejes.len() * 2 * 6);
    for (direccion, color) in ejes {
        for signo in [-1.0, 1.0] {
            vertices.extend_from_slice(&[
                direccion[0] * signo * LARGO_EJES,
                direccion[1] * signo * LARGO_EJES,
                direccion[2] * signo * LARGO_EJES,
            ]);
            vertices.extend_from_slice(&color);
        }
    }
    vertices
}

/// Lo que hay que dibujar en un momento dado. Son préstamos, no copias: el
/// renderer lee directamente el estado de la aplicación.
#[derive(Clone, Copy)]
pub struct Escena<'a> {
    pub formas: &'a [FormaData],
    pub grupos: &'a [GrupoData],
    pub tex_size: usize,
    pub activa: usize,
    /// Esqueleto que deforma las piezas de forma rígida. `None` dibuja las
    /// formas tal y como están guardadas (pose de reposo), que es lo que
    /// quiere el modelador.
    pub rig: Option<&'a RigData>,
}

/// Cámara que gira alrededor de un punto fijo.
#[derive(Clone, Copy, Debug)]
pub struct CamaraOrbital {
    pub objetivo: Point3<f32>,
    /// Ángulo horizontal en radianes.
    pub yaw: f32,
    /// Ángulo vertical en radianes (positivo = cámara más alta).
    pub pitch: f32,
    pub distancia: f32,
}

impl Default for CamaraOrbital {
    fn default() -> Self {
        // Vista inicial cómoda: (3, 2.5, 3) mirando al origen.
        Self {
            objetivo: Point3::origin(),
            yaw: std::f32::consts::FRAC_PI_4,
            pitch: 0.53,
            distancia: 4.92,
        }
    }
}

impl CamaraOrbital {
    /// Posición de la cámara en el espacio.
    pub fn ojo(&self) -> Point3<f32> {
        let cos_pitch = self.pitch.cos();
        Point3::new(
            self.objetivo.x + self.distancia * cos_pitch * self.yaw.sin(),
            self.objetivo.y + self.distancia * self.pitch.sin(),
            self.objetivo.z + self.distancia * cos_pitch * self.yaw.cos(),
        )
    }

    /// Gira la cámara con el desplazamiento del ratón (en puntos de pantalla).
    pub fn girar(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.005;
        self.pitch = (self.pitch + dy * 0.005).clamp(
            -std::f32::consts::FRAC_PI_2 + 0.02,
            std::f32::consts::FRAC_PI_2 - 0.02,
        );
    }

    /// Desplaza el punto de mira en el plano de la pantalla.
    pub fn desplazar(&mut self, dx: f32, dy: f32) {
        let adelante = (self.objetivo - self.ojo()).normalize();
        let derecha = adelante.cross(&Vector3::y()).normalize();
        let arriba = derecha.cross(&adelante).normalize();
        let paso = self.distancia * 0.0015;
        self.objetivo += derecha * (-dx * paso) + arriba * (dy * paso);
    }

    /// Acerca o aleja. `delta` positivo (rueda hacia arriba) acerca.
    pub fn acercar(&mut self, delta: f32) {
        self.distancia = (self.distancia * (-delta * 0.0025).exp()).clamp(0.15, 200.0);
    }

    /// Matriz de vista (mira desde `ojo` al `objetivo`).
    pub fn vista(&self) -> Matrix4<f32> {
        Matrix4::look_at_rh(&self.ojo(), &self.objetivo, &Vector3::y())
    }

    /// Matriz de proyección en perspectiva para un aspecto dado.
    pub fn proyeccion(&self, aspecto: f32) -> Matrix4<f32> {
        Perspective3::new(
            aspecto.max(0.01),
            std::f32::consts::FRAC_PI_4,
            0.001,
            4096.0,
        )
        .to_homogeneous()
    }
}

/// Transformación que se aplica a **toda** la escena con los atajos de teclado
/// (flechas, W/S, Q/E, R/T, Y/U y +/−). Es independiente de la cámara.
#[derive(Clone, Copy, Debug)]
pub struct RaizEscena {
    pub traslacion: Vector3<f32>,
    pub rotacion: UnitQuaternion<f32>,
    pub escala: f32,
}

impl Default for RaizEscena {
    fn default() -> Self {
        Self {
            traslacion: Vector3::zeros(),
            rotacion: UnitQuaternion::identity(),
            escala: 1.0,
        }
    }
}

impl RaizEscena {
    pub fn mover(&mut self, delta: Vector3<f32>) {
        self.traslacion += delta;
    }

    /// Igual que [`Self::mover`] pero con tres números, para no obligar a la
    /// aplicación a depender de nalgebra solo por los atajos de teclado.
    pub fn mover_ejes(&mut self, x: f32, y: f32, z: f32) {
        self.traslacion += Vector3::new(x, y, z);
    }

    /// Rota la escena antes de la rotación que ya tuviera (`q * actual`).
    pub fn rotar(&mut self, rx: f32, ry: f32, rz: f32) {
        if rx != 0.0 || ry != 0.0 || rz != 0.0 {
            self.rotacion = UnitQuaternion::from_euler_angles(rx, ry, rz) * self.rotacion;
        }
    }

    pub fn escalar(&mut self, factor: f32) {
        self.escala = (self.escala * factor).clamp(0.1, 10.0);
    }

    pub fn matriz(&self) -> Matrix4<f32> {
        let traslacion = Translation3::from(self.traslacion).to_homogeneous();
        let rotacion = self.rotacion.to_homogeneous();
        let escala =
            Matrix4::from_diagonal(&Vector4::new(self.escala, self.escala, self.escala, 1.0));
        traslacion * rotacion * escala
    }
}

/// Datos de una malla listos para subir a la GPU.
struct MallaCruda {
    /// Posición (3) + normal (3) + UV (2), intercalados.
    vertices: Vec<f32>,
    indices: Vec<u32>,
    lineas: Vec<u32>,
}

impl MallaCruda {
    /// Una cara plana de cubo/cuboide/pirámide. Las UV y la triangulación son
    /// las mismas que usaba el visor anterior.
    fn desde_cara(verts: &[[f32; 3]], cara: &[usize]) -> Option<Self> {
        let (uvs, indices, lineas) = match cara.len() {
            3 => (
                vec![[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]],
                vec![0, 1, 2],
                vec![0, 1, 1, 2, 2, 0],
            ),
            4 => (
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                vec![0, 1, 2, 0, 2, 3],
                // Solo el borde de la cara: sin la diagonal de los dos
                // triángulos, que antes se veía.
                vec![0, 1, 1, 2, 2, 3, 3, 0],
            ),
            _ => return None,
        };

        let posiciones: Vec<Vector3<f32>> = cara.iter().map(|&i| Vector3::from(verts[i])).collect();
        let normal = if posiciones.len() >= 3 {
            let n = (posiciones[1] - posiciones[0])
                .cross(&(posiciones[2] - posiciones[0]))
                .normalize();
            if n.iter().all(|v| v.is_finite()) {
                n
            } else {
                Vector3::y()
            }
        } else {
            Vector3::y()
        };

        let mut vertices = Vec::with_capacity(posiciones.len() * 8);
        for (i, p) in posiciones.iter().enumerate() {
            vertices.extend_from_slice(&[p.x, p.y, p.z]);
            vertices.extend_from_slice(&[normal.x, normal.y, normal.z]);
            vertices.extend_from_slice(&uvs[i]);
        }

        Some(Self {
            vertices,
            indices,
            lineas,
        })
    }

    /// Una malla procedural (esfera, cilindro, cono, cápsula o plano).
    fn desde_datos(malla: &MallaDatos) -> Self {
        let mut vertices = Vec::with_capacity(malla.pos.len() * 8);
        for i in 0..malla.pos.len() {
            let p = malla.pos[i];
            let n = malla.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
            let uv = malla.uvs.get(i).copied().unwrap_or([0.0, 0.0]);
            vertices.extend_from_slice(&p);
            vertices.extend_from_slice(&n);
            vertices.extend_from_slice(&uv);
        }
        Self {
            vertices,
            indices: malla.indices.clone(),
            lineas: lineas_de_triangulos(&malla.indices),
        }
    }
}

/// Convierte los triángulos en pares de líneas sin repetir aristas.
fn lineas_de_triangulos(indices: &[u32]) -> Vec<u32> {
    let mut vistas = HashSet::new();
    let mut lineas = Vec::new();
    for tri in indices.as_chunks::<3>().0 {
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            let clave = (a.min(b), a.max(b));
            if vistas.insert(clave) {
                lineas.push(a);
                lineas.push(b);
            }
        }
    }
    lineas
}

/// Voltea las filas de una imagen RGBA. Nuestros píxeles empiezan por arriba;
/// OpenGL considera que la primera fila es la de abajo.
fn voltear_vertical(pixeles: &[u8], lado: usize) -> Vec<u8> {
    let fila = lado * 4;
    let mut salida = vec![0; pixeles.len()];
    for y in 0..lado {
        let origen = (lado - 1 - y) * fila;
        let destino = y * fila;
        salida[destino..destino + fila].copy_from_slice(&pixeles[origen..origen + fila]);
    }
    salida
}

struct Programa {
    id: glow::Program,
    u_mvp: Option<glow::UniformLocation>,
    u_model: Option<glow::UniformLocation>,
    u_normal_mat: Option<glow::UniformLocation>,
    u_tex: Option<glow::UniformLocation>,
    u_camara: Option<glow::UniformLocation>,
    u_color: Option<glow::UniformLocation>,
    u_spec: Option<glow::UniformLocation>,
    u_shine: Option<glow::UniformLocation>,
    u_mirror: Option<glow::UniformLocation>,
    u_alpha: Option<glow::UniformLocation>,
    u_lineas: Option<glow::UniformLocation>,
}

impl Programa {
    fn crear(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let id = gl.create_program()?;
            let vertex = compilar_shader(gl, glow::VERTEX_SHADER, PBR_VERTEX_SRC)?;
            let fragment = compilar_shader(gl, glow::FRAGMENT_SHADER, PBR_FRAGMENT_SRC)?;
            gl.attach_shader(id, vertex);
            gl.attach_shader(id, fragment);
            gl.link_program(id);
            if !gl.get_program_link_status(id) {
                return Err(format!(
                    "No se pudo enlazar el shader: {}",
                    gl.get_program_info_log(id)
                ));
            }
            gl.detach_shader(id, vertex);
            gl.detach_shader(id, fragment);
            gl.delete_shader(vertex);
            gl.delete_shader(fragment);

            Ok(Self {
                id,
                u_mvp: gl.get_uniform_location(id, "u_mvp"),
                u_model: gl.get_uniform_location(id, "u_model"),
                u_normal_mat: gl.get_uniform_location(id, "u_normal_mat"),
                u_tex: gl.get_uniform_location(id, "u_tex"),
                u_camara: gl.get_uniform_location(id, "u_camara"),
                u_color: gl.get_uniform_location(id, "u_color"),
                u_spec: gl.get_uniform_location(id, "u_spec"),
                u_shine: gl.get_uniform_location(id, "u_shine"),
                u_mirror: gl.get_uniform_location(id, "u_mirror"),
                u_alpha: gl.get_uniform_location(id, "u_alpha"),
                u_lineas: gl.get_uniform_location(id, "u_lineas"),
            })
        }
    }
}

fn compilar_shader(gl: &glow::Context, tipo: u32, fuente: &str) -> Result<glow::Shader, String> {
    unsafe {
        let shader = gl.create_shader(tipo)?;
        gl.shader_source(shader, fuente);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            return Err(gl.get_shader_info_log(shader));
        }
        Ok(shader)
    }
}

struct ProgramaCielo {
    id: glow::Program,
}

impl ProgramaCielo {
    fn crear(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let id = gl.create_program()?;
            let vertex = compilar_shader(gl, glow::VERTEX_SHADER, CIELO_VERTEX_SRC)?;
            let fragment = compilar_shader(gl, glow::FRAGMENT_SHADER, CIELO_FRAGMENT_SRC)?;
            gl.attach_shader(id, vertex);
            gl.attach_shader(id, fragment);
            gl.link_program(id);
            if !gl.get_program_link_status(id) {
                return Err(format!(
                    "No se pudo enlazar el fondo: {}",
                    gl.get_program_info_log(id)
                ));
            }
            gl.detach_shader(id, vertex);
            gl.detach_shader(id, fragment);
            gl.delete_shader(vertex);
            gl.delete_shader(fragment);
            Ok(Self { id })
        }
    }
}

struct ProgramaEjes {
    id: glow::Program,
    u_mvp: Option<glow::UniformLocation>,
}

impl ProgramaEjes {
    fn crear(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let id = gl.create_program()?;
            let vertex = compilar_shader(gl, glow::VERTEX_SHADER, EJES_VERTEX_SRC)?;
            let fragment = compilar_shader(gl, glow::FRAGMENT_SHADER, EJES_FRAGMENT_SRC)?;
            gl.attach_shader(id, vertex);
            gl.attach_shader(id, fragment);
            gl.link_program(id);
            if !gl.get_program_link_status(id) {
                return Err(format!(
                    "No se pudieron enlazar los ejes: {}",
                    gl.get_program_info_log(id)
                ));
            }
            gl.detach_shader(id, vertex);
            gl.detach_shader(id, fragment);
            gl.delete_shader(vertex);
            gl.delete_shader(fragment);
            Ok(Self {
                id,
                u_mvp: gl.get_uniform_location(id, "u_mvp"),
            })
        }
    }
}

struct GpuMalla {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    ebo_lineas: glow::Buffer,
    num_indices: i32,
    num_lineas: i32,
}

impl GpuMalla {
    fn crear(gl: &glow::Context, malla: &MallaCruda) -> Result<Self, String> {
        unsafe {
            let vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vao));

            let vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&malla.vertices),
                glow::STATIC_DRAW,
            );
            let paso = (8 * std::mem::size_of::<f32>()) as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, paso, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, paso, 12);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, paso, 24);

            let ebo = gl.create_buffer()?;
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            gl.buffer_data_u8_slice(
                glow::ELEMENT_ARRAY_BUFFER,
                bytemuck::cast_slice(&malla.indices),
                glow::STATIC_DRAW,
            );

            let ebo_lineas = gl.create_buffer()?;
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo_lineas));
            gl.buffer_data_u8_slice(
                glow::ELEMENT_ARRAY_BUFFER,
                bytemuck::cast_slice(&malla.lineas),
                glow::STATIC_DRAW,
            );

            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, None);

            Ok(Self {
                vao,
                vbo,
                ebo,
                ebo_lineas,
                num_indices: malla.indices.len() as i32,
                num_lineas: malla.lineas.len() as i32,
            })
        }
    }

    fn destruir(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_vertex_array(self.vao);
            gl.delete_buffer(self.vbo);
            gl.delete_buffer(self.ebo);
            gl.delete_buffer(self.ebo_lineas);
        }
    }
}

struct GpuTextura {
    id: glow::Texture,
    lado: i32,
}

impl GpuTextura {
    fn crear(gl: &glow::Context, pixeles: &[u8], lado: usize) -> Result<Self, String> {
        unsafe {
            let id = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(id));
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::NEAREST as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::NEAREST as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            let datos = voltear_vertical(pixeles, lado);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                lado as i32,
                lado as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                Some(&datos),
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
            Ok(Self {
                id,
                lado: lado as i32,
            })
        }
    }

    fn actualizar(&self, gl: &glow::Context, pixeles: &[u8], lado: usize) {
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.id));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            let datos = voltear_vertical(pixeles, lado);
            gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                0,
                self.lado,
                self.lado,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(&datos),
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }

    fn destruir(&self, gl: &glow::Context) {
        unsafe { gl.delete_texture(self.id) }
    }
}

struct GpuForma {
    mallas: Vec<GpuMalla>,
    texturas: Vec<GpuTextura>,
    revision: u64,
    descartar_caras: bool,
}

impl GpuForma {
    fn destruir(&self, gl: &glow::Context) {
        for malla in &self.mallas {
            malla.destruir(gl);
        }
        for textura in &self.texturas {
            textura.destruir(gl);
        }
    }
}

/// Datos de una forma que el dibujo necesita y que no viven en la GPU.
///
/// Se calculan al sincronizar, para que el callback de pintado (que corre más
/// tarde y no puede tomar prestado el estado de la aplicación) solo tenga que
/// leer este plan.
struct PlanForma {
    /// Grupo × forma, sin la transformación de toda la escena.
    modelo: Matrix4<f32>,
    /// Centro en el espacio, para ordenar las formas transparentes.
    centro: Point3<f32>,
    params: ParametrosMaterial,
    oculta: bool,
    transparente: bool,
    activa: bool,
    cara_sel: usize,
}

/// Renderer de la escena. Se crea una sola vez con el contexto de eframe y se
/// reutiliza cada frame.
pub struct Renderer {
    programa: Programa,
    cielo: ProgramaCielo,
    vao_cielo: glow::VertexArray,
    ejes: ProgramaEjes,
    vao_ejes: glow::VertexArray,
    vbo_ejes: glow::Buffer,
    num_vertices_ejes: i32,
    /// Vértices dinámicos para dibujar el esqueleto encima de la escena.
    vao_huesos: glow::VertexArray,
    vbo_huesos: glow::Buffer,
    formas: Vec<GpuForma>,
    plan: Vec<PlanForma>,
    tex_size: usize,
}

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        let programa = Programa::crear(gl)?;
        let cielo = ProgramaCielo::crear(gl)?;
        let ejes = ProgramaEjes::crear(gl)?;
        let vao_cielo = unsafe { gl.create_vertex_array()? };
        let vertices = vertices_ejes();
        let num_vertices_ejes = (vertices.len() / 6) as i32;
        let (vao_ejes, vbo_ejes) = unsafe {
            let vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vao));
            let vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&vertices),
                glow::STATIC_DRAW,
            );
            let paso = (6 * std::mem::size_of::<f32>()) as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, paso, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, paso, 12);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            (vao, vbo)
        };
        // El esqueleto reutiliza el programa de color por vértice de los ejes,
        // pero con un búfer dinámico propio que se rellena en cada frame.
        let (vao_huesos, vbo_huesos) = unsafe {
            let vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vao));
            let vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let paso = (6 * std::mem::size_of::<f32>()) as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, paso, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, paso, 12);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            (vao, vbo)
        };
        Ok(Self {
            programa,
            cielo,
            vao_cielo,
            ejes,
            vao_ejes,
            vbo_ejes,
            num_vertices_ejes,
            vao_huesos,
            vbo_huesos,
            formas: Vec::new(),
            plan: Vec::new(),
            tex_size: 0,
        })
    }

    /// Reconstruye mallas y texturas si hace falta y actualiza el plan de
    /// dibujo. `reconstruir` lo pone la app cuando cambió la geometría
    /// (`shape_dirty`); además se reconstruye solo si cambió el número de
    /// formas o la resolución de textura.
    pub fn sincronizar(
        &mut self,
        gl: &glow::Context,
        escena: Escena<'_>,
        reconstruir: bool,
    ) -> Result<(), String> {
        let hace_falta = reconstruir
            || self.tex_size != escena.tex_size
            || self.formas.len() != escena.formas.len();
        if hace_falta {
            self.reconstruir(gl, escena)?;
        } else {
            for (i, forma) in escena.formas.iter().enumerate() {
                let gpu = &mut self.formas[i];
                if gpu.revision == forma.revision || forma.pixeles.is_empty() {
                    continue;
                }
                for (j, textura) in gpu.texturas.iter().enumerate() {
                    let idx = j.min(forma.pixeles.len() - 1);
                    textura.actualizar(gl, &forma.pixeles[idx], escena.tex_size);
                }
                gpu.revision = forma.revision;
            }
        }
        self.actualizar_plan(escena);
        Ok(())
    }

    /// Recalcula transformaciones, materiales y orden de dibujo sin tocar la GPU.
    fn actualizar_plan(&mut self, escena: Escena<'_>) {
        self.plan.clear();
        self.plan.reserve(escena.formas.len());
        // La deformación rígida se calcula una vez por fotograma. Un rig
        // normal tiene pocos huesos, así que sale más barato esto que
        // guardar matrices entre fotogramas y acordarse de invalidarlas.
        let deformaciones = escena.rig.map(deformaciones_rigidas).unwrap_or_default();
        for (i, forma) in escena.formas.iter().enumerate() {
            let modelo = matriz_forma_poseida(forma, escena.grupos, &deformaciones);
            let params = parametros(forma.material, forma.transparencia);
            self.plan.push(PlanForma {
                modelo,
                centro: modelo.transform_point(&Point3::origin()),
                params,
                oculta: forma.oculta,
                transparente: params.alfa < 0.999,
                activa: i == escena.activa,
                cara_sel: forma.cara_sel,
            });
        }
    }

    fn reconstruir(&mut self, gl: &glow::Context, escena: Escena<'_>) -> Result<(), String> {
        self.limpiar_formas(gl);
        self.tex_size = escena.tex_size;

        for forma in escena.formas {
            if forma.pixeles.is_empty() {
                self.formas.push(GpuForma {
                    mallas: Vec::new(),
                    texturas: Vec::new(),
                    revision: forma.revision,
                    descartar_caras: false,
                });
                continue;
            }

            let crudas: Vec<MallaCruda> = match forma.tipo {
                FormaTipo::Cubo | FormaTipo::Cuboide | FormaTipo::PirCuadrada => forma
                    .shape_faces
                    .iter()
                    .filter_map(|cara| MallaCruda::desde_cara(&forma.shape_vertices, cara))
                    .collect(),
                _ => mallas_forma(forma)
                    .map(|mallas| mallas.iter().map(MallaCruda::desde_datos).collect())
                    .unwrap_or_default(),
            };

            let mut mallas = Vec::with_capacity(crudas.len());
            for cruda in &crudas {
                mallas.push(GpuMalla::crear(gl, cruda)?);
            }

            let mut texturas = Vec::with_capacity(mallas.len());
            for j in 0..mallas.len() {
                let idx = j.min(forma.pixeles.len() - 1);
                texturas.push(GpuTextura::crear(gl, &forma.pixeles[idx], escena.tex_size)?);
            }

            self.formas.push(GpuForma {
                mallas,
                texturas,
                revision: forma.revision,
                descartar_caras: forma.tipo == FormaTipo::Plano || forma.poligono_plano(),
            });
        }
        Ok(())
    }

    fn limpiar_formas(&mut self, gl: &glow::Context) {
        for forma in self.formas.drain(..) {
            forma.destruir(gl);
        }
    }

    /// Libera los recursos de la GPU. eframe llama a esto al cerrar la app,
    /// cuando todavía existe el contexto OpenGL.
    pub fn destruir(&mut self, gl: &glow::Context) {
        self.limpiar_formas(gl);
        unsafe {
            gl.delete_vertex_array(self.vao_cielo);
            gl.delete_program(self.programa.id);
            gl.delete_program(self.cielo.id);
            gl.delete_vertex_array(self.vao_ejes);
            gl.delete_buffer(self.vbo_ejes);
            gl.delete_vertex_array(self.vao_huesos);
            gl.delete_buffer(self.vbo_huesos);
            gl.delete_program(self.ejes.id);
        }
    }

    /// Dibuja la escena en el viewport actual. El rectángulo y el `glViewport`
    /// ya los preparó egui antes de llamar al callback.
    pub fn dibujar(
        &self,
        gl: &glow::Context,
        ancho_px: i32,
        alto_px: i32,
        camara: &CamaraOrbital,
        raiz: &RaizEscena,
    ) {
        let aspecto = ancho_px as f32 / alto_px.max(1) as f32;
        let vista = camara.vista();
        let proyeccion = camara.proyeccion(aspecto);
        let ojo = camara.ojo();
        let raiz_matriz = raiz.matriz();

        unsafe {
            // Fondo: limpia el viewport y pinta el degradado.
            //
            // La máscara de profundidad afecta a `glClear`: si está apagada,
            // el buffer de profundidad no se limpia y, a partir del segundo
            // fotograma, la prueba LESS descarta todas las formas. Por eso se
            // limpia con la máscara encendida y solo después se apaga para
            // pintar el cielo.
            gl.disable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.clear_color(0.91, 0.94, 0.98, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.depth_mask(false);

            gl.use_program(Some(self.cielo.id));
            gl.bind_vertex_array(Some(self.vao_cielo));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);

            // Ejes del origen, fijos en el mundo (no les afecta la
            // transformación de la escena). Van con prueba de profundidad
            // para que las formas los tapen cuando están delante.
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.depth_func(glow::LESS);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.use_program(Some(self.ejes.id));
            gl.bind_vertex_array(Some(self.vao_ejes));
            let mvp_ejes = proyeccion * vista;
            gl.uniform_matrix_4_f32_slice(self.ejes.u_mvp.as_ref(), false, mvp_ejes.as_slice());
            gl.line_width(2.0);
            gl.draw_arrays(glow::LINES, 0, self.num_vertices_ejes);
            gl.line_width(1.0);

            // Preparar el dibujo de formas.
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.depth_func(glow::LESS);
            gl.enable(glow::CULL_FACE);
            gl.cull_face(glow::BACK);
            gl.front_face(glow::CCW);
            gl.use_program(Some(self.programa.id));
            gl.active_texture(glow::TEXTURE0);
            gl.uniform_1_i32(self.programa.u_tex.as_ref(), 0);
            gl.uniform_3_f32_slice(self.programa.u_camara.as_ref(), &[ojo.x, ojo.y, ojo.z]);
        }

        // Primero las formas opacas: escriben profundidad y tapan lo que está
        // detrás. Después las transparentes, de atrás hacia delante y sin
        // escribir profundidad, para que se mezclen bien entre ellas y no se
        // tapen unas a otras.
        let (opacas, transparentes) = separar_para_dibujo(&self.plan, &ojo, &raiz_matriz);

        for &i in &opacas {
            self.dibujar_forma(gl, i, &vista, &proyeccion, &raiz_matriz);
        }
        unsafe {
            gl.depth_mask(false);
        }
        for &i in &transparentes {
            self.dibujar_forma(gl, i, &vista, &proyeccion, &raiz_matriz);
        }

        unsafe {
            gl.bind_vertex_array(None);
            gl.use_program(None);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.depth_mask(true);
        }
    }

    /// Dibuja segmentos de línea en coordenadas del mundo, **encima** de las
    /// formas (sin prueba de profundidad).
    ///
    /// Lo usa el animador para mostrar el esqueleto: así los huesos no quedan
    /// escondidos dentro de la malla mientras se editan. Cada segmento es
    /// `[x0, y0, z0, x1, y1, z1]` y comparte el `color` indicado.
    pub fn dibujar_segmentos(
        &self,
        gl: &glow::Context,
        vista_px: [i32; 2],
        camara: &CamaraOrbital,
        raiz: &RaizEscena,
        segmentos: &[[f32; 6]],
        color: [f32; 3],
    ) {
        let [ancho_px, alto_px] = vista_px;
        if segmentos.is_empty() || ancho_px <= 0 || alto_px <= 0 {
            return;
        }
        let aspecto = ancho_px as f32 / alto_px.max(1) as f32;
        let vista = camara.vista();
        let proyeccion = camara.proyeccion(aspecto);
        let mvp = proyeccion * vista * raiz.matriz();

        let mut vertices = Vec::with_capacity(segmentos.len() * 2 * 6);
        for s in segmentos {
            for extremo in 0..2 {
                let base = extremo * 3;
                vertices.extend_from_slice(&[s[base], s[base + 1], s[base + 2]]);
                vertices.extend_from_slice(&color);
            }
        }

        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo_huesos));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck::cast_slice(&vertices),
                glow::DYNAMIC_DRAW,
            );
            gl.use_program(Some(self.ejes.id));
            gl.bind_vertex_array(Some(self.vao_huesos));
            gl.uniform_matrix_4_f32_slice(self.ejes.u_mvp.as_ref(), false, mvp.as_slice());
            gl.disable(glow::DEPTH_TEST);
            gl.depth_mask(false);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.line_width(3.0);
            gl.draw_arrays(glow::LINES, 0, (vertices.len() / 6) as i32);
            gl.line_width(1.0);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.use_program(None);
            gl.depth_mask(true);
        }
    }

    fn dibujar_forma(
        &self,
        gl: &glow::Context,
        indice: usize,
        vista: &Matrix4<f32>,
        proyeccion: &Matrix4<f32>,
        raiz: &Matrix4<f32>,
    ) {
        let gpu = match self.formas.get(indice) {
            Some(g) => g,
            None => return,
        };
        let plan = match self.plan.get(indice) {
            Some(p) => p,
            None => return,
        };
        if gpu.mallas.is_empty() {
            return;
        }

        let modelo = raiz * plan.modelo;
        let mvp = proyeccion * vista * modelo;
        let normal = normal_de(&modelo);
        let params = plan.params;
        let activa = plan.activa;
        let color_borde = if activa {
            [0.0, 0.85, 0.90]
        } else {
            [0.0, 0.0, 0.0]
        };
        let color_cara = [1.0, 1.0, 1.0];

        unsafe {
            gl.use_program(Some(self.programa.id));
            gl.bind_vertex_array(Some(gpu.mallas[0].vao));
            gl.uniform_matrix_4_f32_slice(self.programa.u_mvp.as_ref(), false, mvp.as_slice());
            gl.uniform_matrix_4_f32_slice(self.programa.u_model.as_ref(), false, modelo.as_slice());
            gl.uniform_matrix_3_f32_slice(
                self.programa.u_normal_mat.as_ref(),
                false,
                normal.as_slice(),
            );
            gl.uniform_1_f32(self.programa.u_spec.as_ref(), params.especular);
            gl.uniform_1_f32(self.programa.u_shine.as_ref(), params.brillo);
            gl.uniform_1_f32(self.programa.u_mirror.as_ref(), params.espejo);
            gl.uniform_1_f32(self.programa.u_alpha.as_ref(), params.alfa);

            if plan.transparente {
                gl.enable(glow::BLEND);
                gl.blend_func_separate(
                    glow::SRC_ALPHA,
                    glow::ONE_MINUS_SRC_ALPHA,
                    glow::ONE,
                    glow::ONE_MINUS_SRC_ALPHA,
                );
            } else {
                gl.disable(glow::BLEND);
            }

            for (j, malla) in gpu.mallas.iter().enumerate() {
                let textura = &gpu.texturas[j.min(gpu.texturas.len() - 1)];
                gl.bind_vertex_array(Some(malla.vao));
                gl.bind_texture(glow::TEXTURE_2D, Some(textura.id));
                gl.uniform_1_i32(self.programa.u_lineas.as_ref(), 0);
                gl.uniform_3_f32_slice(self.programa.u_color.as_ref(), &[1.0, 1.0, 1.0]);

                if gpu.descartar_caras {
                    gl.disable(glow::CULL_FACE);
                } else {
                    gl.enable(glow::CULL_FACE);
                }
                gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(malla.ebo));
                gl.draw_elements(glow::TRIANGLES, malla.num_indices, glow::UNSIGNED_INT, 0);

                // Bordes de selección: cian en la forma activa, blanco en la
                // cara elegida y negro en las formas inactivas.
                let color = if activa && j == plan.cara_sel {
                    color_cara
                } else {
                    color_borde
                };
                gl.disable(glow::BLEND);
                gl.disable(glow::CULL_FACE);
                gl.uniform_1_i32(self.programa.u_lineas.as_ref(), 1);
                gl.uniform_3_f32_slice(self.programa.u_color.as_ref(), &color);
                gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(malla.ebo_lineas));
                gl.draw_elements(glow::LINES, malla.num_lineas, glow::UNSIGNED_INT, 0);
            }
        }
    }
}

/// Separa las formas que hay que dibujar en opacas y transparentes.
///
/// Las opacas pueden ir en cualquier orden (la prueba de profundidad decide
/// quién gana). Las transparentes se ordenan de la más lejana a la más cercana
/// a la cámara, porque el mezclado de colores depende del orden.
fn separar_para_dibujo(
    plan: &[PlanForma],
    ojo: &Point3<f32>,
    raiz: &Matrix4<f32>,
) -> (Vec<usize>, Vec<usize>) {
    let mut opacas = Vec::new();
    let mut transparentes = Vec::new();
    for (i, forma) in plan.iter().enumerate() {
        if forma.oculta {
            continue;
        }
        if forma.transparente {
            transparentes.push(i);
        } else {
            opacas.push(i);
        }
    }
    transparentes.sort_by(|&a, &b| {
        let centro_a = raiz.transform_point(&plan[a].centro);
        let centro_b = raiz.transform_point(&plan[b].centro);
        let da = (centro_a - ojo).norm_squared();
        let db = (centro_b - ojo).norm_squared();
        db.total_cmp(&da)
    });
    (opacas, transparentes)
}

/// Calcula los segmentos visibles del esqueleto en coordenadas del mundo.
///
/// Cada hueso se dibuja desde su cabeza hasta su cola. La cabeza es la
/// transformación del hueso aplicada al origen; la cola avanza `largo` sobre
/// el eje Y local, que es la convención de Blender. La posición y la rotación
/// de un hueso son relativas a su padre, así que mover la raíz mueve todo el
/// esqueleto.
pub fn segmentos_rig(rig: &RigData) -> Vec<[f32; 6]> {
    let mut cache = std::collections::HashMap::new();
    let mut segmentos = Vec::with_capacity(rig.huesos.len());
    for hueso in &rig.huesos {
        let m = matriz_mundo(rig, hueso.id, &mut cache, &mut HashSet::new());
        let cabeza = m.transform_point(&Point3::origin());
        let cola = m.transform_point(&Point3::new(0.0, hueso.largo.max(0.0), 0.0));
        segmentos.push([cabeza.x, cabeza.y, cabeza.z, cola.x, cola.y, cola.z]);
    }
    segmentos
}

/// Matriz de un hueso en el espacio de escena (sin aplicar `RaizEscena`).
///
/// Un padre repetido o inexistente se trata como raíz para no colgarse.
fn matriz_mundo(
    rig: &RigData,
    id: IdHueso,
    cache: &mut std::collections::HashMap<IdHueso, Matrix4<f32>>,
    en_curso: &mut HashSet<IdHueso>,
) -> Matrix4<f32> {
    matriz_mundo_con(rig, id, false, cache, en_curso)
}

/// Igual que [`matriz_mundo`] pero con la pose de reposo (bind) de cada hueso.
///
/// Los huesos sin entrada de reposo usan su pose actual, así que no se
/// deforman. Las cachés de la pose actual y de la de reposo no se pueden
/// compartir: son matrices distintas para el mismo id.
fn matriz_mundo_reposo(
    rig: &RigData,
    id: IdHueso,
    cache: &mut std::collections::HashMap<IdHueso, Matrix4<f32>>,
    en_curso: &mut HashSet<IdHueso>,
) -> Matrix4<f32> {
    matriz_mundo_con(rig, id, true, cache, en_curso)
}

fn matriz_mundo_con(
    rig: &RigData,
    id: IdHueso,
    usar_reposo: bool,
    cache: &mut std::collections::HashMap<IdHueso, Matrix4<f32>>,
    en_curso: &mut HashSet<IdHueso>,
) -> Matrix4<f32> {
    if let Some(m) = cache.get(&id) {
        return *m;
    }
    let Some(hueso) = rig.hueso(id) else {
        return Matrix4::identity();
    };
    if !en_curso.insert(id) {
        return Matrix4::identity();
    }
    let base = match hueso.padre {
        Some(padre) if padre != id => matriz_mundo_con(rig, padre, usar_reposo, cache, en_curso),
        _ => Matrix4::identity(),
    };
    let (posicion, rotacion) = if usar_reposo {
        rig.reposo_de(id)
            .map(|r| (r.posicion, r.rotacion))
            .unwrap_or((hueso.posicion, hueso.rotacion))
    } else {
        (hueso.posicion, hueso.rotacion)
    };
    let local = matriz_de_transformacion(posicion, rotacion, [1.0; 3]);
    let resultado = base * local;
    en_curso.remove(&id);
    cache.insert(id, resultado);
    resultado
}

/// Deformación rígida que aplica un hueso a la forma o grupo que controla.
///
/// La matriz lleva del espacio de reposo (bind) al de la pose actual, así que
/// la pieza se mueve entera con el hueso, sin deformarse por vértice. Un hueso
/// quieto produce la identidad.
#[derive(Clone, Copy, Debug)]
pub struct DeformacionElemento {
    /// Forma o grupo controlado por el hueso.
    pub elemento: IdElemento,
    /// Matriz que hay que aplicar delante de la transformación de la pieza.
    pub matriz: Matrix4<f32>,
}

/// Calcula la deformación rígida de cada hueso que controla una pieza.
///
/// Solo aparecen los huesos con `elemento`; los estructurales (y el corazón
/// sin pieza) no deforman nada por sí mismos, aunque su movimiento se nota en
/// los hijos porque entra en sus matrices de mundo.
pub fn deformaciones_rigidas(rig: &RigData) -> Vec<DeformacionElemento> {
    let mut cache_actual = std::collections::HashMap::new();
    let mut cache_reposo = std::collections::HashMap::new();
    let mut deformaciones = Vec::new();
    for hueso in &rig.huesos {
        let Some(elemento) = hueso.elemento else {
            continue;
        };
        let actual = matriz_mundo(rig, hueso.id, &mut cache_actual, &mut HashSet::new());
        let reposo = matriz_mundo_reposo(rig, hueso.id, &mut cache_reposo, &mut HashSet::new());
        let Some(inversa) = reposo.try_inverse() else {
            continue;
        };
        deformaciones.push(DeformacionElemento {
            elemento,
            matriz: actual * inversa,
        });
    }
    deformaciones
}

/// Calcula la pose de reposo que deja un hueso justo donde está ahora.
///
/// Se usa al crear un hueso colgando de un padre que ya está posado: la
/// posición local actual se mide contra la pose **actual** del padre, pero el
/// reposo tiene que medirse contra su pose **de reposo**. Sin este ajuste,
/// «Volver al reposo» movería el hueso nuevo a otro sitio.
pub fn reposo_desde_actual(rig: &RigData, id: IdHueso) -> Option<ReposoHueso> {
    let hueso = rig.hueso(id)?;
    let actual = matriz_mundo(
        rig,
        id,
        &mut std::collections::HashMap::new(),
        &mut HashSet::new(),
    );
    let base = match hueso.padre {
        Some(padre) if padre != id => matriz_mundo_reposo(
            rig,
            padre,
            &mut std::collections::HashMap::new(),
            &mut HashSet::new(),
        ),
        _ => Matrix4::identity(),
    };
    let local = base.try_inverse()? * actual;
    let posicion = local.column(3);
    let giro = Rotation3::from_matrix_unchecked(local.fixed_slice::<3, 3>(0, 0).into_owned());
    let rotacion = UnitQuaternion::from_rotation_matrix(&giro).euler_angles();
    let valores = [
        posicion.x, posicion.y, posicion.z, rotacion.0, rotacion.1, rotacion.2,
    ];
    if !valores.iter().all(|v| v.is_finite()) {
        return None;
    }
    Some(ReposoHueso {
        id,
        posicion: [posicion.x, posicion.y, posicion.z],
        rotacion: [rotacion.0, rotacion.1, rotacion.2],
    })
}

/// Matriz de modelo de una forma con la deformación rígida del rig aplicada.
///
/// Un hueso puede controlar la forma directamente o su grupo. El hueso de la
/// forma manda, así que una pieza nunca se deforma dos veces. Sin hueso no hay
/// deformación: la forma se queda donde está guardada.
pub fn matriz_forma_poseida(
    forma: &FormaData,
    grupos: &[GrupoData],
    deformaciones: &[DeformacionElemento],
) -> Matrix4<f32> {
    let buscar = |elemento: IdElemento| {
        deformaciones
            .iter()
            .find(|d| d.elemento == elemento)
            .map(|d| d.matriz)
    };
    let matriz_forma = matriz_de_transformacion(forma.posicion, forma.rotacion, [1.0; 3]);
    let grupo = forma.grupo.and_then(|g| grupos.get(g));
    let matriz_grupo = grupo
        .map(|g| matriz_de_transformacion(g.posicion, g.rotacion, g.escala))
        .unwrap_or_else(Matrix4::identity);
    let deformacion = buscar(forma.id)
        .or_else(|| grupo.and_then(|g| buscar(g.id)))
        .unwrap_or_else(Matrix4::identity);
    deformacion * matriz_grupo * matriz_forma
}

/// Rotación mínima que lleva el eje Y local a `direccion` (unitaria).
///
/// Si la dirección es exactamente la opuesta (-Y), cualquier giro de 180°
/// sirve; se elige uno sobre X para que arrastrar la punta nunca falle.
fn rotacion_desde_y(direccion: &Vector3<f32>) -> UnitQuaternion<f32> {
    UnitQuaternion::rotation_between(&Vector3::y(), direccion).unwrap_or_else(|| {
        UnitQuaternion::from_axis_angle(&Vector3::x_axis(), std::f32::consts::PI)
    })
}

/// Crea los datos de un hueso que va de `desde` a `hasta`, colgando de `padre`.
///
/// Los dos puntos están en el espacio de escena. La posición y la rotación
/// salen relativas al padre, así que el hueso se mueve con él. `id` queda a 0:
/// quien lo inserte debe pedir uno nuevo a `RigData::nuevo_id`.
pub fn hueso_entre(
    rig: &RigData,
    padre: IdHueso,
    desde: [f32; 3],
    hasta: [f32; 3],
    nombre: String,
) -> Option<HuesoData> {
    rig.hueso(padre)?;
    let desde = Point3::new(desde[0], desde[1], desde[2]);
    let hasta = Point3::new(hasta[0], hasta[1], hasta[2]);
    let largo = (hasta - desde).norm();
    if largo < 1e-5 {
        return None;
    }
    let matriz_padre = matriz_mundo(
        rig,
        padre,
        &mut std::collections::HashMap::new(),
        &mut HashSet::new(),
    );
    let inversa = matriz_padre.try_inverse()?;
    let local_desde = inversa.transform_point(&desde);
    let local_hasta = inversa.transform_point(&hasta);
    let direccion = (local_hasta - local_desde).normalize();
    let rotacion = rotacion_desde_y(&direccion).euler_angles();
    Some(HuesoData {
        id: 0,
        nombre,
        padre: Some(padre),
        elemento: None,
        posicion: [local_desde.x, local_desde.y, local_desde.z],
        rotacion: [rotacion.0, rotacion.1, rotacion.2],
        largo,
    })
}

/// Devuelve la cabeza de un hueso en coordenadas de escena.
pub fn cabeza_hueso(rig: &RigData, id: IdHueso) -> Option<[f32; 3]> {
    rig.hueso(id)?;
    let m = matriz_mundo(
        rig,
        id,
        &mut std::collections::HashMap::new(),
        &mut HashSet::new(),
    );
    let p = m.transform_point(&Point3::origin());
    Some([p.x, p.y, p.z])
}

/// Mueve la cabeza del hueso `id` al punto `destino` del espacio de escena.
///
/// La posición se guarda relativa al padre, así que el hueso y sus hijos se
/// mueven juntos y el padre se queda quieto. Devuelve `false` si el hueso no
/// existe o si su padre no se puede invertir.
pub fn mover_hueso(rig: &mut RigData, id: IdHueso, destino: [f32; 3]) -> bool {
    let Some(hueso) = rig.hueso(id) else {
        return false;
    };
    let inversa = match hueso.padre {
        Some(padre) if padre != id => {
            let m = matriz_mundo(
                rig,
                padre,
                &mut std::collections::HashMap::new(),
                &mut HashSet::new(),
            );
            match m.try_inverse() {
                Some(inversa) => inversa,
                None => return false,
            }
        }
        _ => Matrix4::identity(),
    };
    let local = inversa.transform_point(&Point3::new(destino[0], destino[1], destino[2]));
    if !local.x.is_finite() || !local.y.is_finite() || !local.z.is_finite() {
        return false;
    }
    if let Some(hueso) = rig.hueso_mut(id) {
        hueso.posicion = [local.x, local.y, local.z];
        true
    } else {
        false
    }
}

/// Devuelve la cola de un hueso en coordenadas de escena.
pub fn cola_hueso(rig: &RigData, id: IdHueso) -> Option<[f32; 3]> {
    let hueso = rig.hueso(id)?;
    let m = matriz_mundo(
        rig,
        id,
        &mut std::collections::HashMap::new(),
        &mut HashSet::new(),
    );
    let p = m.transform_point(&Point3::new(0.0, hueso.largo.max(0.0), 0.0));
    Some([p.x, p.y, p.z])
}

/// Orienta el hueso `id` para que su cola llegue al punto `destino` del
/// espacio de escena.
///
/// La cabeza no se mueve. La nueva rotación y el nuevo largo se guardan
/// respecto al padre, así que los hijos giran con el hueso. Devuelve `false`
/// si el hueso no existe, si el destino coincide con la cabeza o si el padre
/// no se puede invertir.
pub fn orientar_hueso(rig: &mut RigData, id: IdHueso, destino: [f32; 3]) -> bool {
    let Some(hueso) = rig.hueso(id) else {
        return false;
    };
    let posicion = hueso.posicion;
    let inversa = match hueso.padre {
        Some(padre) if padre != id => {
            let m = matriz_mundo(
                rig,
                padre,
                &mut std::collections::HashMap::new(),
                &mut HashSet::new(),
            );
            match m.try_inverse() {
                Some(inversa) => inversa,
                None => return false,
            }
        }
        _ => Matrix4::identity(),
    };
    let local = inversa.transform_point(&Point3::new(destino[0], destino[1], destino[2]));
    let direccion = Vector3::new(
        local.x - posicion[0],
        local.y - posicion[1],
        local.z - posicion[2],
    );
    let largo = direccion.norm();
    if !largo.is_finite() || largo < 1e-4 {
        return false;
    }
    let rotacion = rotacion_desde_y(&direccion.normalize()).euler_angles();
    if let Some(hueso) = rig.hueso_mut(id) {
        hueso.rotacion = [rotacion.0, rotacion.1, rotacion.2];
        hueso.largo = largo;
        true
    } else {
        false
    }
}

/// Proyecta un punto del espacio de escena a coordenadas normalizadas (-1..1).
///
/// Devuelve `None` si el punto queda detrás de la cámara o fuera del volumen
/// visible. La app convierte el resultado a píxeles o puntos de egui.
pub fn proyectar_ndc(
    camara: &CamaraOrbital,
    aspecto: f32,
    raiz: &RaizEscena,
    punto: [f32; 3],
) -> Option<[f32; 2]> {
    let mvp = camara.proyeccion(aspecto) * camara.vista() * raiz.matriz();
    let clip = mvp * Vector4::new(punto[0], punto[1], punto[2], 1.0);
    if clip.w <= 1e-6 {
        return None;
    }
    let z = clip.z / clip.w;
    if !(-1.0..=1.0).contains(&z) {
        return None;
    }
    let ndc = [clip.x / clip.w, clip.y / clip.w];
    if ndc[0].is_finite() && ndc[1].is_finite() {
        Some(ndc)
    } else {
        None
    }
}

/// Punto del espacio de escena bajo `ndc`, sobre el plano que pasa por
/// `punto_plano` y mira de frente a la cámara.
///
/// Sirve para crear huesos y arrastrar el corazón «en la pantalla»: lo que se
/// mueve el ratón es lo que se mueve el punto, sin cambiar de profundidad.
pub fn punto_en_plano_camara(
    camara: &CamaraOrbital,
    aspecto: f32,
    raiz: &RaizEscena,
    ndc: [f32; 2],
    punto_plano: [f32; 3],
) -> Option<[f32; 3]> {
    let mvp = camara.proyeccion(aspecto) * camara.vista() * raiz.matriz();
    let inversa = mvp.try_inverse()?;
    let desproyectar = |x: f32, y: f32, z: f32| -> Option<Point3<f32>> {
        let v = inversa * Vector4::new(x, y, z, 1.0);
        if v.w.abs() < 1e-9 {
            return None;
        }
        Some(Point3::new(v.x / v.w, v.y / v.w, v.z / v.w))
    };
    let cerca = desproyectar(ndc[0], ndc[1], -1.0)?;
    let lejos = desproyectar(ndc[0], ndc[1], 1.0)?;
    let direccion = (lejos - cerca).normalize();
    // La dirección de la vista en el espacio de escena es la normal del plano.
    let centro_cerca = desproyectar(0.0, 0.0, -1.0)?;
    let centro_lejos = desproyectar(0.0, 0.0, 1.0)?;
    let normal = (centro_lejos - centro_cerca).normalize();
    let plano = Point3::new(punto_plano[0], punto_plano[1], punto_plano[2]);
    let denominador = normal.dot(&direccion);
    if denominador.abs() < 1e-6 {
        return None;
    }
    let t = normal.dot(&(plano - cerca)) / denominador;
    if !t.is_finite() || t <= 0.0 {
        return None;
    }
    let p = cerca + direccion * t;
    Some([p.x, p.y, p.z])
}

fn matriz_de_transformacion(
    posicion: [f32; 3],
    rotacion: [f32; 3],
    escala: [f32; 3],
) -> Matrix4<f32> {
    let traslacion = Translation3::new(posicion[0], posicion[1], posicion[2]).to_homogeneous();
    let rotacion =
        UnitQuaternion::from_euler_angles(rotacion[0], rotacion[1], rotacion[2]).to_homogeneous();
    let escala = Matrix4::from_diagonal(&Vector4::new(escala[0], escala[1], escala[2], 1.0));
    traslacion * rotacion * escala
}

fn normal_de(modelo: &Matrix4<f32>) -> Matrix3<f32> {
    modelo
        .fixed_slice::<3, 3>(0, 0)
        .into_owned()
        .try_inverse()
        .unwrap_or_else(Matrix3::identity)
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_camara_orbital_esta_a_la_distancia_indicada() {
        let camara = CamaraOrbital::default();
        let ojo = camara.ojo();
        assert!(((ojo - camara.objetivo).norm() - camara.distancia).abs() < 1e-4);
        assert!(camara.vista().iter().all(|v| v.is_finite()));
        assert!(camara.proyeccion(1.7).iter().all(|v| v.is_finite()));
    }

    #[test]
    fn acercar_y_alejar_respetan_los_limites() {
        let mut camara = CamaraOrbital::default();
        camara.acercar(10_000.0);
        assert!(camara.distancia >= 0.15);
        camara.acercar(-10_000.0);
        assert!(camara.distancia <= 200.0);
    }

    #[test]
    fn una_cara_cuadrada_no_dibuja_la_diagonal() {
        let verts = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        let malla = MallaCruda::desde_cara(&verts, &[0, 1, 2, 3]).unwrap();
        assert_eq!(malla.indices, vec![0, 1, 2, 0, 2, 3]);
        assert_eq!(malla.lineas, vec![0, 1, 1, 2, 2, 3, 3, 0]);
        assert!(!malla.lineas.windows(2).any(|p| p == [0, 2] || p == [2, 0]));
    }

    #[test]
    fn los_vertices_van_intercalados_posicion_normal_uv() {
        let datos = MallaDatos {
            pos: vec![[0.0, 1.0, 2.0], [3.0, 4.0, 5.0], [6.0, 7.0, 8.0]],
            normals: vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            uvs: vec![[0.25, 0.5], [0.5, 0.75], [1.0, 1.0]],
            indices: vec![0, 1, 2],
        };
        let malla = MallaCruda::desde_datos(&datos);
        assert_eq!(malla.vertices.len(), 3 * 8);
        assert_eq!(
            &malla.vertices[0..8],
            &[0.0, 1.0, 2.0, 1.0, 0.0, 0.0, 0.25, 0.5]
        );
        assert_eq!(
            &malla.vertices[8..16],
            &[3.0, 4.0, 5.0, 0.0, 1.0, 0.0, 0.5, 0.75]
        );
        // Un triángulo tiene tres aristas.
        assert_eq!(malla.lineas, vec![0, 1, 1, 2, 2, 0]);
    }

    #[test]
    fn voltear_vertical_cambia_el_orden_de_las_filas() {
        let pixeles = vec![
            1, 1, 1, 255, 2, 2, 2, 255, // fila de arriba
            3, 3, 3, 255, 4, 4, 4, 255, // fila de abajo
        ];
        let volteada = voltear_vertical(&pixeles, 2);
        assert_eq!(
            volteada,
            vec![3, 3, 3, 255, 4, 4, 4, 255, 1, 1, 1, 255, 2, 2, 2, 255]
        );
    }

    #[test]
    fn los_ejes_van_del_lado_negativo_al_positivo_con_su_color() {
        let v = vertices_ejes();
        assert_eq!(v.len(), 3 * 2 * 6);
        // X: de -LARGO a +LARGO, en rojo.
        assert_eq!(&v[0..6], &[-LARGO_EJES, 0.0, 0.0, 0.92, 0.18, 0.20]);
        assert_eq!(&v[6..12], &[LARGO_EJES, 0.0, 0.0, 0.92, 0.18, 0.20]);
        // Y: verde.
        assert_eq!(&v[12..18], &[0.0, -LARGO_EJES, 0.0, 0.16, 0.80, 0.28]);
        assert_eq!(&v[18..24], &[0.0, LARGO_EJES, 0.0, 0.16, 0.80, 0.28]);
        // Z: azul.
        assert_eq!(&v[24..30], &[0.0, 0.0, -LARGO_EJES, 0.20, 0.45, 0.95]);
        assert_eq!(&v[30..36], &[0.0, 0.0, LARGO_EJES, 0.20, 0.45, 0.95]);
    }

    #[test]
    fn las_transparentes_se_dibujan_despues_y_de_lejos_a_cerca() {
        use simplified_core::MaterialTipo;

        fn plan_forma(centro: [f32; 3], transparencia: f32, oculta: bool) -> PlanForma {
            PlanForma {
                modelo: Matrix4::identity(),
                centro: Point3::new(centro[0], centro[1], centro[2]),
                params: parametros(MaterialTipo::Plastico, transparencia),
                oculta,
                transparente: transparencia > 0.0,
                activa: false,
                cara_sel: 0,
            }
        }

        let plan = vec![
            plan_forma([0.0, 0.0, 5.0], 0.0, false),  // opaca
            plan_forma([0.0, 0.0, 1.0], 0.5, false),  // transparente intermedia
            plan_forma([0.0, 0.0, 10.0], 0.5, false), // transparente cercana
            plan_forma([0.0, 0.0, 0.0], 0.5, false),  // transparente lejana
            plan_forma([0.0, 0.0, 15.0], 0.5, true),  // oculta: no se dibuja
        ];
        let ojo = Point3::new(0.0, 0.0, 20.0);
        let (opacas, transparentes) = separar_para_dibujo(&plan, &ojo, &Matrix4::identity());

        assert_eq!(opacas, vec![0]);
        // La cámara está en z=20: primero la más lejana (z=0), después z=1
        // y por último la más cercana (z=10).
        assert_eq!(transparentes, vec![3, 1, 2]);
    }

    #[test]
    fn los_huesos_se_dibujan_desde_la_cabeza_hasta_la_cola() {
        use simplified_core::{HuesoData, RigData};

        let rig = RigData {
            huesos: vec![
                HuesoData {
                    id: 1,
                    nombre: "Raíz".into(),
                    padre: None,
                    elemento: None,
                    posicion: [0.0, 0.0, 0.0],
                    rotacion: [0.0, 0.0, 0.0],
                    largo: 1.0,
                },
                HuesoData {
                    id: 2,
                    nombre: "Hijo".into(),
                    padre: Some(1),
                    elemento: Some(10),
                    posicion: [1.0, 2.0, 3.0],
                    rotacion: [0.0, 0.0, 0.0],
                    largo: 0.5,
                },
            ],
            siguiente_id: 3,
            reposo: Vec::new(),
        };

        let segmentos = segmentos_rig(&rig);
        assert_eq!(segmentos.len(), 2);
        // Raíz: del origen a 1 unidad sobre Y.
        assert_eq!(segmentos[0], [0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        // Hijo: su posición es relativa al padre, que está en el origen.
        assert_eq!(segmentos[1], [1.0, 2.0, 3.0, 1.0, 2.5, 3.0]);
    }

    fn cerca(a: Point3<f32>, b: [f32; 3]) -> bool {
        (a.x - b[0]).abs() < 1e-5 && (a.y - b[1]).abs() < 1e-5 && (a.z - b[2]).abs() < 1e-5
    }

    #[test]
    fn un_hueso_quieto_no_deforma_la_pieza() {
        use simplified_core::{HuesoData, ReposoHueso};

        let rig = RigData {
            huesos: vec![HuesoData {
                id: 1,
                elemento: Some(10),
                posicion: [2.0, 0.0, 0.0],
                ..Default::default()
            }],
            siguiente_id: 2,
            reposo: vec![ReposoHueso {
                id: 1,
                posicion: [2.0, 0.0, 0.0],
                rotacion: [0.0; 3],
            }],
        };
        let deformaciones = deformaciones_rigidas(&rig);
        assert_eq!(deformaciones.len(), 1);
        assert_eq!(deformaciones[0].elemento, 10);
        let punto = deformaciones[0]
            .matriz
            .transform_point(&Point3::new(5.0, 6.0, 7.0));
        assert!(
            cerca(punto, [5.0, 6.0, 7.0]),
            "la matriz debe ser la identidad"
        );
    }

    #[test]
    fn mover_un_hueso_desplaza_su_pieza() {
        use simplified_core::{HuesoData, ReposoHueso};

        let rig = RigData {
            huesos: vec![HuesoData {
                id: 1,
                elemento: Some(10),
                posicion: [0.0; 3],
                ..Default::default()
            }],
            siguiente_id: 2,
            reposo: vec![ReposoHueso {
                id: 1,
                posicion: [0.0; 3],
                rotacion: [0.0; 3],
            }],
        };
        let mut rig = rig;
        rig.huesos[0].posicion = [3.0, 0.0, -1.0];

        let deformaciones = deformaciones_rigidas(&rig);
        let punto = deformaciones[0].matriz.transform_point(&Point3::origin());
        assert!(cerca(punto, [3.0, 0.0, -1.0]), "la pieza sigue al hueso");
    }

    #[test]
    fn la_deformacion_de_un_hijo_incluye_el_movimiento_del_padre() {
        use simplified_core::{HuesoData, ReposoHueso};

        let mut rig = RigData {
            huesos: vec![
                HuesoData {
                    id: 1,
                    padre: None,
                    elemento: None,
                    ..Default::default()
                },
                HuesoData {
                    id: 2,
                    padre: Some(1),
                    elemento: Some(20),
                    posicion: [1.0, 0.0, 0.0],
                    ..Default::default()
                },
            ],
            siguiente_id: 3,
            reposo: vec![
                ReposoHueso {
                    id: 1,
                    posicion: [0.0; 3],
                    rotacion: [0.0; 3],
                },
                ReposoHueso {
                    id: 2,
                    posicion: [1.0, 0.0, 0.0],
                    rotacion: [0.0; 3],
                },
            ],
        };
        // La raíz se mueve; el hijo no ha cambiado respecto a su padre.
        rig.huesos[0].posicion = [0.0, 0.0, 5.0];

        let deformaciones = deformaciones_rigidas(&rig);
        assert_eq!(deformaciones.len(), 1, "solo el hijo controla una pieza");
        let punto = deformaciones[0]
            .matriz
            .transform_point(&Point3::new(1.0, 0.0, 0.0));
        assert!(
            cerca(punto, [1.0, 0.0, 5.0]),
            "el hijo hereda el movimiento"
        );
    }

    #[test]
    fn una_forma_en_un_grupo_se_mueve_con_el_hueso_del_grupo() {
        use simplified_core::{FormaData, FormaTipo, GrupoData};

        let grupo = GrupoData {
            id: 10,
            posicion: [0.0, 1.0, 0.0],
            ..Default::default()
        };
        let mut forma = FormaData::new(FormaTipo::Cubo, 8, "Dentro".into());
        forma.id = 11;
        forma.grupo = Some(0);
        forma.posicion = [1.0, 0.0, 0.0];

        let deformaciones = vec![DeformacionElemento {
            elemento: 10,
            matriz: Matrix4::new_translation(&Vector3::new(0.0, 0.0, 2.0)),
        }];
        let modelo = matriz_forma_poseida(&forma, &[grupo], &deformaciones);
        let origen = modelo.transform_point(&Point3::origin());
        assert!(cerca(origen, [1.0, 1.0, 2.0]));
    }

    #[test]
    fn el_reposo_de_un_hueso_creado_sobre_un_padre_posado_lo_deja_quieto() {
        use simplified_core::{HuesoData, ReposoHueso};

        let mut rig = RigData {
            huesos: vec![
                HuesoData {
                    id: 1,
                    padre: None,
                    ..Default::default()
                },
                HuesoData {
                    id: 2,
                    padre: Some(1),
                    posicion: [0.0, 1.0, 0.0],
                    ..Default::default()
                },
            ],
            siguiente_id: 3,
            reposo: vec![
                ReposoHueso {
                    id: 1,
                    posicion: [0.0; 3],
                    rotacion: [0.0; 3],
                },
                ReposoHueso {
                    id: 2,
                    posicion: [0.0, 1.0, 0.0],
                    rotacion: [0.0; 3],
                },
            ],
        };
        // La raíz se mueve 5 en Y. El hueso nuevo sale de la punta del hijo,
        // que ahora está en y=6, y llega a y=7.
        rig.huesos[0].posicion = [0.0, 5.0, 0.0];
        let mut nuevo = hueso_entre(&rig, 2, [0.0, 6.0, 0.0], [0.0, 7.0, 0.0], "Nuevo".into())
            .expect("el hueso debería crearse");
        nuevo.id = rig.nuevo_id();
        let id = nuevo.id;
        rig.huesos.push(nuevo);
        rig.reposo
            .push(reposo_desde_actual(&rig, id).expect("reposo del hueso nuevo"));

        // Al volver al reposo la raíz sube al origen, pero el hueso nuevo se
        // queda donde se dibujó (y=6), no encima del padre.
        assert!(rig.volver_al_reposo());
        let cabeza = cabeza_hueso(&rig, id).expect("cabeza del hueso nuevo");
        assert!(
            (cabeza[1] - 6.0).abs() < 1e-4,
            "la cabeza quedó en {cabeza:?}"
        );
    }

    #[test]
    fn el_hueso_de_la_forma_manda_sobre_el_del_grupo() {
        use simplified_core::{FormaData, FormaTipo, GrupoData};

        let grupo = GrupoData {
            id: 10,
            posicion: [0.0, 1.0, 0.0],
            ..Default::default()
        };
        let mut forma = FormaData::new(FormaTipo::Cubo, 8, "Dentro".into());
        forma.id = 11;
        forma.grupo = Some(0);
        forma.posicion = [1.0, 0.0, 0.0];

        let deformaciones = vec![
            DeformacionElemento {
                elemento: 10,
                matriz: Matrix4::new_translation(&Vector3::new(0.0, 0.0, 2.0)),
            },
            DeformacionElemento {
                elemento: 11,
                matriz: Matrix4::new_translation(&Vector3::new(0.0, 5.0, 0.0)),
            },
        ];
        let modelo = matriz_forma_poseida(&forma, &[grupo], &deformaciones);
        let origen = modelo.transform_point(&Point3::origin());
        // Se aplica solo el hueso de la forma, no los dos.
        assert!(cerca(origen, [1.0, 6.0, 0.0]));
    }

    #[test]
    fn la_raiz_escala_y_rota_sin_perder_la_traslacion() {
        let mut raiz = RaizEscena::default();
        raiz.mover(Vector3::new(1.0, 2.0, 3.0));
        raiz.escalar(2.0);
        raiz.rotar(0.0, std::f32::consts::FRAC_PI_2, 0.0);
        let m = raiz.matriz();
        let origen = m.transform_point(&Point3::origin());
        assert!((origen.x - 1.0).abs() < 1e-5);
        assert!((origen.y - 2.0).abs() < 1e-5);
        assert!((origen.z - 3.0).abs() < 1e-5);
        let x = m.transform_point(&Point3::new(1.0, 0.0, 0.0));
        // Rotar 90° sobre Y convierte +X en -Z (y la escala 2 duplica).
        assert!((x.x - 1.0).abs() < 1e-5);
        assert!((x.z - (3.0 - 2.0)).abs() < 1e-5);
    }

    fn corazon_de_prueba() -> RigData {
        use simplified_core::HuesoData;
        RigData {
            huesos: vec![HuesoData {
                id: 1,
                nombre: "Corazón".into(),
                padre: None,
                elemento: None,
                posicion: [0.0; 3],
                rotacion: [0.0; 3],
                largo: 0.0,
            }],
            siguiente_id: 2,
            reposo: Vec::new(),
        }
    }

    #[test]
    fn el_hueso_creado_entre_dos_puntos_llega_al_destino() {
        let mut rig = corazon_de_prueba();
        let mut hueso = hueso_entre(&rig, 1, [0.0, 0.0, 0.0], [0.0, 2.0, 0.0], "Hueso 1".into())
            .expect("el hueso debería crearse");
        hueso.id = rig.nuevo_id();
        rig.huesos.push(hueso);

        let s = segmentos_rig(&rig);
        assert!((s[1][3] - 0.0).abs() < 1e-5);
        assert!((s[1][4] - 2.0).abs() < 1e-5);
        assert!((s[1][5] - 0.0).abs() < 1e-5);
    }

    #[test]
    fn mover_el_corazon_mueve_hijos_y_nietos() {
        let mut rig = corazon_de_prueba();

        let mut hijo =
            hueso_entre(&rig, 1, [0.0, 0.0, 0.0], [0.0, 2.0, 0.0], "Hijo".into()).expect("hijo");
        hijo.id = rig.nuevo_id();
        let hijo_id = hijo.id;
        rig.huesos.push(hijo);

        let mut nieto = hueso_entre(
            &rig,
            hijo_id,
            [0.0, 2.0, 0.0],
            [2.0, 2.0, 0.0],
            "Nieto".into(),
        )
        .expect("nieto");
        nieto.id = rig.nuevo_id();
        rig.huesos.push(nieto);

        rig.huesos[0].posicion = [10.0, 0.0, 0.0];
        let s = segmentos_rig(&rig);

        // El hijo empieza donde estaba el corazón y conserva su forma.
        assert!((s[1][0] - 10.0).abs() < 1e-4);
        assert!((s[1][3] - 10.0).abs() < 1e-4);
        assert!((s[1][4] - 2.0).abs() < 1e-4);
        // El nieto también se desplaza con el corazón.
        assert!((s[2][0] - 10.0).abs() < 1e-4);
        assert!((s[2][3] - 12.0).abs() < 1e-4);
        assert!((s[2][4] - 2.0).abs() < 1e-4);
    }

    #[test]
    fn mover_un_hijo_a_un_punto_del_mundo_deja_al_padre_quieto() {
        let mut rig = corazon_de_prueba();
        let mut hijo =
            hueso_entre(&rig, 1, [0.0, 0.0, 0.0], [0.0, 2.0, 0.0], "Hijo".into()).expect("hijo");
        hijo.id = rig.nuevo_id();
        let hijo_id = hijo.id;
        rig.huesos.push(hijo);

        assert!(mover_hueso(&mut rig, hijo_id, [1.0, 1.0, 0.0]));

        let s = segmentos_rig(&rig);
        // El corazón no se ha movido…
        assert!(s[0][0].abs() < 1e-5);
        assert!(s[0][1].abs() < 1e-5);
        assert!(s[0][2].abs() < 1e-5);
        // …y el hijo empieza en el punto indicado.
        assert!((s[1][0] - 1.0).abs() < 1e-4);
        assert!((s[1][1] - 1.0).abs() < 1e-4);
        assert!((s[1][2] - 0.0).abs() < 1e-4);
    }

    #[test]
    fn orientar_el_hueso_lleva_la_cola_al_destino() {
        let mut rig = corazon_de_prueba();
        let mut hijo =
            hueso_entre(&rig, 1, [0.0, 0.0, 0.0], [0.0, 2.0, 0.0], "Hijo".into()).expect("hijo");
        hijo.id = rig.nuevo_id();
        let hijo_id = hijo.id;
        rig.huesos.push(hijo);

        assert!(orientar_hueso(&mut rig, hijo_id, [2.0, 0.0, 0.0]));

        let s = segmentos_rig(&rig);
        // La cabeza sigue en el origen y la cola llega al destino.
        assert!(s[1][0].abs() < 1e-4);
        assert!(s[1][1].abs() < 1e-4);
        assert!((s[1][3] - 2.0).abs() < 1e-4);
        assert!((s[1][4] - 0.0).abs() < 1e-4);
        assert!((s[1][5] - 0.0).abs() < 1e-4);
    }

    #[test]
    fn orientar_un_hueso_hijo_respeta_la_rotacion_del_padre() {
        let mut rig = corazon_de_prueba();
        // El corazón gira 90° sobre Z: su +Y local pasa a apuntar a -X.
        rig.huesos[0].rotacion = [0.0, 0.0, std::f32::consts::FRAC_PI_2];
        let mut hijo =
            hueso_entre(&rig, 1, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], "Hijo".into()).expect("hijo");
        hijo.id = rig.nuevo_id();
        let hijo_id = hijo.id;
        rig.huesos.push(hijo);

        assert!(orientar_hueso(&mut rig, hijo_id, [-3.0, 0.0, 0.0]));

        let s = segmentos_rig(&rig);
        assert!((s[1][3] + 3.0).abs() < 1e-4);
        assert!((s[1][4] - 0.0).abs() < 1e-4);
    }

    #[test]
    fn orientar_un_hueso_hacia_abajo_tambien_funciona() {
        let mut rig = corazon_de_prueba();
        let mut hijo =
            hueso_entre(&rig, 1, [0.0, 0.0, 0.0], [0.0, 2.0, 0.0], "Hijo".into()).expect("hijo");
        hijo.id = rig.nuevo_id();
        let hijo_id = hijo.id;
        rig.huesos.push(hijo);

        assert!(orientar_hueso(&mut rig, hijo_id, [0.0, -2.0, 0.0]));

        let s = segmentos_rig(&rig);
        assert!((s[1][3] - 0.0).abs() < 1e-4);
        assert!((s[1][4] + 2.0).abs() < 1e-4);
        assert!((s[1][5] - 0.0).abs() < 1e-4);
    }

    #[test]
    fn el_centro_de_la_pantalla_es_el_objetivo_de_la_camara() {
        let camara = CamaraOrbital::default();
        let raiz = RaizEscena::default();
        let aspecto = 16.0 / 9.0;
        let ndc = proyectar_ndc(&camara, aspecto, &raiz, [0.0, 0.0, 0.0]).expect("proyectar");
        assert!(ndc[0].abs() < 1e-3);
        assert!(ndc[1].abs() < 1e-3);

        let punto = punto_en_plano_camara(&camara, aspecto, &raiz, [0.0, 0.0], [0.0, 0.0, 0.0])
            .expect("plano");
        assert!(punto[0].abs() < 1e-3);
        assert!(punto[1].abs() < 1e-3);
        assert!(punto[2].abs() < 1e-3);
    }

    #[test]
    fn proyectar_y_desproyectar_el_mismo_punto_da_lo_mismo() {
        let camara = CamaraOrbital::default();
        let raiz = RaizEscena::default();
        let aspecto = 16.0 / 9.0;
        let ndc = [0.3, -0.2];
        let punto = punto_en_plano_camara(&camara, aspecto, &raiz, ndc, [0.0; 3]).expect("punto");
        let vuelta = proyectar_ndc(&camara, aspecto, &raiz, punto).expect("proyectar");
        assert!((vuelta[0] - ndc[0]).abs() < 1e-3);
        assert!((vuelta[1] - ndc[1]).abs() < 1e-3);
    }
}
