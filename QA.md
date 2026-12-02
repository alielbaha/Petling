# Petling QA

## Automated tests

- `cargo test --manifest-path engine/Cargo.toml` covers the interval, daily, and one-off schedules, spring and autumn DST, weekdays, overnight hours, missed-tick coalescing, inactivity, work hours, quiet hours, pause, escalation boundaries and action logs.
- `npm test` covers quick-add parsing and the minute values used by time controls. `npm run build` runs TypeScript checks and builds the frontend.

## Desktop acceptance checklist

Run in a desktop session that has a system tray and a notification service. Use a separate test profile if you already have reminders.

| Area | Check |
| --- | --- |
| Pet and input | Keep a text editor focused. Start Petling. Click within its transparent corners and confirm the editor receives the clicks. Click the pet and its bubble, then type in the editor. Drag the pet somewhere new and reopen the app. |
| Tray | Use Show, Hide, Pause / resume, Quick add, Preferences and Quit. Close the pet via the window manager and confirm that only the pet hides. |
| Hidden scheduler | Hide Petling. Open Quick add with Alt+Space, create an item for one minute later and wait for the OS notification near the scheduled second. Show Petling and confirm the item is available in its bubble. |
| Escalation | Create an item and leave it unhandled. Confirm the initial hop and actions, then top-center position and enlarged pet at two minutes, then return home with a badge at five minutes. Confirm input and keyboard focus still reach the foreground app. |
| Actions | Use Snooze with each offered duration and verify it fires again. Complete an occurrence and check the celebration. Dismiss a separate occurrence. Verify the correct action and level in the SQLite logs. |
| Quiet and idle behavior | Span the current time with quiet hours, then create an ordinary item and a critical deadline. Check that only the deadline alerts, capped at L1. Wait five minutes without input with a periodic reminder due, then return and check for a single catch-up. |
| Preferences | Save quiet hours, work hours, pet size, reduced motion, chime and a focus pin. Use Test sound, then check delivery with the chime enabled and disabled. Reopen and restart. Check that the pin and size are visible and reduced motion keeps the pet in place during L2. |
| Launch on login | Enable it, log out and back in, and verify there is one Petling instance. Disable it and repeat. |
| Position recovery | Drag between monitors, restart, and check the saved position. Disconnect the saved monitor and confirm the pet returns to a reachable work area. |
| Package and updater | Install the release package cleanly and launch from its desktop entry. For a configured release feed, install an update signed by the configured key and reopen. |
| Endurance | After WebKit warms up, sample the combined private memory of Petling and its WebKit processes for 24 hours. Target at most 50 MB growth. Use another foreground application over a two-hour mixed-use session and verify that keyboard focus never changes except when opening Quick add. |

The acceptance checks require native windows. A browser-only preview cannot establish click-through, tray behavior, global shortcuts or OS notification delivery.

## Debian 13 amd64 test run for v0.1.0

The Tauri release build produced a Debian package. The bundled executable was extracted and exercised in an isolated X11 desktop with Openbox, an Xfce StatusNotifier tray, and Dunst. The system development libraries were staged in the test workspace.

- All eight Rust tests and four TypeScript tests passed. The production frontend compiled and the Debian package was readable by `dpkg-deb`.
- Tested transparent-region click-through against an underlying window, non-activating pet and preferences windows, and global quick-add focus. Creating a reminder while the pet was fully hidden took 1.8 seconds in the scripted run. Dunst received it 19 seconds after the due time.
- Observed the L1 bubble, L2 enlarged pet and top-center position, L3 home position and persistent badge, and the Lottie completion animation. For the native L2 and L3 checks, the test advanced the persisted presentation age and let the real scheduler publish the change. The Rust tests verify the exact time boundaries.
- Tested Snooze, Done and Dismiss through the bubble and verified SQLite history. Also tested validation and a database write-lock failure, then retried successfully after releasing the lock and checked that one task was created.
- Tested tray show, hide, pause, quick add, preferences and quit. Verified saved position across restart, movement across two virtual monitors, and recovery from an off-screen saved position. The generated login entry launched the packaged app through GIO and a second launch reused the existing instance.
- Verified saved preferences and reduced motion at L2. Captured the optional reminder chime through a virtual PulseAudio sink. Openbox gave the focused fullscreen window precedence over the pet's always-on-top flag.

The 24-hour memory and two-hour mixed-use focus acceptance runs still require their full durations. A real account logout/login, signed update installation and desktop runs on macOS, Windows and Wayland remain unverified.
