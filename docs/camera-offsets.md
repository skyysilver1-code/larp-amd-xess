# Vehicle camera offsets (`camera.ini`)

Build 1.0.2.1 only. Default third-person camera offsets while you ride in a
vehicle (driver or passenger). `camera.ini` is made beside `options.ini` on the
first start, all off. The file is read again about twice a second while the
game runs, so edit, save and watch the view.

| Key | Unit | Range | Effect |
|---|---|---|---|
| `vehicle_distance` | metres | -5 to 30 | Camera moves back (negative: closer) |
| `vehicle_height` | metres | -5 to 15 | Camera moves up (negative: lower) |
| `vehicle_pitch` | degrees | -45 to 45 | View tilts down (negative: up) about the camera's own position |
| `vehicle_zoom` | factor | 0.5 to 3 | Above 1 narrows the view, below 1 widens it |

The offsets are in the camera's own axes and ease in over about a quarter of a
second. First-person views (the title's own, or F7), cinematic cameras,
cutscenes, menus, on foot and aircraft are left alone. The hook is the same
place as the upstream field-of-view option, so do not combine the two.

`play.log.err` says `camera: hook installed`, `camera: ... read` each time the
file's values change, and logs the title's camera matrix once at the first
frame it changes. If a frame is not a camera matrix it is left alone and
`camera: the frame is not a camera matrix` is logged.
