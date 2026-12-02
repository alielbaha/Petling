# Stack

| Area | Choice |
| --- | --- |
| Desktop shell | Tauri v2 |
| Interface | React and TypeScript |
| Animation | React-driven CSS poses for the placeholder vector pet and Lottie confetti (fallback to Rive) |
| Storage | SQLite through bundled rusqlite |
| Scheduler | Rust background worker aligned to each system clock second |
| Delivery | Pet bubble with system notification fallback |

Linux uses a native input region for the interactive parts of the pet window. The other desktop targets use the same frontend geometry with native cursor hit-testing so the window can recover input when a pointer moves back onto the pet.
