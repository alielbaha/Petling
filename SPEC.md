# Petling v1

Petling is an always-on-top desktop character with a local reminder engine. The pet never requests keyboard focus. Quick-add requests focus when invoked, as does Preferences on Windows. Only the pet and its open controls accept pointer input. Close hides the pet to the tray. The tray controls visibility, pause, settings and quit.

- L0 breathes and blinks. Hover and drag change its pose.
- L1 hops and shows Done, Snooze and Dismiss.
- L2 starts at two minutes unacknowledged. The pet moves to top center and grows to 1.4 times its usual size.
- L3 starts at five minutes. The pet returns home and retains a badge that opens the reminder and its actions.
- Snooze suppresses the current occurrence temporarily. Done records completion and celebrates. Dismiss records acknowledgement without completion.
- Quiet hours defer ordinary reminders and cap critical deadlines at L1. Periodic reminders also defer during inactivity and outside work hours. Missed repeating occurrences coalesce into one pending occurrence.
- The scheduler checks for due reminders at each system clock second in Rust even when all windows are hidden. Hidden reminders use system notifications.

SQLite keeps tasks, recurrences, action logs and settings. The only schedule types are one-off, interval and daily time. Recurrence rows hold the next scheduled fire, requested local time, optional weekdays and optional daily window. Task rows track the current occurrence and snooze independently of the recurrence. Civil schedules use the system time zone. A nonexistent local time advances to the first valid minute, and an ambiguous local time fires once at its first occurrence.
