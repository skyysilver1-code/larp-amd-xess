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
mod steady;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};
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

/// `0x140a81b12: call 0x1453af8b0`, the copy of the title's camera frame
/// (the global the camera system writes, `rdx`) into the local one the
/// viewport is made from (`rcx`). Moving the source moves everything that
/// reads it, not only the viewport.
const FRAME_COPY_CALL_SITE: usize = 0x0a81_b12;
const FRAME_COPY: usize = 0x053a_f8b0;

/// The title's own first-person view mode, as `larp_hle::firstperson` has it.
const FIRST_PERSON_MODE: u32 = 2;

/// The time constant of the ease into the view or out of a seat.
const EASE_SECONDS: f32 = 0.25;
/// How often the title's own camera is logged while riding (`sample`).
const SAMPLE_SECONDS: f32 = 0.5;
/// The car is taken as at rest below this speed (m/s) and the held angle is
/// fully in play from twice this.
const REST_SPEED: f32 = 1.5;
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

/// "Hold height at speed" (F10): the camera's angle above the vehicle is kept
/// as it was when the vehicle was slow, so speed does not lift or lower it.
static STEADY: AtomicBool = AtomicBool::new(false);

/// The option's value (`crate::settings`).
pub fn set_steady(on: bool) {
    if STEADY.swap(on, Ordering::Relaxed) != on {
        tracing::info!(on, "camera: hold height at speed changed");
    }
}

static EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);
/// The title's own camera last seen (before our changes): position and
/// forward direction, as `f32` bits, and when (`EPOCH` microseconds, 0: not yet).
static VIEW: [AtomicU32; 6] = [const { AtomicU32::new(0) }; 6];
static VIEW_AT: AtomicU64 = AtomicU64::new(0);
/// The player looked up or down last at this (`EPOCH` microseconds, 0: not yet).
static LOOKED_AT: AtomicU64 = AtomicU64::new(0);
/// The player turned the camera in any direction last at this.
static LOOKED_ABOUT_AT: AtomicU64 = AtomicU64::new(0);
/// The way the vehicle drove: a level unit direction (`f32` bits x, y), and
/// when it was last taken (0: not known).
static TRAVEL: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
static TRAVEL_AT: AtomicU64 = AtomicU64::new(0);
/// The held angle lets go while the player looks up or down, and for this
/// long after, microseconds.
const LOOK_RELEASE_US: u64 = 450_000;
/// Moving at least this fast (m/s), the camera's way is the vehicle's.
const TRAVEL_SPEED: f32 = 3.0;
/// The view is this old, microseconds, and it is no longer the camera's.
const VIEW_STALE_US: u64 = 500_000;

fn publish_view(m: &offsets::Matrix) {
    let now = EPOCH.elapsed().as_micros() as u64 + 1;
    for (slot, v) in VIEW.iter().zip([m[12], m[13], m[14], m[4], m[5], m[6]]) {
        slot.store(v.to_bits(), Ordering::Relaxed);
    }
    VIEW_AT.store(now, Ordering::Release);
}

/// Where the title's own camera is and which way it looks (a direction),
/// as of the last tick; `None` if it has not been seen lately.
pub fn own_view() -> Option<([f32; 3], [f32; 3])> {
    let at = VIEW_AT.load(Ordering::Acquire);
    let now = EPOCH.elapsed().as_micros() as u64 + 1;
    if at == 0 || now.saturating_sub(at) > VIEW_STALE_US {
        return None;
    }
    let get = |i: usize| f32::from_bits(VIEW[i].load(Ordering::Relaxed));
    Some(([get(0), get(1), get(2)], [get(3), get(4), get(5)]))
}

/// The player is turning the camera now (a stick or the mouse), as of this
/// poll: `up_down` if up or down, `about` if in any direction. The held
/// angle lets go of up and down for a moment.
pub fn note_look(up_down: bool, about: bool) {
    let now = EPOCH.elapsed().as_micros() as u64 + 1;
    if up_down {
        LOOKED_AT.store(now, Ordering::Relaxed);
    }
    if about || up_down {
        LOOKED_ABOUT_AT.store(now, Ordering::Relaxed);
    }
}

fn within(stamp: &AtomicU64, us: u64) -> bool {
    let at = stamp.load(Ordering::Relaxed);
    at != 0 && (EPOCH.elapsed().as_micros() as u64 + 1).saturating_sub(at) < us
}

fn looked_within(us: u64) -> bool {
    within(&LOOKED_AT, us)
}

/// The way the vehicle has been driving, a level unit direction, as seen
/// from how the camera that follows it moved; `None` before it has gone
/// anywhere (or when not riding).
pub fn travel_direction() -> Option<[f32; 3]> {
    if TRAVEL_AT.load(Ordering::Acquire) == 0 {
        return None;
    }
    let get = |i: usize| f32::from_bits(TRAVEL[i].load(Ordering::Relaxed));
    Some([get(0), get(1), 0.0])
}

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

/// A camera frame: its matrix and vertical field of view.
type Frame = (offsets::Matrix, f32);

struct State {
    /// How much of the offsets is in play, 0 to 1.
    weight: f32,
    at: Option<Instant>,
    /// The first frame that was changed has been logged.
    logged: bool,
    /// A frame that was not a camera has been logged.
    warned: bool,
    /// The source frame as the title wrote it, and as we left it. If the
    /// frame in memory is still what we left, the title has not written it
    /// again and the offsets are made from the first, so they never pile up.
    base: Option<Frame>,
    out: Option<Frame>,
    /// The source frame was moved this tick, so the viewport's copy is not.
    applied: bool,
    /// The last drive sample: when, and where the title's camera was.
    sample_at: Option<Instant>,
    sample_pos: [f32; 3],
    /// For the held angle: the angle (radians) above the vehicle the camera
    /// had when it was last slow or being looked with, how far the hold is
    /// let in since (0 to 1), where the camera was and when, how fast it
    /// goes (smoothed), where the vehicle is from it in its own axes
    /// (smoothed), and when it was last logged.
    rest: Option<f32>,
    /// Likewise how far over the line to the vehicle the camera looks.
    rest_aim: Option<f32>,
    ramp: f32,
    cam_prev: Option<(Instant, [f32; 3])>,
    speed: f32,
    car_rel: Option<[f32; 3]>,
    hold_logged: Option<Instant>,
    /// Where the camera was and when, for the way the vehicle drove.
    travel_prev: Option<(Instant, [f32; 3])>,
}

static STATE: Mutex<State> = Mutex::new(State {
    weight: 0.0,
    at: None,
    logged: false,
    warned: false,
    base: None,
    out: None,
    applied: false,
    sample_at: None,
    sample_pos: [0.0; 3],
    rest: None,
    rest_aim: None,
    ramp: 0.0,
    cam_prev: None,
    speed: 0.0,
    car_rel: None,
    hold_logged: None,
    travel_prev: None,
});

/// While riding, twice a second: the title's own camera (before the
/// offsets), its height, tilt and field of view, and how fast it moves, so
/// that what speed does to the view can be read off the log.
fn sample(state: &mut State, own: &Frame, weight: f32) {
    let now = Instant::now();
    let due = state.sample_at.is_none_or(|at| now.duration_since(at).as_secs_f32() >= SAMPLE_SECONDS);
    if !due {
        return;
    }
    if cut() || !matches!(vehicle::seat(), Seat::Driver | Seat::Passenger) || !offsets::is_camera(&own.0) {
        state.sample_at = None;
        return;
    }
    let m = &own.0;
    let position = [m[12], m[13], m[14]];
    let speed = state.sample_at.map(|at| {
        let seconds = now.duration_since(at).as_secs_f32().max(1.0e-3);
        let d = [position[0] - state.sample_pos[0], position[1] - state.sample_pos[1], position[2] - state.sample_pos[2]];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() / seconds
    });
    state.sample_at = Some(now);
    state.sample_pos = position;
    tracing::info!(
        speed_mps = ?speed,
        height = position[2],
        tilt_degrees = m[6].clamp(-1.0, 1.0).asin().to_degrees(),
        fov = own.1,
        weight,
        "camera: drive sample (the title's own camera)"
    );
}

/// The time constant of the smoothing of where the vehicle is from the camera.
const CAR_SMOOTH_SECONDS: f32 = 0.25;
/// How long the held angle takes to come back in after a look.
const RAMP_SECONDS: f32 = 0.3;
/// A held angle further than this (radians, 20 degrees) from the camera's is
/// not about speed: it is taken as the new one.
const MOST_HELD_BY: f32 = 0.35;
/// The look is turned back by no more than this (radians, 15 degrees).
const MOST_AIMED_BY: f32 = 0.26;

/// Holds the camera `m`'s angle above the vehicle at what it was when the
/// vehicle was slow, more the faster it goes, and lets go of it while the
/// player looks up or down (and takes the angle looked to as the new one).
/// Whether it moved the camera.
fn steady_hold(state: &mut State, m: &mut offsets::Matrix) -> bool {
    let position = [m[12], m[13], m[14]];
    let now = Instant::now();
    let seconds = match state.cam_prev.replace((now, position)) {
        Some((at, was)) => {
            let seconds = now.duration_since(at).as_secs_f32();
            if seconds > 0.004 {
                let d = [position[0] - was[0], position[1] - was[1], position[2] - was[2]];
                let speed = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() / seconds;
                state.speed += (speed.min(150.0) - state.speed) * 0.25;
            }
            seconds.clamp(0.001, 0.1)
        }
        None => {
            state.speed = 0.0;
            0.016
        }
    };
    let Some((car, _)) = vehicle::car_pose(position) else {
        state.car_rel = None;
        return false;
    };
    // The vehicle's place in the camera's own axes: it hardly changes while
    // the camera follows, so it is smoothed, and a vehicle's bounce does not
    // shake the camera.
    let seen = steady::relative(m, car);
    let k = 1.0 - (-seconds / CAR_SMOOTH_SECONDS).exp();
    let rel = match state.car_rel {
        Some(was) => [was[0] + (seen[0] - was[0]) * k, was[1] + (seen[1] - was[1]) * k, was[2] + (seen[2] - was[2]) * k],
        None => seen,
    };
    state.car_rel = Some(rel);
    let pivot = steady::absolute(m, rel);
    let Some(angle) = steady::elevation(position, pivot) else {
        return false;
    };
    let looking = looked_within(LOOK_RELEASE_US);
    let aimed = steady::aim(m, pivot).unwrap_or(0.0);
    let rest = *state.rest.get_or_insert(angle);
    let letting_go = state.speed < REST_SPEED || looking || (rest - angle).abs() > MOST_HELD_BY;
    if letting_go {
        state.rest = Some(angle);
        state.rest_aim = Some(aimed);
        state.ramp = 0.0;
    } else {
        state.ramp += (1.0 - state.ramp) * (1.0 - (-seconds / RAMP_SECONDS).exp());
    }
    let weight = ((state.speed - REST_SPEED) / REST_SPEED).clamp(0.0, 1.0) * state.ramp;
    if state.hold_logged.is_none_or(|at| now.duration_since(at).as_secs_f32() >= 1.0) {
        state.hold_logged = Some(now);
        tracing::info!(
            speed_mps = state.speed,
            angle_degrees = angle.to_degrees(),
            held_degrees = state.rest.unwrap_or(angle).to_degrees(),
            aim_degrees = aimed.to_degrees(),
            held_aim_degrees = state.rest_aim.unwrap_or(aimed).to_degrees(),
            looking,
            weight,
            "camera: height hold"
        );
    }
    if letting_go {
        return false;
    }
    let moved = steady::hold(m, pivot, state.rest.unwrap_or(angle), weight);
    // Where the camera looks too: the game tilts its view with speed.
    let Some(now_aimed) = steady::aim(m, pivot) else {
        return moved;
    };
    let by = ((state.rest_aim.unwrap_or(now_aimed) - now_aimed) * weight).clamp(-MOST_AIMED_BY, MOST_AIMED_BY);
    if by.abs() > 1.0e-4 {
        steady::pitch(m, by);
        return true;
    }
    moved
}

/// The way the vehicle drives, from how the camera that follows it moves:
/// a level unit direction kept for the recenter, taken from the camera's
/// own place (before any change of ours) every quarter second the camera
/// goes quickly, and not while the player turns the camera about by hand.
fn track_travel(state: &mut State, m: &offsets::Matrix) {
    let now = Instant::now();
    let position = [m[12], m[13], m[14]];
    if crate::vehicle::recentering_now() {
        // The recenter turns the camera about the vehicle: that is not the way it drives.
        state.travel_prev = None;
        return;
    }
    let Some((at, was)) = state.travel_prev else {
        state.travel_prev = Some((now, position));
        return;
    };
    let seconds = now.duration_since(at).as_secs_f32();
    if seconds < 0.25 {
        return;
    }
    state.travel_prev = Some((now, position));
    if within(&LOOKED_ABOUT_AT, LOOK_RELEASE_US) {
        return;
    }
    let (dx, dy) = (position[0] - was[0], position[1] - was[1]);
    let level = dx.hypot(dy);
    if level / seconds >= TRAVEL_SPEED {
        TRAVEL[0].store((dx / level).to_bits(), Ordering::Relaxed);
        TRAVEL[1].store((dy / level).to_bits(), Ordering::Relaxed);
        TRAVEL_AT.store(EPOCH.elapsed().as_micros() as u64 + 1, Ordering::Release);
    }
}

/// Riding in a vehicle in a view we change (not first person, a cutscene or a menu).
fn riding_now() -> bool {
    !cut() && matches!(vehicle::seat(), Seat::Driver | Seat::Passenger)
}

fn same(a: &Frame, b: &Frame) -> bool {
    a.1.to_bits() == b.1.to_bits() && a.0.iter().zip(&b.0).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// One tick of the ease: how much of the offsets is in play now, 0 to 1.
fn step(state: &mut State, offsets: Offsets) -> f32 {
    let now = Instant::now();
    let seconds = state.at.replace(now).map_or(0.0, |was| now.duration_since(was).as_secs_f32());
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
    state.weight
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
    if std::mem::take(&mut state.applied) {
        // The source frame was moved this tick and the copy has it.
        return;
    }
    let offsets = current();
    let weight = step(&mut state, offsets);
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

/// Moves the title's source camera frame (the one the local copy and so
/// the viewport are made from), by the offsets; puts it back when they are
/// not in play.
///
/// # Safety
/// `frame` is the title's camera frame global: readable and writable, a
/// matrix then the field of view at [`FRAME_FOV`].
unsafe fn adjust_source(frame: usize) {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let offsets = current();
    let weight = step(&mut state, offsets);
    let at = (frame + FRAME_FOV) as *mut f32;
    // SAFETY: the caller's frame; sixteen floats of matrix, then the field of view.
    let found: Frame = unsafe { ((frame as *const offsets::Matrix).read_unaligned(), at.read_unaligned()) };
    // Still what we left: the title has not written it since, so start from its own.
    let ours = matches!(&state.out, Some(out) if same(out, &found));
    let input = if ours { state.base.unwrap_or(found) } else { found };
    state.base = Some(input);
    state.out = None;
    state.applied = false;
    sample(&mut state, &input, weight);
    let put = |frame_in: &Frame| {
        // SAFETY: as above.
        unsafe {
            (frame as *mut offsets::Matrix).write_unaligned(frame_in.0);
            at.write_unaligned(frame_in.1);
        }
    };
    let camera = offsets::is_camera(&input.0);
    if camera {
        publish_view(&input.0);
    }
    let mut made = input;
    let mut changed = false;
    if camera {
        if riding_now() {
            track_travel(&mut state, &input.0);
        } else {
            state.travel_prev = None;
            TRAVEL_AT.store(0, Ordering::Release);
        }
        if STEADY.load(Ordering::Relaxed) && riding_now() {
            changed |= steady_hold(&mut state, &mut made.0);
        } else {
            state.cam_prev = None;
            state.rest = None;
            state.rest_aim = None;
            state.ramp = 0.0;
            state.speed = 0.0;
            state.car_rel = None;
        }
        if weight >= NEGLIGIBLE {
            offsets::apply(&mut made.0, offsets, weight);
            made.1 = offsets::zoomed(input.1, offsets.zoom, weight);
            changed = true;
        }
    } else if weight >= NEGLIGIBLE && !state.warned {
        state.warned = true;
        tracing::warn!(matrix = ?input.0, "camera: the source frame is not a camera matrix, left alone");
    }
    if !changed {
        if ours {
            put(&input);
        }
        return;
    }
    put(&made);
    state.out = Some(made);
    state.applied = true;
    if !state.logged {
        state.logged = true;
        tracing::info!(
            right = ?&input.0[0..3],
            forward = ?&input.0[4..7],
            up = ?&input.0[8..11],
            position = ?&input.0[12..15],
            fov = input.1,
            weight,
            "camera: the first vehicle frame changed (the source frame as the title had it)"
        );
    }
}

/// Before the title copies its camera frame: the source moved by the offsets.
unsafe extern "C" fn copying_frame(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved registers.
    let frame = unsafe { (*regs).rdx } as usize;
    if frame == 0 {
        return;
    }
    // A panic must not cross into the title.
    // SAFETY: the call's second argument, the source camera frame.
    let _ = std::panic::catch_unwind(|| unsafe { adjust_source(frame) });
}

/// Before the viewport is made: the camera frame moved by the offsets, if
/// the source was not (the fallback).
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
        Err(e) => {
            tracing::warn!(error = %e, "camera: not hooked, the vehicle camera options do nothing");
            return;
        }
    }
    // SAFETY: as above.
    match unsafe { callhook::redirect_call(base + FRAME_COPY_CALL_SITE, base + FRAME_COPY, copying_frame) } {
        Ok(()) => tracing::info!("camera: source frame hook installed (what reads the camera follows the offsets)"),
        Err(e) => tracing::warn!(error = %e, "camera: the source frame is not hooked, only the viewport follows the offsets"),
    }
}
