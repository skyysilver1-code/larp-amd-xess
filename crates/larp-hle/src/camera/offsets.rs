//! The arithmetic of the vehicle camera offsets: the `camera.ini` text, and
//! what the offsets do to a camera frame's matrix and field of view. Plain
//! numbers only, so it is tested on its own (`super` does the hooking).

/// The ranges `camera.ini` is held to, so a typo cannot throw the view away.
pub const DISTANCE_RANGE: (f32, f32) = (-5.0, 30.0);
pub const HEIGHT_RANGE: (f32, f32) = (-5.0, 15.0);
pub const PITCH_RANGE: (f32, f32) = (-45.0, 45.0);
pub const ZOOM_RANGE: (f32, f32) = (0.5, 3.0);

/// No view is made wider than this, vertical degrees; none narrower than
/// [`NARROWEST_VERTICAL`].
const WIDEST_VERTICAL: f32 = 130.0;
const NARROWEST_VERTICAL: f32 = 5.0;

/// What the user asked for the third-person view in a vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offsets {
    /// Metres the camera moves back along its own view axis (negative: closer).
    pub distance: f32,
    /// Metres the camera moves up along its own up axis (negative: lower).
    pub height: f32,
    /// Degrees the view tilts down (negative: up), about the camera's own position.
    pub pitch: f32,
    /// A factor on the tangent of the half field of view's inverse: above 1 zooms in.
    pub zoom: f32,
}

impl Offsets {
    /// Everything as the title has it.
    pub const NONE: Offsets = Offsets { distance: 0.0, height: 0.0, pitch: 0.0, zoom: 1.0 };

    pub fn is_none(&self) -> bool {
        *self == Self::NONE
    }
}

impl Default for Offsets {
    fn default() -> Self {
        Self::NONE
    }
}

fn clamped(value: f32, (low, high): (f32, f32)) -> f32 {
    if value.is_finite() { value.clamp(low, high) } else { 0.0 }
}

/// The offsets in the text of a `camera.ini`: `key = value` lines, `;` or
/// `#` starting a comment, keys in any case. A line that is not understood,
/// or has no number, is left out (the title's value stays).
pub fn parse(text: &str) -> Offsets {
    let mut o = Offsets::NONE;
    for line in text.lines() {
        let line = line.split([';', '#']).next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once('=') else { continue };
        let Ok(value) = value.trim().parse::<f32>() else { continue };
        match key.trim().to_ascii_lowercase().as_str() {
            "vehicle_distance" => o.distance = clamped(value, DISTANCE_RANGE),
            "vehicle_height" => o.height = clamped(value, HEIGHT_RANGE),
            "vehicle_pitch" => o.pitch = clamped(value, PITCH_RANGE),
            "vehicle_zoom" => {
                o.zoom = if value.is_finite() { value.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1) } else { 1.0 };
            }
            _ => {}
        }
    }
    o
}

/// A camera frame's matrix: sixteen floats, the rows right, up, back and
/// position in the world (`larp_game::hooks::Viewports::camera`).
pub type Matrix = [f32; 16];

fn row(m: &Matrix, i: usize) -> [f32; 3] {
    [m[i * 4], m[i * 4 + 1], m[i * 4 + 2]]
}

fn set_row(m: &mut Matrix, i: usize, v: [f32; 3]) {
    m[i * 4] = v[0];
    m[i * 4 + 1] = v[1];
    m[i * 4 + 2] = v[2];
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Whether `m` is a camera we know how to move: finite, with right, up and
/// back three perpendicular unit vectors. Anything else is left alone.
pub fn is_camera(m: &Matrix) -> bool {
    if m.iter().any(|f| !f.is_finite()) {
        return false;
    }
    let (r, u, b) = (row(m, 0), row(m, 1), row(m, 2));
    let unit = |v: [f32; 3]| (dot(v, v) - 1.0).abs() < 0.02;
    let square = |a: [f32; 3], c: [f32; 3]| dot(a, c).abs() < 0.02;
    unit(r) && unit(u) && unit(b) && square(r, u) && square(r, b) && square(u, b) && row(m, 3).iter().all(|f| f.abs() < 1.0e7)
}

/// `m` moved and tilted by `offsets`, all in the camera's own axes: back by
/// the distance, up by the height, then the view tilted down by the pitch
/// about the camera's right axis. `weight` (0 to 1) is how much of it: the
/// ease into and out of the view. Rows that are not a camera are not touched.
pub fn apply(m: &mut Matrix, offsets: Offsets, weight: f32) {
    let weight = if weight.is_finite() { weight.clamp(0.0, 1.0) } else { 0.0 };
    if weight == 0.0 || !is_camera(m) {
        return;
    }
    let (up, back, pos) = (row(m, 1), row(m, 2), row(m, 3));
    let (distance, height) = (offsets.distance * weight, offsets.height * weight);
    let moved = [
        pos[0] + back[0] * distance + up[0] * height,
        pos[1] + back[1] * distance + up[1] * height,
        pos[2] + back[2] * distance + up[2] * height,
    ];
    set_row(m, 3, moved);
    let theta = (offsets.pitch * weight).to_radians();
    if theta != 0.0 {
        let (sin, cos) = theta.sin_cos();
        // Forward is minus back. Tilting down: forward' = forward cos - up sin,
        // so back' = back cos + up sin and up' = up cos - back sin.
        let new_back = [
            back[0] * cos + up[0] * sin,
            back[1] * cos + up[1] * sin,
            back[2] * cos + up[2] * sin,
        ];
        let new_up = [
            up[0] * cos - back[0] * sin,
            up[1] * cos - back[1] * sin,
            up[2] * cos - back[2] * sin,
        ];
        set_row(m, 1, new_up);
        set_row(m, 2, new_back);
    }
}

/// The vertical field of view `fov` (degrees) zoomed by `zoom` (above 1
/// narrower), by `weight` of the way. A value that is not a view's is kept.
pub fn zoomed(fov: f32, zoom: f32, weight: f32) -> f32 {
    let weight = if weight.is_finite() { weight.clamp(0.0, 1.0) } else { 0.0 };
    let factor = 1.0 + (zoom - 1.0) * weight;
    if !(1.0..WIDEST_VERTICAL).contains(&fov) || !factor.is_finite() || (factor - 1.0).abs() < 1.0e-4 {
        return fov;
    }
    let made = 2.0 * ((fov.to_radians() / 2.0).tan() / factor).atan();
    made.to_degrees().clamp(NARROWEST_VERTICAL, WIDEST_VERTICAL)
}

/// The text a new `camera.ini` starts with.
pub const TEMPLATE: &str = "\
; Default third-person camera offsets while you ride in a vehicle (driver or
; passenger), LarpCity game build 1.0.2.1 only. 0 (zoom 1) leaves the title's
; own camera. The file is read again about twice a second while the game
; runs: edit it, save, and watch the view change.
; The title's first-person views (hood, bumper, F7) and its cinematic cameras
; are left alone. The offsets are in the camera's own axes, so they follow
; the view whichever way you face.

; Metres the camera moves back (negative: closer). Range -5 to 30.
vehicle_distance = 0

; Metres the camera moves up (negative: lower). Range -5 to 15.
vehicle_height = 0

; Degrees the view tilts down (negative: up). Range -45 to 45.
; If it tilts the wrong way on your build, use the opposite sign.
vehicle_pitch = 0

; Zoom: above 1 narrows the view (closer), below 1 widens it. Range 0.5 to 3.
vehicle_zoom = 1
";

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera at (10, 20, 30) looking along +y with z up: right = +x,
    /// up = +z, back = -y.
    fn camera() -> Matrix {
        [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, -1.0, 0.0, 0.0, //
            10.0, 20.0, 30.0, 1.0,
        ]
    }

    fn forward(m: &Matrix) -> [f32; 3] {
        let b = row(m, 2);
        [-b[0], -b[1], -b[2]]
    }

    #[test]
    fn nothing_asked_changes_nothing() {
        assert!(Offsets::default().is_none());
        assert_eq!(parse(""), Offsets::NONE);
        assert_eq!(parse(TEMPLATE), Offsets::NONE);
        let mut m = camera();
        apply(&mut m, Offsets::NONE, 1.0);
        assert_eq!(m, camera());
        assert_eq!(zoomed(50.0, 1.0, 1.0), 50.0);
    }

    #[test]
    fn the_ini_text_is_read_clamped_and_forgiving() {
        let o = parse("Vehicle_Distance = 3.5 ; back\n# note\nvehicle_height=1\nvehicle_pitch = -4\nvehicle_zoom = 1.25\nbogus = 9\nvehicle_zoom_x");
        assert_eq!(o, Offsets { distance: 3.5, height: 1.0, pitch: -4.0, zoom: 1.25 });
        let wild = parse("vehicle_distance = 999\nvehicle_height = -999\nvehicle_pitch = 400\nvehicle_zoom = 99");
        assert_eq!(wild, Offsets { distance: 30.0, height: -5.0, pitch: 45.0, zoom: 3.0 });
        // A line with no number leaves the title's value; nan and inf are not numbers we take.
        assert_eq!(parse("vehicle_distance = abc\nvehicle_height = nan\nvehicle_zoom = inf"), Offsets::NONE);
    }

    #[test]
    fn distance_moves_the_camera_back_and_height_up() {
        let mut m = camera();
        apply(&mut m, Offsets { distance: 4.0, height: 1.5, ..Offsets::NONE }, 1.0);
        // Back is -y, up is +z.
        assert_eq!(row(&m, 3), [10.0, 16.0, 31.5]);
        // The view's directions are unchanged.
        assert_eq!(row(&m, 0), [1.0, 0.0, 0.0]);
        assert_eq!(row(&m, 1), [0.0, 0.0, 1.0]);
        assert_eq!(row(&m, 2), [0.0, -1.0, 0.0]);
        assert_eq!(m[3], 0.0);
        assert_eq!(m[15], 1.0);
    }

    #[test]
    fn a_positive_pitch_tilts_the_view_down_and_keeps_the_camera_true() {
        let mut m = camera();
        apply(&mut m, Offsets { pitch: 10.0, ..Offsets::NONE }, 1.0);
        let f = forward(&m);
        assert!(f[2] < 0.0, "looking down: {f:?}");
        assert!((f[2] + 10.0_f32.to_radians().sin()).abs() < 1.0e-5);
        assert!(is_camera(&m));
        assert_eq!(row(&m, 3), [10.0, 20.0, 30.0], "tilted about its own position");
        let mut up = camera();
        apply(&mut up, Offsets { pitch: -10.0, ..Offsets::NONE }, 1.0);
        assert!(forward(&up)[2] > 0.0);
    }

    #[test]
    fn the_weight_eases_the_offsets_in_and_a_non_camera_is_left_alone() {
        let mut m = camera();
        apply(&mut m, Offsets { distance: 4.0, height: 2.0, pitch: 10.0, zoom: 1.0 }, 0.5);
        assert_eq!(row(&m, 3), [10.0, 18.0, 31.0]);
        let mut none = camera();
        apply(&mut none, Offsets { distance: 4.0, ..Offsets::NONE }, 0.0);
        assert_eq!(none, camera());
        let mut skewed = camera();
        skewed[0] = 2.0;
        let before = skewed;
        apply(&mut skewed, Offsets { distance: 4.0, ..Offsets::NONE }, 1.0);
        assert_eq!(skewed, before);
        let mut broken = camera();
        broken[14] = f32::NAN;
        assert!(!is_camera(&broken));
    }

    #[test]
    fn zoom_narrows_and_widens_the_view_and_keeps_what_is_not_a_view() {
        assert!(zoomed(50.0, 1.5, 1.0) < 50.0);
        assert!(zoomed(50.0, 0.75, 1.0) > 50.0);
        // Twice the zoom halves the tangent of the half angle.
        let z = zoomed(50.0, 2.0, 1.0);
        assert!(((z.to_radians() / 2.0).tan() * 2.0 - (50.0_f32.to_radians() / 2.0).tan()).abs() < 1.0e-5);
        // Eased halfway it is between.
        let half = zoomed(50.0, 2.0, 0.5);
        assert!(half < 50.0 && half > z);
        assert_eq!(zoomed(0.0, 2.0, 1.0), 0.0);
        assert_eq!(zoomed(150.0, 2.0, 1.0), 150.0);
        assert!(zoomed(f32::NAN, 2.0, 1.0).is_nan());
        assert!(zoomed(50.0, 3.0, 1.0) >= NARROWEST_VERTICAL);
    }
}
