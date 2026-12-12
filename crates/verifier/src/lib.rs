use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

/// Side length of every unit square.
pub const UNIT_SIDE: f64 = 1.0;

/// Half the side length of a unit square.
pub const HALF_SIDE: f64 = 0.5 * UNIT_SIDE;

/// Numerical tolerance for the SAT overlap test.
/// Pairwise penetrations <= `TOLERANCE` are treated as non-overlapping (touching).
pub const TOLERANCE: f64 = 1e-9;

/// A unit square (side = 1.0) defined by its center `(x, y)` and orientation `theta` (radians).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Square {
    pub x: f64,
    pub y: f64,
    pub theta: f64,
}

impl Square {
    #[inline]
    pub const fn new(x: f64, y: f64, theta: f64) -> Self {
        Self { x, y, theta }
    }

    /// Returns true if all coordinates and angle are finite numbers.
    #[inline]
    pub fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.theta.is_finite()
    }

    /// Returns the 4 corners of the unit square in counter-clockwise order.
    pub fn corners(&self) -> [(f64, f64); 4] {
        let (sin_t, cos_t) = self.theta.sin_cos();
        let ux = HALF_SIDE * cos_t;
        let uy = HALF_SIDE * sin_t;
        let vx = -HALF_SIDE * sin_t;
        let vy = HALF_SIDE * cos_t;

        [
            (self.x - ux - vx, self.y - uy - vy),
            (self.x + ux - vx, self.y + uy - vy),
            (self.x + ux + vx, self.y + uy + vy),
            (self.x - ux + vx, self.y - uy + vy),
        ]
    }

    /// Half-extent of the square's axis-aligned bounding box along both X and Y.
    #[inline]
    pub fn aabb_half_extent(&self) -> f64 {
        let (sin_t, cos_t) = self.theta.sin_cos();
        HALF_SIDE * (cos_t.abs() + sin_t.abs())
    }
}

/// Complete verification summary for a square packing configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct VerificationResult {
    pub valid: bool,
    pub side_length: f64,
    pub overlap_count: usize,
    pub max_penetration: f64,
}

/// Computes the exact penetration depth between two oriented unit squares
/// using the Separating Axis Theorem (SAT) over the 4 candidate edge normals.
///
/// Returns:
/// - `0.0` if the squares are separated or only touching at their boundary.
/// - `> 0.0` equal to the minimum translation distance along edge normals if they overlap.
/// - `f64::INFINITY` if either square contains non-finite values.
pub fn sat_penetration(a: &Square, b: &Square) -> f64 {
    if !a.is_finite() || !b.is_finite() {
        return f64::INFINITY;
    }

    let (sa, ca) = a.theta.sin_cos();
    let (sb, cb) = b.theta.sin_cos();

    // Local orthonormal axes of square A and square B.
    let a1 = (ca, sa);
    let a2 = (-sa, ca);
    let b1 = (cb, sb);
    let b2 = (-sb, cb);

    let dx = b.x - a.x;
    let dy = b.y - a.y;

    let axes = [a1, a2, b1, b2];
    let mut min_overlap = f64::INFINITY;

    for (nx, ny) in axes {
        let ra = HALF_SIDE * ((a1.0 * nx + a1.1 * ny).abs() + (a2.0 * nx + a2.1 * ny).abs());
        let rb = HALF_SIDE * ((b1.0 * nx + b1.1 * ny).abs() + (b2.0 * nx + b2.1 * ny).abs());
        let dist = (dx * nx + dy * ny).abs();
        let overlap = ra + rb - dist;

        if overlap <= 0.0 {
            return 0.0;
        }
        if overlap < min_overlap {
            min_overlap = overlap;
        }
    }

    min_overlap
}

/// Returns `true` if two oriented unit squares strictly overlap beyond [`TOLERANCE`].
#[inline]
pub fn squares_overlap(a: &Square, b: &Square) -> bool {
    sat_penetration(a, b) > TOLERANCE
}

/// Computes the axis-aligned bounding box `(min_x, max_x, min_y, max_y)` containing all squares.
/// Returns `None` if `squares` is empty or contains any non-finite value.
pub fn bounding_box(squares: &[Square]) -> Option<(f64, f64, f64, f64)> {
    if squares.is_empty() {
        return None;
    }

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for sq in squares {
        if !sq.is_finite() {
            return None;
        }
        let h = sq.aabb_half_extent();
        min_x = min_x.min(sq.x - h);
        max_x = max_x.max(sq.x + h);
        min_y = min_y.min(sq.y - h);
        max_y = max_y.max(sq.y + h);
    }

    Some((min_x, max_x, min_y, max_y))
}

/// Computes the exact side length `L` of the smallest axis-aligned square
/// containing all given unit squares.
pub fn bounding_square_side(squares: &[Square]) -> f64 {
    if squares.is_empty() {
        return 0.0;
    }
    match bounding_box(squares) {
        Some((min_x, max_x, min_y, max_y)) => (max_x - min_x).max(max_y - min_y),
        None => f64::INFINITY,
    }
}

/// Verifies a square packing configuration:
/// - Checks that all coordinates and angles are finite.
/// - Checks every pair of squares for overlap via exact SAT with [`TOLERANCE`].
/// - Computes the exact enclosing axis-aligned square side length `L`.
pub fn verify(squares: &[Square]) -> VerificationResult {
    if squares.is_empty() {
        return VerificationResult {
            valid: true,
            side_length: 0.0,
            overlap_count: 0,
            max_penetration: 0.0,
        };
    }

    if squares.iter().any(|sq| !sq.is_finite()) {
        return VerificationResult {
            valid: false,
            side_length: f64::INFINITY,
            overlap_count: 0,
            max_penetration: f64::INFINITY,
        };
    }

    let side_length = bounding_square_side(squares);
    let mut overlap_count = 0usize;
    let mut max_penetration = 0.0f64;

    for i in 0..squares.len() {
        for j in (i + 1)..squares.len() {
            let pen = sat_penetration(&squares[i], &squares[j]);
            if pen > TOLERANCE {
                overlap_count += 1;
                if pen > max_penetration {
                    max_penetration = pen;
                }
            }
        }
    }

    VerificationResult {
        valid: overlap_count == 0,
        side_length,
        overlap_count,
        max_penetration,
    }
}

/// Exports a clean SVG visualization of the packed squares and their enclosing square of side `L`.
pub fn export_svg<P: AsRef<Path>>(
    squares: &[Square],
    side_length: f64,
    path: P,
) -> io::Result<()> {
    let palette = [
        "#3b82f6", // blue
        "#10b981", // emerald
        "#f59e0b", // amber
        "#ef4444", // red
        "#8b5cf6", // violet
        "#06b6d4", // cyan
        "#ec4899", // pink
        "#84cc16", // lime
        "#f97316", // orange
        "#14b8a6", // teal
        "#6366f1", // indigo
        "#eab308", // yellow
    ];

    let canvas_w = 640.0_f64;
    let header_h = 56.0_f64;
    let margin = 40.0_f64;
    let box_px = canvas_w - 2.0 * margin;
    let canvas_h = header_h + box_px + margin;

    let safe_side = if side_length.is_finite() && side_length > 0.0 {
        side_length
    } else {
        1.0
    };

    // Determine world origin so the configuration is centered inside the [0, L] x [0, L] square.
    let (origin_x, origin_y) = match bounding_box(squares) {
        Some((min_x, max_x, min_y, max_y)) => {
            let w = max_x - min_x;
            let h = max_y - min_y;
            let pad_x = (safe_side - w).max(0.0) * 0.5;
            let pad_y = (safe_side - h).max(0.0) * 0.5;
            (min_x - pad_x, min_y - pad_y)
        }
        None => (0.0, 0.0),
    };

    let scale = box_px / safe_side;
    let to_svg = |wx: f64, wy: f64| -> (f64, f64) {
        let sx = margin + (wx - origin_x) * scale;
        let sy = header_h + box_px - (wy - origin_y) * scale;
        (sx, sy)
    };

    let mut svg = String::with_capacity(2048 + squares.len() * 256);
    let _ = writeln!(
        svg,
        r#"<?xml version="1.0" encoding="UTF-8"?>"#
    );
    let _ = writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#,
        w = canvas_w as u32,
        h = canvas_h as u32
    );

    // Light background
    let _ = writeln!(
        svg,
        r##"  <rect width="100%" height="100%" fill="#f8fafc"/>"##
    );

    // Header label with N and L
    let side_text = if side_length.is_finite() {
        format!("{side_length:.8}")
    } else {
        "invalid".to_string()
    };
    let _ = writeln!(
        svg,
        r##"  <text x="{cx:.1}" y="34" text-anchor="middle" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="18" font-weight="600" fill="#0f172a">Square Packing — N = {n}   |   L = {side_text}</text>"##,
        cx = canvas_w * 0.5,
        n = squares.len()
    );

    // Enclosing big square
    let _ = writeln!(
        svg,
        r##"  <rect x="{x:.2}" y="{y:.2}" width="{s:.2}" height="{s:.2}" fill="#ffffff" stroke="#1e293b" stroke-width="2.5"/>"##,
        x = margin,
        y = header_h,
        s = box_px
    );

    // Packed unit squares
    for (idx, sq) in squares.iter().enumerate() {
        if !sq.is_finite() {
            continue;
        }
        let color = palette[idx % palette.len()];
        let corners = sq.corners();
        let mut points = String::new();
        for (k, &(cx, cy)) in corners.iter().enumerate() {
            let (sx, sy) = to_svg(cx, cy);
            if k > 0 {
                points.push(' ');
            }
            let _ = write!(points, "{sx:.2},{sy:.2}");
        }

        let _ = writeln!(
            svg,
            r##"  <polygon points="{points}" fill="{color}" fill-opacity="0.82" stroke="#0f172a" stroke-width="1.5" stroke-linejoin="round"/>"##
        );

        let (scx, scy) = to_svg(sq.x, sq.y);
        let font_size = (scale * 0.22).clamp(9.0, 16.0);
        let _ = writeln!(
            svg,
            r##"  <text x="{scx:.2}" y="{scy:.2}" text-anchor="middle" dominant-baseline="central" font-family="ui-sans-serif, system-ui, sans-serif" font-size="{font_size:.1}" font-weight="600" fill="#0f172a">{idx}</text>"##
        );
    }

    let _ = writeln!(svg, "</svg>");

    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, svg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_4};

    #[test]
    fn optimal_n5_packing_is_valid() {
        // Known optimal packing for N = 5:
        // L = 2 + sqrt(2) / 2 ≈ 2.7071067811865475
        // 4 axis-aligned squares in the 4 corners + 1 central square rotated by 45 degrees.
        let l = 2.0 + FRAC_1_SQRT_2;
        let squares = vec![
            Square::new(0.5, 0.5, 0.0),
            Square::new(l - 0.5, 0.5, 0.0),
            Square::new(0.5, l - 0.5, 0.0),
            Square::new(l - 0.5, l - 0.5, 0.0),
            Square::new(l * 0.5, l * 0.5, FRAC_PI_4),
        ];

        let res = verify(&squares);
        assert!(res.valid, "Optimal N=5 solution must be valid: {res:?}");
        assert_eq!(res.overlap_count, 0);
        assert!(res.max_penetration <= TOLERANCE);
        assert!(
            (res.side_length - l).abs() < 1e-9,
            "Expected L ≈ {l}, got {}",
            res.side_length
        );
    }

    #[test]
    fn optimal_n5_slightly_shrunk_is_invalid() {
        // Shrinking L by 1e-5 forces the 4 corner squares to penetrate the 45-degree central square.
        let l = 2.0 + FRAC_1_SQRT_2 - 1e-5;
        let squares = vec![
            Square::new(0.5, 0.5, 0.0),
            Square::new(l - 0.5, 0.5, 0.0),
            Square::new(0.5, l - 0.5, 0.0),
            Square::new(l - 0.5, l - 0.5, 0.0),
            Square::new(l * 0.5, l * 0.5, FRAC_PI_4),
        ];

        let res = verify(&squares);
        assert!(!res.valid, "Shrunk N=5 solution must be invalid");
        assert_eq!(res.overlap_count, 4);
        assert!(res.max_penetration > TOLERANCE);
    }

    #[test]
    fn touching_squares_within_tolerance_are_valid() {
        let a = Square::new(0.0, 0.0, 0.0);
        let b = Square::new(1.0 - 5e-10, 0.0, 0.0);
        assert!(!squares_overlap(&a, &b));

        let res = verify(&[a, b]);
        assert!(res.valid);
        assert_eq!(res.overlap_count, 0);
    }

    #[test]
    fn overlapping_squares_beyond_tolerance_are_invalid() {
        let a = Square::new(0.0, 0.0, 0.0);
        let b = Square::new(1.0 - 1e-6, 0.0, 0.0);
        assert!(squares_overlap(&a, &b));

        let res = verify(&[a, b]);
        assert!(!res.valid);
        assert_eq!(res.overlap_count, 1);
        assert!((res.max_penetration - 1e-6).abs() < 1e-12);
    }

    #[test]
    fn non_finite_coordinates_are_invalid() {
        let squares = vec![Square::new(0.0, 0.0, 0.0), Square::new(f64::NAN, 1.0, 0.0)];
        let res = verify(&squares);
        assert!(!res.valid);
        assert!(!res.side_length.is_finite());
    }

    #[test]
    fn export_svg_writes_valid_markup() {
        let l = 2.0 + FRAC_1_SQRT_2;
        let squares = vec![
            Square::new(0.5, 0.5, 0.0),
            Square::new(l - 0.5, 0.5, 0.0),
            Square::new(0.5, l - 0.5, 0.0),
            Square::new(l - 0.5, l - 0.5, 0.0),
            Square::new(l * 0.5, l * 0.5, FRAC_PI_4),
        ];

        let tmp = std::env::temp_dir().join("square_evolve_verifier_test.svg");
        export_svg(&squares, l, &tmp).expect("export_svg should succeed");
        let content = fs::read_to_string(&tmp).expect("SVG file should be readable");
        let _ = fs::remove_file(&tmp);

        assert!(content.contains("<svg"));
        assert!(content.contains("</svg>"));
        assert!(content.contains("L = 2.70710678"));
        assert_eq!(content.matches("<polygon ").count(), 5);
    }
}
