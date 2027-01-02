//! Live cabin instruments for driver view (mode 4): speedometer + RPM gauge with moving
//! needles, gear indicator and fuel bar. The 3D cabin/steering/gear lever are models
//! drawn by `scene::render_world`; this is the live dial cluster over the dash.
use macroquad::prelude::*;

fn gauge(cx: f32, cy: f32, r: f32, frac: f32, label: &str, value: &str, accent: Color) {
    draw_circle(cx, cy, r, Color::new(0.03, 0.04, 0.07, 0.88));
    draw_circle_lines(cx, cy, r, 2.5, Color::new(0.55, 0.65, 0.8, 0.9));
    draw_circle_lines(cx, cy, r * 0.86, 1.2, accent);
    for i in 0..=12 {
        let a = (135.0 + i as f32 * 22.5).to_radians();
        let (s, c) = (a.sin(), a.cos());
        let inner = if i % 3 == 0 { 0.72 } else { 0.80 };
        draw_line(
            cx + c * r * inner,
            cy + s * r * inner,
            cx + c * r * 0.90,
            cy + s * r * 0.90,
            if i % 3 == 0 { 3.0 } else { 1.6 },
            WHITE,
        );
    }
    let a = (135.0 + frac.clamp(0.0, 1.0) * 270.0).to_radians();
    draw_line(cx, cy, cx + a.cos() * r * 0.78, cy + a.sin() * r * 0.78, 4.0, Color::new(1.0, 0.15, 0.1, 1.0));
    draw_circle(cx, cy, r * 0.10, Color::new(0.8, 0.83, 0.88, 1.0));
    let dim = measure_text(value, None, (r * 0.42) as u16, 1.0);
    draw_text(value, cx - dim.width / 2.0, cy + r * 0.52, r * 0.42, WHITE);
    let dim = measure_text(label, None, (r * 0.20) as u16, 1.0);
    draw_text(label, cx - dim.width / 2.0, cy + r * 0.74, r * 0.20, accent);
}

/// speed_kmh / fuel_frac / gear (0=P 1=R 2=N 3=D)
pub fn draw_speed_hud(speed_kmh: f32, fuel_frac: f32) {
    draw_instruments(speed_kmh, fuel_frac, 3);
}

pub fn draw_instruments(speed_kmh: f32, fuel_frac: f32, gear: i32) {
    let (w, h) = (screen_width(), screen_height());
    let u = (w / 1600.0).max(0.6);
    let r = 92.0 * u;
    let cy = h - r - 34.0 * u;
    let cyan = Color::new(0.15, 0.85, 1.0, 1.0);
    let amber = Color::new(1.0, 0.62, 0.12, 1.0);
    // RPM from speed (fake but lively): idle + speed curve with gear steps
    // start-up needle sweep (first ~1.6s of driver view): full sweep and back
    use std::sync::atomic::{AtomicU64, Ordering};
    static START_MS: AtomicU64 = AtomicU64::new(0);
    let now_ms = (get_time() * 1000.0) as u64;
    let start = START_MS.load(Ordering::Relaxed);
    if start == 0 { START_MS.store(now_ms.max(1), Ordering::Relaxed); }
    let t = (now_ms.saturating_sub(START_MS.load(Ordering::Relaxed))) as f32 / 1600.0;
    let sweep = if t < 1.0 { (t * std::f32::consts::PI).sin() } else { 0.0 };
    let rpm_frac = ((0.12 + (speed_kmh / 240.0) * 0.85) + sweep * 0.85).clamp(0.0, 1.0);
    gauge(w - r * 3.35, cy, r * 0.82, rpm_frac, "RPM x1000", &format!("{:.1}", rpm_frac * 8.0), amber);
    gauge(w - r * 1.25, cy, r, speed_kmh / 260.0 + sweep * 0.9, "km/h", &format!("{}", speed_kmh.max(0.0) as i32), cyan);
    // gear indicator
    let g = ["P", "R", "N", "D"][(gear.clamp(0, 3)) as usize];
    let gx = w - r * 2.28;
    draw_circle(gx, cy - r * 0.15, 30.0 * u, Color::new(0.03, 0.04, 0.07, 0.88));
    draw_circle_lines(gx, cy - r * 0.15, 30.0 * u, 2.0, cyan);
    let dim = measure_text(g, None, (38.0 * u) as u16, 1.0);
    draw_text(g, gx - dim.width / 2.0, cy - r * 0.15 + 13.0 * u, 38.0 * u, WHITE);
    // fuel bar under gauges
    let (bw, bh) = (r * 3.4, 8.0 * u);
    let (bx, by) = (w - bw - 26.0 * u, h - 24.0 * u);
    draw_rectangle(bx, by, bw, bh, Color::new(0.12, 0.12, 0.14, 0.85));
    let frac = fuel_frac.clamp(0.0, 1.0);
    let col = if frac < 0.15 { Color::new(0.9, 0.25, 0.2, 1.0) } else { cyan };
    draw_rectangle(bx, by, bw * frac, bh, col);
    draw_rectangle_lines(bx, by, bw, bh, 1.5, Color::new(0.6, 0.6, 0.65, 0.9));
}
