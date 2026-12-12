//! The arithmetic of the vehicle camera's recenter (a tap of the right
//! stick, `vehicle::watch_recenter_button`): which presses are taps, and
//! the heading and pitch it eases from where the camera is to straight
//! behind the vehicle. Plain numbers, so it is tested on its own.

/// A press shorter than this is a tap; a longer one is the title's own
/// look behind and does nothing here.
pub const TAP_MAX_US: u64 = 300_000;

/// How long the camera takes to come round, fast but not a cut.
pub const SECONDS: f32 = 0.28;

/// The recenter is given up on if the camera is not asked for this long
/// after it began (the follow camera is not the one showing).
pub const GIVE_UP_SECONDS: f32 = 1.0;

/// Whether a press from `down_us` to `up_us` is a tap.
pub fn is_tap(down_us: u64, up_us: u64) -> bool {
    up_us.saturating_sub(down_us) < TAP_MAX_US
}

/// The heading and pitch `elapsed` seconds into a recenter that began at
/// `from`, and whether it is done: they ease out (fast, then settling)
/// to 0, 0, the camera straight behind the vehicle.
pub fn at(from: (f32, f32), elapsed: f32) -> ((f32, f32), bool) {
    if !elapsed.is_finite() || elapsed >= SECONDS {
        return ((0.0, 0.0), true);
    }
    let t = (elapsed / SECONDS).clamp(0.0, 1.0);
    let left = (1.0 - t).powi(3);
    ((from.0 * left, from.1 * left), false)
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
    fn it_starts_where_the_camera_is_and_ends_behind_the_vehicle() {
        let from = (1.2, -0.3);
        assert_eq!(at(from, 0.0), (from, false));
        assert_eq!(at(from, SECONDS), ((0.0, 0.0), true));
        assert_eq!(at(from, 5.0), ((0.0, 0.0), true));
        assert_eq!(at(from, f32::NAN), ((0.0, 0.0), true));
    }

    #[test]
    fn it_eases_out_and_never_overshoots() {
        let from = (2.0, 0.5);
        let mut last = from;
        for i in 1..28 {
            let ((h, p), done) = at(from, i as f32 * 0.01);
            assert!(!done);
            assert!(h < last.0 && h > 0.0, "{h} after {}", last.0);
            assert!(p < last.1 && p > 0.0);
            last = (h, p);
        }
        // Fast at first: well past half of the way a quarter in.
        assert!(at(from, SECONDS / 4.0).0.0 < 2.0 * 0.5);
        // The other way round is mirrored.
        let ((h, p), _) = at((-2.0, -0.5), 0.1);
        assert!(h < 0.0 && p < 0.0);
    }
}
