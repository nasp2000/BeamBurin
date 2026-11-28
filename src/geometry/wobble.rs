//! Deterministic hand-drawn wobble for paths.
//!
//! Each point is displaced by a smooth, seeded noise field so the same seed,
//! wavelength and amplitude always produce the same result.

use crate::geometry::path::Segment;
use crate::geometry::{CubicBezier, Path, Point2};

use super::warp::warp_path;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WobbleOptions {
    /// Peak displacement in millimetres.
    pub amplitude_mm: f64,
    /// Distance between noise features in millimetres.
    pub wavelength_mm: f64,
    /// Seed for the deterministic noise field.
    pub seed: u64,
}

impl Default for WobbleOptions {
    fn default() -> Self {
        Self {
            amplitude_mm: 0.5,
            wavelength_mm: 4.0,
            seed: 1,
        }
    }
}

impl WobbleOptions {
    pub fn validate(&self) -> Result<(), String> {
        if !self.amplitude_mm.is_finite() || self.amplitude_mm < 0.0 {
            return Err("Wobble amplitude must be zero or a positive number".to_string());
        }
        if !self.wavelength_mm.is_finite() || self.wavelength_mm <= 0.0 {
            return Err("Wobble wavelength must be greater than zero".to_string());
        }
        Ok(())
    }
}

/// Apply a deterministic wobble to a path.
///
/// Returns the original path unchanged when amplitude is zero.
pub fn wobble_path(path: &Path, options: WobbleOptions) -> Result<Path, String> {
    options.validate()?;
    if options.amplitude_mm == 0.0 || path.is_empty() {
        return Ok(path.clone());
    }
    let (min, max) = path_bounds(path).ok_or_else(|| "The path has no bounds".to_string())?;
    let domain = (min, max);
    let seed = options.seed;
    let amp = options.amplitude_mm;
    let freq = 1.0 / options.wavelength_mm;
    warp_path(path, domain, |u, v| {
        let x = min.x + (max.x - min.x).max(1.0) * u;
        let y = min.y + (max.y - min.y).max(1.0) * v;
        let dx = noise2(x * freq, y * freq, seed, 0);
        let dy = noise2(x * freq, y * freq, seed, 1);
        Point2::new(x + dx * amp, y + dy * amp)
    })
}

fn path_bounds(path: &Path) -> Option<(Point2, Point2)> {
    let mut min = Point2::new(f64::INFINITY, f64::INFINITY);
    let mut max = Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut seen = false;
    for segment in &path.segments {
        let cubic = match *segment {
            Segment::Line { from, to } => CubicBezier {
                p0: from,
                p1: from,
                p2: to,
                p3: to,
            },
            Segment::Cubic(cubic) => cubic,
        };
        for point in [cubic.p0, cubic.p1, cubic.p2, cubic.p3] {
            if !point.x.is_finite() || !point.y.is_finite() {
                continue;
            }
            min.x = min.x.min(point.x);
            min.y = min.y.min(point.y);
            max.x = max.x.max(point.x);
            max.y = max.y.max(point.y);
            seen = true;
        }
    }
    seen.then_some((min, max))
}

/// Smooth deterministic 2D value noise in approximately [-1, 1].
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn noise2(x: f64, y: f64, seed: u64, channel: u64) -> f64 {
    let x0 = x.floor() as i64;
    let y0 = y.floor() as i64;
    let xf = x - x0 as f64;
    let yf = y - y0 as f64;
    let u = fade(xf);
    let v = fade(yf);
    let n00 = hash_to_unit(x0, y0, seed, channel);
    let n10 = hash_to_unit(x0 + 1, y0, seed, channel);
    let n01 = hash_to_unit(x0, y0 + 1, seed, channel);
    let n11 = hash_to_unit(x0 + 1, y0 + 1, seed, channel);
    let nx0 = lerp(n00, n10, u);
    let nx1 = lerp(n01, n11, u);
    lerp(nx0, nx1, v)
}

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[allow(clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn hash_to_unit(x: i64, y: i64, seed: u64, channel: u64) -> f64 {
    let mut n = seed ^ channel.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    n ^= (x as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
    n ^= (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    n = mix64(n);
    // map to [-1, 1]
    (n as f64 / u64::MAX as f64) * 2.0 - 1.0
}

fn mix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect_path() -> Path {
        Path::from_points(&[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)], true)
    }

    #[test]
    fn wobble_is_deterministic_for_same_seed() {
        let path = rect_path();
        let options = WobbleOptions {
            amplitude_mm: 0.5,
            wavelength_mm: 4.0,
            seed: 42,
        };
        let a = wobble_path(&path, options).unwrap();
        let b = wobble_path(&path, options).unwrap();
        assert_eq!(a.to_points(), b.to_points());
    }

    #[test]
    fn wobble_changes_with_seed() {
        let path = rect_path();
        let a = wobble_path(
            &path,
            WobbleOptions {
                amplitude_mm: 0.5,
                wavelength_mm: 4.0,
                seed: 1,
            },
        )
        .unwrap();
        let b = wobble_path(
            &path,
            WobbleOptions {
                amplitude_mm: 0.5,
                wavelength_mm: 4.0,
                seed: 2,
            },
        )
        .unwrap();
        assert_ne!(a.to_points(), b.to_points());
    }

    #[test]
    fn zero_amplitude_returns_original() {
        let path = rect_path();
        let wobble = wobble_path(
            &path,
            WobbleOptions {
                amplitude_mm: 0.0,
                wavelength_mm: 4.0,
                seed: 1,
            },
        )
        .unwrap();
        assert_eq!(wobble.to_points(), path.to_points());
    }

    #[test]
    fn invalid_wavelength_is_rejected() {
        let err = wobble_path(
            &rect_path(),
            WobbleOptions {
                amplitude_mm: 0.5,
                wavelength_mm: 0.0,
                seed: 1,
            },
        )
        .unwrap_err();
        assert!(err.contains("wavelength"));
    }
}
