# Vehicle camera options (F10, Controls, Camera)

Build 1.0.2.1 only. Four options for the default third-person camera while you
ride in a vehicle (driver or passenger). They change at once while the game
runs, and are saved in `settings.ini` like the other F10 options.

| Key | Unit | Choices | Effect |
|---|---|---|---|
| `vehicle_cam_distance` | metres | -2 to 20, steps of 0.25 near 0 | Camera moves back along the view, level (negative: closer) (negative: closer) |
| `vehicle_cam_height` | metres | -2 to 8, steps of 0.25 near 0 | Camera moves straight up (negative: lower) |
| `vehicle_cam_pitch` | degrees | -15 to 30, steps of 1 degree near 0 | View tilts down (negative: up) about the camera's own position |
| `vehicle_cam_zoom` | factor | 0.7 to 2.5, steps of 0.05 near 1 | Above 1 narrows the view (closer), below 1 widens it |

`default` leaves the title's own camera. The offsets are in the camera's own
axes and ease in over about a quarter of a second. First-person views (the
title's own, or F7), cinematic cameras, cutscenes, menus, on foot and aircraft
are left alone. The offsets are applied to the title's own camera frame, just before it is
copied for the viewport, so what else reads that frame (the character's hair)
follows too; the viewport's copy is the fallback. Do not combine with the
upstream field-of-view option.

`play.log.err` says `camera: hook installed`, `camera: option changed` for each
change, and logs the title's camera matrix once at the first frame it changes.
A frame that is not a camera matrix is left alone and logged once.

The title's frame matrix has the rows right, forward, up (z up) and position.

`camera: source frame hook installed` says the source frame is hooked; if it
says `not hooked`, only the viewport follows the offsets.

## Recenter (tap R3)

While you ride in a vehicle (driver or passenger, third person), a quick tap of
the right stick press (R3, or the key or middle click that sends it, `C` by
default) turns the follow camera, in about a quarter of a second, to look where
the vehicle's nose points. The vehicle's direction is read from its transform
in memory, which is searched for by what a transform looks like (the log says
`the vehicle's transform found`); it then checks where the camera ended up and
corrects once or twice if it is not on the nose (and tries the other way round
if the first turn went the wrong way). If the transform is not found it sends
the camera to heading 0 as before. Holding it is the title's own look
behind and nothing else happens. Your distance, height, pitch and zoom stay.
It does nothing on foot, in an aircraft, in first person or in a cutscene.

`play.log` logs `vehicle controls: camera recenter from` with the heading,
pitch and error, and `another pass` / `done` lines after it; send them if the
camera ends anywhere but behind the vehicle.

## Hold height at speed (F10, Picture)

`vehicle_cam_steady`, off by default. While the vehicle is slow or stopped the
camera's angle above it is tracked as you set it; as it speeds up (1.5 to 3 m/s
and above) the camera is turned about the vehicle to keep that angle, so speed
no longer lifts or lowers it. Looking up and down is held while the vehicle
moves. It is applied before the distance, height, pitch and zoom options.
Experimental: it needs the vehicle's transform (see above) and holds the angle
above the vehicle's origin.

## Drive sample (diagnostic)

While you ride, `play.log.err` gets `camera: drive sample (the title's own
camera)` twice a second: speed in metres per second, the camera's height,
its tilt in degrees and the field of view, all as the title has them before
our offsets. Drive from a stop up to speed and back, then send the log: it
shows what speed does to the camera's height and tilt.

## xess.19: what changed

- **Recenter and the height hold now use the live vehicle.** The vehicle's memory holds frozen copies of its place (where it spawned or last stopped) that look like its transform. The search now keeps every candidate near the camera and takes the one that went with the camera once it has moved 4 m (and whose nose points the way it went). Until then (the first metres of a drive) the recenter turns the camera to the way the vehicle has been driving, and does nothing if that is not known yet. The log says `the vehicle's transform found (it went with the camera)` and, on each tap, which source the nose came from.
- **Hold height at speed lets go while you look up or down.** The stick or the mouse's vertical motion releases the hold (and a moment after); the angle you look to becomes the held one. The vehicle's place is smoothed in the camera's own axes so its bounce does not shake the camera. The log has a `camera: height hold` line each second while it is on.
- **F10, Picture: "Vehicle camera: tap R3 to recenter"** (on by default) turns the R3 tap off.

## xess.30

- **Hold height at speed also holds the view's tilt.** The log showed the camera's place over the vehicle stayed put with the hold on, but the tilt of the view still changed with speed (about -1.6 to -7.7 degrees), which moves the scene up and down on screen. The hold now keeps how far over the line to the vehicle the camera looks, as it was when slow. It still lets go while you look up or down.
- **The vehicle's transform is kept at any camera distance** (it was dropped when the camera was more than 30 m away, which the distance option allows); the range is 80 m.
- **Recenter:** the way-it-drives fallback is no longer updated while the recenter itself turns the camera (that made the second and third passes chase a wrong direction).
