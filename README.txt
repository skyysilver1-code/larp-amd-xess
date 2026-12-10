LarpCity v1.2.4-amd - Windows AMD [Test] - GPL-3.0-or-later
==========================================================

Official LarpCity builds come only from https://github.com/larpcity/larp/releases
(other "larp" builds, such as CNF builds and other forks, are separate projects).
The window title shows "LarpCity v1.2.4-amd" while the game runs.

This is a TEST build for AMD Radeon cards. It can have problems the
NVIDIA build does not. If it misbehaves, keep your old folder and go
back to it (see "GOING BACK" below), and please report it.

This package contains NO game files. You need your own copy of the game.

FIRST INSTALL
-------------
1. Extract the FULL zip anywhere (not inside the game's folder). You get a
   "Larp" folder.
2. Run  configure.cmd  once and pick your game folder (the folder with
   the game's .exe in it). It writes game-dir.txt.
3. Run  series-x.cmd  (Xbox Series X) or  series-s.cmd  (Series S,
   recommended for 6-12 GB VRAM cards).
4. The first start builds the shader cache. It is SLOW (it can take
   30-60 minutes on the landing screen with a progress bar at the top).
   Let it finish once; later starts are fast. Don't close it halfway.

UPDATING FROM AN OLDER LARP FOLDER  (keeps your saves and settings)
----------------------------------
EASIEST:
1. Extract the FULL zip into a NEW, EMPTY folder (not over or next to
   your old Larp folder: the zip has a Larp folder inside).
2. Double-click  update-from-old-folder.cmd  in the NEW folder.
   It finds your old Larp folder (or lets you pick it) and brings over:
   your saves and settings (data\), the shader cache (cache\), your game
   folder (game-dir.txt), controls.ini, options.ini and mods.
   Your old folder keeps its saves. Its cache is MOVED (instant) unless
   you choose Copy.
3. Start series-x.cmd / series-s.cmd in the new folder.

OR: use the UPDATE zip. It has a Larp folder inside, so extract it into
the folder that CONTAINS your Larp folder (for example D:\Games if your
Larp folder is D:\Games\Larp) and let it replace files. Check that you do
not end up with Larp\Larp. Your saves, settings and cache are not in
that zip and stay where they are. This replaces the old version: to
keep a way back, use the FULL zip in a new folder instead.

DON'T: delete or empty cache\ or data\. data\ holds your SAVES.

THIS VERSION REBUILDS SHADERS
-----------------------------
This build changes the shader translator, so the first start after
updating rebuilds the whole shader cache once, even if you kept it (see
BUILD.txt, "Shader Cache Impact"). Bringing the old cache over saves no
time this once: when update-from-old-folder asks, choose Copy (C)
so your old folder keeps a working cache if you go back to it.

GOING BACK
----------
Keep your old Larp folder until this one works for you. If you moved
the cache, the old folder rebuilds its cache once when started again;
your saves are still in it.

CONTROLS
--------
- F9  performance panel,  F10  settings menu,  F7  first-person view
- Keyboard + mouse work out of the box. Custom keys: copy
  controls.example.ini to controls.ini and edit it.

SETTINGS FOR SOME PCs
---------------------
- Ryzen 9 with two CCDs (5950X, 7950X, 9950X ...): this build no longer
  pins the game to one half of the CPU (it caused stutter). To get the
  old behaviour back, open bin\launch.ps1 in Notepad and add the line
      $env:LARP_CORES = 'ccd'
  just above the line that starts  $p = Start-Process  (the launcher
  clears LARP_ settings from the shell, so setting it there does
  nothing). An UPDATE zip replaces launch.ps1: add it again after.

REPORTING A PROBLEM
-------------------
Run  bin\larp.exe zip-logs  and attach the ZIP from logs\ to an issue:
https://github.com/larpcity/larp/issues  (say it is LarpCity v1.2.4-amd,
your card, driver and CPU).
