# Product video AC Server Wrapper

**English** · [Nederlands](README.nl.md)

`ac-server-wrapper-demo.mp4`: 1920×1080, 30 fps, about 2 minutes 49. It shows:
the loading screen, server list, new server, Server tab with sub-tabs, track picker with world globe,
content sharing, entry list as tiles, car picker with filters and multi-select, adding slots,
bulk actions, validation with quick fixes, the other tabs, the hardlinks setting and the
changelog window. As the finale, an extended Rubberband AI chapter (over a minute):
free roam or race, profiles, difficulty, the rubber band, sharpness, pressure after overtaking,
drivers, spawning, player awareness and blue flag, driving like a racer and learning from players.

The video itself is not in the repository; make it with the script below.

## Making it

```powershell
.\demo\make-video.ps1
```

What happens:
1. `cargo build --release` (skip with `-NoBuild`);
2. `setup-demo.ps1` prepares a fresh `demo\env\`: a copy of the exe in `env\run\` with its own
   `wrapper_settings.json`, and three demo servers in `env\servers\` based on `Mettet server AI`.
   cfg, plugins and text files are copied, the exe and content are shared as hardlinks;
3. the exe starts in demo mode, plays the script and closes itself. Takes about a minute.
   Leave the window alone; the real mouse and keyboard are ignored in demo mode.

Your real `wrapper_settings.json` and servers are not used or changed.

Options: `-Out <path.mp4>`, `-Fps 60`, `-Root <folder>` (another place for the demo environment, for example
a path without your user name, because the server folders are visible), `-Shots <folder>` (a PNG every
second, useful to check the script).

## How it works

- `assetto_gui_wrapper\src\app\demo.rs`: the demo mode. Only active with `WRAPPER_DEMO=1`.
  The script (`fn script()`) is a list of steps: caption, mouse to an element, click,
  type, scroll, drag. Screens report where their buttons are with `demo::mark`; outside
  demo mode that does nothing.
- Clicks are real egui input (via `raw_input_hook`), so the app reacts as it does for a user.
- While recording, the clock runs virtually (fixed step per frame). That keeps the video smooth,
  even though recording a frame takes longer.
- Environment variables: `WRAPPER_DEMO`, `WRAPPER_DEMO_FFMPEG`, `WRAPPER_DEMO_OUT`,
  `WRAPPER_DEMO_FPS`, `WRAPPER_DEMO_SHOTS`.

To change the script: edit `fn script()` in `demo.rs` and run `make-video.ps1` again.
If a step fails (element not found), it is logged in `demo\env\run\demo.log`.

## Files

- `tools\ffmpeg\`: ffmpeg essentials build from gyan.dev (the Windows build that ffmpeg.org
  recommends). Not in the repository; place it there yourself. Licence in `tools\ffmpeg\LICENSE`.
- `env\`: disposable environment; can be deleted, `make-video.ps1` recreates it.
- Not shown: a running server with an invite link (the demo does not start a real server).
