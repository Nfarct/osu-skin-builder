//! Чистый аналитический OpenGL 2D SDF-шейдер слайдеров (`sdSegment`) через `eframe::egui_glow::CallbackFn`.
//!
//! Без offscreen FBO, без `gl_FragDepth` и без дискретных кружков — только
//! один quad по bounding box слайдера и точное расстояние до ломаной линии пути.
//! Даёт идеально ровные края, гладкий градиент тела и отсутствие наложений
//! прозрачности на изгибах и самопересечениях на любом GPU (включая слабые/старые).

use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use eframe::{
    egui::{self, Color32, PaintCallback, Pos2, Rect},
    egui_glow::{self, glow},
};
use glow::HasContext;

const MAX_POINTS: usize = 64;

pub struct SliderDrawSpec {
    pub clip_rect: Rect,
    pub points: Vec<Pos2>,
    pub radius_px: f32,
    pub border: Color32,
    pub track: Color32,
    pub alpha: f32,
}

static GL_RENDERER: OnceLock<Mutex<Option<SliderGlRenderer>>> = OnceLock::new();
/// Если шейдер не скомпилировался на текущем GPU, ставим флаг в `true`,
/// чтобы `preview.rs` честно откатывался на `paint_slider_ribbon` вместо пустоты.
static GL_FAILED: AtomicBool = AtomicBool::new(false);

pub fn paint_slider_gl(painter: &egui::Painter, spec: SliderDrawSpec) -> bool {
    if GL_FAILED.load(Ordering::Relaxed) {
        return false;
    }
    if spec.points.len() < 2 || spec.radius_px <= 1.0 || spec.alpha <= 0.005 {
        return false;
    }
    let rect = spec.clip_rect;
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return false;
    }
    let simplified = simplify_points(&spec.points, MAX_POINTS);
    if simplified.len() < 2 {
        return false;
    }
    let spec = Arc::new(SliderDrawSpec {
        clip_rect: rect,
        points: simplified,
        radius_px: spec.radius_px,
        border: spec.border,
        track: spec.track,
        alpha: spec.alpha,
    });
    let callback = PaintCallback {
        rect,
        callback: Arc::new(egui_glow::CallbackFn::new(move |info, glow_painter| {
            if GL_FAILED.load(Ordering::Relaxed) {
                return;
            }
            let gl = glow_painter.gl();
            let guard = GL_RENDERER.get_or_init(|| Mutex::new(None));
            let Ok(mut slot) = guard.lock() else {
                GL_FAILED.store(true, Ordering::Relaxed);
                return;
            };
            let renderer = slot.get_or_insert_with(|| SliderGlRenderer::new(gl));
            if !renderer.ready {
                GL_FAILED.store(true, Ordering::Relaxed);
                return;
            }
            renderer.draw(gl, &info, &spec);
        })),
    };
    painter.add(callback);
    true
}

/// Упрощает полилинию до `max_points` точек методом Дугласа–Пекера с учётом
/// кривизны: сохраняет начало, конец и острые углы / red anchor-точки.
fn simplify_points(points: &[Pos2], max_points: usize) -> Vec<Pos2> {
    if points.len() <= max_points {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;

    // Сначала помечаем острые изломы (red anchors / резкие повороты > ~25°).
    for i in 1..points.len() - 1 {
        let a = points[i] - points[i - 1];
        let b = points[i + 1] - points[i];
        let la = a.length();
        let lb = b.length();
        if la > 0.25 && lb > 0.25 {
            let cos_angle = (a.dot(b) / (la * lb)).clamp(-1.0, 1.0);
            if cos_angle < 0.90 {
                keep[i] = true;
            }
        }
    }

    // Если после сохранения углов точек меньше `max_points`, добираем самые значимые
    // по перпендикулярному отклонению (жадный Douglas–Peucker по сегментам).
    let mut kept_count = keep.iter().filter(|&&k| k).count();
    while kept_count < max_points {
        let mut best_idx = None;
        let mut best_dist_sq = 0.25_f32; // минимум 0.5 px отклонения
        let mut seg_start = 0;
        for i in 1..points.len() {
            if keep[i] {
                for j in (seg_start + 1)..i {
                    let d2 = point_segment_dist_sq(points[j], points[seg_start], points[i]);
                    if d2 > best_dist_sq {
                        best_dist_sq = d2;
                        best_idx = Some(j);
                    }
                }
                seg_start = i;
            }
        }
        let Some(idx) = best_idx else {
            break;
        };
        keep[idx] = true;
        kept_count += 1;
    }

    let mut out: Vec<Pos2> = points
        .iter()
        .enumerate()
        .filter_map(|(i, &p)| keep[i].then_some(p))
        .collect();
    if out.len() > max_points {
        // Если острых углов оказалось больше `max_points`, равномерно прореживаем,
        // гарантированно сохраняя начало и конец.
        let last = out.len() - 1;
        out = (0..max_points)
            .map(|i| out[((i as f32 / (max_points - 1) as f32) * last as f32).round() as usize])
            .collect();
    }
    out
}

fn point_segment_dist_sq(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq <= 1e-6 {
        return p.distance_sq(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = a + ab * t;
    p.distance_sq(proj)
}

struct UniformLocations {
    count: Option<glow::UniformLocation>,
    points: Option<glow::UniformLocation>,
    radius_px: Option<glow::UniformLocation>,
    alpha: Option<glow::UniformLocation>,
    border: Option<glow::UniformLocation>,
    track: Option<glow::UniformLocation>,
}

struct SliderGlRenderer {
    ready: bool,
    program: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    vbo: Option<glow::Buffer>,
    uniforms: UniformLocations,
}

// `glow` handles are opaque GLuint/NonZeroU32 IDs on desktop targets; access is
// serialized behind `Mutex` and executed on the GL render thread.
unsafe impl Send for SliderGlRenderer {}

impl SliderGlRenderer {
    fn new(gl: &glow::Context) -> Self {
        let mut this = Self {
            ready: false,
            program: None,
            vao: None,
            vbo: None,
            uniforms: UniformLocations {
                count: None,
                points: None,
                radius_px: None,
                alpha: None,
                border: None,
                track: None,
            },
        };
        unsafe {
            let Ok(program) = compile_program(gl, SLIDER_VERT, SLIDER_FRAG) else {
                return this;
            };
            let Ok(vao) = gl.create_vertex_array() else {
                gl.delete_program(program);
                return this;
            };
            let Ok(vbo) = gl.create_buffer() else {
                gl.delete_vertex_array(vao);
                gl.delete_program(program);
                return this;
            };
            // Кэшируем UniformLocation один раз при компиляции программы.
            this.uniforms = UniformLocations {
                count: gl.get_uniform_location(program, "u_count"),
                points: gl
                    .get_uniform_location(program, "u_points[0]")
                    .or_else(|| gl.get_uniform_location(program, "u_points")),
                radius_px: gl.get_uniform_location(program, "u_radius_px"),
                alpha: gl.get_uniform_location(program, "u_alpha"),
                border: gl.get_uniform_location(program, "u_border"),
                track: gl.get_uniform_location(program, "u_track"),
            };
            this.program = Some(program);
            this.vao = Some(vao);
            this.vbo = Some(vbo);
            this.ready = true;
        }
        this
    }

    fn draw(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, spec: &SliderDrawSpec) {
        if !self.ready {
            return;
        }
        let (Some(program), Some(vao), Some(vbo)) = (self.program, self.vao, self.vbo) else {
            return;
        };
        let vp = info.viewport_in_pixels();
        let width = vp.width_px as f32;
        let height = vp.height_px as f32;
        if width <= 1.0 || height <= 1.0 {
            return;
        }
        let ppp = info.pixels_per_point;
        let radius = (spec.radius_px * ppp).max(2.0);
        let pad = radius + 3.0;

        // Переводим точки в локальные пиксели `info.viewport` (левый-верхний угол, Y вниз).
        // `egui_glow` передаёт `viewport = callback.rect` в логических точках, поэтому
        // вычитаем `info.viewport.min.x / min.y`, а НЕ `vp.from_bottom_px`.
        let mut pts_flat = [0.0_f32; MAX_POINTS * 2];
        let count = spec.points.len().min(MAX_POINTS);
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for (i, pt) in spec.points.iter().take(count).enumerate() {
            let px = (pt.x - info.viewport.min.x) * ppp;
            let py = (pt.y - info.viewport.min.y) * ppp;
            pts_flat[i * 2] = px;
            pts_flat[i * 2 + 1] = py;
            min_x = min_x.min(px);
            max_x = max_x.max(px);
            min_y = min_y.min(py);
            max_y = max_y.max(py);
        }

        // Один bounding-box quad по слайдеру.
        let x0 = (min_x - pad).max(0.0);
        let y0 = (min_y - pad).max(0.0);
        let x1 = (max_x + pad).min(width);
        let y1 = (max_y + pad).min(height);
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        // NDC (-1..1), при этом в `a_px` передаём локальные пиксели (Y вниз).
        let ndc_x = |x: f32| (x / width) * 2.0 - 1.0;
        let ndc_y = |y: f32| 1.0 - (y / height) * 2.0;
        let vertices: [f32; 24] = [
            ndc_x(x0),
            ndc_y(y0),
            x0,
            y0,
            ndc_x(x1),
            ndc_y(y0),
            x1,
            y0,
            ndc_x(x1),
            ndc_y(y1),
            x1,
            y1,
            ndc_x(x0),
            ndc_y(y0),
            x0,
            y0,
            ndc_x(x1),
            ndc_y(y1),
            x1,
            y1,
            ndc_x(x0),
            ndc_y(y1),
            x0,
            y1,
        ];

        unsafe {
            let prev_prog = gl.get_parameter_i32(glow::CURRENT_PROGRAM);
            let prev_vao = gl.get_parameter_i32(glow::VERTEX_ARRAY_BINDING);
            let prev_blend = gl.is_enabled(glow::BLEND);
            let prev_blend_src_rgb = gl.get_parameter_i32(glow::BLEND_SRC_RGB);
            let prev_blend_dst_rgb = gl.get_parameter_i32(glow::BLEND_DST_RGB);
            let prev_blend_src_alpha = gl.get_parameter_i32(glow::BLEND_SRC_ALPHA);
            let prev_blend_dst_alpha = gl.get_parameter_i32(glow::BLEND_DST_ALPHA);
            let prev_depth = gl.is_enabled(glow::DEPTH_TEST);
            let prev_cull = gl.is_enabled(glow::CULL_FACE);

            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::BLEND);
            // Premultiplied alpha (соответствует шейдеру и egui_glow).
            gl.blend_func_separate(
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
            );

            gl.use_program(Some(program));
            if let Some(loc) = &self.uniforms.count {
                gl.uniform_1_i32(Some(loc), count as i32);
            }
            if let Some(loc) = &self.uniforms.points {
                gl.uniform_2_f32_slice(Some(loc), &pts_flat[..count * 2]);
            }
            if let Some(loc) = &self.uniforms.radius_px {
                gl.uniform_1_f32(Some(loc), radius);
            }
            if let Some(loc) = &self.uniforms.alpha {
                gl.uniform_1_f32(Some(loc), spec.alpha.clamp(0.0, 1.0));
            }
            if let Some(loc) = &self.uniforms.border {
                gl.uniform_3_f32(
                    Some(loc),
                    spec.border.r() as f32 / 255.0,
                    spec.border.g() as f32 / 255.0,
                    spec.border.b() as f32 / 255.0,
                );
            }
            if let Some(loc) = &self.uniforms.track {
                gl.uniform_3_f32(
                    Some(loc),
                    spec.track.r() as f32 / 255.0,
                    spec.track.g() as f32 / 255.0,
                    spec.track.b() as f32 / 255.0,
                );
            }

            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                bytemuck_slice(&vertices),
                glow::STREAM_DRAW,
            );
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 16, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, 16, 8);
            gl.draw_arrays(glow::TRIANGLES, 0, 6);

            // Полностью восстанавливаем состояние OpenGL для egui_glow.
            gl.bind_vertex_array(
                std::num::NonZeroU32::new(prev_vao as u32).map(glow::NativeVertexArray),
            );
            gl.use_program(std::num::NonZeroU32::new(prev_prog as u32).map(glow::NativeProgram));
            gl.blend_func_separate(
                prev_blend_src_rgb as u32,
                prev_blend_dst_rgb as u32,
                prev_blend_src_alpha as u32,
                prev_blend_dst_alpha as u32,
            );
            if !prev_blend {
                gl.disable(glow::BLEND);
            }
            if prev_depth {
                gl.enable(glow::DEPTH_TEST);
            }
            if prev_cull {
                gl.enable(glow::CULL_FACE);
            }
        }
    }
}

fn bytemuck_slice(data: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), std::mem::size_of_val(data)) }
}

unsafe fn compile_program(
    gl: &glow::Context,
    vert_src: &str,
    frag_src: &str,
) -> Result<glow::Program, String> {
    unsafe {
        let program = gl.create_program().map_err(|e| e.to_string())?;
        let vert = compile_shader(gl, glow::VERTEX_SHADER, vert_src)?;
        let frag = compile_shader(gl, glow::FRAGMENT_SHADER, frag_src)?;
        gl.attach_shader(program, vert);
        gl.attach_shader(program, frag);
        gl.bind_attrib_location(program, 0, "a_pos");
        gl.bind_attrib_location(program, 1, "a_px");
        gl.link_program(program);
        gl.delete_shader(vert);
        gl.delete_shader(frag);
        if !gl.get_program_link_status(program) {
            let log = gl.get_program_info_log(program);
            gl.delete_program(program);
            return Err(log);
        }
        Ok(program)
    }
}

unsafe fn compile_shader(gl: &glow::Context, kind: u32, src: &str) -> Result<glow::Shader, String> {
    unsafe {
        let shader = gl.create_shader(kind).map_err(|e| e.to_string())?;
        gl.shader_source(shader, src);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            let log = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            return Err(log);
        }
        Ok(shader)
    }
}

const SLIDER_VERT: &str = r#"#version 130
in vec2 a_pos;
in vec2 a_px;
out vec2 v_px;
void main() {
    gl_Position = vec4(a_pos, 0.0, 1.0);
    v_px = a_px;
}
"#;

const SLIDER_FRAG: &str = r#"#version 130
in vec2 v_px;
out vec4 frag_color;

uniform int u_count;
uniform vec2 u_points[64];
uniform float u_radius_px;
uniform float u_alpha;
uniform vec3 u_border;
uniform vec3 u_track;

float sd_segment(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a;
    vec2 ba = b - a;
    float denom = max(dot(ba, ba), 1e-6);
    float h = clamp(dot(pa, ba) / denom, 0.0, 1.0);
    return length(pa - ba * h);
}

void main() {
    float min_d = 1e9;
    for (int i = 0; i < 63; i++) {
        if (i + 1 >= u_count) break;
        min_d = min(min_d, sd_segment(v_px, u_points[i], u_points[i + 1]));
    }
    float dist = min_d / max(u_radius_px, 1.0);
    if (dist > 1.0) discard;

    float aa = clamp(1.25 / max(u_radius_px, 4.0), 0.008, 0.06);
    float border_thickness = max(0.115, 2.5 / max(u_radius_px, 4.0));
    float border_edge = 0.90;
    float body_edge = border_edge - border_thickness;

    float t = clamp(dist / max(body_edge, 0.05), 0.0, 1.0);
    vec3 body_rgb = u_track * mix(1.28, 0.78, t * t);
    float body_a = 180.0 / 255.0;

    // Смешиваем в premultiplied alpha, чтобы при переходе от светлого бортика
    // к тени (alpha -> 0) не возникала тёмная кайма от неверного взвешивания RGB.
    vec4 body_pm = vec4(body_rgb * body_a, body_a);
    vec4 border_pm = vec4(u_border * 0.96, 0.96);
    float shadow_a = (1.0 - smoothstep(border_edge, 1.0, dist)) * 0.42;
    vec4 shadow_pm = vec4(0.0, 0.0, 0.0, shadow_a);

    float to_border = smoothstep(body_edge - aa, body_edge + aa, dist);
    float to_shadow = smoothstep(border_edge - aa, border_edge + aa, dist);
    vec4 col = mix(body_pm, border_pm, to_border);
    col = mix(col, shadow_pm, to_shadow);

    frag_color = col * u_alpha;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplify_preserves_sharp_corner_and_endpoints() {
        let mut pts = Vec::new();
        for i in 0..=40 {
            pts.push(Pos2::new(i as f32 * 2.0, 0.0));
        }
        // Резкий угол (red anchor) на (80, 0) → вниз к (80, 80).
        for i in 1..=40 {
            pts.push(Pos2::new(80.0, i as f32 * 2.0));
        }
        let simplified = simplify_points(&pts, 16);
        assert_eq!(simplified.first().copied(), Some(Pos2::new(0.0, 0.0)));
        assert_eq!(simplified.last().copied(), Some(Pos2::new(80.0, 80.0)));
        assert!(
            simplified
                .iter()
                .any(|p| p.distance(Pos2::new(80.0, 0.0)) < 0.01),
            "острый угол должен сохраняться"
        );
    }
}
