//! Default third-person camera offsets while the player rides in a vehicle,
//! build 1.0.2.1 only: distance, height, pitch and zoom, four options of the
//! F10 menu (Controls, Camera) and of `settings.ini`.
//!
//! The title keeps the frame of the camera it renders (the matrix, its rows
//! right, forward, up and position, then at `+0x50` the vertical field of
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

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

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
/// Below this weight nothing is changed.
const NEGLIGIBLE: f32 = 0.0005;

/// The options, as `f32` bits: distance, height, pitch, zoom (the title's
/// own is 0, 0, 0, 1).
static VALUES: [AtomicU32; 4] = [
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(1.0_f32.to_bits()),
];

/// An option of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Distance = 0,
    Height = 1,
    Pitch = 2,
    Zoom = 3,
}

/// The option's value (`crate::settings`); `None` the title's own.
pub fn set(field: Field, value: Option<f64>) {
    let own = if field == Field::Zoom { 1.0 } else { 0.0 };
    let bits = value.map_or(own, |v| v as f32).to_bits();
    if VALUES[field as usize].swap(bits, Ordering::Relaxed) != bits {
        tracing::info!(?field, value = f32::from_bits(bits), "camera: option changed");
    }
}

fn current() -> Offsets {
    let get = |field: Field| f32::from_bits(VALUES[field as usize].load(Ordering::Relaxed));
    Offsets::new(get(Field::Distance), get(Field::Height), get(Field::Pitch), get(Field::Zoom))
}

struct State {
    /// How much of the offsets is in play, 0 to 1.
    weight: f32,
    at: Option<Instant>,
    /// The first frame that was changed has been logged.
    logged: bool,
    /// A frame that was not a camera has been logged.
    warned: bool,
}

static STATE: Mutex<State> = Mutex::new(State { weight: 0.0, at: None, logged: false, warned: false });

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
    let seconds = state.at.replace(now).map_or(0.0, |was| now.duration_since(was).as_secs_f32());
    let offsets = current();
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
            forward = ?&before[4..7],
            up = ?&before[8..11],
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

/// Redirects the call that makes the main viewport, if the image is build
/// 1.0.2.1 (`blake3_hex`).
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        tracing::warn!("camera: not for this build, the vehicle camera options do nothing");
        return;
    }
    // SAFETY: the caller's promise; the bytes are checked to be that call first.
    match unsafe { callhook::redirect_call(base + VIEWPORT_CALL_SITE, base + VIEWPORT_FROM_FRAME, making_viewport) } {
        Ok(()) => {
            // SAFETY: the caller's image, of the build checked above.
            unsafe { vehicle::know_image(base) };
            tracing::info!("camera: hook installed (F10, Controls, Camera)");
        }
        Err(e) => tracing::warn!(error = %e, "camera: not hooked, the vehicle camera options do nothing"),
    }
}
