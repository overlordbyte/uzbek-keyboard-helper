//! The application icon: a small, rounded Uzbekistan flag drawn in code, so
//! the binary carries no image files or decoders.

const BLUE: [u8; 3] = [0x00, 0x99, 0xB5];
const RED: [u8; 3] = [0xCE, 0x11, 0x26];
const WHITE: [u8; 3] = [0xFF, 0xFF, 0xFF];
const GREEN: [u8; 3] = [0x1E, 0xB5, 0x3A];

/// Samples per pixel along each axis, for anti-aliasing.
const SS: usize = 4;

/// Renders the icon as `size × size` straight (non-premultiplied) RGBA pixels.
///
/// When `active` is false the flag is drawn in grey, which is how the tray
/// shows that replacement is paused.
pub fn rgba(size: usize, active: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(size * size * 4);
    let n = (size * SS) as f32;

    for py in 0..size {
        for px in 0..size {
            let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = ((px * SS + sx) as f32 + 0.5) / n;
                    let y = ((py * SS + sy) as f32 + 0.5) / n;
                    if let Some(c) = sample(x, y) {
                        let c = if active { c } else { grey(c) };
                        r += u32::from(c[0]);
                        g += u32::from(c[1]);
                        b += u32::from(c[2]);
                        a += 1;
                    }
                }
            }
            let samples = (SS * SS) as u32;
            match (r.checked_div(a), g.checked_div(a), b.checked_div(a)) {
                (Some(r), Some(g), Some(b)) => {
                    out.extend_from_slice(&[r as u8, g as u8, b as u8, (a * 255 / samples) as u8])
                }
                _ => out.extend_from_slice(&[0, 0, 0, 0]),
            }
        }
    }
    out
}

/// The colour at normalized coordinates, or `None` outside the rounded shape.
fn sample(x: f32, y: f32) -> Option<[u8; 3]> {
    if !inside_rounded_square(x, y, 0.18) {
        return None;
    }

    // Crescent and stars on the blue band.
    if y < 0.33 {
        let in_moon = dist(x, y, 0.24, 0.165) < 0.115 && dist(x, y, 0.29, 0.165) >= 0.1;
        let in_star = [
            (0.48, 0.1),
            (0.62, 0.1),
            (0.76, 0.1),
            (0.55, 0.22),
            (0.69, 0.22),
        ]
        .iter()
        .any(|&(sx, sy)| dist(x, y, sx, sy) < 0.035);
        return Some(if in_moon || in_star { WHITE } else { BLUE });
    }

    Some(match y {
        y if y < 0.37 => RED,
        y if y < 0.63 => WHITE,
        y if y < 0.67 => RED,
        _ => GREEN,
    })
}

fn inside_rounded_square(x: f32, y: f32, radius: f32) -> bool {
    let cx = x.clamp(radius, 1.0 - radius);
    let cy = y.clamp(radius, 1.0 - radius);
    dist(x, y, cx, cy) <= radius
}

fn dist(x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    ((x0 - x1).powi(2) + (y0 - y1).powi(2)).sqrt()
}

fn grey([r, g, b]: [u8; 3]) -> [u8; 3] {
    let l = (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)) as u8;
    // Lift and flatten the contrast so the paused icon reads as "inactive".
    let l = 90 + l / 2;
    [l, l, l]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_expected_size_and_transparent_corners() {
        for size in [16, 20, 24, 32, 64] {
            let px = rgba(size, true);
            assert_eq!(px.len(), size * size * 4);
            assert!(
                px[3] < 32,
                "top-left corner is (nearly) transparent at {size}px"
            );
        }
    }

    #[test]
    fn stripes_have_flag_colours() {
        let size = 32;
        let px = rgba(size, true);
        let at = |x: usize, y: usize| {
            let i = (y * size + x) * 4;
            [px[i], px[i + 1], px[i + 2], px[i + 3]]
        };
        assert_eq!(at(16, 16), [WHITE[0], WHITE[1], WHITE[2], 255]);
        assert_eq!(at(16, 28), [GREEN[0], GREEN[1], GREEN[2], 255]);
        assert_eq!(at(28, 8)[..3], BLUE);
    }

    #[test]
    fn inactive_icon_is_grey() {
        let px = rgba(16, false);
        assert!(
            px.as_chunks::<4>()
                .0
                .iter()
                .all(|[r, g, b, _]| r == g && g == b)
        );
    }
}
