//! The test scene, independent of any graphics API: a vertex-coloured terrain
//! strip with a road, and a camera that drives along it and loops.

pub const LENGTH: f32 = 1200.0; // one loop of the road, metres
const SEG_Z: usize = 300;
const SEG_X: usize = 24;
const HALF_WIDTH: f32 = 60.0;
const ROAD: f32 = 4.0;
const TAU: f32 = std::f32::consts::TAU;

#[derive(Clone, Copy)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub color: [f32; 3], // sRGB
}

fn road_x(s: f32) -> f32 {
    18.0 * (TAU * 2.0 * s / LENGTH).sin() + 7.0 * (TAU * 5.0 * s / LENGTH).sin()
}
fn road_y(s: f32) -> f32 {
    6.0 * (TAU * 3.0 * s / LENGTH).sin() + 2.0 * (TAU * 7.0 * s / LENGTH).cos()
}
fn ground_y(s: f32, off: f32) -> f32 {
    let away = ((off.abs() - ROAD * 1.5) / HALF_WIDTH).max(0.0);
    road_y(s) + away * (14.0 + 10.0 * (s * 0.047 + off * 0.11).sin() + 5.0 * (s * 0.13 - off * 0.23).sin())
}
fn point(s: f32, off: f32, lift: f32) -> [f32; 3] {
    [road_x(s) + off, ground_y(s, off) + lift, -s]
}

/// Triangle list (not indexed). The strip covers one loop plus the view distance.
pub fn mesh() -> Vec<Vertex> {
    let mut v = Vec::new();
    let mut quad = |p: [[f32; 3]; 4], c: [f32; 3]| {
        for i in [0, 1, 2, 2, 1, 3] {
            v.push(Vertex { pos: p[i], color: c });
        }
    };
    let ds = LENGTH / SEG_Z as f32;
    for k in 0..SEG_Z + 90 {
        let (s0, s1) = (k as f32 * ds, (k + 1) as f32 * ds);
        for i in 0..SEG_X {
            let off = |i: usize| {
                let t = i as f32 / SEG_X as f32 * 2.0 - 1.0;
                t * t.abs() * HALF_WIDTH
            };
            let (a, b) = (off(i), off(i + 1));
            let m = (s0 % LENGTH) * 0.05 + (a + b) * 0.12;
            let shade = 0.5 + 0.5 * (m.sin() * (m * 2.7).cos());
            let c = [0.22 + 0.10 * shade, 0.40 + 0.16 * shade, 0.18 + 0.06 * shade];
            quad([point(s0, a, 0.0), point(s0, b, 0.0), point(s1, a, 0.0), point(s1, b, 0.0)], c);
        }
        let g = if k % 2 == 0 { 0.27 } else { 0.29 };
        quad(
            [point(s0, -ROAD, 0.05), point(s0, ROAD, 0.05), point(s1, -ROAD, 0.05), point(s1, ROAD, 0.05)],
            [g, g, g + 0.02],
        );
        for (lo, hi, dashed) in [(-ROAD + 0.2, -ROAD + 0.45, false), (ROAD - 0.45, ROAD - 0.2, false), (-0.12, 0.12, true)] {
            if !dashed || k % 2 == 0 {
                quad(
                    [point(s0, lo, 0.09), point(s0, hi, 0.09), point(s1, lo, 0.09), point(s1, hi, 0.09)],
                    [0.85, 0.85, 0.82],
                );
            }
        }
    }
    v
}

pub struct Camera {
    pub eye: [f32; 3],
    pub target: [f32; 3],
}

pub const FOV_Y: f32 = 1.05;
pub const SKY: [f32; 3] = [0.55, 0.70, 0.86];

/// Camera `seconds` into the ride, at 10 m/s.
pub fn camera(seconds: f32) -> Camera {
    let s = (seconds * 10.0) % LENGTH;
    let at = |s: f32, h: f32| [road_x(s), road_y(s) + h, -s];
    Camera { eye: at(s, 2.6), target: at(s + 18.0, 1.4) }
}
