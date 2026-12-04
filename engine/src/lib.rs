use chrono::{DateTime, Datelike, Days, Duration, LocalResult, NaiveTime, TimeZone, Timelike};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("Could not access local reminders: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("Could not read local settings: {0}")]
    Json(#[from] serde_json::Error),
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub quiet_start: Option<u16>,
    pub quiet_end: Option<u16>,
    pub work_start: Option<u16>,
    pub work_end: Option<u16>,
    pub paused: bool,
    pub autostart: bool,
    pub scale: f64,
    pub reduced_motion: bool,
    pub sound: bool,
    pub position: Option<[i32; 2]>,
    pub focus: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            quiet_start: None,
            quiet_end: None,
            work_start: None,
            work_end: None,
            paused: false,
            autostart: false,
            scale: 1.0,
            reduced_motion: false,
            sound: false,
            position: None,
            focus: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    pub title: String,
    #[serde(default)]
    pub notes: String,
    pub kind: String,
    #[serde(default)]
    pub critical: bool,
    pub schedule: String,
    pub minutes: Option<i64>,
    pub time: Option<u16>,
    #[serde(default)]
    pub weekdays: u8,
    pub window_start: Option<u16>,
    pub window_end: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub notes: String,
    pub kind: String,
    pub critical: bool,
    pub due_at: i64,
    pub escalation_level: u8,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub reminders: Vec<Task>,
    pub today: Vec<Task>,
    pub upcoming: Vec<Task>,
    pub recurring: Vec<Task>,
    pub settings: Settings,
}

pub struct Engine(Connection);

fn minute<T: TimeZone>(dt: &DateTime<T>) -> u16 {
    (dt.hour() * 60 + dt.minute()) as u16
}

fn in_window(now: u16, start: Option<u16>, end: Option<u16>) -> bool {
    match (start, end) {
        (Some(s), Some(e)) if s < e => (s..e).contains(&now),
        (Some(s), Some(e)) if s > e => now >= s || now < e,
        _ => false,
    }
}

fn local_at<T: TimeZone>(day: chrono::NaiveDate, mins: u16, tz: &T) -> i64 {
    let wall = day
        .and_time(NaiveTime::from_num_seconds_from_midnight_opt(u32::from(mins) * 60, 0).unwrap());
    for offset in 0..=1440 {
        match tz.from_local_datetime(&(wall + Duration::minutes(offset))) {
            LocalResult::Single(t) | LocalResult::Ambiguous(t, _) => return t.timestamp(),
            LocalResult::None => {}
        }
    }
    unreachable!("time-zone gap exceeds one day")
}

fn next_daily<T: TimeZone>(after: i64, mins: u16, weekdays: u8, tz: &T) -> i64 {
    let mut day = tz.timestamp_opt(after, 0).single().unwrap().date_naive();
    loop {
        if weekdays == 0 || weekdays & (1 << day.weekday().num_days_from_monday()) != 0 {
            let candidate = local_at(day, mins, tz);
            if candidate > after {
                return candidate;
            }
        }
        day = day.succ_opt().unwrap();
    }
}

fn next_interval(due: i64, now: i64, minutes: i64) -> i64 {
    let step = minutes * 60;
    due + ((now - due) / step + 1) * step
}

fn valid_range(start: Option<u16>, end: Option<u16>) -> bool {
    match (start, end) {
        (None, None) => true,
        (Some(start), Some(end)) => start < 1440 && end < 1440 && start != end,
        _ => false,
    }
}

fn task(row: &Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get(0)?,
        title: row.get(1)?,
        notes: row.get(2)?,
        kind: row.get(3)?,
        critical: row.get(4)?,
        due_at: row.get(5)?,
        escalation_level: row.get(6)?,
    })
}

impl Engine {
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(3))?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        if conn.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))? < 1 {
            conn.execute_batch(include_str!("migration.sql"))?;
        }
        Ok(Self(conn))
    }

    pub fn settings(&self) -> Result<Settings> {
        let value: Option<String> = self
            .0
            .query_row(
                "SELECT value FROM settings WHERE key='preferences'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match value {
            Some(value) => Ok(serde_json::from_str(&value)?),
            None => Ok(Settings::default()),
        }
    }

    pub fn save_settings(&self, value: &Settings) -> Result<()> {
        if !valid_range(value.quiet_start, value.quiet_end)
            || !valid_range(value.work_start, value.work_end)
            || !(0.7..=1.25).contains(&value.scale)
            || value.focus.chars().count() > 180
        {
            return Err(Error::Invalid(
                "Check the time ranges, pet size or focus text.",
            ));
        }
        self.0.execute(
            "INSERT INTO settings VALUES ('preferences', ?1)
            ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [serde_json::to_string(value)?],
        )?;
        Ok(())
    }

    pub fn create(&mut self, input: NewTask, now: i64, tz: &impl TimeZone) -> Result<i64> {
        let title = input.title.trim();
        if title.is_empty()
            || title.chars().count() > 180
            || input.notes.chars().count() > 2000
            || !matches!(
                input.kind.as_str(),
                "deadline" | "meeting" | "periodic" | "chore"
            )
            || (input.critical && input.kind != "deadline")
            || input.weekdays > 127
            || !valid_range(input.window_start, input.window_end)
        {
            return Err(Error::Invalid(
                "Check the title, category, notes and schedule window.",
            ));
        }
        let next = match (input.schedule.as_str(), input.minutes, input.time) {
            ("interval" | "one_off", Some(m), None) if (1..=525600).contains(&m) => now + m * 60,
            ("one_off" | "daily_time", None, Some(m)) if m < 1440 => {
                next_daily(now, m, input.weekdays, tz)
            }
            _ => return Err(Error::Invalid("Enter a valid reminder time.")),
        };
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT INTO tasks(title,notes,kind,critical,due_at,status,created_at)
            VALUES (?1,?2,?3,?4,?5,'scheduled',?6)",
            params![title, input.notes, input.kind, input.critical, next, now],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute("INSERT INTO recurrences(task_id,type,interval_minutes,time_of_day,days_of_week,window_start,window_end,next_fire_at,active)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,1)", params![id,input.schedule,input.minutes,input.time,input.weekdays,input.window_start,input.window_end,next])?;
        tx.commit()?;
        Ok(id)
    }

    pub fn tick<T: TimeZone>(&mut self, now: i64, tz: &T, idle: bool) -> Result<Snapshot> {
        let settings = self.settings()?;
        let mins = minute(&tz.timestamp_opt(now, 0).single().unwrap());
        let quiet = in_window(mins, settings.quiet_start, settings.quiet_end);
        let outside_work = settings.work_start.is_some()
            && !in_window(mins, settings.work_start, settings.work_end);
        let tx = self.0.transaction()?;
        if settings.paused {
            tx.execute("UPDATE tasks SET presented_at=NULL, escalation=0 WHERE status='pending' AND escalation>0", [])?;
        } else {
            let pending = {
                let mut stmt = tx.prepare("SELECT t.id,t.kind,t.critical,t.status,t.snoozed_until,t.presented_at,
                    r.type,r.next_fire_at,r.interval_minutes,r.time_of_day,r.days_of_week,r.window_start,r.window_end
                    FROM tasks t JOIN recurrences r ON r.task_id=t.id
                    WHERE t.status IN ('pending','snoozed') OR (r.active=1 AND r.next_fire_at<=?1)")?;
                let rows = stmt.query_map([now], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, bool>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<i64>>(4)?,
                        r.get::<_, Option<i64>>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, i64>(7)?,
                        r.get::<_, Option<i64>>(8)?,
                        r.get::<_, Option<u16>>(9)?,
                        r.get::<_, u8>(10)?,
                        r.get::<_, Option<u16>>(11)?,
                        r.get::<_, Option<u16>>(12)?,
                    ))
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            for (
                id,
                kind,
                critical,
                status,
                snooze,
                presented,
                schedule,
                due,
                interval,
                clock,
                days,
                start,
                end,
            ) in pending
            {
                let defer = (quiet && !critical)
                    || (kind == "periodic" && (idle || outside_work))
                    || (start.is_some() && !in_window(mins, start, end));
                if defer {
                    if status == "pending" {
                        tx.execute(
                            "UPDATE tasks SET presented_at=NULL, escalation=0 WHERE id=?1",
                            [id],
                        )?;
                    }
                    continue;
                }
                if status == "snoozed" && snooze.is_some_and(|until| until > now) {
                    continue;
                }
                if status != "pending" || presented.is_none() {
                    tx.execute("UPDATE tasks SET status='pending',snoozed_until=NULL,presented_at=?2,escalation=1 WHERE id=?1", params![id,now])?;
                } else {
                    let elapsed = now.saturating_sub(presented.unwrap_or(now));
                    let level = if quiet {
                        1
                    } else if elapsed >= 300 {
                        3
                    } else if elapsed >= 120 {
                        2
                    } else {
                        1
                    };
                    tx.execute(
                        "UPDATE tasks SET escalation=?2 WHERE id=?1 AND escalation<>?2",
                        params![id, level],
                    )?;
                }

                if due <= now {
                    match schedule.as_str() {
                        "one_off" => {
                            tx.execute(
                                "UPDATE recurrences SET active=0 WHERE task_id=?1 AND active=1",
                                [id],
                            )?;
                        }
                        "interval" | "daily_time" => {
                            let next = if schedule == "interval" {
                                next_interval(due, now, interval.unwrap())
                            } else {
                                next_daily(now, clock.unwrap(), days, tz)
                            };
                            tx.execute(
                                "UPDATE recurrences SET next_fire_at=?2 WHERE task_id=?1",
                                params![id, next],
                            )?;
                        }
                        _ => return Err(Error::Invalid("Unknown schedule in the local database.")),
                    }
                }
            }
        }
        tx.commit()?;
        self.snapshot(now, tz)
    }

    pub fn snapshot<T: TimeZone>(&self, now: i64, tz: &T) -> Result<Snapshot> {
        let settings = self.settings()?;
        let today = tz.timestamp_opt(now, 0).single().unwrap().date_naive();
        let tomorrow = local_at(today.checked_add_days(Days::new(1)).unwrap(), 0, tz);
        let mut upcoming = self.0.prepare(
            "SELECT id,title,notes,kind,critical,COALESCE(snoozed_until,due_at),escalation
            FROM tasks WHERE status IN ('scheduled','pending','snoozed')
            ORDER BY COALESCE(snoozed_until,due_at),id",
        )?;
        let mut upcoming = upcoming
            .query_map([], task)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let upcoming_start = upcoming.partition_point(|task| task.due_at < tomorrow);
        let today = upcoming.drain(..upcoming_start).collect();
        let reminders = if settings.paused {
            Vec::new()
        } else {
            let mut stmt = self.0.prepare("SELECT id,title,notes,kind,critical,due_at,escalation FROM tasks
                WHERE status='pending' AND escalation>0 ORDER BY (escalation=3), critical DESC, escalation DESC, due_at, id")?;
            let rows = stmt
                .query_map([], task)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        let mut repeating = self.0.prepare(
            "SELECT t.id,t.title,t.notes,t.kind,t.critical,r.next_fire_at,t.escalation
             FROM tasks t JOIN recurrences r ON r.task_id=t.id
             WHERE r.active=1 AND r.type IN ('interval','daily_time')
             ORDER BY r.next_fire_at,t.id",
        )?;
        let recurring = repeating
            .query_map([], task)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Snapshot {
            reminders,
            today,
            upcoming,
            recurring,
            settings,
        })
    }

    pub fn delete_one_off(&mut self, id: i64, now: i64) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let (status, level) = tx
            .query_row(
                "SELECT t.status,t.escalation FROM tasks t JOIN recurrences r ON r.task_id=t.id
                 WHERE t.id=?1 AND r.type='one_off'",
                [id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, u8>(1)?)),
            )
            .optional()?
            .ok_or(Error::Invalid("This is not a one-time reminder."))?;
        match status.as_str() {
            "scheduled" | "pending" | "snoozed" => {
                tx.execute("UPDATE recurrences SET active=0 WHERE task_id=?1", [id])?;
                tx.execute(
                    "UPDATE tasks SET status='deleted',snoozed_until=NULL,presented_at=NULL,escalation=0 WHERE id=?1",
                    [id],
                )?;
                tx.execute(
                    "INSERT INTO logs(task_id,action,at,escalation_level) VALUES (?1,'deleted',?2,?3)",
                    params![id, now, level],
                )?;
            }
            "deleted" => {}
            _ => return Err(Error::Invalid("This reminder has already been handled.")),
        }
        tx.commit()?;
        Ok(())
    }

    pub fn stop_recurring(&mut self, id: i64, now: i64) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let (active, level) = tx
            .query_row(
                "SELECT r.active,t.escalation FROM recurrences r JOIN tasks t ON t.id=r.task_id
             WHERE t.id=?1 AND r.type IN ('interval','daily_time')",
                [id],
                |row| Ok((row.get::<_, bool>(0)?, row.get::<_, u8>(1)?)),
            )
            .optional()?
            .ok_or(Error::Invalid("This reminder does not repeat."))?;
        if active {
            tx.execute("UPDATE recurrences SET active=0 WHERE task_id=?1", [id])?;
            tx.execute(
                "UPDATE tasks SET status='stopped',snoozed_until=NULL,presented_at=NULL,escalation=0 WHERE id=?1",
                [id],
            )?;
            tx.execute(
                "INSERT INTO logs(task_id,action,at,escalation_level) VALUES (?1,'stopped',?2,?3)",
                params![id, now, level],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn act<T: TimeZone>(
        &mut self,
        id: i64,
        action: &str,
        minutes: Option<i64>,
        now: i64,
        tz: &T,
    ) -> Result<()> {
        let tx = self.0.transaction()?;
        let (level, active, next, schedule, interval, clock, days) = tx.query_row(
            "SELECT t.escalation,r.active,r.next_fire_at,r.type,r.interval_minutes,r.time_of_day,r.days_of_week
            FROM tasks t JOIN recurrences r ON r.task_id=t.id WHERE t.id=?1 AND t.status='pending' AND t.escalation>0",
            [id], |r| Ok((r.get::<_,u8>(0)?,r.get::<_,bool>(1)?,r.get::<_,i64>(2)?,r.get::<_,String>(3)?,
                r.get::<_,Option<i64>>(4)?,r.get::<_,Option<u16>>(5)?,r.get::<_,u8>(6)?)),
        ).optional()?.ok_or(Error::Invalid("This reminder has already been handled."))?;
        match (action, minutes) {
            ("snoozed", Some(m)) if (1..=1440).contains(&m) => {
                tx.execute("UPDATE tasks SET status='snoozed',snoozed_until=?2,presented_at=NULL,escalation=0 WHERE id=?1", params![id,now+m*60])?;
                if schedule == "one_off" {
                    tx.execute("UPDATE recurrences SET active=0 WHERE task_id=?1", [id])?;
                }
            }
            ("done" | "dismissed", None) => {
                if active && schedule != "one_off" {
                    let next = if next > now {
                        next
                    } else if schedule == "interval" {
                        next_interval(next, now.max(next), interval.unwrap())
                    } else {
                        next_daily(now.max(next), clock.unwrap(), days, tz)
                    };
                    tx.execute(
                        "UPDATE recurrences SET next_fire_at=?2 WHERE task_id=?1",
                        params![id, next],
                    )?;
                    tx.execute("UPDATE tasks SET status='scheduled',due_at=?2,snoozed_until=NULL,presented_at=NULL,escalation=0 WHERE id=?1", params![id,next])?;
                } else {
                    tx.execute("UPDATE tasks SET status=?2,snoozed_until=NULL,presented_at=NULL,escalation=0 WHERE id=?1", params![id,action])?;
                    tx.execute("UPDATE recurrences SET active=0 WHERE task_id=?1", [id])?;
                }
            }
            _ => return Err(Error::Invalid("Choose a valid reminder action.")),
        }
        tx.execute(
            "INSERT INTO logs(task_id,action,at,escalation_level) VALUES (?1,?2,?3,?4)",
            params![id, action, now, level],
        )?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use chrono_tz::Europe::Paris;

    const START: i64 = 1_800_000_000;

    fn input(kind: &str, schedule: &str) -> NewTask {
        NewTask {
            title: "Send the draft".into(),
            notes: String::new(),
            kind: kind.into(),
            critical: false,
            schedule: schedule.into(),
            minutes: Some(1),
            time: None,
            weekdays: 0,
            window_start: None,
            window_end: None,
        }
    }

    #[test]
    fn clock_schedules_after_their_time_are_visible_for_tomorrow() {
        let mut engine = Engine::open(":memory:").unwrap();
        let now = Paris
            .with_ymd_and_hms(2026, 12, 3, 10, 0, 0)
            .unwrap()
            .timestamp();
        let tomorrow_at_nine = Paris
            .with_ymd_and_hms(2026, 12, 4, 9, 0, 0)
            .unwrap()
            .timestamp();
        let one_off = engine
            .create(
                NewTask {
                    minutes: None,
                    time: Some(540),
                    ..input("chore", "one_off")
                },
                now,
                &Paris,
            )
            .unwrap();
        let daily = engine
            .create(
                NewTask {
                    minutes: None,
                    time: Some(540),
                    ..input("chore", "daily_time")
                },
                now,
                &Paris,
            )
            .unwrap();
        let relative = engine
            .create(input("chore", "one_off"), now, &Paris)
            .unwrap();
        let interval = engine
            .create(input("chore", "interval"), now, &Paris)
            .unwrap();

        let snapshot = engine.snapshot(now, &Paris).unwrap();
        assert_eq!(
            snapshot
                .today
                .iter()
                .map(|task| task.id)
                .collect::<Vec<_>>(),
            [relative, interval]
        );
        assert_eq!(
            snapshot
                .upcoming
                .iter()
                .map(|task| (task.id, task.due_at))
                .collect::<Vec<_>>(),
            [(one_off, tomorrow_at_nine), (daily, tomorrow_at_nine)]
        );

        let midnight = Paris
            .with_ymd_and_hms(2026, 12, 4, 0, 0, 0)
            .unwrap()
            .timestamp();
        let snapshot = engine.snapshot(midnight, &Paris).unwrap();
        assert!(snapshot.upcoming.is_empty());
        assert!(snapshot.today.iter().any(|task| task.id == one_off));

        let early = engine.tick(tomorrow_at_nine - 1, &Paris, false).unwrap();
        assert!(early
            .reminders
            .iter()
            .all(|task| task.id != one_off && task.id != daily));
        let due = engine.tick(tomorrow_at_nine, &Paris, false).unwrap();
        assert!(due.reminders.iter().any(|task| task.id == one_off));
        assert!(due.reminders.iter().any(|task| task.id == daily));
    }

    #[test]
    fn deleting_one_time_reminders_cancels_all_active_states_across_restart() {
        let dir = std::env::temp_dir().join(format!(
            "petling-delete-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("reminders.sqlite3");
        let mut e = Engine::open(&path).unwrap();
        let future = e
            .create(
                NewTask {
                    minutes: Some(1440),
                    ..input("chore", "one_off")
                },
                START,
                &Utc,
            )
            .unwrap();
        let pending = e.create(input("chore", "one_off"), START, &Utc).unwrap();
        let snoozed = e.create(input("chore", "one_off"), START, &Utc).unwrap();
        let other = e.create(input("chore", "one_off"), START, &Utc).unwrap();
        let repeating = e.create(input("chore", "interval"), START, &Utc).unwrap();
        let due = e.tick(START + 60, &Utc, false).unwrap();
        assert!(due.upcoming.iter().any(|task| task.id == future));
        assert!(due.reminders.iter().any(|task| task.id == pending));
        e.act(snoozed, "snoozed", Some(5), START + 60, &Utc)
            .unwrap();
        assert!(e.delete_one_off(repeating, START + 61).is_err());
        for id in [future, pending, snoozed] {
            e.delete_one_off(id, START + 61).unwrap();
            e.delete_one_off(id, START + 62).unwrap();
        }
        let deleted = [future, pending, snoozed];
        let check = |snapshot: Snapshot| {
            for list in [snapshot.today, snapshot.upcoming, snapshot.reminders] {
                assert!(list.iter().all(|task| !deleted.contains(&task.id)));
            }
            assert_eq!(snapshot.recurring[0].id, repeating);
        };
        check(e.snapshot(START + 62, &Utc).unwrap());
        drop(e);

        let mut e = Engine::open(&path).unwrap();
        let later = e.tick(START + 172_800, &Utc, false).unwrap();
        assert!(later.reminders.iter().any(|task| task.id == other));
        check(later);
        for id in deleted {
            let deletes: i64 =
                e.0.query_row(
                    "SELECT count(*) FROM logs WHERE task_id=?1 AND action='deleted'",
                    [id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(deletes, 1);
        }
        drop(e);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stopping_recurrences_preserves_history_across_restart() {
        let dir = std::env::temp_dir().join(format!(
            "petling-stop-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("reminders.sqlite3");
        let mut e = Engine::open(&path).unwrap();
        let scheduled = e.create(input("chore", "interval"), START, &Utc).unwrap();
        let pending = e.create(input("chore", "interval"), START, &Utc).unwrap();
        let snoozed = e.create(input("chore", "interval"), START, &Utc).unwrap();
        let one_off = e
            .create(input("chore", "one_off"), START + 60, &Utc)
            .unwrap();
        let daily = e
            .create(
                NewTask {
                    minutes: None,
                    time: Some(540),
                    ..input("chore", "daily_time")
                },
                START,
                &Utc,
            )
            .unwrap();
        let due = e.tick(START + 60, &Utc, false).unwrap();
        assert_eq!(due.recurring.len(), 4);
        assert_eq!(
            due.recurring
                .iter()
                .find(|task| task.id == pending)
                .unwrap()
                .due_at,
            START + 120
        );
        e.act(scheduled, "done", None, START + 60, &Utc).unwrap();
        e.act(snoozed, "snoozed", Some(5), START + 60, &Utc)
            .unwrap();
        assert!(e.stop_recurring(one_off, START + 61).is_err());
        for id in [scheduled, pending, snoozed, daily] {
            e.stop_recurring(id, START + 61).unwrap();
            e.stop_recurring(id, START + 62).unwrap();
        }
        let now = e.snapshot(START + 62, &Utc).unwrap();
        assert!(now.recurring.is_empty());
        assert!(now.reminders.is_empty());
        assert_eq!(
            now.today.iter().map(|task| task.id).collect::<Vec<_>>(),
            [one_off]
        );
        drop(e);

        let mut e = Engine::open(&path).unwrap();
        let later = e.tick(START + 172_800, &Utc, false).unwrap();
        assert_eq!(
            later
                .reminders
                .iter()
                .map(|task| task.id)
                .collect::<Vec<_>>(),
            [one_off]
        );
        assert!(later.recurring.is_empty());
        for (id, expected) in [
            (scheduled, vec!["done", "stopped"]),
            (pending, vec!["stopped"]),
            (snoozed, vec!["snoozed", "stopped"]),
            (daily, vec!["stopped"]),
        ] {
            let history =
                e.0.prepare("SELECT action FROM logs WHERE task_id=?1 ORDER BY id")
                    .unwrap()
                    .query_map([id], |row| row.get::<_, String>(0))
                    .unwrap()
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .unwrap();
            assert_eq!(history, expected);
        }
        drop(e);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn paris_spring_gap_advances_to_first_valid_minute() {
        let before = Paris
            .with_ymd_and_hms(2026, 3, 29, 0, 0, 0)
            .unwrap()
            .timestamp();
        let next = next_daily(before, 150, 0, &Paris);
        assert_eq!(
            next,
            Paris
                .with_ymd_and_hms(2026, 3, 29, 3, 0, 0)
                .unwrap()
                .timestamp()
        );
        assert_eq!(
            next_daily(next, 150, 0, &Paris),
            Paris
                .with_ymd_and_hms(2026, 3, 30, 2, 30, 0)
                .unwrap()
                .timestamp()
        );
    }

    #[test]
    fn paris_fall_overlap_fires_once() {
        let times = Paris.with_ymd_and_hms(2026, 10, 25, 2, 30, 0);
        let first = times.earliest().unwrap().timestamp();
        assert_eq!(next_daily(first - 1, 150, 0, &Paris), first);
        assert_eq!(
            next_daily(first, 150, 0, &Paris),
            Paris
                .with_ymd_and_hms(2026, 10, 26, 2, 30, 0)
                .unwrap()
                .timestamp()
        );
    }

    #[test]
    fn weekdays_and_overnight_ranges() {
        let friday = Utc
            .with_ymd_and_hms(2026, 12, 4, 11, 0, 0)
            .unwrap()
            .timestamp();
        assert_eq!(
            next_daily(friday, 540, 0b0011111, &Utc),
            Utc.with_ymd_and_hms(2026, 12, 7, 9, 0, 0)
                .unwrap()
                .timestamp()
        );
        assert!(in_window(0, Some(1200), Some(480)));
        assert!(!in_window(480, Some(1200), Some(480)));
    }

    #[test]
    fn one_off_ladder_is_bounded_and_logs_snooze_then_done() {
        let mut e = Engine::open(":memory:").unwrap();
        let id = e.create(input("chore", "one_off"), START, &Utc).unwrap();
        assert!(e
            .tick(START + 59, &Utc, false)
            .unwrap()
            .reminders
            .is_empty());
        for (delta, level) in [(60, 1), (179, 1), (180, 2), (359, 2), (360, 3), (3600, 3)] {
            assert_eq!(
                e.tick(START + delta, &Utc, false).unwrap().reminders[0].escalation_level,
                level
            );
        }
        e.act(id, "snoozed", Some(5), START + 3600, &Utc).unwrap();
        assert!(e
            .tick(START + 3899, &Utc, false)
            .unwrap()
            .reminders
            .is_empty());
        assert_eq!(
            e.tick(START + 3900, &Utc, false).unwrap().reminders[0].escalation_level,
            1
        );
        e.act(id, "done", None, START + 3900, &Utc).unwrap();
        assert!(e
            .tick(START + 4000, &Utc, false)
            .unwrap()
            .reminders
            .is_empty());
        let logs =
            e.0.prepare("SELECT action,escalation_level FROM logs ORDER BY id")
                .unwrap()
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, u8>(1)?))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
        assert_eq!(logs, vec![("snoozed".into(), 3), ("done".into(), 1)]);
    }

    #[test]
    fn interval_missed_ticks_and_idle_coalesce() {
        let mut e = Engine::open(":memory:").unwrap();
        let id = e
            .create(input("periodic", "interval"), START, &Utc)
            .unwrap();
        assert!(e
            .tick(START + 1020, &Utc, true)
            .unwrap()
            .reminders
            .is_empty());
        assert_eq!(
            e.tick(START + 1021, &Utc, false).unwrap().reminders.len(),
            1
        );
        e.act(id, "dismissed", None, START + 1021, &Utc).unwrap();
        assert!(e.act(id, "dismissed", None, START + 1021, &Utc).is_err());
        assert!(e
            .tick(START + 1079, &Utc, false)
            .unwrap()
            .reminders
            .is_empty());
        assert_eq!(
            e.tick(START + 1080, &Utc, false).unwrap().reminders.len(),
            1
        );
    }

    #[test]
    fn quiet_hours_defer_ordinary_and_cap_critical() {
        let mut e = Engine::open(":memory:").unwrap();
        let at = Utc
            .with_ymd_and_hms(2026, 12, 2, 22, 0, 0)
            .unwrap()
            .timestamp();
        let mut s = e.settings().unwrap();
        s.quiet_start = Some(22 * 60);
        s.quiet_end = Some(6 * 60);
        e.save_settings(&s).unwrap();
        e.create(input("chore", "one_off"), at, &Utc).unwrap();
        let id = e
            .create(
                NewTask {
                    critical: true,
                    ..input("deadline", "one_off")
                },
                at,
                &Utc,
            )
            .unwrap();
        for elapsed in [60, 300, 1000] {
            let due = e.tick(at + elapsed, &Utc, false).unwrap().reminders;
            assert_eq!((due.len(), due[0].id, due[0].escalation_level), (1, id, 1));
        }
        assert_eq!(
            e.tick(at + 8 * 3600, &Utc, false).unwrap().reminders.len(),
            2
        );
    }

    #[test]
    fn periodic_work_and_pause_represent_without_escalating() {
        let mut e = Engine::open(":memory:").unwrap();
        let at = Utc
            .with_ymd_and_hms(2026, 12, 2, 8, 45, 0)
            .unwrap()
            .timestamp();
        let mut s = e.settings().unwrap();
        s.work_start = Some(9 * 60);
        s.work_end = Some(17 * 60);
        e.save_settings(&s).unwrap();
        e.create(input("periodic", "interval"), at, &Utc).unwrap();
        assert!(e.tick(at + 60, &Utc, false).unwrap().reminders.is_empty());
        assert_eq!(
            e.tick(at + 900, &Utc, false).unwrap().reminders[0].escalation_level,
            1
        );
        s.paused = true;
        e.save_settings(&s).unwrap();
        assert!(e.tick(at + 1000, &Utc, false).unwrap().reminders.is_empty());
        s.paused = false;
        e.save_settings(&s).unwrap();
        assert_eq!(
            e.tick(at + 1500, &Utc, false).unwrap().reminders[0].escalation_level,
            1
        );
    }

    #[test]
    fn daily_completion_preserves_tomorrow_and_one_off_clock_runs_once() {
        let mut e = Engine::open(":memory:").unwrap();
        let at = Utc
            .with_ymd_and_hms(2026, 12, 2, 8, 59, 0)
            .unwrap()
            .timestamp();
        let daily = e
            .create(
                NewTask {
                    minutes: None,
                    time: Some(540),
                    ..input("chore", "daily_time")
                },
                at,
                &Utc,
            )
            .unwrap();
        let once = e
            .create(
                NewTask {
                    minutes: None,
                    time: Some(540),
                    ..input("meeting", "one_off")
                },
                at,
                &Utc,
            )
            .unwrap();
        assert_eq!(e.tick(at + 60, &Utc, false).unwrap().reminders.len(), 2);
        e.act(daily, "done", None, at + 60, &Utc).unwrap();
        e.act(once, "done", None, at + 60, &Utc).unwrap();
        let due = e.tick(at + 86460, &Utc, false).unwrap().reminders;
        assert_eq!((due.len(), due[0].id), (1, daily));
    }
}
