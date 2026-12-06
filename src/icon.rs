/// Generates anti-aliased RGBA icon buffers in pure Rust for the system tray and desktop window.
/// `active = false`: Indigo/blue circular studio microphone icon.
/// `active = true`: Vibrant crimson/red recording microphone icon with live status dot.
pub fn generate_rgba_icon(size: u32, active: bool) -> Vec<u8> {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let cx = s * 0.5;
    let cy = s * 0.5;
    let radius = s * 0.46;

    let (bg_top, bg_bot): ([f32; 3], [f32; 3]) = if active {
        ([239.0, 68.0, 68.0], [185.0, 28.0, 28.0]) // Red-500 -> Red-700
    } else {
        ([79.0, 70.0, 229.0], [37.0, 99.0, 235.0]) // Indigo-600 -> Blue-600
    };

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let t = py / s;

            let dx = px - cx;
            let dy = py - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let circle_alpha = (radius + 0.6 - dist).clamp(0.0, 1.0);

            if circle_alpha <= 0.0 {
                continue;
            }

            let mut r = bg_top[0] * (1.0 - t) + bg_bot[0] * t;
            let mut g = bg_top[1] * (1.0 - t) + bg_bot[1] * t;
            let mut b = bg_top[2] * (1.0 - t) + bg_bot[2] * t;

            // Studio microphone capsule (rounded vertical pill)
            let cap_w = s * 0.115;
            let cap_top = s * 0.25;
            let cap_bot = s * 0.49;
            let clamped_y = py.clamp(cap_top, cap_bot);
            let cap_dist = ((px - cx).powi(2) + (py - clamped_y).powi(2)).sqrt();
            let cap_mask = (cap_w + 0.55 - cap_dist).clamp(0.0, 1.0);

            // U-shaped cradle around lower half of capsule
            let arc_cy = s * 0.47;
            let arc_r = s * 0.205;
            let stroke_half = (s * 0.032).max(0.85);
            let arc_d = ((px - cx).powi(2) + (py - arc_cy).powi(2)).sqrt();
            let arc_mask = if py >= arc_cy - s * 0.02 {
                (stroke_half + 0.55 - (arc_d - arc_r).abs()).clamp(0.0, 1.0)
            } else {
                0.0
            };

            // Vertical stem + horizontal base
            let stem_top = arc_cy + arc_r;
            let stem_bot = s * 0.77;
            let stem_mask = if py >= stem_top - 0.5 && py <= stem_bot + 0.5 {
                (stroke_half + 0.55 - (px - cx).abs()).clamp(0.0, 1.0)
            } else {
                0.0
            };

            let base_w = s * 0.14;
            let base_y = stem_bot;
            let clamped_bx = px.clamp(cx - base_w, cx + base_w);
            let base_d = ((px - clamped_bx).powi(2) + (py - base_y).powi(2)).sqrt();
            let base_mask = (stroke_half + 0.55 - base_d).clamp(0.0, 1.0);

            let fg_mask = cap_mask.max(arc_mask).max(stem_mask).max(base_mask);
            r = r * (1.0 - fg_mask) + 255.0 * fg_mask;
            g = g * (1.0 - fg_mask) + 255.0 * fg_mask;
            b = b * (1.0 - fg_mask) + 255.0 * fg_mask;

            // Live white/amber indicator badge in top-right when actively dictating
            if active {
                let bx = s * 0.77;
                let by = s * 0.23;
                let br = s * 0.14;
                let bd = ((px - bx).powi(2) + (py - by).powi(2)).sqrt();
                let badge = (br + 0.5 - bd).clamp(0.0, 1.0);
                if badge > 0.0 {
                    r = r * (1.0 - badge) + 254.0 * badge;
                    g = g * (1.0 - badge) + 240.0 * badge;
                    b = b * (1.0 - badge) + 138.0 * badge;
                }
            }

            let idx = ((y * size + x) * 4) as usize;
            rgba[idx] = r.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.round().clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = (circle_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    rgba
}
