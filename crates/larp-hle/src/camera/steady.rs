//! The arithmetic of holding the camera's angle above the vehicle (the F10
//! option "hold height at speed"): the angle of the camera over the
//! vehicle, and the camera frame turned about the vehicle to a held angle,
//! the camera's position and where it looks together. Plain numbers, so it
//! is tested on its own.

use super::offsets::Matrix;

type V3 = [f32; 3];

/// Closer than this to the vehicle, or further than [`FARTHEST`], is not a
/// follow camera of it and is left alone (metres).
const NEAREST: f32 = 0.5;
const FARTHEST: f32 = 60.0;
/// The camera straight over or under the vehicle has no direction to turn about.
const LEVEL_MIN: f32 = 0.2;

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// `v` turned about the unit `axis` by `angle` radians.
fn rotate(v: V3, axis: V3, angle: f32) -> V3 {
    let (sin, cos) = angle.sin_cos();
    add(add(scale(v, cos), scale(cross(axis, v), sin)), scale(axis, dot(axis, v) * (1.0 - cos)))
}

/// `point` in the axes of the camera `m` (its rows right, forward, up): how
/// far to its right, ahead and up it is.
pub fn relative(m: &Matrix, point: V3) -> V3 {
    let d = sub(point, [m[12], m[13], m[14]]);
    [
        dot(d, [m[0], m[1], m[2]]),
        dot(d, [m[4], m[5], m[6]]),
        dot(d, [m[8], m[9], m[10]]),
    ]
}

/// The place at `rel` (right, ahead, up) in the axes of the camera `m`.
pub fn absolute(m: &Matrix, rel: V3) -> V3 {
    let position = [m[12], m[13], m[14]];
    let right = scale([m[0], m[1], m[2]], rel[0]);
    let ahead = scale([m[4], m[5], m[6]], rel[1]);
    let up = scale([m[8], m[9], m[10]], rel[2]);
    add(add(add(position, right), ahead), up)
}

/// How far (radians, up positive) the camera `m` looks over the line to
/// `pivot`: 0 when it looks straight at it. What the game's own camera
/// changes with speed is this tilt, more than where the camera is.
pub fn aim(m: &Matrix, pivot: V3) -> Option<f32> {
    let over = elevation([m[12], m[13], m[14]], pivot)?;
    Some(m[6].clamp(-1.0, 1.0).asin() + over)
}

/// Looks `by` radians up (down when negative) about the camera's own place:
/// turns the forward and up rows about the right one.
pub fn pitch(m: &mut Matrix, by: f32) {
    let (sin, cos) = by.sin_cos();
    for i in 0..3 {
        let (forward, up) = (m[4 + i], m[8 + i]);
        m[4 + i] = forward * cos + up * sin;
        m[8 + i] = up * cos - forward * sin;
    }
}

/// The angle (radians, up positive) the camera at `camera` is over the
/// level through `pivot`; `None` when it is too near, too far or too
/// nearly straight over the pivot to be a follow camera's.
pub fn elevation(camera: V3, pivot: V3) -> Option<f32> {
    let r = sub(camera, pivot);
    let level = r[0].hypot(r[1]);
    let length = dot(r, r).sqrt();
    if !(length.is_finite() && (NEAREST..=FARTHEST).contains(&length) && level >= LEVEL_MIN) {
        return None;
    }
    Some(r[2].atan2(level))
}

/// `m`'s camera turned about `pivot`, the way a camera orbits, so that its
/// elevation moves `weight` (0 to 1) of the way from what it is to `to`:
/// its position on the sphere about the pivot, and its three directions
/// turned the same, so it looks where it did. Returns whether it moved.
pub fn hold(m: &mut Matrix, pivot: V3, to: f32, weight: f32) -> bool {
    let weight = if weight.is_finite() { weight.clamp(0.0, 1.0) } else { 0.0 };
    let position = [m[12], m[13], m[14]];
    let Some(now) = elevation(position, pivot) else {
        return false;
    };
    let by = (to - now) * weight;
    if !by.is_finite() || by.abs() < 1.0e-5 {
        return false;
    }
    let r = sub(position, pivot);
    let level = r[0].hypot(r[1]);
    // The way the camera lies from the pivot, level; the axis is across it.
    let bearing = [r[0] / level, r[1] / level, 0.0];
    let axis = cross([0.0, 0.0, 1.0], bearing);
    // Turning about this axis lowers the camera for a positive angle.
    let angle = -by;
    let moved = add(pivot, rotate(r, axis, angle));
    for row in 0..3 {
        let v = [m[row * 4], m[row * 4 + 1], m[row * 4 + 2]];
        let v = rotate(v, axis, angle);
        m[row * 4..row * 4 + 3].copy_from_slice(&v);
    }
    m[12..15].copy_from_slice(&moved);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera 6 m behind and 2 m above a pivot at (100, 200, 5), looking
    /// along +x with z up, the rows right, forward, up, position.
    fn camera() -> Matrix {
        [
            0.0, -1.0, 0.0, 0.0, //
            1.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            94.0, 200.0, 7.0, 1.0,
        ]
    }

    const PIVOT: V3 = [100.0, 200.0, 5.0];

    fn at(m: &Matrix) -> V3 {
        [m[12], m[13], m[14]]
    }

    #[test]
    fn the_aim_is_how_far_over_the_pivot_it_looks_and_pitch_changes_it() {
        let mut m = camera();
        // Level, 2 m over a pivot 6 m ahead: looks about 18.4 degrees over it.
        let level = aim(&m, PIVOT).unwrap();
        assert!((level - (2.0f32 / 6.0).atan()).abs() < 1.0e-4, "{level}");
        // Looking 5 degrees up more.
        pitch(&mut m, 5.0f32.to_radians());
        assert!((aim(&m, PIVOT).unwrap() - level - 5.0f32.to_radians()).abs() < 1.0e-4);
        // Still a rotation: forward and up stay perpendicular unit vectors.
        let (f, u) = ([m[4], m[5], m[6]], [m[8], m[9], m[10]]);
        assert!(dot(f, u).abs() < 1.0e-5 && (dot(f, f) - 1.0).abs() < 1.0e-5 && (dot(u, u) - 1.0).abs() < 1.0e-5);
        // And the camera did not move.
        assert_eq!(at(&m), at(&camera()));
        // Turning it back restores it.
        pitch(&mut m, -5.0f32.to_radians());
        assert!((aim(&m, PIVOT).unwrap() - level).abs() < 1.0e-4);
    }

    #[test]
    fn a_place_in_the_camera_s_axes_and_back() {
        let m = camera();
        let rel = relative(&m, PIVOT);
        // Six metres ahead, two below, none aside.
        assert!((rel[0]).abs() < 1.0e-5 && (rel[1] - 6.0).abs() < 1.0e-5 && (rel[2] + 2.0).abs() < 1.0e-5, "{rel:?}");
        let back = absolute(&m, rel);
        for i in 0..3 {
            assert!((back[i] - PIVOT[i]).abs() < 1.0e-4);
        }
    }

    #[test]
    fn the_elevation_is_the_angle_over_the_pivot() {
        let e = elevation(at(&camera()), PIVOT).unwrap();
        assert!((e - 2.0f32.atan2(6.0)).abs() < 1.0e-6);
        assert!(elevation([100.0, 200.0, 25.0], PIVOT).is_none(), "straight over");
        assert!(elevation([100.1, 200.0, 5.0], PIVOT).is_none(), "too near");
        assert!(elevation([900.0, 200.0, 5.0], PIVOT).is_none(), "too far");
        assert!(elevation([f32::NAN, 0.0, 0.0], PIVOT).is_none());
        let low = elevation([94.0, 200.0, 3.0], PIVOT).unwrap();
        assert!(low < 0.0);
    }

    #[test]
    fn holding_a_lower_angle_lowers_the_camera_on_its_sphere_and_looks_up_at_the_pivot_still() {
        let mut m = camera();
        let before = sub(at(&m), PIVOT);
        let radius = dot(before, before).sqrt();
        assert!(hold(&mut m, PIVOT, 0.0, 1.0));
        let after = sub(at(&m), PIVOT);
        // Level with the pivot, the same distance from it, the same bearing.
        assert!(after[2].abs() < 1.0e-4, "{after:?}");
        assert!((dot(after, after).sqrt() - radius).abs() < 1.0e-4);
        assert!(after[0] < 0.0 && after[1].abs() < 1.0e-4);
        // Lowered, it looks up more than level: forward rises.
        assert!(m[6] > 0.0, "forward z {}", m[6]);
        // Still a camera: three perpendicular unit rows.
        let rows = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]];
        for (i, a) in rows.iter().enumerate() {
            assert!((dot(*a, *a) - 1.0).abs() < 1.0e-4);
            for b in &rows[i + 1..] {
                assert!(dot(*a, *b).abs() < 1.0e-4);
            }
        }
        // The right row is level and unchanged: it is the axis' own direction.
        assert!((m[0]).abs() < 1.0e-5 && (m[1] + 1.0).abs() < 1.0e-5 && m[2].abs() < 1.0e-5);
    }

    #[test]
    fn holding_a_higher_angle_raises_it_and_looks_down_more() {
        let mut m = camera();
        let e = elevation(at(&m), PIVOT).unwrap();
        assert!(hold(&mut m, PIVOT, e + 0.3, 1.0));
        let after = elevation(at(&m), PIVOT).unwrap();
        assert!((after - (e + 0.3)).abs() < 1.0e-4, "{after}");
        assert!(m[6] < 0.0, "forward z {}", m[6]);
    }

    #[test]
    fn the_weight_eases_it_and_nothing_to_do_moves_nothing() {
        let e = elevation(at(&camera()), PIVOT).unwrap();
        let mut half = camera();
        assert!(hold(&mut half, PIVOT, 0.0, 0.5));
        let got = elevation(at(&half), PIVOT).unwrap();
        assert!((got - e / 2.0).abs() < 1.0e-4);
        let mut none = camera();
        assert!(!hold(&mut none, PIVOT, 0.0, 0.0));
        assert_eq!(none, camera());
        let mut same = camera();
        assert!(!hold(&mut same, PIVOT, e, 1.0));
        assert_eq!(same, camera());
        let mut far = camera();
        far[12] = 900.0;
        assert!(!hold(&mut far, PIVOT, 0.0, 1.0));
    }

    #[test]
    fn it_works_from_any_side_of_the_pivot() {
        // The camera on the other side, looking along -x.
        let mut m: Matrix = [
            0.0, 1.0, 0.0, 0.0, //
            -1.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            106.0, 200.0, 7.0, 1.0,
        ];
        assert!(hold(&mut m, PIVOT, 0.0, 1.0));
        let after = sub(at(&m), PIVOT);
        assert!(after[2].abs() < 1.0e-4 && after[0] > 0.0);
        assert!(m[6] > 0.0);
    }
}
