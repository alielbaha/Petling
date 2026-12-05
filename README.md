# Petling

**A little desktop pet for things you don't want to forget.**

Give Petling a task and a time. It keeps you company on your desktop, then hops when there's something to remember. Your reminders, preferences, and action history stay on your computer in SQLite.

[See Petling’s moves](#the-move-book) · [See how it works](#from-quick-add-to-confetti) · [Install on Windows](#install-on-windows-x64) · [Build from source](#build-from-source)

## The move book

![Petling breathes, blinks and glances, perks up on hover, tilts when dragged, hops for a reminder, grows and waves, returns with a pulsing badge, rests with sleepy eyes when paused, and celebrates with confetti.](docs/media/petling-motion-showcase.gif)

A little smile when you hover, a wobble when you drag it, and confetti when you tick something off. This illustrated reel shows all seven pet poses, plus the pulsing reminder badge. The long waits are sped up.

## From Quick add to confetti

![Illustration: enter “Water the basil” and “in 20 min” in Quick add. When it’s due, Petling hops and opens a reminder. Choosing Done triggers confetti.](docs/media/quick-add-to-done.gif)

1. Press **Alt + Space**, or choose **Quick add** from the tray.
2. Enter a title and a time. Try `in 20 min` for the basil, `9am` for the next 9 a.m., `every 45 min` for a stretch break, or `daily at 9am` for a morning routine. In **More options**, you can set weekdays for daily reminders or a delivery window for repeats.
3. When it fires, pick **Done** to complete it, **Snooze** to hear about it later, or **Dismiss** to acknowledge it without marking it done.

Click Petling to see today's reminders and later ones. Drag it to a spot on your desktop where it won't cover your work.

## When you don't answer the first nudge

![Illustration: Petling hops when a reminder is due, moves to the top center after two unhandled minutes, then goes back to its usual spot with a pending badge after five minutes.](docs/media/reminder-stages.gif)

| Time since the alert | What Petling does |
| --- | --- |
| **Just due** | Hops and opens the reminder with its actions. |
| **2 minutes** | Moves to the top center and grows a little. |
| **5 minutes** | Returns to its usual spot with a badge. Click the badge to reopen the reminder. |

The animations are illustrations, with the waiting time shortened. Enable **Reduced motion** in Preferences to keep Petling in place.

## Make it yours

- **Added the wrong reminder?** Go to **Preferences → One-time reminders → Delete**, then confirm. For a repeating reminder, use **Preferences → Recurring reminders → Stop repeating**. Snoozing or dismissing a repeat does not stop its future alerts.
- **Need some quiet?** Set quiet hours, pause reminders, or turn off the chime. Critical deadlines can still give a first nudge during quiet hours. Reminders in the **Periodic** category can also wait until you're active and within work hours.
- **Want more desk space?** Hide Petling from the tray or close its window. While hidden, it keeps scheduling and uses system notifications. Use **Quit Petling** in the tray to stop it entirely.

See [QA.md](QA.md) for desktop test coverage and [SPEC.md](SPEC.md) for scheduling details.

## Installation

### Install on Windows (x64)

1. [Download the Petling v0.1.1 installer](https://github.com/alielbaha/Petling/releases/download/v0.1.1/Petling_0.1.1_x64-setup.exe).
2. Open `Petling_0.1.1_x64-setup.exe` and follow the setup prompts.
3. Open **Petling** from the Start menu.

The installer is unsigned. You can install Petling without cloning the repository or installing developer tools.

### Build from source

Use these steps to build Petling on Windows, Debian, Ubuntu, or macOS.

#### 1. Set up and get the source

Install Git, Node.js **22.12+** (or a later supported LTS), stable Rust, and the [Tauri v2 prerequisites for your operating system](https://v2.tauri.app/start/prerequisites/). On Windows, these include the Microsoft C++ build tools and WebView2.

```sh
git clone https://github.com/alielbaha/Petling.git
cd Petling
npm ci
```

#### 2. Build and install on your desktop

Run the command for your OS from the `Petling` folder. The paths below assume the default Cargo target directory.

| OS | Build | Install and open |
| --- | --- | --- |
| **Windows** | `npm run tauri build -- --bundles nsis` | Run the `-setup.exe` in `src-tauri/target/release/bundle/nsis/`, then open **Petling** from Start. See the [Tauri Windows installer guide](https://v2.tauri.app/distribute/windows-installer/). |
| **Debian / Ubuntu** | `npm run tauri build -- --bundles deb` | In `src-tauri/target/release/bundle/deb/`, install the generated package with `sudo apt install ./*.deb` if it is the only package in that folder. Open **Petling** from your app launcher. |
| **macOS** | `npm run tauri build -- --bundles app` | Move **Petling.app** from `src-tauri/target/release/bundle/macos/` to **Applications**, then open it. |

Native desktop QA is documented for Debian 13 on X11 with a system tray and notification service. See [QA.md](QA.md) for Windows, macOS, and Wayland verification status. If your window manager already uses **Alt + Space**, open **Quick add** from the tray instead.

To run Petling from source, use `npm run tauri dev` from the `Petling` folder.

### Try a first reminder

Choose **Quick add** from the tray and make a test reminder for `in 1 min`.
