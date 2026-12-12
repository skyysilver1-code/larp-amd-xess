//! The arithmetic of the vehicle camera's recenter (a tap of the right
//! stick, `vehicle::watch_recenter_button`): which presses are taps, how a
//! vehicle's transform is told in its memory, how far the camera is from
//! where the vehicle's nose points, and the heading and pitch eased to
//! turn it there. Plain numbers, so it is tested on its own.

/// A press shorter than this is a tap; a longer one is the title's own
/// look behind and does nothing here.
pub const TAP_MAX_US: u64 = 300_000;

/// How long the camera takes to come round, fast but not a cut.
pub const SECONDS: f32 = 0.28;

/// How long the camera is held where it was sent before it is looked at
/// again: it follows its heading a little late.
pub const SETTLE_SECONDS: f32 = 0.18;

/// The recenter is given up on if the camera is not asked for this long
/// after it began (the follow camera is not the one showing).
pub const GIVE_UP_SECONDS: f32 = 2.0;

/// Radians of error left that need no further pass.
pub const GOOD_ENOUGH: f32 = 0.10;

/// Most passes after the first.
pub const MAX_PASSES: u8 = 2;

/// Whether a press from `down_us` to `up_us` is a tap.
pub fn is_tap(down_us: u64, up_us: u64) -> bool {
    up_us.saturating_sub(down_us) < TAP_MAX_US
}

/// `angle` (radians) as the same direction in (-pi, pi].
pub fn wrap(angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    let turned = angle.rem_euclid(std::f32::consts::TAU);
    if turned > std::f32::consts::PI { turned - std::f32::consts::TAU } else { turned }
}

/// The direction (radians, counter-clockwise from +x, z up) a level
/// `forward` points; `None` when it points too nearly straight up or down
/// to say.
pub fn yaw(forward: [f32; 2]) -> Option<f32> {
    let length = forward[0].hypot(forward[1]);
    (length.is_finite() && length > 0.1).then(|| forward[1].atan2(forward[0]))
}

/// How far (radians, signed) the camera, looking along `camera`, has to
/// turn to look along `car`.
pub fn error(car: f32, camera: f32) -> f32 {
    wrap(car - camera)
}

/// The heading to send the camera to, from its `heading` now: moved by the
/// `error`, one radian of heading for one of the camera's turn, in the
/// direction `sign` (+1 or -1).
pub fn heading_for(heading: f32, error: f32, sign: f32) -> f32 {
    heading + sign * error
}

/// Whether a pass left too much of `before` for its sign to be right: the
/// error is nearly as large (or larger) than it was.
pub fn sign_was_wrong(before: f32, after: f32) -> bool {
    after.abs() > 0.6 * before.abs()
}

/// A transform's four rows (right, forward, up, position).
pub type Rows = [[f32; 4]; 4];

fn dot(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Whether `rows` is the transform of something in the world near `near`
/// (within `within` metres): the first three rows three perpendicular
/// unit vectors, the last a position that is not the origin.
pub fn is_transform(rows: &Rows, near: [f32; 3], within: f32) -> bool {
    if rows.iter().flatten().any(|f| !f.is_finite()) {
        return false;
    }
    let unit = |r: &[f32; 4]| (dot(r, r) - 1.0).abs() < 0.02;
    let square = |a: &[f32; 4], b: &[f32; 4]| dot(a, b).abs() < 0.02;
    let (r, f, u, p) = (&rows[0], &rows[1], &rows[2], &rows[3]);
    if !(unit(r) && unit(f) && unit(u) && square(r, f) && square(r, u) && square(f, u)) {
        return false;
    }
    if dot(p, p) < 1.0e-4 {
        return false;
    }
    let d = [p[0] - near[0], p[1] - near[1], p[2] - near[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() <= within
}

/// The distance from `rows`' position to `near`.
pub fn distance(rows: &Rows, near: [f32; 3]) -> f32 {
    let p = &rows[3];
    let d = [p[0] - near[0], p[1] - near[1], p[2] - near[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// How far from the camera's own move the move of a candidate transform is,
/// as a part of the camera's move, if the candidate is a vehicle the camera
/// follows: it moved with the camera (the camera trails the vehicle, so
/// the two moves are alike) and its forward row points the way it moved.
/// `None` when the camera has not moved far enough to tell, or the
/// candidate did not move with it (a frozen copy, another vehicle).
pub fn live_score(camera_move: [f32; 3], candidate_move: [f32; 3], forward: [f32; 3]) -> Option<f32> {
    let length = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let travelled = length(camera_move);
    if !(travelled.is_finite() && travelled >= MOVE_TO_TELL) {
        return None;
    }
    let off = [
        candidate_move[0] - camera_move[0],
        candidate_move[1] - camera_move[1],
        candidate_move[2] - camera_move[2],
    ];
    let score = length(off) / travelled;
    if !(score.is_finite() && score <= LIVE_WITHIN) {
        return None;
    }
    // Moving forward: its nose points the way it went.
    let went = length(candidate_move);
    let along = (forward[0] * candidate_move[0] + forward[1] * candidate_move[1] + forward[2] * candidate_move[2]) / went;
    (along > 0.8).then_some(score)
}

/// The camera has to have moved this far (metres) for a candidate's move
/// to be told from a frozen one's.
pub const MOVE_TO_TELL: f32 = 4.0;
/// A live candidate's move is within this part of the camera's move of it.
pub const LIVE_WITHIN: f32 = 0.3;

/// The heading and pitch `elapsed` seconds into a pass that began at
/// `from` and is going to `to`, and whether it has arrived: it eases out
/// (fast, then settling).
pub fn at(from: (f32, f32), to: (f32, f32), elapsed: f32) -> ((f32, f32), bool) {
    if !elapsed.is_finite() || elapsed >= SECONDS {
        return (to, true);
    }
    let t = (elapsed / SECONDS).clamp(0.0, 1.0);
    let left = (1.0 - t).powi(3);
    ((to.0 + (from.0 - to.0) * left, to.1 + (from.1 - to.1) * left), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_press_is_a_tap_and_a_hold_is_not() {
        assert!(is_tap(1_000, 100_000));
        assert!(!is_tap(1_000, 400_000));
        assert!(is_tap(5, 5));
        // A clock that went backwards is no hold.
        assert!(is_tap(900, 100));
    }

    #[test]
    fn angles_are_wrapped_to_the_short_way_round() {
        use std::f32::consts::PI;
        assert!((wrap(0.5) - 0.5).abs() < 1.0e-6);
        assert!((wrap(2.0 * PI + 0.25) - 0.25).abs() < 1.0e-5);
        assert!((wrap(-2.0 * PI - 0.25) + 0.25).abs() < 1.0e-5);
        assert!((wrap(3.5) - (3.5 - 2.0 * PI)).abs() < 1.0e-5);
        assert!((wrap(-3.5) - (2.0 * PI - 3.5)).abs() < 1.0e-5);
        assert_eq!(wrap(f32::NAN), 0.0);
        assert!(wrap(PI).abs() <= PI + 1.0e-6);
    }

    #[test]
    fn the_yaw_of_a_level_direction_and_none_for_a_vertical_one() {
        assert_eq!(yaw([1.0, 0.0]), Some(0.0));
        assert!((yaw([0.0, 1.0]).unwrap() - std::f32::consts::FRAC_PI_2).abs() < 1.0e-6);
        assert!((yaw([-1.0, 0.0]).unwrap().abs() - std::f32::consts::PI).abs() < 1.0e-6);
        assert_eq!(yaw([0.01, 0.0]), None);
        assert_eq!(yaw([f32::NAN, 0.0]), None);
    }

    #[test]
    fn the_error_is_how_far_the_camera_must_turn_to_look_where_the_car_does() {
        // Car along +y, camera along +x: a quarter turn counter-clockwise.
        let e = error(std::f32::consts::FRAC_PI_2, 0.0);
        assert!((e - std::f32::consts::FRAC_PI_2).abs() < 1.0e-6);
        // The other way round, the short way.
        let e = error(-3.0, 3.0);
        assert!(e > 0.0 && e < 0.3, "{e}");
        assert_eq!(error(1.0, 1.0), 0.0);
    }

    #[test]
    fn the_heading_moves_by_the_error_in_the_sign_asked() {
        assert!((heading_for(1.0, 0.5, 1.0) - 1.5).abs() < 1.0e-6);
        assert!((heading_for(1.0, 0.5, -1.0) - 0.5).abs() < 1.0e-6);
    }

    #[test]
    fn a_pass_that_left_most_of_the_error_had_the_wrong_sign() {
        assert!(sign_was_wrong(1.0, 2.0));
        assert!(sign_was_wrong(1.0, 0.9));
        assert!(sign_was_wrong(-1.0, 1.0));
        assert!(!sign_was_wrong(1.0, 0.05));
        assert!(!sign_was_wrong(-1.0, -0.3));
    }

    fn car() -> Rows {
        [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [100.0, 200.0, 5.0, 1.0],
        ]
    }

    #[test]
    fn a_transform_near_the_camera_is_told_from_one_that_is_not() {
        let near = [104.0, 196.0, 8.0];
        assert!(is_transform(&car(), near, 12.0));
        assert!(!is_transform(&car(), near, 3.0));
        assert!((distance(&car(), near) - (16.0f32 + 16.0 + 9.0).sqrt()).abs() < 1.0e-5);
        let mut skewed = car();
        skewed[1] = [1.0, 1.0, 0.0, 0.0];
        assert!(!is_transform(&skewed, near, 12.0));
        let mut broken = car();
        broken[3][0] = f32::NAN;
        assert!(!is_transform(&broken, near, 12.0));
        // A local transform at the origin is not a place in the world.
        let mut local = car();
        local[3] = [0.0, 0.0, 0.0, 1.0];
        assert!(!is_transform(&local, [1.0, 1.0, 1.0], 12.0));
        // A rotated car is still one.
        let mut turned = car();
        turned[0] = [0.0, -1.0, 0.0, 0.0];
        turned[1] = [1.0, 0.0, 0.0, 0.0];
        assert!(is_transform(&turned, near, 12.0));
    }

    #[test]
    fn a_pass_starts_where_the_camera_is_and_ends_where_it_was_sent() {
        let from = (1.2, -0.3);
        let to = (2.0, 0.0);
        assert_eq!(at(from, to, 0.0), (from, false));
        assert_eq!(at(from, to, SECONDS), (to, true));
        assert_eq!(at(from, to, 5.0), (to, true));
        assert_eq!(at(from, to, f32::NAN), (to, true));
    }

    #[test]
    fn a_pass_eases_out_and_never_overshoots() {
        let from = (2.0, 0.5);
        let to = (0.0, 0.0);
        let mut last = from;
        for i in 1..28 {
            let ((h, p), done) = at(from, to, i as f32 * 0.01);
            assert!(!done);
            assert!(h < last.0 && h > 0.0, "{h} after {}", last.0);
            assert!(p < last.1 && p > 0.0);
            last = (h, p);
        }
        // Fast at first: well past half of the way a quarter in.
        assert!(at(from, to, SECONDS / 4.0).0.0 < 2.0 * 0.5);
        // Going the other way round is mirrored.
        let ((h, _), _) = at((-2.0, 0.0), (0.0, 0.0), 0.1);
        assert!(h < 0.0);
        let ((h, _), _) = at((0.0, 0.0), (2.0, 0.0), 0.1);
        assert!(h > 0.0 && h < 2.0);
    }

    #[test]
    fn a_frozen_copy_is_not_live_and_a_vehicle_that_went_with_the_camera_is() {
        let went = [10.0, 0.0, 0.0];
        let nose = [1.0, 0.0, 0.0];
        // Went along with the camera, nose along its move.
        assert!(live_score(went, [9.5, 0.2, 0.0], nose).is_some_and(|s| s < 0.1));
        // A frozen copy did not move.
        assert_eq!(live_score(went, [0.0, 0.0, 0.0], nose), None);
        // Moved, but not with the camera (another vehicle).
        assert_eq!(live_score(went, [0.0, 10.0, 0.0], nose), None);
        // Went with the camera, but its "forward" is its side: not the nose.
        assert_eq!(live_score(went, [10.0, 0.0, 0.0], [0.0, 1.0, 0.0]), None);
        // The camera has not moved far enough to tell.
        assert_eq!(live_score([1.0, 0.0, 0.0], [1.0, 0.0, 0.0], nose), None);
    }
}
