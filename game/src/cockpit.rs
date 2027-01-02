//! Minimal live telemetry overlay for driver view (mode 4).
//!
//! The cockpit itself - dashboard, gauge cluster, infotainment screen, steering wheel, seats,
//! mirrors - is now real 3D geometry (`assets/cars/car_cabin.obj` + `car_wheel.obj`, drawn by
//! `scene::render_world`'s `cockpit` parameter), not drawn here. The baked-in gauge cluster on
//! that dashboard is a static texture, though, so it can't actually show the player's current
//! speed or fuel - this is just that one missing piece of live information, kept small and out
//! of the way instead of redrawing a whole fake dashboard in front of the real one.
use macroquad::prelude::*;

/// `speed_kmh`/`fuel_frac` are the only two things a static dashboard texture can't show live.
pub fn draw_speed_hud(speed_kmh: f32, fuel_frac: f32) {
    let (w, h) = (screen_width(), screen_height());
    let u = (w / 1600.0).max(0.6);
    let (x, y) = (w - 26.0 * u, h - 26.0 * u);

    let txt = format!("{}", speed_kmh.max(0.0) as i32);
    let dim = measure_text(&txt, None, (44.0 * u) as u16, 1.0);
    draw_text(&txt, x - dim.width, y - 30.0 * u, 44.0 * u, WHITE);
    draw_text("km/h", x - measure_text("km/h", None, (16.0 * u) as u16, 1.0).width, y, 16.0 * u, Color::new(0.75, 0.8, 0.85, 1.0));

    // fuel bar
    let (bw, bh) = (110.0 * u, 8.0 * u);
    let (bx, by) = (x - bw, y + 14.0 * u);
    draw_rectangle(bx, by, bw, bh, Color::new(0.12, 0.12, 0.14, 0.85));
    let frac = fuel_frac.clamp(0.0, 1.0);
    let low = frac < 0.15;
    let col = if low { Color::new(0.9, 0.25, 0.2, 1.0) } else { Color::new(0.4, 0.75, 1.0, 1.0) };
    draw_rectangle(bx, by, bw * frac, bh, col);
    draw_rectangle_lines(bx, by, bw, bh, 1.5, Color::new(0.6, 0.6, 0.65, 0.9));
}
