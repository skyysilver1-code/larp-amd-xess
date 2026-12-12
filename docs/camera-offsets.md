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
