use crate::{amount_cents, fail, Result};
use chrono::{Local, NaiveDate};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Marks a SQLite file as ours ("BFlw").
pub const APP_ID: i64 = 0x4246_6c77;
pub const SCHEMA: i64 = 3;
pub(crate) const MAX_FLAT: i64 = 100_000_000;
const MAX_MINUTES: i64 = 31 * 24 * 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    #[serde(default)]
    pub id: String,
    pub client: String,
    pub name: String,
    pub rate_cents: i64,
    pub budget_minutes: Option<i64>,
    #[serde(default)]
    pub archived: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub id: String,
    pub project_id: String,
    pub date: String,
    pub work: String,
    pub minutes: i64,
    pub rate_cents: i64,
    pub billable: bool,
    /// A flat price for the whole entry, used instead of the hourly rate.
    #[serde(default)]
    pub flat_cents: Option<i64>,
    /// She said it is right that this entry has no charge, so it is not flagged.
    #[serde(default)]
    pub no_charge: bool,
    #[serde(default)]
    pub billed_at: Option<String>,
    /// These three are kept as text, so renaming a work type never rewrites past entries.
    #[serde(default)]
    pub work_type: String,
    #[serde(default)]
    pub revision: String,
    #[serde(default)]
    pub requested_by: String,
    #[serde(default)]
    pub client: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub amount_cents: i64,
}

/// A kind of work. With no rate of its own, it uses the project's rate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkType {
    pub name: String,
    pub rate_cents: Option<i64>,
}

#[derive(Serialize)]
pub struct Change {
    pub at: String,
    pub action: String,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
}

pub struct Store {
    pub(crate) conn: Connection,
    path: PathBuf,
}

pub fn now_text() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

pub(crate) const ENTRY_SQL: &str = "SELECT e.id, e.project_id, e.date, e.work, e.minutes, e.rate_cents, e.billable,
    e.billed_at, p.client, p.name, e.work_type, e.revision, e.requested_by, e.flat_cents, e.no_charge FROM entries e JOIN projects p ON p.id = e.project_id";

pub(crate) fn entry_row(r: &Row) -> rusqlite::Result<Entry> {
    let (minutes, rate_cents, billable, flat_cents) = (r.get(4)?, r.get(5)?, r.get(6)?, r.get::<_, Option<i64>>(13)?);
    Ok(Entry {
        id: r.get(0)?,
        project_id: r.get(1)?,
        date: r.get(2)?,
        work: r.get(3)?,
        minutes,
        rate_cents,
        billable,
        billed_at: r.get(7)?,
        client: r.get(8)?,
        project: r.get(9)?,
        work_type: r.get(10)?,
        revision: r.get(11)?,
        requested_by: r.get(12)?,
        flat_cents,
        no_charge: r.get(14)?,
        amount_cents: if billable { flat_cents.unwrap_or_else(|| amount_cents(minutes, rate_cents)) } else { 0 },
    })
}

fn project_row(r: &Row) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get(0)?,
        client: r.get(1)?,
        name: r.get(2)?,
        rate_cents: r.get(3)?,
        budget_minutes: r.get(4)?,
        archived: r.get(5)?,
    })
}

pub(crate) fn log(conn: &Connection, id: &str, action: &str, before: Option<&impl Serialize>, after: Option<&impl Serialize>) -> Result<()> {
    let b = before.map(serde_json::to_string).transpose()?;
    let a = after.map(serde_json::to_string).transpose()?;
    conn.execute(
        "INSERT INTO history (at, record_id, action, before, after) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![now_text(), id, action, b, a],
    )?;
    Ok(())
}

impl Store {
    /// Opens (or creates) the records file. A damaged file is refused, never replaced.
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let existed = path.exists() && std::fs::metadata(path)?.len() > 0;
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        if existed {
            check_file(&conn)?;
        }
        conn.pragma_update(None, "journal_mode", "DELETE")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        if !existed {
            conn.execute_batch(&format!(
                "BEGIN;
                 PRAGMA application_id = {APP_ID};
                 PRAGMA user_version = 1;
                 CREATE TABLE projects (
                    id TEXT PRIMARY KEY, client TEXT NOT NULL, name TEXT NOT NULL,
                    rate_cents INTEGER NOT NULL CHECK (rate_cents >= 0),
                    budget_minutes INTEGER, archived INTEGER NOT NULL DEFAULT 0);
                 CREATE TABLE entries (
                    id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id),
                    date TEXT NOT NULL, work TEXT NOT NULL,
                    minutes INTEGER NOT NULL CHECK (minutes > 0),
                    rate_cents INTEGER NOT NULL CHECK (rate_cents >= 0),
                    billable INTEGER NOT NULL, billed_at TEXT, deleted_at TEXT);
                 CREATE INDEX entries_date ON entries(date);
                 CREATE TABLE history (
                    id INTEGER PRIMARY KEY, at TEXT NOT NULL, record_id TEXT NOT NULL,
                    action TEXT NOT NULL, before TEXT, after TEXT);
                 CREATE TABLE timer (
                    one INTEGER PRIMARY KEY CHECK (one = 1), project_id TEXT NOT NULL REFERENCES projects(id),
                    work TEXT NOT NULL, rate_cents INTEGER NOT NULL, billable INTEGER NOT NULL,
                    date TEXT NOT NULL, accum_ms INTEGER NOT NULL, started_ms INTEGER, seen_ms INTEGER NOT NULL);
                 COMMIT;"
            ))?;
        }
        let mut store = Store { conn, path: path.to_owned() };
        if existed && store.version()? < SCHEMA {
            // The program's own backups live elsewhere; this copy covers an upgrade by hand.
            let copy = path.with_extension(format!("before-v{SCHEMA}.db"));
            if !copy.exists() {
                std::fs::copy(path, &copy)?;
            }
        }
        store.upgrade()?;
        Ok(store)
    }

    fn version(&self) -> Result<i64> {
        Ok(self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    /// Brings older records up to date. Each step happens completely or not at all.
    pub(crate) fn upgrade(&mut self) -> Result<()> {
        if self.version()? < 2 {
            let tx = self.conn.transaction()?;
            for table in ["entries", "timer"] {
                for column in ["work_type", "revision", "requested_by"] {
                    tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} TEXT NOT NULL DEFAULT ''"))?;
                }
            }
            tx.execute_batch(
                "CREATE TABLE work_types (place INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, rate_cents INTEGER CHECK (rate_cents >= 0));
                 INSERT INTO work_types (name) VALUES ('Drafting'), ('Redlines'), ('Site measure'), ('Engineer coordination'), ('Rush');
                 PRAGMA user_version = 2;",
            )?;
            tx.commit()?;
        }
        if self.version()? < 3 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(
                "ALTER TABLE entries ADD COLUMN flat_cents INTEGER CHECK (flat_cents >= 0);
                 ALTER TABLE entries ADD COLUMN no_charge INTEGER NOT NULL DEFAULT 0;
                 ALTER TABLE timer ADD COLUMN flat_cents INTEGER;
                 PRAGMA user_version = 3;",
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn work_types(&self) -> Result<Vec<WorkType>> {
        let mut q = self.conn.prepare("SELECT name, rate_cents FROM work_types ORDER BY place")?;
        let rows = q.query_map([], |r| Ok(WorkType { name: r.get(0)?, rate_cents: r.get(1)? }))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Replaces the list. Past entries keep the type and rate they were saved with.
    pub fn save_work_types(&mut self, list: &[WorkType]) -> Result<()> {
        let before = self.work_types()?;
        let list: Vec<WorkType> = list.iter().map(|t| WorkType { name: t.name.trim().into(), ..t.clone() }).collect();
        for (i, t) in list.iter().enumerate() {
            if t.name.is_empty() {
                return fail("Give every work type a name.");
            }
            if list[..i].iter().any(|o| o.name.to_lowercase() == t.name.to_lowercase()) {
                return fail(format!("\"{}\" is in the list twice.", t.name));
            }
            if t.rate_cents.is_some_and(|r| !(0..=10_000_000).contains(&r)) {
                return fail("Enter an hourly rate between $0 and $100,000.");
            }
        }
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM work_types", [])?;
        for t in &list {
            tx.execute("INSERT INTO work_types (name, rate_cents) VALUES (?1, ?2)", params![t.name, t.rate_cents])?;
        }
        log(&tx, "work types", "work types changed", Some(&before), Some(&list))?;
        tx.commit()?;
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Rises with every recorded change; used to tell whether a backup is out of date.
    pub fn revision(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT COALESCE(MAX(id), 0) FROM history", [], |r| r.get(0))?)
    }

    pub fn projects(&self) -> Result<Vec<Project>> {
        let mut q = self.conn.prepare(
            "SELECT id, client, name, rate_cents, budget_minutes, archived FROM projects
             ORDER BY archived, client COLLATE NOCASE, name COLLATE NOCASE",
        )?;
        let rows = q.query_map([], project_row)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn project(&self, id: &str) -> Result<Project> {
        match self
            .conn
            .query_row(
                "SELECT id, client, name, rate_cents, budget_minutes, archived FROM projects WHERE id = ?1",
                [id],
                project_row,
            )
            .optional()?
        {
            Some(p) => Ok(p),
            None => fail("Choose a project first."),
        }
    }

    /// Adds a project, or updates it when `id` is set. A new rate applies to new
    /// entries only, because every entry stores its own rate.
    pub fn save_project(&mut self, mut p: Project) -> Result<Project> {
        p.client = p.client.trim().into();
        p.name = p.name.trim().into();
        if p.client.is_empty() || p.name.is_empty() {
            return fail("Enter both a client and a project name.");
        }
        if !(0..=10_000_000).contains(&p.rate_cents) {
            return fail("Enter an hourly rate between $0 and $100,000.");
        }
        let before = if p.id.is_empty() { None } else { Some(self.project(&p.id)?) };
        let tx = self.conn.transaction()?;
        if before.is_none() {
            p.id = uuid::Uuid::new_v4().to_string();
        }
        tx.execute(
            "INSERT INTO projects (id, client, name, rate_cents, budget_minutes, archived) VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(id) DO UPDATE SET client=?2, name=?3, rate_cents=?4, budget_minutes=?5, archived=?6",
            params![p.id, p.client, p.name, p.rate_cents, p.budget_minutes, p.archived],
        )?;
        log(&tx, &p.id, if before.is_some() { "project changed" } else { "project added" }, before.as_ref(), Some(&p))?;
        tx.commit()?;
        Ok(p)
    }

    pub fn entries(&self) -> Result<Vec<Entry>> {
        let mut q = self.conn.prepare(&format!("{ENTRY_SQL} WHERE e.deleted_at IS NULL ORDER BY e.date DESC, e.rowid DESC"))?;
        let rows = q.query_map([], entry_row)?.collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    pub fn entry(&self, id: &str) -> Result<Entry> {
        match self
            .conn
            .query_row(&format!("{ENTRY_SQL} WHERE e.id = ?1 AND e.deleted_at IS NULL"), [id], entry_row)
            .optional()?
        {
            Some(e) => Ok(e),
            None => fail("That entry no longer exists."),
        }
    }

    pub fn save_entry(&mut self, mut e: Entry) -> Result<Entry> {
        self.project(&e.project_id)?;
        e.work = e.work.trim().into();
        tidy(&mut e.work_type, &mut e.revision, &mut e.requested_by);
        if e.work.is_empty() {
            return fail("Describe the work.");
        }
        if NaiveDate::parse_from_str(&e.date, "%Y-%m-%d").is_err() || e.date.len() != 10 {
            return fail("Enter a valid date.");
        }
        if !(1..=MAX_MINUTES).contains(&e.minutes) {
            return fail("Enter a time longer than zero.");
        }
        if !(0..=10_000_000).contains(&e.rate_cents) {
            return fail("Enter an hourly rate between $0 and $100,000.");
        }
        if !e.billable {
            e.flat_cents = None;
        }
        if e.flat_cents.is_some_and(|f| !(0..=MAX_FLAT).contains(&f)) {
            return fail("Enter a flat price between $0 and $1,000,000.");
        }
        let before = if e.id.is_empty() { None } else { Some(self.entry(&e.id)?) };
        if before.as_ref().is_some_and(|b| b.billed_at.is_some()) {
            return fail("This entry is billed and locked. Mark it unbilled first.");
        }
        let tx = self.conn.transaction()?;
        if before.is_none() {
            e.id = uuid::Uuid::new_v4().to_string();
        }
        write_entry(&tx, &e)?;
        let read = || tx.query_row(&format!("{ENTRY_SQL} WHERE e.id = ?1"), [&e.id], entry_row);
        let mut after = read()?;
        if after.no_charge && after.amount_cents > 0 {
            tx.execute("UPDATE entries SET no_charge = 0 WHERE id = ?1", [&e.id])?;
            after = read()?;
        }
        log(&tx, &e.id, if before.is_some() { "entry changed" } else { "entry added" }, before.as_ref(), Some(&after))?;
        tx.commit()?;
        Ok(after)
    }

    pub fn delete_entry(&mut self, id: &str) -> Result<()> {
        let e = self.entry(id)?;
        if e.billed_at.is_some() {
            return fail("This entry is billed and locked. Mark it unbilled first.");
        }
        let tx = self.conn.transaction()?;
        tx.execute("UPDATE entries SET deleted_at = ?2 WHERE id = ?1", params![id, now_text()])?;
        log(&tx, id, "entry deleted", Some(&e), None::<&Entry>)?;
        tx.commit()?;
        Ok(())
    }

    pub fn undelete_entry(&mut self, id: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        if tx.execute("UPDATE entries SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL", [id])? == 0 {
            return fail("That entry is not deleted.");
        }
        let e = tx.query_row(&format!("{ENTRY_SQL} WHERE e.id = ?1"), [id], entry_row)?;
        log(&tx, id, "entry undeleted", None::<&Entry>, Some(&e))?;
        tx.commit()?;
        Ok(())
    }

    /// Marks billable entries billed (locking them) or unbilled. All or nothing.
    pub fn set_billed(&mut self, ids: &[String], billed: bool) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut n = 0;
        for id in ids {
            let e = tx.query_row(&format!("{ENTRY_SQL} WHERE e.id = ?1 AND e.deleted_at IS NULL"), [id], entry_row)?;
            if !e.billable || e.billed_at.is_some() == billed {
                continue;
            }
            let at = billed.then(now_text);
            tx.execute("UPDATE entries SET billed_at = ?2 WHERE id = ?1", params![id, at])?;
            let after = Entry { billed_at: at, ..e.clone() };
            log(&tx, id, if billed { "marked billed" } else { "marked unbilled" }, Some(&e), Some(&after))?;
            n += 1;
        }
        tx.commit()?;
        Ok(n)
    }

    pub fn history(&self, record_id: &str) -> Result<Vec<Change>> {
        let mut q = self.conn.prepare("SELECT at, action, before, after FROM history WHERE record_id = ?1 ORDER BY id DESC")?;
        let parse = |s: Option<String>| s.and_then(|s| serde_json::from_str(&s).ok());
        let rows = q
            .query_map([record_id], |r| {
                Ok(Change { at: r.get(0)?, action: r.get(1)?, before: parse(r.get(2)?), after: parse(r.get(3)?) })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
}

/// Who asked only means something for a revision.
pub(crate) fn tidy(work_type: &mut String, revision: &mut String, requested_by: &mut String) {
    for s in [&mut *work_type, &mut *revision, &mut *requested_by] {
        *s = s.trim().chars().take(80).collect();
    }
    if !revision.starts_with("Rev") {
        requested_by.clear();
    }
}

pub(crate) fn write_entry(conn: &Connection, e: &Entry) -> Result<()> {
    conn.execute(
        "INSERT INTO entries (id, project_id, date, work, minutes, rate_cents, billable, billed_at, work_type, revision, requested_by,
         flat_cents, no_charge) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
         ON CONFLICT(id) DO UPDATE SET project_id=?2, date=?3, work=?4, minutes=?5, rate_cents=?6, billable=?7,
         work_type=?9, revision=?10, requested_by=?11, flat_cents=?12, no_charge=?13",
        params![
            e.id, e.project_id, e.date, e.work, e.minutes, e.rate_cents, e.billable, e.billed_at, e.work_type, e.revision, e.requested_by,
            e.flat_cents, e.no_charge
        ],
    )?;
    Ok(())
}

/// Confirms a file is an undamaged BillableFlow records file this version can read.
pub(crate) fn check_file(conn: &Connection) -> Result<()> {
    let app: i64 = conn.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    if app != APP_ID {
        return fail("That is not a BillableFlow records file.");
    }
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > SCHEMA {
        return fail("These records were made by a newer version of BillableFlow. Install the newer version to open them.");
    }
    let ok: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if ok != "ok" {
        return fail(format!("The records file is damaged ({ok})."));
    }
    Ok(())
}
