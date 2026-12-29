//! The timer is stored as clock times, so its length never depends on ticks.
use crate::store::{log, tidy, Entry, Store, MAX_FLAT};
use crate::{fail, Result};
use chrono::{Local, TimeZone};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Unseen for longer than this means the PC slept or the program was closed.
pub const GAP_MS: i64 = 5 * 60 * 1000;

/// What is being timed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub project_id: String,
    pub work: String,
    pub rate_cents: i64,
    pub billable: bool,
    #[serde(default)]
    pub flat_cents: Option<i64>,
    #[serde(default)]
    pub work_type: String,
    #[serde(default)]
    pub revision: String,
    #[serde(default)]
    pub requested_by: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Timer {
    #[serde(flatten)]
    pub job: Job,
    pub date: String,
    pub running: bool,
    pub elapsed_ms: i64,
    /// Set when the user must say whether an absence was work: (from, to).
    pub gap: Option<(i64, i64)>,
    #[serde(skip)]
    started_ms: Option<i64>,
    #[serde(skip)]
    accum_ms: i64,
    #[serde(skip)]
    seen_ms: i64,
}

fn day(ms: i64) -> String {
    Local.timestamp_millis_opt(ms).single().unwrap_or_else(Local::now).format("%Y-%m-%d").to_string()
}

impl Store {
    pub fn timer(&self, now: i64) -> Result<Option<Timer>> {
        Ok(self
            .conn
            .query_row(
                "SELECT project_id, work, rate_cents, billable, date, accum_ms, started_ms, seen_ms, work_type, revision, requested_by, flat_cents FROM timer",
                [],
                |r| {
                    let (accum_ms, started_ms, seen_ms): (i64, Option<i64>, i64) = (r.get(5)?, r.get(6)?, r.get(7)?);
                    let gap = (started_ms.is_some() && now - seen_ms > GAP_MS).then_some((seen_ms, now));
                    let upto = if gap.is_some() { seen_ms } else { now };
                    Ok(Timer {
                        job: Job {
                            project_id: r.get(0)?,
                            work: r.get(1)?,
                            rate_cents: r.get(2)?,
                            billable: r.get(3)?,
                            work_type: r.get(8)?,
                            revision: r.get(9)?,
                            requested_by: r.get(10)?,
                            flat_cents: r.get(11)?,
                        },
                        date: r.get(4)?,
                        running: started_ms.is_some(),
                        elapsed_ms: accum_ms + started_ms.map_or(0, |s| (upto - s).max(0)),
                        gap,
                        started_ms,
                        accum_ms,
                        seen_ms,
                    })
                },
            )
            .optional()?)
    }

    fn active(&self, now: i64) -> Result<Timer> {
        match self.timer(now)? {
            Some(t) if t.gap.is_some() => fail("First answer whether the time away should be counted."),
            Some(t) => Ok(t),
            None => fail("The timer is not running."),
        }
    }

    fn put(&self, t: &Timer) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO timer (one, project_id, work, rate_cents, billable, date, accum_ms, started_ms, seen_ms, work_type, revision, requested_by, flat_cents)
             VALUES (1,?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                t.job.project_id, t.job.work, t.job.rate_cents, t.job.billable, t.date, t.accum_ms, t.started_ms, t.seen_ms,
                t.job.work_type, t.job.revision, t.job.requested_by, t.job.flat_cents
            ],
        )?;
        Ok(())
    }

    fn job(&self, mut j: Job) -> Result<Job> {
        self.project(&j.project_id)?;
        j.work = j.work.trim().into();
        j.rate_cents = j.rate_cents.clamp(0, 10_000_000);
        j.flat_cents = j.flat_cents.filter(|_| j.billable).map(|f| f.clamp(0, MAX_FLAT));
        tidy(&mut j.work_type, &mut j.revision, &mut j.requested_by);
        Ok(j)
    }

    /// Starts at `from`, which is earlier than now when she chose to count time already worked.
    pub fn timer_start(&mut self, job: Job, from: i64, now: i64) -> Result<()> {
        if self.timer(now)?.is_some() {
            return fail("The timer already has time on it.");
        }
        if from > now || now - from > 12 * 3_600_000 {
            return fail("That start time is not possible.");
        }
        self.put(&Timer {
            job: self.job(job)?,
            date: day(from),
            running: true,
            elapsed_ms: 0,
            gap: None,
            started_ms: Some(from),
            accum_ms: 0,
            seen_ms: now,
        })
    }

    /// Changes what is being timed without touching the time itself.
    pub fn timer_edit(&mut self, job: Job) -> Result<()> {
        let j = self.job(job)?;
        self.conn.execute(
            "UPDATE timer SET project_id=?1, work=?2, rate_cents=?3, billable=?4, work_type=?5, revision=?6, requested_by=?7, flat_cents=?8",
            params![j.project_id, j.work, j.rate_cents, j.billable, j.work_type, j.revision, j.requested_by, j.flat_cents],
        )?;
        Ok(())
    }

    /// Records that the program is awake. Leaves an unanswered gap alone.
    pub fn timer_heartbeat(&mut self, now: i64) -> Result<()> {
        if let Some(t) = self.timer(now)? {
            if t.running && t.gap.is_none() && now > t.seen_ms {
                self.conn.execute("UPDATE timer SET seen_ms = ?1", [now])?;
            }
        }
        Ok(())
    }

    pub fn timer_gap(&mut self, count_it: bool, now: i64) -> Result<()> {
        let Some(mut t) = self.timer(now)? else { return Ok(()) };
        if t.gap.is_none() {
            return Ok(());
        }
        if !count_it {
            t.started_ms = t.started_ms.map(|s| s + (now - t.seen_ms));
        }
        t.seen_ms = now;
        self.put(&t)
    }

    pub fn timer_pause(&mut self, now: i64) -> Result<()> {
        let mut t = self.active(now)?;
        t.accum_ms = t.elapsed_ms;
        t.started_ms = None;
        t.seen_ms = now;
        self.put(&t)
    }

    pub fn timer_resume(&mut self, now: i64) -> Result<()> {
        let mut t = self.active(now)?;
        if !t.running {
            t.started_ms = Some(now);
            t.seen_ms = now;
            self.put(&t)?;
        }
        Ok(())
    }

    /// Turns the timer into an entry. Both happen, or neither does.
    pub fn timer_stop(&mut self, now: i64) -> Result<Entry> {
        let t = self.active(now)?;
        if t.job.work.is_empty() {
            return fail("Describe the work before saving.");
        }
        let e = Entry {
            id: uuid::Uuid::new_v4().to_string(),
            project_id: t.job.project_id,
            date: t.date,
            work: t.job.work,
            minutes: ((t.elapsed_ms + 30_000) / 60_000).max(1),
            rate_cents: t.job.rate_cents,
            billable: t.job.billable,
            flat_cents: t.job.flat_cents,
            work_type: t.job.work_type,
            revision: t.job.revision,
            requested_by: t.job.requested_by,
            ..Default::default()
        };
        let tx = self.conn.transaction()?;
        crate::store::write_entry(&tx, &e)?;
        log(&tx, &e.id, "entry added from timer", None::<&Entry>, Some(&e))?;
        tx.execute("DELETE FROM timer", [])?;
        tx.commit()?;
        self.entry(&e.id)
    }

    pub fn timer_discard(&mut self) -> Result<()> {
        self.conn.execute("DELETE FROM timer", [])?;
        Ok(())
    }
}
