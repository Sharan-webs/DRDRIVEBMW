//! 3D scene rendering: a port of `drdriving.m` (`renderObject` and the camera rigs).

use crate::assets::Assets;
use crate::gfx::Gfx;
use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Comparison, CullFace, Equation, FrontFaceOrder, PipelineParams};
use crate::model::at;
use drdriving_core::cars::car;
use drdriving_core::mission::Mission;
use drdriving_core::world::World;
use macroquad::prelude::*;

const DEG: f32 = std::f32::consts::PI / 180.0;

const VERT: &str = "#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
}";
const FRAG: &str = "#version 100
varying lowp vec4 color;
varying lowp vec2 uv;
uniform sampler2D Texture;
void main() {
    gl_FragColor = color * texture2D(Texture, uv);
}";

/// The original draws with `GL_CULL_FACE` (CCW front faces); the mirror cameras use a negative
/// aspect ratio, which flips handedness, so they get the opposite winding.
pub struct Materials {
    /// no blending: for surfaces that are always opaque (sky dome, road)
    pub opaque: Material,
    pub normal: Material,
    pub mirrored: Material,
}

fn material(front: FrontFaceOrder, blend: bool) -> Material {
    load_material(
        ShaderSource::Glsl { vertex: VERT, fragment: FRAG },
        MaterialParams {
            pipeline_params: PipelineParams {
                depth_test: Comparison::LessOrEqual,
                depth_write: true,
                cull_face: CullFace::Back,
                front_face_order: front,
                color_blend: blend.then(|| BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha))),
                alpha_blend: blend.then(|| BlendState::new(Equation::Add, BlendFactor::One, BlendFactor::OneMinusValue(BlendValue::SourceAlpha))),
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .expect("3D material")
}

pub fn make_materials() -> Materials {
    Materials {
        opaque: material(FrontFaceOrder::CounterClockwise, false),
        normal: material(FrontFaceOrder::CounterClockwise, true),
        mirrored: material(FrontFaceOrder::Clockwise, true),
    }
}

#[derive(Clone, Copy)]
pub struct DriftMark {
    pub x: f32,
    pub y: f32,
    pub angle: f32,
}

/// Ring of recent skid marks (`tool.s`, 50 entries).
#[derive(Default)]
pub struct DriftMarks {
    pub marks: Vec<DriftMark>,
    next: usize,
}

impl DriftMarks {
    pub fn clear(&mut self) {
        self.marks.clear();
        self.next = 0;
    }
    pub fn push(&mut self, m: DriftMark) {
        if self.marks.len() < 40 {
            self.marks.push(m);
        } else {
            self.marks[self.next] = m;
        }
        self.next = (self.next + 1) % 40;
    }
}

/// A view into the world: where the camera is and what it uses to render.
pub struct View {
    pub cam: Camera3D,
    /// Extra cells drawn around the player (`renderObject(cam, radius)`).
    pub radius: i32,
    /// World-space point this frame's camera/model matrices are built relative to (see
    /// "floating origin" note on `chase_view`/`driver_view`/`mirror_view`). `Vec2::ZERO` for
    /// views that stay in absolute world space (car select, ending, success - all short,
    /// one-off cameras where this never matters).
    pub origin: Vec2,
}

fn camera(fov_deg: f32, near: f32, far: f32, pos: Vec3, target: Vec3, up: Vec3, aspect: Option<f32>) -> Camera3D {
    Camera3D {
        position: pos,
        target,
        up,
        fovy: fov_deg.to_radians(),
        aspect,
        projection: Projection::Perspective,
        render_target: None,
        viewport: None,
        z_near: near,
        z_far: far,
    }
}

/// Full-layout viewport with the window's aspect (cams 0-3, ending, success, car select).
fn with_full(mut cam: Camera3D, g: &Gfx) -> Camera3D {
    if g.sh >= 400.0 {
        cam.viewport = Some(g.viewport_px(0.0, 100.0, g.vw, g.vw * 17.0 / 25.0));
        cam.aspect = Some(1.47);
    } else {
        cam.viewport = Some(g.viewport_px(0.0, 100.0, g.vw, g.sh));
        cam.aspect = Some(g.vw / g.sh);
    }
    cam
}

/// Chase cameras 2 (far) and 3 (near): behind the car along its (slightly lagged) heading.
///
/// Floating origin: `w.player.cx/cy` (and everything else in world.rs) keeps growing for as
/// long as the player keeps driving in one direction - there's no wraparound or rebasing in the
/// simulation, by design, since save games/online play need those absolute coordinates to stay
/// meaningful. After enough distance those f32 values get big enough that their own precision
/// (an f32 only carries ~7 significant digits) stops being fine enough for a ~3m-wide road lane,
/// and *everything* on screen starts to visibly swim/judder every frame - worse the further out
/// you are. That's the "fine at first, laggy once you've driven a while" symptom: it's not a
/// slowdown, it's a precision problem, and it scales with distance exactly like that.
/// The fix is to keep the simulation's coordinates exactly as they are (so nothing about
/// physics, missions, saves or netplay changes) and instead make *rendering* relative to the
/// player's current position each frame: every position fed to the camera or to a model matrix
/// has `origin` subtracted first, so the numbers the GPU actually sees always stay small (a few
/// hundred units at most, the draw radius) no matter how far `cx`/`cy` have grown. `render_world`
/// below does the same subtraction for every car/building/road tile it draws, using this same
/// `origin`, so everything stays in the same shifted frame together.
pub fn chase_view(w: &World, idx: i32, g: &Gfx) -> View {
    let (fov, near, far, h, look_y, dist) = match idx {
        2 => (20.0, 6.0, 210.0, 12.0, 1.0, 40.0),
        _ => (20.0, 6.0, 210.0, 5.0, 1.0, 19.5),
    };
    let a = w.poslist.last_angle(0.09) * DEG;
    let p = &w.player;
    let origin = vec2(p.cx, p.cy);
    let pos = vec3(-dist * a.sin(), h, dist * a.cos());
    View { cam: with_full(camera(fov, near, far, pos, vec3(0.0, look_y, 0.0), Vec3::Y, None), g), radius: 0, origin }
}

/// Driver's-seat camera (mode 4): eye placed ahead of the rear axle, leaning with inertia.
pub fn driver_view(w: &World, right_driver: bool, g: &Gfx) -> View {
    let p = &w.player;
    let info = car(p.kind);
    let eye = info.eye;
    let eh = info.eye_height;
    let e1 = eye - 1.0;
    // body-centre cx/cy *is* the origin (shifts to exactly 0); x/y (the rear axle) is a separate
    // point a few metres away, so it becomes a small bounded offset from that origin instead of
    // another huge absolute coordinate - same trick `render_world` uses for every other position.
    let origin = vec2(p.cx, p.cy);
    let (cx, cy) = (0.0, 0.0);
    let (rx, ry) = (p.x - origin.x, p.y - origin.y);
    let mut pos = vec3(cx * eye - rx * e1, eh, cy * eye - ry * e1);
    let mut tgt = vec3(rx * -7.5 - cx * -8.5, eh, ry * -7.5 - cy * -8.5);
    let mut side = vec2(cx - rx, cy - ry);
    side = vec2(-side.y, side.x); // rotate 90 degrees
    let s = if right_driver { 1.0 } else { -1.0 };
    pos.x += s * side.x * 0.12;
    pos.z += s * side.y * 0.12;
    tgt.x += s * side.x * 0.08;
    tgt.z += s * side.y * 0.08;
    let up = vec3(-w.vec_inertia.x * 0.005, 1.0, -w.vec_inertia.y * 0.005);
    let mut cam = camera(45.0, 0.8, 210.0, pos, tgt, up, None);
    // Lift the 3D view 100 (virtual) units above the bottom edge so the dashboard covers that
    // strip, and fill everything above it, full width. (The old fixed-1.47/taller-than-screen
    // viewport was tuned for a narrower device screen with a big top letterbox gap; on a plain
    // 16:9 PC window there is no such gap, so that viewport ran off the top of the window and
    // silently clipped away the horizon / road ahead. Sizing the viewport to the space that is
    // actually on-screen, and deriving the aspect from that same rect, removes both the clipping
    // and any stretch distortion.)
    let vh = (g.sh - 100.0).max(50.0);
    let (vx, vy, mut vpw, mut vph) = g.viewport_px(0.0, 100.0, g.vw, vh);
    // Some Android GLES drivers hard-abort on glViewport(w<=0 or h<=0), where desktop GL just
    // silently tolerates it — clamp defensively so a degenerate rect can never reach the driver.
    vpw = vpw.max(1);
    vph = vph.max(1);
    cam.viewport = Some((vx, vy, vpw, vph));
    cam.aspect = Some(g.vw / vh);
    View { cam, radius: 0, origin }
}

// ending_view/success_view/carselect_view are short, one-off cameras (race end, car select)
// rather than the continuous driving view, so they're left in absolute world space
// (origin: Vec2::ZERO - render_world does no shifting for them).

pub fn ending_view(w: &World, t: f32, g: &Gfx) -> View {
    let f4 = (t + 15.0).min(20.0);
    let p = &w.player;
    let pos = vec3(p.cx - (0.3 * t).cos() * f4, 0.2 * f4, p.cy + f4 * (0.3 * t).sin());
    View { cam: with_full(camera(20.0, 5.0, 280.0, pos, vec3(p.cx, 1.0, p.cy), Vec3::Y, None), g), radius: 1, origin: Vec2::ZERO }
}

/// Fixed spot just beside the road, chosen when the mission is completed.
pub fn success_pos(w: &World) -> Vec3 {
    let p = &w.player;
    vec3(p.cx + p.v.x * 0.9 + w.curr_dir.y as f32 * 16.0, 4.0, p.cy + p.v.y * 0.9 + w.curr_dir.x as f32 * 16.0)
}

pub fn success_view(w: &World, pos: Vec3, g: &Gfx) -> View {
    let p = &w.player;
    View { cam: with_full(camera(25.0, 1.0, 280.0, pos, vec3(p.cx, 1.0, p.cy), Vec3::Y, None), g), radius: 1, origin: Vec2::ZERO }
}

/// Car-select screen: slow orbit around the parked car.
pub fn carselect_view(w: &World, t: f32, right_driver: bool, g: &Gfx) -> View {
    let a = t * 0.1;
    let s = if right_driver { 1.0 } else { -1.0 };
    let pos = vec3(s * (4.8 - 10.0 * a.cos()) + 1960.0, 3.0, 1984.0 - 10.0 * a.sin());
    View { cam: with_full(camera(36.0, 2.0, 210.0, pos, vec3(w.player.cx, 0.5, w.player.cy), Vec3::Y, None), g), radius: 0, origin: Vec2::ZERO }
}

/// Rear-view and side mirrors (cameras `camBack`, `camLeft`, `camRight`). Same floating-origin
/// treatment as `driver_view`: `cx`/`cy` (body centre) is the origin, `x`/`y` (rear axle) becomes
/// the small bounded offset `(rx, ry)` from it.
pub fn mirror_view(w: &World, which: u8) -> View {
    let p = &w.player;
    let eh = car(p.kind).eye_height;
    let origin = vec2(p.cx, p.cy);
    let (cx, cy) = (0.0, 0.0);
    let (rx, ry) = (p.x - origin.x, p.y - origin.y);
    match which {
        0 => {
            let pos = vec3(rx * -1.5 + cx * 2.5, eh, ry * -1.5 + cy * 2.5);
            let tgt = vec3(cx * -1.5 + rx * 2.5, eh, cy * -1.5 + ry * 2.5);
            View { cam: camera(15.0, 4.0, 210.0, pos, tgt, Vec3::Y, Some(-2.5)), radius: 0, origin }
        }
        _ => {
            let mut v = vec2(cx - rx, cy - ry);
            v = vec2(-v.y, v.x);
            let k = (p.half_width * 1.42) / p.pitch;
            let mut pos = vec3(rx * -0.5 + cx * 1.5, eh - 0.2, ry * -0.5 + cy * 1.5);
            let mut tgt = vec3(cx * -0.5 + rx * 1.5, eh - 0.2, cy * -0.5 + ry * 1.5);
            let sgn = if which == 1 { -1.0 } else { 1.0 };
            pos.x += sgn * v.x * k;
            pos.z += sgn * v.y * k;
            tgt.x += sgn * v.x * k;
            tgt.z += sgn * v.y * k;
            View { cam: camera(30.0, 0.1, 210.0, pos, tgt, Vec3::Y, Some(-1.5)), radius: 0, origin }
        }
    }
}

/// Rotates `car_steering.obj` about its own hub by `steer_deg`, in the same car-local space the
/// model's vertices are already in (before the outer `at(...)` body transform is applied).
/// Pivot and spin axis were measured off the converted M5 CS steering mesh with a PCA over its
/// points (the smallest-variance axis is the disc's own normal).
fn steering_wheel_spin(steer_deg: f32) -> Mat4 {
    const PIVOT: Vec3 = vec3(0.388, 0.760, 0.300); // hub centre, roundel dead centre
    const AXIS: Vec3 = vec3(0.0, -0.280, 0.960);
    Mat4::from_translation(PIVOT) * Mat4::from_axis_angle(AXIS, steer_deg * DEG) * Mat4::from_translation(-PIVOT)
}

fn draw_wheels(a: &Assets, cx: f32, cz: f32, yaw: f32, h: f32, front: f32, back: f32, ratio: f32, spin: f32) {
    draw_wheels_tinted(a, cx, cz, yaw, h, front, back, ratio, spin, WHITE, 0.0);
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn draw_wheels_tinted(a: &Assets, cx: f32, cz: f32, yaw: f32, h: f32, front: f32, back: f32, ratio: f32, spin: f32, tint: Color, steer_deg: f32) {
    // single-wheel model (envi/tire.obj): drawn 4x, spinning full-round with travel;
    // front pair also yaws with the player's steering input
    let base = at(cx, h, cz, yaw);
    let _ = ratio; let scale = Mat4::from_scale(vec3(0.62, h * 1.06, h * 1.06)); // arch cutout in body; outer face 0.924 flush, tyre fills arch
    let spin_m = Mat4::from_rotation_x(spin * DEG);
    for (x, z, is_front) in [(0.75, front, true), (-0.75, front, true), (0.75, -back, false), (-0.75, -back, false)] {
        let yaw_m = if is_front {
            Mat4::from_rotation_y((steer_deg * 0.12).clamp(-35.0, 35.0) * DEG) // front tyres follow steering L/R
        } else {
            Mat4::IDENTITY
        };
        let mirror = if x < 0.0 { Mat4::from_scale(vec3(-1.0, 1.0, 1.0)) } else { Mat4::IDENTITY };
        let m = base * Mat4::from_translation(vec3(x, 0.0, z)) * yaw_m * spin_m * mirror * scale;
        a.road_model[7].draw(&a.road_tex[7], &m, tint);
    }
}

/// Draws the whole scene for the active camera (`renderObject`).
/// `cockpit`: `Some(steer_deg)` draws the separately-rigged steering wheel (rotated by
/// `steer_deg` about its own hub; the cabin itself is part of the M5 body model) -
/// pass `None` from any view where the player isn't sitting in the driver's seat (chase cameras,
/// mirrors), since there's no reason to pay for that draw when it can't be seen.
pub fn render_world(a: &Assets, w: &World, right_driver: bool, view: &View, drifts: &DriftMarks, cockpit: Option<f32>, steer_deg: f32) {
    set_camera(&view.cam);
    if view.cam.render_target.is_some() {
        clear_background(Color::new(0.0, 0.0, 0.0, 1.0));
    }
    let mirrored = view.cam.aspect.map_or(false, |a| a < 0.0);
    gl_use_material(if mirrored { &a.mats.mirrored } else { &a.mats.normal });
    let cam = view.cam.position;
    let rm = &a.road_model;
    let rt = &a.road_tex;
    // floating origin (see the comment on `chase_view`): every world-space coordinate below has
    // `ox`/`oy` subtracted before it reaches a model matrix, so it stays small regardless of how
    // far `cx`/`cy` have actually grown. `view.cam.position`/`.target` were already built relative
    // to this same origin by whichever `*_view` function made this `View`.
    let (ox, oy) = (view.origin.x, view.origin.y);

    // which strip of city blocks is visible: along the direction of travel
    let (cxi, cyi) = (w.player.cell_x, w.player.cell_y);
    let near_junction = (w.g_cx < 30.0 && w.g_cy < 30.0) || (w.g_dx < 30.0 && w.g_dy < 30.0);
    let heading = if near_junction { w.player.angle } else { (w.curr_dir.index() * 90) as f32 };
    let r = view.radius;
    let (mut x0, mut y0, mut x1, mut y1) = (cxi - r, cyi - r, cxi + r, cyi + r);
    if !(45.0..=315.0).contains(&heading) {
        y0 = cyi - 1;
        y1 = cyi + 1;
    } else if heading < 135.0 {
        x1 = cxi + 1;
        x0 = cxi - 1;
    } else if heading < 225.0 {
        y1 = cyi + 1;
        y0 = cyi - 1;
    } else {
        x0 = cxi - 1;
        x1 = cxi + 1;
    }

    // sky dome follows the camera
    rm[3].draw(&rt[3], &Mat4::from_translation(vec3(cam.x, 0.0, cam.z)), WHITE);

    // traffic lights at every corner of each block
    let rd_flag = if right_driver { 180.0 } else { 0.0 };
    let lights_on = ((w.travel_time * 3.0) as i32) % 3 != 0;
    let (lt, lm) = (&rt[if lights_on { 5 } else { 4 }], &rm[if right_driver { 5 } else { 4 }]);
    for i in 0..8 {
        let z = match i {
            0 | 1 => -15.0,
            4 | 5 => 15.0,
            3 | 6 => 7.5,
            _ => -7.5,
        };
        let x = match i {
            2 | 3 => -15.0,
            6 | 7 => 15.0,
            0 | 5 => 7.5,
            _ => -7.5,
        };
        for cx in x0..=x1 {
            for cy in y0..=y1 {
                let yaw = ((i / 2) * 90 + (i % 2) * 180) as f32 + rd_flag;
                lm.draw(lt, &at((cx * 140) as f32 + x - ox, 0.0, (cy * 140) as f32 + z - oy, yaw), WHITE);
            }
        }
    }

    // roads
    for cx in x0..=x1 {
        for cy in y0..=y1 {
            rm[0].draw(&rt[0], &at((cx * 140) as f32 - ox, 0.0, (cy * 140) as f32 - oy, 0.0), WHITE);
        }
    }
    // buildings alternate between two facades
    for cx in x0..=x1 {
        for cy in y0..=y1 {
            let tex = if (cx + cy) % 2 == 0 { &rt[13] } else { &rt[14] };
            rm[18].draw(tex, &at((cx * 140) as f32 - ox, 0.0, (cy * 140) as f32 - oy, 0.0), WHITE);
        }
    }

    // parking spot and checkpoint
    if w.parking.active {
        let m = if w.in_parking_lot { &rm[13] } else { &rm[12] };
        let rect = &w.parking.rect;
        let yaw = if rect.hy < rect.hx { 90.0 } else { 0.0 };
        m.draw(&rt[12], &at(rect.c.x - ox, 0.0, rect.c.y - oy, yaw), WHITE);
    }
    if w.checkpoint.active {
        let rect = &w.checkpoint.rect;
        let yaw = if rect.hy < rect.hx { 90.0 } else { 0.0 };
        rm[2].draw(&rt[2], &at(rect.c.x - ox, 0.0, rect.c.y - oy, yaw), WHITE);
    }

    // barricades: two posts per arm
    for b in w.barricades.iter().filter(|b| b.active) {
        let horiz = b.rect.hy < b.rect.hx;
        for d in [-5.0, 5.0] {
            let m = if horiz {
                at(b.rect.c.x + d - ox, 0.0, b.rect.c.y - oy, 90.0)
            } else {
                at(b.rect.c.x - ox, 0.0, b.rect.c.y + d - oy, 0.0)
            };
            rm[1].draw(&rt[1], &m, WHITE);
        }
    }

    // skid marks
    for d in &drifts.marks {
        rm[6].draw(&rt[6], &at(d.x - ox, 0.0, d.y - oy, d.angle), WHITE);
    }

    // traffic, brake lights, wheels
    for c in w.cars.iter().filter(|c| c.visible) {
        let m = at(c.rec.c.x - ox, 0.0, c.rec.c.y - oy, 180.0 - c.angle as f32);
        a.car_model[c.kind].draw(&a.car_tex[c.kind], &m, WHITE);
        if c.braking {
            a.light_model[c.kind].draw(&a.car_tex[c.kind], &m, WHITE);
        }
        draw_wheels(a, c.rec.c.x - ox, c.rec.c.y - oy, 180.0 - c.angle as f32, c.wheel_height, c.wheel_front, c.wheel_back, c.wheel_width_ratio, c.ang_distance);
        a.glass_model.draw(&a.glass_tex, &m, WHITE);
    }
    let p = &w.player;
    // subtle suspension bounce that grows with speed
    let bounce = 0.010 * (get_time() as f32 * 16.0).sin() * (w.speed.abs() * 0.08).clamp(0.0, 1.0);
    let m = at(p.cx - ox, bounce, p.cy - oy, 180.0 - p.angle);
    a.car_model[p.kind].draw(&a.car_tex[p.kind], &m, WHITE);
    if p.braking {
        a.light_model[p.kind].draw(&a.car_tex[p.kind], &m, WHITE);
    }
    // indicator blink while steering hard (amber tint, 2 Hz)
    if cockpit.map(|d| d.abs() > 45.0).unwrap_or(false) && (get_time() * 2.0) % 1.0 < 0.55 {
        a.light_model[p.kind].draw(&a.car_tex[p.kind], &m, Color::new(1.0, 0.62, 0.08, 1.0));
    }
    draw_wheels_tinted(a, p.cx - ox, p.cy - oy, 180.0 - p.angle, p.wheel_height, car(p.kind).wheel_front, car(p.kind).wheel_back, car(p.kind).wheel_width_ratio, p.ang_distance, WHITE, steer_deg);
    if let Some(steer_deg) = cockpit {
        let pulse = 0.94 + 0.06 * (get_time() as f32 * 2.2).sin();
        a.steering_model.draw(&a.glass_tex, &(m * steering_wheel_spin(steer_deg)), Color::new(pulse, pulse, pulse, 1.0));
        // animated gear lever: tilts fore/aft by gear (P R N D = 0..3)
        let tilt = (w.gear as f32 - 1.5) * 14.0;
        let gear_m = m
            * Mat4::from_translation(vec3(0.0, 0.66, 0.05))
            * Mat4::from_rotation_x(tilt * DEG);
        a.gear_model.draw(&a.glass_tex, &gear_m, WHITE);
    }
    // glass last: transparent layer over the cabin (windshield/windows), depth-write on
    a.glass_model.draw(&a.glass_tex, &m, WHITE);

    // the remote opponent (`renderOpponentCar`): drawn with glColor4f(0.2, 0.2, 0.2, 0.2), a faint
    // dark shadow of a car that never collides with ours
    if w.online {
        let o = &w.opponent;
        let ghost = Color::new(0.2, 0.2, 0.2, 0.2);
        let m = at(o.cx - ox, 0.0, o.cy - oy, 180.0 - o.angle);
        a.car_model[o.kind].draw(&a.car_tex[o.kind], &m, ghost);
        a.glass_model.draw(&a.glass_tex, &m, ghost);
        draw_wheels_tinted(a, o.cx - ox, o.cy - oy, 180.0 - o.angle, o.wheel_height, car(o.kind).wheel_front, car(o.kind).wheel_back, car(o.kind).wheel_width_ratio, o.ang_distance, ghost, 0.0);
    }

    // roadside fences
    for cx in x0..=x1 {
        for cy in y0..=y1 {
            rm[19].draw(&rt[13], &at((cx * 140) as f32 - ox, 0.0, (cy * 140) as f32 - oy, 0.0), WHITE);
        }
    }

    // characters at the end of a crash / VIP drop-off (ending camera only)
    if view.radius == 1 {
        draw_characters(a, w, w.mission, view.origin);
    }
    gl_use_default_material();
}

fn draw_characters(a: &Assets, w: &World, _mission: Mission, origin: Vec2) {
    let (ox, oy) = (origin.x, origin.y);
    let t = w.travel_time; // animation clock: bob between two poses
    let rt = &a.road_tex;
    let rm = &a.road_model;
    if w.driver.active {
        let d = &w.driver.rect.c;
        let (m1, m2) = ((1.5 * t) as i32 % 2 == 0, ((t + 0.5) as i32) % 2 == 0);
        rm[if m1 { 9 } else { 8 }].draw(&rt[8], &at(d.x - ox, 0.0, d.y - 0.8 - oy, 0.0), WHITE);
        rm[if m2 { 11 } else { 10 }].draw(&rt[10], &at(d.x - ox, 0.0, d.y + 0.8 - oy, 180.0), WHITE);
    }
    if w.professor.active {
        let pr = &w.professor.rect;
        let alt = ((t + 0.5) as i32) % 2 == 0;
        let (m1, m2) = (if alt { 15 } else { 14 }, if alt { 17 } else { 16 });
        if pr.hy > pr.hx {
            rm[m1].draw(&rt[8], &at(pr.c.x + 0.8 - ox, 0.0, pr.c.y - oy, 270.0), WHITE);
            rm[m2].draw(&rt[11], &at(pr.c.x - 0.8 - ox, 0.0, pr.c.y - oy, 90.0), WHITE);
        } else {
            rm[m1].draw(&rt[8], &at(pr.c.x - ox, 0.0, pr.c.y - 0.8 - oy, 0.0), WHITE);
            rm[m2].draw(&rt[11], &at(pr.c.x - ox, 0.0, pr.c.y + 0.8 - oy, 180.0), WHITE);
        }
    }
}

/// Garage car (`renderCurCar`): fixed 330 degree turn, camera 22 units back, drawn straight onto
/// the screen in an 800x500 viewport anchored at the bottom (taller than most screens).
pub fn render_cur_car(a: &Assets, g: &Gfx, kind: usize) {
    let mut cam = camera(13.0, 4.0, 25.0, vec3(0.0, 5.0, 22.0), vec3(0.0, 1.5, 0.0), Vec3::Y, Some(1.6));
    cam.viewport = Some(g.viewport_px(g.shift, 0.0, 800.0, 500.0));
    set_camera(&cam);
    gl_use_material(&a.mats.normal);
    let info = car(kind);
    let m = Mat4::from_rotation_y(330.0_f32.to_radians());
    a.car_model[kind].draw(&a.car_tex[kind], &m, WHITE);
    a.glass_model.draw(&a.glass_tex, &m, WHITE);
    let scale = Mat4::from_scale(vec3(0.62, info.wheel_height * 1.06, info.wheel_height * 1.06));
    for (x, z) in [(0.75, info.wheel_front), (-0.75, info.wheel_front), (0.75, -info.wheel_back), (-0.75, -info.wheel_back)] {
        let mirror = if x < 0.0 { Mat4::from_scale(vec3(-1.0, 1.0, 1.0)) } else { Mat4::IDENTITY };
        let wm = m * Mat4::from_translation(vec3(x, info.wheel_height, z)) * mirror * scale;
        a.road_model[7].draw(&a.road_tex[7], &wm, WHITE);
    }
    gl_use_default_material();
    set_default_camera();
}

/// Render a mirror view into its render target.
pub fn render_mirror(a: &Assets, w: &World, right_driver: bool, which: u8, rt: &RenderTarget, drifts: &DriftMarks) {
    let mut view = mirror_view(w, which);
    view.cam.render_target = Some(rt.clone());
    render_world(a, w, right_driver, &view, drifts, None, 0.0); // mirrors never show the steering wheel
    set_default_camera();
}
