//! Compact heading-up vector minimap / navigator rendered in the 2D HUD layer
//! directly from `ht2_sim::road::RoadNet`, active traffic positions, and active cargo destination.

use glam::Vec3;
use ht2_render::hud::{text, Rect};
use ht2_sim::road::{RoadNet, Shape};

/// Project a world `(x, y)` point into minimap pixel coordinates `(px, py)`
/// relative to `player_pos` and `player_fwd` (heading-up: forward points up).
pub fn project(
    world_xy: [f32; 2],
    player_xy: [f32; 2],
    player_fwd: [f32; 2],
    center: [f32; 2],
    px_per_m: f32,
) -> [f32; 2] {
    let dx = world_xy[0] - player_xy[0];
    let dy = world_xy[1] - player_xy[1];
    let fl = (player_fwd[0] * player_fwd[0] + player_fwd[1] * player_fwd[1]).sqrt().max(1e-6);
    let fx = player_fwd[0] / fl;
    let fy = player_fwd[1] / fl;
    // Right vector in XY plane (Z is up, forward = (fx, fy) => right = (fy, -fx)).
    let rx = fy;
    let ry = -fx;
    let local_fwd = dx * fx + dy * fy;
    let local_right = dx * rx + dy * ry;
    [center[0] + local_right * px_per_m, center[1] - local_fwd * px_per_m]
}

fn eval_curve(pos: &[[f64; 3]; 4], t: f64) -> [f32; 2] {
    let eval1 = |i: usize| ((pos[0][i] * t + pos[1][i]) * t + pos[2][i]) * t + pos[3][i];
    [eval1(0) as f32, eval1(1) as f32]
}

fn draw_segment_dots(
    out: &mut Vec<Rect>,
    a: [f32; 2],
    b: [f32; 2],
    bounds: (f32, f32, f32, f32),
    dot_size: f32,
    color: [f32; 4],
) {
    let (x0, y0, x1, y1) = bounds;
    let d = ((b[0] - a[0]).hypot(b[1] - a[1])).max(1.0);
    let steps = (d / (dot_size * 0.9)).ceil().clamp(1.0, 48.0) as usize;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let px = a[0] + (b[0] - a[0]) * t;
        let py = a[1] + (b[1] - a[1]) * t;
        if px >= x0 && px + dot_size <= x1 && py >= y0 && py + dot_size <= y1 {
            out.push(Rect { x: px - dot_size * 0.5, y: py - dot_size * 0.5, w: dot_size, h: dot_size, color });
        }
    }
}

/// Append minimap HUD rectangles to `out` in the top-right corner of the viewport.
pub fn draw(
    out: &mut Vec<Rect>,
    size: (u32, u32),
    roads: &RoadNet,
    player_pos: Vec3,
    player_fwd: Vec3,
    traffic: &[(Vec3, bool)],
    dest_xy: Option<[f32; 2]>,
) {
    let (w, h) = (size.0 as f32, size.1 as f32);
    let k = (h / 480.0).max(1.0).floor();
    let map_size = 128.0 * k;
    let margin = 12.0 * k;
    let mx = w - map_size - margin;
    let my = margin;
    let cx = mx + map_size * 0.5;
    let cy = my + map_size * 0.5;
    let radius_m = 450.0f32;
    let px_per_m = (map_size * 0.5) / radius_m;
    let bounds = (mx + 3.0, my + 3.0, mx + map_size - 3.0, my + map_size - 3.0);

    // Metallic beveled frame matching original esc16.RES mirrors and pager.
    out.push(Rect { x: mx - 3.0, y: my - 3.0, w: map_size + 6.0, h: map_size + 6.0, color: [0.12, 0.14, 0.18, 0.95] });
    out.push(Rect { x: mx - 2.0, y: my - 2.0, w: map_size + 4.0, h: 2.0, color: [0.72, 0.76, 0.82, 0.9] });
    out.push(Rect { x: mx - 2.0, y: my - 2.0, w: 2.0, h: map_size + 4.0, color: [0.62, 0.66, 0.72, 0.9] });
    out.push(Rect { x: mx - 2.0, y: my + map_size, w: map_size + 4.0, h: 2.0, color: [0.22, 0.25, 0.30, 0.95] });
    out.push(Rect { x: mx + map_size, y: my - 2.0, w: 2.0, h: map_size + 4.0, color: [0.22, 0.25, 0.30, 0.95] });
    out.push(Rect { x: mx, y: my, w: map_size, h: map_size, color: [0.05, 0.08, 0.12, 0.80] });

    let pxy = [player_pos.x, player_pos.y];
    let pfwd = [player_fwd.x, player_fwd.y];
    let cull_r2 = (radius_m * 1.45) * (radius_m * 1.45);
    let road_col = [0.58, 0.64, 0.72, 0.85];
    let dot = (2.0 * k).max(2.0);

    for seg in &roads.segments {
        match &seg.shape {
            Shape::Polyline(pts) => {
                if pts.len() < 2 {
                    continue;
                }
                let p0 = [pts[0][0] as f32, pts[0][1] as f32];
                let d2 = (p0[0] - pxy[0]).powi(2) + (p0[1] - pxy[1]).powi(2);
                if d2 > cull_r2 * 4.0 {
                    continue;
                }
                for win in pts.windows(2) {
                    let a = project([win[0][0] as f32, win[0][1] as f32], pxy, pfwd, [cx, cy], px_per_m);
                    let b = project([win[1][0] as f32, win[1][1] as f32], pxy, pfwd, [cx, cy], px_per_m);
                    draw_segment_dots(out, a, b, bounds, dot, road_col);
                }
            }
            Shape::Curve { pos, .. } => {
                let p0 = eval_curve(pos, 0.0);
                let d2 = (p0[0] - pxy[0]).powi(2) + (p0[1] - pxy[1]).powi(2);
                if d2 > cull_r2 * 4.0 {
                    continue;
                }
                let mut prev = project(p0, pxy, pfwd, [cx, cy], px_per_m);
                for s in 1..=6 {
                    let pt = eval_curve(pos, s as f64 / 6.0);
                    let cur = project(pt, pxy, pfwd, [cx, cy], px_per_m);
                    draw_segment_dots(out, prev, cur, bounds, dot, road_col);
                    prev = cur;
                }
            }
        }
    }

    // Active traffic (yellow) and police (red-blue) markers.
    let msz = (3.5 * k).max(3.0);
    for &(pos, is_police) in traffic {
        let p = project([pos.x, pos.y], pxy, pfwd, [cx, cy], px_per_m);
        if p[0] >= bounds.0 && p[0] <= bounds.2 && p[1] >= bounds.1 && p[1] <= bounds.3 {
            let color = if is_police { [1.0, 0.25, 0.35, 1.0] } else { [1.0, 0.82, 0.2, 1.0] };
            out.push(Rect { x: p[0] - msz * 0.5, y: p[1] - msz * 0.5, w: msz, h: msz, color });
        }
    }

    // Active cargo destination beacon (clamped to minimap edge if distant).
    if let Some(dxy) = dest_xy {
        let mut p = project(dxy, pxy, pfwd, [cx, cy], px_per_m);
        p[0] = p[0].clamp(bounds.0 + 4.0, bounds.2 - 4.0);
        p[1] = p[1].clamp(bounds.1 + 4.0, bounds.3 - 4.0);
        let bsz = (5.0 * k).max(5.0);
        out.push(Rect { x: p[0] - bsz * 0.5, y: p[1] - bsz * 0.5, w: bsz, h: bsz, color: [0.2, 1.0, 0.45, 1.0] });
    }

    // Player truck marker at center (green arrow pointing up).
    let psz = (4.0 * k).max(4.0);
    out.push(Rect { x: cx - psz * 0.5, y: cy - psz * 0.5, w: psz, h: psz, color: [0.25, 1.0, 0.4, 1.0] });
    out.push(Rect { x: cx - psz * 0.25, y: cy - psz * 1.3, w: psz * 0.5, h: psz * 0.9, color: [0.85, 1.0, 0.9, 1.0] });
    text(out, "MAP", mx + 5.0 * k, my + 4.0 * k, k, [0.85, 0.85, 0.85, 0.9]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_up_projection_puts_forward_above_center() {
        let center = [100.0, 100.0];
        let p = project([10.0, 0.0], [0.0, 0.0], [1.0, 0.0], center, 1.0);
        assert!((p[0] - 100.0).abs() < 1e-4);
        assert!((p[1] - 90.0).abs() < 1e-4);
        let right = project([0.0, -10.0], [0.0, 0.0], [1.0, 0.0], center, 1.0);
        assert!((right[0] - 110.0).abs() < 1e-4);
        assert!((right[1] - 100.0).abs() < 1e-4);
    }
}
