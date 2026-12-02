BEGIN;
CREATE TABLE IF NOT EXISTS tasks (
  id INTEGER PRIMARY KEY, title TEXT NOT NULL, notes TEXT NOT NULL, kind TEXT NOT NULL,
  critical INTEGER NOT NULL, due_at INTEGER NOT NULL, status TEXT NOT NULL, created_at INTEGER NOT NULL,
  presented_at INTEGER, snoozed_until INTEGER, escalation INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS recurrences (
  id INTEGER PRIMARY KEY, task_id INTEGER UNIQUE NOT NULL REFERENCES tasks(id),
  type TEXT NOT NULL, interval_minutes INTEGER, time_of_day INTEGER, days_of_week INTEGER NOT NULL,
  window_start INTEGER, window_end INTEGER, next_fire_at INTEGER NOT NULL, active INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS logs (
  id INTEGER PRIMARY KEY, task_id INTEGER NOT NULL REFERENCES tasks(id), action TEXT NOT NULL,
  at INTEGER NOT NULL, escalation_level INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS recurrences_due ON recurrences(active,next_fire_at);
PRAGMA user_version=1;
COMMIT;
