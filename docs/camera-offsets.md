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
are left alone. The hook is the same place as the upstream field-of-view
option, so do not combine the two.

`play.log.err` says `camera: hook installed`, `camera: option changed` for each
change, and logs the title's camera matrix once at the first frame it changes.
A frame that is not a camera matrix is left alone and logged once.

The title's frame matrix has the rows right, forward, up (z up) and position.
