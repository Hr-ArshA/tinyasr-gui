/// Generates anti-aliased RGBA icon buffers in pure Rust for the system tray and desktop window.
/// `active = false`: Dark graphite studio badge with crisp off-white microphone silhouette and subtle rim.
/// `active = true`: Broadcast tally red recording badge with white microphone and live dot.
pub fn generate_rgba_icon(size: u32, active: bool) -> Vec<u8> {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let cx = s * 0.5;
    let cy = s * 0.5;
    let half = s * 0.45;
    let corner_r = s * 0.22;

    let (bg_top, bg_bot, rim): ([f32; 3], [f32; 3], [f32; 3]) = if active {
        (
            [220.0, 38.0, 38.0],
            [185.0, 28.0, 28.0],
            [248.0, 113.0, 113.0],
        )
    } else {
        ([34.0, 34.0, 38.0], [20.0, 20.0, 23.0], [72.0, 72.0, 80.0])
    };

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let t = py / s;

            // Signed distance to rounded square (squircle-like studio keycap)
            let qx = (px - cx).abs() - (half - corner_r);
            let qy = (py - cy).abs() - (half - corner_r);
            let out_d =
                (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - corner_r;
            let shape_alpha = (0.6 - out_d).clamp(0.0, 1.0);

            if shape_alpha <= 0.0 {
                continue;
            }

            let mut r = bg_top[0] * (1.0 - t) + bg_bot[0] * t;
            let mut g = bg_top[1] * (1.0 - t) + bg_bot[1] * t;
            let mut b = bg_top[2] * (1.0 - t) + bg_bot[2] * t;

            // 1px subtle border rim
            let rim_mask = (1.15 - (out_d + 0.55).abs()).clamp(0.0, 1.0) * 0.65;
            r = r * (1.0 - rim_mask) + rim[0] * rim_mask;
            g = g * (1.0 - rim_mask) + rim[1] * rim_mask;
            b = b * (1.0 - rim_mask) + rim[2] * rim_mask;

            // Studio microphone capsule
            let cap_w = s * 0.11;
            let cap_top = s * 0.25;
            let cap_bot = s * 0.48;
            let clamped_y = py.clamp(cap_top, cap_bot);
            let cap_dist = ((px - cx).powi(2) + (py - clamped_y).powi(2)).sqrt();
            let cap_mask = (cap_w + 0.55 - cap_dist).clamp(0.0, 1.0);

            // U-shaped cradle
            let arc_cy = s * 0.46;
            let arc_r = s * 0.20;
            let stroke_half = (s * 0.032).max(0.85);
            let arc_d = ((px - cx).powi(2) + (py - arc_cy).powi(2)).sqrt();
            let arc_mask = if py >= arc_cy - s * 0.02 {
                (stroke_half + 0.55 - (arc_d - arc_r).abs()).clamp(0.0, 1.0)
            } else {
                0.0
            };

            // Stem + base
            let stem_top = arc_cy + arc_r;
            let stem_bot = s * 0.76;
            let stem_mask = if py >= stem_top - 0.5 && py <= stem_bot + 0.5 {
                (stroke_half + 0.55 - (px - cx).abs()).clamp(0.0, 1.0)
            } else {
                0.0
            };

            let base_w = s * 0.13;
            let clamped_bx = px.clamp(cx - base_w, cx + base_w);
            let base_d = ((px - clamped_bx).powi(2) + (py - stem_bot).powi(2)).sqrt();
            let base_mask = (stroke_half + 0.55 - base_d).clamp(0.0, 1.0);

            let fg_mask = cap_mask.max(arc_mask).max(stem_mask).max(base_mask);
            r = r * (1.0 - fg_mask) + 250.0 * fg_mask;
            g = g * (1.0 - fg_mask) + 250.0 * fg_mask;
            b = b * (1.0 - fg_mask) + 250.0 * fg_mask;

            // Subtle teal indicator dot when idle, crisp white dot when recording
            let dot_x = s * 0.76;
            let dot_y = s * 0.24;
            let dot_r = if active { s * 0.085 } else { s * 0.065 };
            let dot_d = ((px - dot_x).powi(2) + (py - dot_y).powi(2)).sqrt();
            let dot_mask = (dot_r + 0.5 - dot_d).clamp(0.0, 1.0);
            if dot_mask > 0.0 {
                let (dr, dg, db) = if active {
                    (255.0, 255.0, 255.0)
                } else {
                    (20.0, 184.0, 166.0) // Teal-500
                };
                r = r * (1.0 - dot_mask) + dr * dot_mask;
                g = g * (1.0 - dot_mask) + dg * dot_mask;
                b = b * (1.0 - dot_mask) + db * dot_mask;
            }

            let idx = ((y * size + x) * 4) as usize;
            rgba[idx] = r.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = (shape_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_expected_rgba_buffers_for_idle_and_active_icons() {
        for size in [32u32, 64u32] {
            let idle = generate_rgba_icon(size, false);
            let active = generate_rgba_icon(size, true);

            assert_eq!(idle.len(), (size * size * 4) as usize);
            assert_eq!(active.len(), (size * size * 4) as usize);
            assert_ne!(idle, active, "active recording icon must differ from idle");

            // Corner pixel (0,0) lies outside the rounded squircle -> fully transparent
            assert_eq!(idle[3], 0);
            assert_eq!(active[3], 0);

            // Center pixel lies inside the microphone capsule -> opaque bright white
            let center = (((size / 2) * size + (size / 2)) * 4) as usize;
            assert_eq!(idle[center + 3], 255);
            assert!(idle[center] >= 200);
        }
    }
}
