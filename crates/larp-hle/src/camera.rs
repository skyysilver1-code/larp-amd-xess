//! Default third-person camera offsets while the player rides in a vehicle,
//! build 1.0.2.1 only: distance, height, pitch and zoom, set in
//! `camera.ini` beside `options.ini` (made on the first start, read again
//! about twice a second so it can be tuned in play).
//!
//! The title keeps the frame of the camera it renders (the matrix, its rows
//! right, up, back and position, then at `+0x50` the vertical field of
//! view), copies it each tick and makes the main viewport from the copy.
//! The one call that does that is redirected and the copy changed: the
//! projection, culling, the upscaler's and frame generation's camera all
//! follow from the viewport, and the title's own frame is not written, so
//! nothing compounds (the same place the field-of-view option of upstream
//! LarpCity hooks). The arithmetic is in [`offsets`].
//!
//! Left alone: the title's first-person views (its own, hood and bumper, or
//! ours, F7), cinematic cameras, cutscenes, menus and any frame that is not
//! a camera matrix, and on foot or in an aircraft.

mod offsets;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use larp_loader::callhook::{self, Regs};

use crate::vehicle::{self, Seat};
use offsets::Offsets;

/// The first 16 hex digits of build 1.0.2.1's BLAKE3 hash.
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

/// `0x144a24896: call 0x140874e80`, the viewport made from a camera frame
/// (`rcx` the viewport, `rdx` the frame).
const VIEWPORT_CALL_SITE: usize = 0x04a2_4896;
const VIEWPORT_FROM_FRAME: usize = 0x0087_4e80;
/// The vertical field of view in a camera frame, degrees (`f32`).
const FRAME_FOV: usize = 0x50;

/// The title's own first-person view mode, as `larp_hle::firstperson` has it.
const FIRST_PERSON_MODE: u32 = 2;

/// The time constant of the ease into the view or out of a seat.
const EASE_SECONDS: f32 = 0.25;
/// How often the file's time is looked at.
const CHECK_EVERY: Duration = Duration::from_millis(500);
/// Below this weight nothing is changed.
const NEGLIGIBLE: f32 = 0.0005;

struct State {
    path: Option<PathBuf>,
    stamp: Option<SystemTime>,
    checked: Option<Instant>,
    offsets: Offsets,
    /// How much of the offsets is in play, 0 to 1.
    weight: f32,
    at: Option<Instant>,
    /// The first frame that was changed has been logged.
    logged: bool,
    /// A frame that was not a camera has been logged.
    warned: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    path: None,
    stamp: None,
    checked: None,
    offsets: Offsets::NONE,
    weight: 0.0,
    at: None,
    logged: false,
    warned: false,
});

/// The folder that holds `camera.ini`: the Larp folder (the parent of `bin`,
/// where `controls.ini` and `options.ini` are), else the folder of the exe.
fn ini_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(bin) = exe.parent()
    {
        if bin.file_name().is_some_and(|n| n.eq_ignore_ascii_case("bin"))
            && let Some(root) = bin.parent()
        {
            return root.join("camera.ini");
        }
        return bin.join("camera.ini");
    }
    PathBuf::from("camera.ini")
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Reads the file again when its time changed (at most every
/// [`CHECK_EVERY`]), and says what it asks for.
fn refresh(state: &mut State, now: Instant) {
    if state.checked.is_some_and(|at| now.duration_since(at) < CHECK_EVERY) {
        return;
    }
    state.checked = Some(now);
    let Some(path) = state.path.clone() else { return };
    let stamp = modified(&path);
    if stamp == state.stamp {
        return;
    }
    state.stamp = stamp;
    let offsets = match std::fs::read_to_string(&path) {
        Ok(text) => offsets::parse(&text),
        Err(_) => Offsets::NONE,
    };
    if offsets != state.offsets {
        tracing::info!(
            distance = offsets.distance,
            height = offsets.height,
            pitch = offsets.pitch,
            zoom = offsets.zoom,
            "camera: {} read",
            path.display()
        );
    }
    state.offsets = offsets;
}

/// The title is not showing a view we change at all, so the offsets leave
/// at once rather than ease: a cutscene or cinematic camera, a menu or
/// pause, or a first-person view (the title's own, or ours).
fn cut() -> bool {
    !vehicle::playing()
        || vehicle::is_cinematic_camera_active()
        || crate::firstperson::on()
        || crate::firstperson::view_mode() == Some(FIRST_PERSON_MODE)
}

/// Changes the frame the viewport is about to be made from.
///
/// # Safety
/// `frame` is the title's local copy of a camera frame: readable and
/// writable, a matrix then the field of view at [`FRAME_FOV`].
unsafe fn adjust(frame: usize) {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let now = Instant::now();
    refresh(&mut state, now);
    let seconds = state.at.replace(now).map_or(0.0, |was| now.duration_since(was).as_secs_f32());
    let offsets = state.offsets;
    if cut() {
        state.weight = 0.0;
    } else {
        // A change of seat eases in or out.
        let riding = matches!(vehicle::seat(), Seat::Driver | Seat::Passenger);
        let target = if riding && !offsets.is_none() { 1.0 } else { 0.0 };
        let part = if seconds == 0.0 { 1.0 } else { 1.0 - (-seconds / EASE_SECONDS).exp() };
        state.weight += (target - state.weight) * part;
        if (state.weight - target).abs() < NEGLIGIBLE {
            state.weight = target;
        }
    }
    let weight = state.weight;
    if weight < NEGLIGIBLE {
        return;
    }
    // SAFETY: the caller's frame; sixteen floats of matrix, unaligned reads and writes.
    let mut matrix = unsafe { (frame as *const offsets::Matrix).read_unaligned() };
    if !offsets::is_camera(&matrix) {
        if !state.warned {
            state.warned = true;
            tracing::warn!(?matrix, "camera: the frame is not a camera matrix, left alone");
        }
        return;
    }
    let before = matrix;
    offsets::apply(&mut matrix, offsets, weight);
    // SAFETY: as above.
    unsafe { (frame as *mut offsets::Matrix).write_unaligned(matrix) };
    let at = (frame + FRAME_FOV) as *mut f32;
    // SAFETY: the same frame's field of view.
    let fov = unsafe { at.read_unaligned() };
    let zoomed = offsets::zoomed(fov, offsets.zoom, weight);
    if zoomed != fov {
        // SAFETY: as above.
        unsafe { at.write_unaligned(zoomed) };
    }
    if !state.logged {
        state.logged = true;
        tracing::info!(
            right = ?&before[0..3],
            up = ?&before[4..7],
            back = ?&before[8..11],
            position = ?&before[12..15],
            fov,
            weight,
            "camera: the first vehicle frame changed (the matrix as the title had it)"
        );
    }
}

/// Before the viewport is made: the camera frame moved by the offsets.
unsafe extern "C" fn making_viewport(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved registers.
    let frame = unsafe { (*regs).rdx } as usize;
    if frame == 0 {
        return;
    }
    // A panic must not cross into the title.
    // SAFETY: the call's second argument, the title's local copy of the camera frame.
    let _ = std::panic::catch_unwind(|| unsafe { adjust(frame) });
}

/// Makes `camera.ini` if there is none, and redirects the call that makes
/// the main viewport, if the image is build 1.0.2.1 (`blake3_hex`).
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        tracing::warn!("camera: not for this build, camera.ini does nothing");
        return;
    }
    let path = ini_path();
    if !path.exists() {
        match std::fs::write(&path, offsets::TEMPLATE) {
            Ok(()) => tracing::info!("camera: {} made (all off)", path.display()),
            Err(e) => tracing::warn!(error = %e, "camera: {} not made", path.display()),
        }
    }
    {
        let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
        state.path = Some(path);
        refresh(&mut state, Instant::now());
    }
    // SAFETY: the caller's promise; the bytes are checked to be that call first.
    match unsafe { callhook::redirect_call(base + VIEWPORT_CALL_SITE, base + VIEWPORT_FROM_FRAME, making_viewport) } {
        Ok(()) => {
            // SAFETY: the caller's image, of the build checked above.
            unsafe { vehicle::know_image(base) };
            tracing::info!("camera: hook installed (camera.ini)");
        }
        Err(e) => tracing::warn!(error = %e, "camera: not hooked, camera.ini does nothing"),
    }
}
