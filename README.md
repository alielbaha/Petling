# Petling

A floating desktop companion for local reminders. Petling lives in its tray and in a small transparent window. The SQLite database stays on the computer.

## Use it

- Press **Alt+Space** or choose **Quick add** from the tray. Enter a title and a time such as `9am`, `in 20 min`, `every 45 min` or `daily at 9am`.
- Click Petling for today's reminders. Drag the character to move it. Choose **Done**, **Snooze** or **Dismiss** from the reminder bubble.
- To remove a reminder before it fires, open **Preferences → One-time reminders** and choose **Delete**, then **Confirm delete**. For repeating reminders, use **Preferences → Recurring reminders → Stop repeating**.
- Open **Preferences** for quiet hours, work hours, the current focus pin, pet size, reduced motion, reminder chime or launch on login.
- Hide the pet from the tray or close the pet window to hide it. The scheduler keeps running. **Quit Petling** stops it.

An unhandled reminder nudges at first, moves Petling to the top center after two minutes, then settles into a badge after five minutes. Reduced motion keeps the pet in place. A hidden pet uses your operating system's notification service.

## Build and test

Install a current stable Rust toolchain, Node 22 or later and the [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your operating system.

```sh
npm ci
npm test
cargo test --manifest-path engine/Cargo.toml
npm run tauri dev
```

On Debian, `npm run tauri build -- --bundles deb` creates an installer under `src-tauri/target/release/bundle/deb` unless you set a different Cargo target directory. Open **Petling** from the desktop launcher after installing it. Linux desktop QA used X11 with a StatusNotifier tray and a desktop notification service. If the window manager already owns **Alt+Space**, use **Quick add** in the tray.

The default build has no updater feed. A release publisher can set `plugins.updater.pubkey` and HTTPS `plugins.updater.endpoints` in a Tauri release configuration, enable `bundle.createUpdaterArtifacts`, then build and publish signed artifacts and their manifest. Keep the signing key out of source control. The app checks for updates when explicitly requested in Preferences.
