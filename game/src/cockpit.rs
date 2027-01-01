//! Procedural BMW-style cockpit, drawn in code every frame (no image).
//! Steering wheel rotates with the player's steering, gauge needles move
//! with speed and fuel, and the whole cabin leans slightly with inertia.

use macroquad::prelude::*;

fn poly(points: &[(f32, f32)], color: Color) {
    if points.len() < 3 {
        return;
    }
    for i in 1..points.len() - 1 {
        draw_triangle(
            vec2(points[0].0, points[0].1),
            vec2(points[i].0, points[i].1),
            vec2(points[i + 1].0, points[i + 1].1),
            color,
        );
    }
}

fn gauge(cx: f32, cy: f32, r: f32, frac: f32, label: &str) {
    draw_circle(cx, cy, r, Color::new(0.02, 0.03, 0.06, 1.0));
    draw_circle_lines(cx, cy, r, 3.0, Color::new(0.35, 0.65, 1.0, 1.0));
    for i in 0..=8 {
        let a = (135.0 + i as f32 * 33.75).to_radians();
        let (x1, y1) = (cx + (r * 0.78) * a.cos(), cy + (r * 0.78) * a.sin());
        let (x2, y2) = (cx + (r * 0.92) * a.cos(), cy + (r * 0.92) * a.sin());
        draw_line(x1, y1, x2, y2, 2.0, WHITE);
    }
    let a = (135.0 + frac.clamp(0.0, 1.0) * 270.0).to_radians();
    draw_line(cx, cy, cx + r * 0.8 * a.cos(), cy + r * 0.8 * a.sin(), 4.0, Color::new(1.0, 0.25, 0.2, 1.0));
    draw_circle(cx, cy, r * 0.12, Color::new(0.8, 0.85, 0.9, 1.0));
    let dim = measure_text(label, None, (r * 0.34) as u16, 1.0);
    draw_text(label, cx - dim.width / 2.0, cy + r * 0.62, r * 0.34, Color::new(0.7, 0.85, 1.0, 1.0));
}

/// Draw the cockpit. `steer_deg` is the steering-wheel angle, `speed_kmh`
/// and `fuel_frac` drive the needles, `lean` shifts the cabin sideways.
pub fn draw_cockpit(steer_deg: f32, speed_kmh: f32, fuel_frac: f32, lean: f32) {
    let (w, h) = (screen_width(), screen_height());
    let u = w / 1600.0; // design unit
    let lx = lean.clamp(-1.0, 1.0) * 14.0 * u;
    let dark = Color::new(0.05, 0.05, 0.07, 1.0);
    let dash = Color::new(0.09, 0.09, 0.11, 1.0);
    let trim = Color::new(0.55, 0.32, 0.16, 1.0); // tan leather
    let chrome = Color::new(0.75, 0.8, 0.85, 1.0);

    // roof + A-pillars
    poly(&[(0.0, 0.0), (w, 0.0), (w, 0.06 * h), (0.82 * w + lx, 0.10 * h), (0.30 * w + lx, 0.10 * h), (0.0, 0.16 * h)], dark);
    poly(&[(0.16 * w + lx, 0.0), (0.30 * w + lx, 0.0), (0.40 * w + lx, 0.52 * h), (0.30 * w + lx, 0.56 * h), (0.10 * w + lx, 0.30 * h)], dark);
    poly(&[(0.86 * w + lx, 0.0), (w, 0.0), (w, 0.42 * h), (0.93 * w + lx, 0.48 * h), (0.84 * w + lx, 0.16 * h)], dark);
    // left door panel
    poly(&[(0.0, 0.52 * h), (0.30 * w + lx, 0.56 * h), (0.34 * w + lx, h), (0.0, h)], dash);
    poly(&[(0.0, 0.66 * h), (0.31 * w + lx, 0.68 * h), (0.33 * w + lx, 0.80 * h), (0.0, 0.84 * h)], trim);
    // rear-view mirror
    draw_rectangle(0.68 * w + lx, 0.07 * h, 0.24 * w, 0.13 * h, dark);
    draw_rectangle(0.69 * w + lx, 0.085 * h, 0.22 * w, 0.10 * h, Color::new(0.10, 0.14, 0.22, 1.0));
    // left mirror
    draw_rectangle(0.06 * w + lx, 0.34 * h, 0.15 * w, 0.15 * h, dark);
    draw_rectangle(0.07 * w + lx, 0.355 * h, 0.13 * w, 0.12 * h, Color::new(0.10, 0.14, 0.22, 1.0));

    // dashboard
    poly(
        &[
            (0.26 * w + lx, 0.56 * h),
            (0.55 * w + lx, 0.50 * h),
            (w, 0.52 * h),
            (w, h),
            (0.30 * w + lx, h),
        ],
        dash,
    );
    poly(&[(0.30 * w + lx, 0.86 * h), (w, 0.80 * h), (w, 0.88 * h), (0.32 * w + lx, 0.95 * h)], trim);
    // centre infotainment screen
    draw_rectangle(0.62 * w + lx, 0.53 * h, 0.20 * w, 0.15 * h, Color::new(0.02, 0.05, 0.12, 1.0));
    draw_rectangle_lines(0.62 * w + lx, 0.53 * h, 0.20 * w, 0.15 * h, 3.0, chrome);
    draw_text("BMW M5", 0.645 * w + lx, 0.585 * h, 34.0 * u + 10.0, Color::new(0.5, 0.8, 1.0, 1.0));
    draw_text(&format!("{} km/h", speed_kmh as i32), 0.645 * w + lx, 0.645 * h, 30.0 * u + 10.0, WHITE);
    // vents
    for i in 0..3 {
        let x = 0.60 * w + lx + i as f32 * 0.075 * w;
        draw_rectangle(x, 0.72 * h, 0.06 * w, 0.045 * h, Color::new(0.16, 0.16, 0.18, 1.0));
        for j in 0..3 {
            draw_line(x, 0.73 * h + j as f32 * 0.014 * h, x + 0.06 * w, 0.73 * h + j as f32 * 0.014 * h, 2.0, chrome);
        }
    }

    // instrument cluster behind the wheel
    let (gx, gy, gr) = (0.465 * w + lx, 0.66 * h, 0.085 * h);
    gauge(gx - gr * 1.15, gy, gr, speed_kmh / 260.0, "km/h");
    gauge(gx + gr * 1.15, gy, gr, fuel_frac, "FUEL");

    // steering wheel (rotates with steering)
    let (cx, cy, r) = (0.465 * w + lx, 0.78 * h, 0.30 * h);
    draw_circle_lines(cx, cy, r, 26.0 * u + 8.0, Color::new(0.03, 0.03, 0.04, 1.0));
    draw_circle_lines(cx, cy, r, 3.0, chrome);
    let a = steer_deg.to_radians();
    for k in 0..3 {
        let ang = a + (90.0 + k as f32 * 120.0).to_radians();
        draw_line(cx, cy, cx + r * ang.cos(), cy + r * ang.sin(), 20.0 * u + 6.0, Color::new(0.06, 0.06, 0.08, 1.0));
    }
    draw_circle(cx, cy, r * 0.34, Color::new(0.05, 0.05, 0.07, 1.0));
    draw_circle_lines(cx, cy, r * 0.34, 3.0, chrome);
    // BMW roundel
    draw_circle(cx, cy, r * 0.20, WHITE);
    for k in 0..4 {
        let start = a + (k as f32 * 90.0).to_radians();
        let col = if k % 2 == 0 { Color::new(0.1, 0.45, 0.9, 1.0) } else { WHITE };
        poly(
            &[
                (cx, cy),
                (cx + r * 0.20 * start.cos(), cy + r * 0.20 * start.sin()),
                (cx + r * 0.20 * (start + 1.57).cos(), cy + r * 0.20 * (start + 1.57).sin()),
            ],
            col,
        );
    }
    draw_circle_lines(cx, cy, r * 0.20, 3.0, dark);
}
