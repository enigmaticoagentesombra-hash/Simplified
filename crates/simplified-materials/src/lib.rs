//! Materiales de Simplified para el visor 3D (kiss3d).
//!
//! Reimplementa el render de `ObjectMaterial` de kiss3d con un fragment
//! shader propio que añade especular, brillo y un reflejo "falso" de cielo
//! (fresnel). Cada tipo de material (`Plastico`, `Metal`, `Mate`, `Espejo`)
//! tiene su combinación de parámetros y la transparencia se controla con el
//! uniform `u_alpha`.
//!
//! Este crate sí depende de kiss3d (habla con la tarjeta gráfica), pero no de
//! la interfaz ni del formato `.glb`.

use ka::{Isometry3, Matrix3, Matrix4, Point2, Point3, Vector3};
use kiss3d::camera::Camera;
use kiss3d::context::Context;
use kiss3d::light::Light;
use kiss3d::nalgebra as ka;
use kiss3d::resource::vertex_index::VERTEX_INDEX_TYPE;
use kiss3d::resource::{Effect, Material, Mesh, ShaderAttribute, ShaderUniform};
use kiss3d::scene::{InstancesBuffer, ObjectData};
use simplified_core::MaterialTipo;
use std::cell::RefCell;
use std::rc::Rc;

const PBR_VERTEX_SRC: &str = r###"#version 100
attribute vec3 position;
attribute vec2 tex_coord;
attribute vec3 normal;
attribute vec3 inst_tra;
attribute vec4 inst_color;
attribute vec3 inst_def_0;
attribute vec3 inst_def_1;
attribute vec3 inst_def_2;
uniform mat3 ntransform, scale;
uniform mat4 proj, view, transform;
uniform vec3 light_position;
varying vec3 local_light_position;
varying vec2 tex_coord_v;
varying vec3 normalInterp;
varying vec3 vertPos;
varying vec4 vertColor;
void main(){
    mat3 deformation = mat3(inst_def_0, inst_def_1, inst_def_2);
    vec4 pt = vec4(inst_tra, 0.0) + transform * vec4(deformation * scale * position, 1.0);
    gl_Position = proj * view * pt;
    vec4 vertPos4 = view * pt;
    vertPos = vec3(vertPos4) / vertPos4.w;
    normalInterp = mat3(view) * ntransform * normal;
    tex_coord_v = tex_coord;
    local_light_position = (view * vec4(light_position, 1.0)).xyz;
    vertColor = inst_color;
}
"###;

const PBR_FRAGMENT_SRC: &str = r###"#version 100
#ifdef GL_FRAGMENT_PRECISION_HIGH
   precision highp float;
#else
   precision mediump float;
#endif
varying vec3 local_light_position;
varying vec2 tex_coord_v;
varying vec3 normalInterp;
varying vec3 vertPos;
varying vec4 vertColor;
uniform vec3 color;
uniform sampler2D tex;
uniform float u_spec;
uniform float u_shine;
uniform float u_mirror;
uniform float u_alpha;
void main() {
  vec3 normal = normalize(normalInterp);
  vec3 lightDir = normalize(local_light_position - vertPos);
  float lambert = clamp(dot(lightDir, normal), 0.0, 1.0);
  vec3 viewDir = normalize(-vertPos);
  float ndv = clamp(dot(viewDir, normal), 0.0, 1.0);
  float specular = 0.0;
  if(lambert > 0.0) {
    vec3 halfDir = normalize(lightDir + viewDir);
    specular = pow(max(dot(halfDir, normal), 0.0), u_shine);
  }
  vec3 skyA = vec3(0.05, 0.06, 0.09);
  vec3 skyB = vec3(0.66, 0.75, 0.95);
  vec3 sky = mix(skyA, skyB, clamp(normal.y * 0.5 + 0.5, 0.0, 1.0));
  float fresnel = pow(1.0 - ndv, 3.0) * u_mirror;
  vec3 baseColor = vertColor.rgb * color;
  vec3 albedo = texture2D(tex, tex_coord_v).rgb;
  vec3 lit = albedo * baseColor * (0.45 + 0.95 * lambert);
  vec3 col = mix(lit, sky, fresnel);
  col += vec3(u_spec) * specular;
  gl_FragColor = vec4(col, u_alpha);
}
"###;

struct Matpbr {
    effect: Effect,
    pos: ShaderAttribute<Point3<f32>>,
    normal: ShaderAttribute<Vector3<f32>>,
    tex_coord: ShaderAttribute<Point2<f32>>,
    inst_tra: ShaderAttribute<Point3<f32>>,
    inst_color: ShaderAttribute<[f32; 4]>,
    inst_def0: ShaderAttribute<Vector3<f32>>,
    inst_def1: ShaderAttribute<Vector3<f32>>,
    inst_def2: ShaderAttribute<Vector3<f32>>,
    light: ShaderUniform<Point3<f32>>,
    color: ShaderUniform<Point3<f32>>,
    transform: ShaderUniform<Matrix4<f32>>,
    scale: ShaderUniform<Matrix3<f32>>,
    ntransform: ShaderUniform<Matrix3<f32>>,
    proj: ShaderUniform<Matrix4<f32>>,
    view: ShaderUniform<Matrix4<f32>>,
    u_spec: ShaderUniform<f32>,
    u_shine: ShaderUniform<f32>,
    u_mirror: ShaderUniform<f32>,
    u_alpha: ShaderUniform<f32>,
    spec: f32,
    shine: f32,
    mirror: f32,
    alpha: f32,
}

impl Matpbr {
    fn new(spec: f32, shine: f32, mirror: f32, alpha: f32) -> Option<Matpbr> {
        let mut effect = Effect::new_from_str(PBR_VERTEX_SRC, PBR_FRAGMENT_SRC);
        effect.use_program();
        Some(Matpbr {
            pos: effect.get_attrib("position")?,
            normal: effect.get_attrib("normal")?,
            tex_coord: effect.get_attrib("tex_coord")?,
            inst_tra: effect.get_attrib("inst_tra")?,
            inst_color: effect.get_attrib("inst_color")?,
            inst_def0: effect.get_attrib("inst_def_0")?,
            inst_def1: effect.get_attrib("inst_def_1")?,
            inst_def2: effect.get_attrib("inst_def_2")?,
            light: effect.get_uniform("light_position")?,
            color: effect.get_uniform("color")?,
            transform: effect.get_uniform("transform")?,
            scale: effect.get_uniform("scale")?,
            ntransform: effect.get_uniform("ntransform")?,
            proj: effect.get_uniform("proj")?,
            view: effect.get_uniform("view")?,
            u_spec: effect.get_uniform("u_spec")?,
            u_shine: effect.get_uniform("u_shine")?,
            u_mirror: effect.get_uniform("u_mirror")?,
            u_alpha: effect.get_uniform("u_alpha")?,
            spec,
            shine,
            mirror,
            alpha,
            effect,
        })
    }

    fn activate(&mut self) {
        self.effect.use_program();
        self.pos.enable();
        self.normal.enable();
        self.tex_coord.enable();
        self.inst_tra.enable();
        self.inst_color.enable();
        self.inst_def0.enable();
        self.inst_def1.enable();
        self.inst_def2.enable();
    }

    fn deactivate(&mut self) {
        self.pos.disable();
        self.normal.disable();
        self.tex_coord.disable();
        self.inst_tra.disable();
        self.inst_color.disable();
        self.inst_def0.disable();
        self.inst_def1.disable();
        self.inst_def2.disable();
    }
}

impl Material for Matpbr {
    fn render(
        &mut self,
        pass: usize,
        transform: &Isometry3<f32>,
        scale: &Vector3<f32>,
        camera: &mut dyn Camera,
        light: &Light,
        data: &ObjectData,
        instances: &mut InstancesBuffer,
        mesh: &mut Mesh,
    ) {
        let context = Context::get();
        self.activate();
        camera.upload(pass, &mut self.proj, &mut self.view);
        let pos = match *light {
            Light::Absolute(ref p) => *p,
            Light::StickToCamera => camera.eye(),
        };
        self.light.upload(&pos);
        let ftransform = transform.to_homogeneous();
        let fntransform = transform.rotation.to_rotation_matrix().into_inner();
        let fscale = Matrix3::from_diagonal(&Vector3::new(scale.x, scale.y, scale.z));
        let instance_count = instances.len() as i32;
        {
            self.transform.upload(&ftransform);
            self.ntransform.upload(&fntransform);
            self.scale.upload(&fscale);
            mesh.bind(&mut self.pos, &mut self.normal, &mut self.tex_coord);
            self.inst_tra.bind(&mut instances.positions);
            kiss3d::verify!(context.vertex_attrib_divisor(self.inst_tra.id(), 1));
            self.inst_color.bind(&mut instances.colors);
            kiss3d::verify!(context.vertex_attrib_divisor(self.inst_color.id(), 1));
            self.inst_def0
                .bind_sub_buffer(&mut instances.deformations, 2, 0);
            kiss3d::verify!(context.vertex_attrib_divisor(self.inst_def0.id(), 1));
            self.inst_def1
                .bind_sub_buffer(&mut instances.deformations, 2, 1);
            kiss3d::verify!(context.vertex_attrib_divisor(self.inst_def1.id(), 1));
            self.inst_def2
                .bind_sub_buffer(&mut instances.deformations, 2, 2);
            kiss3d::verify!(context.vertex_attrib_divisor(self.inst_def2.id(), 1));

            self.u_spec.upload(&self.spec);
            self.u_shine.upload(&self.shine);
            self.u_mirror.upload(&self.mirror);
            self.u_alpha.upload(&self.alpha);
            let transparente = self.alpha < 0.999;
            if transparente {
                kiss3d::verify!(context.enable(Context::BLEND));
                kiss3d::verify!(context.blend_func_separate(
                    Context::SRC_ALPHA,
                    Context::ONE_MINUS_SRC_ALPHA,
                    Context::SRC_ALPHA,
                    Context::ONE_MINUS_SRC_ALPHA,
                ));
            }

            kiss3d::verify!(context.active_texture(Context::TEXTURE0));
            kiss3d::verify!(context.bind_texture(Context::TEXTURE_2D, Some(&**data.texture())));

            if data.surface_rendering_active() {
                self.color.upload(data.color());
                if data.backface_culling_enabled() {
                    kiss3d::verify!(context.enable(Context::CULL_FACE));
                } else {
                    kiss3d::verify!(context.disable(Context::CULL_FACE));
                }
                let _ =
                    kiss3d::verify!(context.polygon_mode(Context::FRONT_AND_BACK, Context::FILL));
                kiss3d::verify!(context.draw_elements_instanced(
                    Context::TRIANGLES,
                    mesh.num_pts() as i32,
                    VERTEX_INDEX_TYPE,
                    0,
                    instance_count
                ));
            }
            if transparente {
                kiss3d::verify!(context.disable(Context::BLEND));
                self.u_alpha.upload(&1.0);
            }

            if data.lines_width() != 0.0 {
                self.color
                    .upload(data.lines_color().unwrap_or(data.color()));
                kiss3d::verify!(context.disable(Context::CULL_FACE));
                kiss3d::ignore!(context.line_width(data.lines_width()));
                if kiss3d::verify!(context.polygon_mode(Context::FRONT_AND_BACK, Context::LINE)) {
                    kiss3d::verify!(context.draw_elements_instanced(
                        Context::TRIANGLES,
                        mesh.num_pts() as i32,
                        VERTEX_INDEX_TYPE,
                        0,
                        instance_count
                    ));
                } else {
                    mesh.bind_edges();
                    kiss3d::verify!(context.draw_elements_instanced(
                        Context::LINES,
                        mesh.num_pts() as i32 * 2,
                        VERTEX_INDEX_TYPE,
                        0,
                        instance_count
                    ));
                }
                context.line_width(1.0);
            }

            if data.points_size() != 0.0 {
                self.color.upload(data.color());
                kiss3d::verify!(context.disable(Context::CULL_FACE));
                context.point_size(data.points_size());
                if kiss3d::verify!(context.polygon_mode(Context::FRONT_AND_BACK, Context::POINT)) {
                    kiss3d::verify!(context.draw_elements_instanced(
                        Context::TRIANGLES,
                        mesh.num_pts() as i32,
                        VERTEX_INDEX_TYPE,
                        0,
                        instance_count
                    ));
                } else {
                    kiss3d::verify!(context.draw_elements_instanced(
                        Context::POINTS,
                        mesh.num_pts() as i32,
                        VERTEX_INDEX_TYPE,
                        0,
                        instance_count
                    ));
                }
                context.point_size(1.0);
            }
        }
        kiss3d::verify!(context.vertex_attrib_divisor(self.inst_tra.id(), 0));
        kiss3d::verify!(context.vertex_attrib_divisor(self.inst_color.id(), 0));
        kiss3d::verify!(context.vertex_attrib_divisor(self.inst_def0.id(), 0));
        kiss3d::verify!(context.vertex_attrib_divisor(self.inst_def1.id(), 0));
        kiss3d::verify!(context.vertex_attrib_divisor(self.inst_def2.id(), 0));
        mesh.unbind();
        self.deactivate();
    }
}

pub fn material_pbr(
    tipo: MaterialTipo,
    transparencia: f32,
) -> Option<Rc<RefCell<Box<dyn Material + 'static>>>> {
    let (spec, shine, mirror) = match tipo {
        MaterialTipo::Plastico => (0.35, 24.0, 0.08),
        MaterialTipo::Metal => (0.42, 90.0, 0.5),
        MaterialTipo::Mate => (0.04, 2.0, 0.0),
        MaterialTipo::Espejo => (0.35, 300.0, 0.85),
    };
    let alpha = (1.0 - transparencia).clamp(0.15, 1.0);
    Some(Rc::new(RefCell::new(Box::new(Matpbr::new(
        spec, shine, mirror, alpha,
    )?))))
}
