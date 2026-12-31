//! Backups are complete, checked copies of the records file.
use crate::store::{check_file, Store};
use crate::{fail, Result};
use chrono::{DateTime, Local};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const EXT: &str = "bfbackup";
const KEEP_DAYS: usize = 60;

/// Kept beside the records file rather than in it, so a restore cannot change it
/// and it can still be read when the records file is damaged.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    pub local_dir: PathBuf,
    pub second_dir: Option<PathBuf>,
    /// Where to look for new versions.
    #[serde(default)]
    pub update_dir: Option<PathBuf>,
    /// The daily look for a new version online is on unless this is set.
    #[serde(default)]
    pub online_off: bool,
    /// Printed at the top of reports.
    #[serde(default)]
    pub report_name: String,
    /// The reminder to start the timer is on unless this is set.
    #[serde(default)]
    pub reminder_off: bool,
    /// Programs she added to the known CAD programs, by file name.
    #[serde(default)]
    pub cad_programs: Vec<String>,
    /// Keep the small timer window open above other programs.
    #[serde(default)]
    pub small_timer: bool,
    /// Let other windows cover it.
    #[serde(default)]
    pub small_timer_under: bool,
    /// Where she put it, in screen pixels.
    #[serde(default)]
    pub small_timer_at: Option<(i32, i32)>,
    #[serde(default)]
    pub last_backup: Option<Outcome>,
}

impl Settings {
    pub fn load(file: &Path, default_dir: PathBuf) -> Settings {
        fs::read(file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(Settings { local_dir: default_dir, ..Default::default() })
    }
    pub fn save(&self, file: &Path) -> Result<()> {
        let tmp = file.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, file)?;
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Outcome {
    pub at: DateTime<Local>,
    pub revision: i64,
    pub file: String,
    /// Why the second copy failed, if it did.
    pub second_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Summary {
    pub projects: i64,
    pub entries: i64,
    pub minutes: i64,
    pub unbilled_cents: i64,
    pub first: Option<String>,
    pub last: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Found {
    pub path: PathBuf,
    pub name: String,
    pub at: DateTime<Local>,
    pub kind: String,
    pub second: bool,
}

fn summary(c: &Connection) -> Result<Summary> {
    // A backup from before version 3 has no flat prices.
    let version: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let hourly = "(minutes*rate_cents+30)/60";
    let amount = if version < 3 { hourly.to_string() } else { format!("COALESCE(flat_cents, {hourly})") };
    let projects = c.query_row("SELECT COUNT(*) FROM projects", [], |r| r.get(0))?;
    Ok(c.query_row(
        &format!(
            "SELECT COUNT(*), COALESCE(SUM(minutes),0), MIN(date), MAX(date),
             COALESCE(SUM(CASE WHEN billable AND billed_at IS NULL THEN {amount} END),0)
             FROM entries WHERE deleted_at IS NULL"
        ),
        [],
        |r| {
            Ok(Summary { projects, entries: r.get(0)?, minutes: r.get(1)?, first: r.get(2)?, last: r.get(3)?, unbilled_cents: r.get(4)? })
        },
    )?)
}

fn open_copy(path: &Path) -> Result<Connection> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    check_file(&c)?;
    Ok(c)
}

/// Fully checks a backup and says what is in it, without changing anything.
pub fn preview(path: &Path) -> Result<Summary> {
    if !path.is_file() {
        return fail("That backup file is not there. If it is on Google Drive, check that Drive is running.");
    }
    summary(&open_copy(path)?)
}

fn parse_name(name: &str) -> Option<(DateTime<Local>, String)> {
    let stem = name.strip_prefix("BillableFlow-")?.strip_suffix(&format!(".{EXT}"))?;
    let (stamp, kind) = (stem.get(..17)?, stem.get(18..)?);
    let t = chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d-%H%M%S").ok()?;
    Some((t.and_local_timezone(Local).earliest()?, kind.to_string()))
}

fn list_dir(dir: &Path, second: bool) -> Vec<Found> {
    let Ok(rd) = fs::read_dir(dir) else { return vec![] };
    rd.flatten()
        .filter_map(|f| {
            let name = f.file_name().into_string().ok()?;
            let (at, kind) = parse_name(&name)?;
            Some(Found { path: f.path(), name, at, kind, second })
        })
        .collect()
}

/// Newest first; a backup present in both places is listed once, from this PC.
pub fn list(s: &Settings) -> Vec<Found> {
    let mut all = list_dir(&s.local_dir, false);
    let names: HashSet<String> = all.iter().map(|f| f.name.clone()).collect();
    if let Some(d) = &s.second_dir {
        all.extend(list_dir(d, true).into_iter().filter(|f| !names.contains(&f.name)));
    }
    all.sort_by(|a, b| b.name.cmp(&a.name));
    all
}

/// Copies under a temporary name, compares the bytes, then renames.
fn copy_checked(from: &Path, dir: &Path, name: &str) -> Result<()> {
    if !dir.is_dir() && dir.parent().is_some_and(Path::is_dir) {
        fs::create_dir(dir)?;
    }
    if !dir.is_dir() {
        return fail(format!("The folder {} was not found.", dir.display()));
    }
    let tmp = dir.join(format!("{name}.part"));
    let done = (|| -> Result<()> {
        fs::copy(from, &tmp)?;
        if fs::read(from)? != fs::read(&tmp)? {
            return fail("The second copy did not match the first.");
        }
        fs::rename(&tmp, dir.join(name))?;
        Ok(())
    })();
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

/// Old automatic backups are thinned to one a day for 60 days and one a month
/// after that. Backups made by hand or before a restore or import are never removed.
fn thin(dir: &Path) {
    let mut autos: Vec<Found> = list_dir(dir, false).into_iter().filter(|f| f.kind == "auto").collect();
    autos.sort_by(|a, b| b.name.cmp(&a.name));
    let (mut days, mut months) = (HashSet::new(), HashSet::new());
    for f in autos {
        let new_day = days.insert(f.at.format("%F").to_string());
        let new_month = months.insert(f.at.format("%Y-%m").to_string());
        if !((new_day && days.len() <= KEEP_DAYS) || new_month) {
            let _ = fs::remove_file(f.path);
        }
    }
}

impl Store {
    pub fn summary(&self) -> Result<Summary> {
        summary(&self.conn)
    }

    /// Writes a checked backup to this PC, then a second copy. Fails only when the
    /// copy on this PC fails; a second-copy problem is reported in the outcome.
    pub fn backup(&self, s: &Settings, kind: &str) -> Result<Outcome> {
        fs::create_dir_all(&s.local_dir)?;
        let mut at = Local::now();
        let name_at = |t: &DateTime<Local>| format!("BillableFlow-{}-{kind}.{EXT}", t.format("%Y-%m-%d-%H%M%S"));
        while s.local_dir.join(name_at(&at)).exists() {
            at += chrono::Duration::seconds(1);
        }
        let name = name_at(&at);
        let tmp = s.local_dir.join(format!("{name}.part"));
        let _ = fs::remove_file(&tmp);
        let done = (|| -> Result<()> {
            let Some(tmp_text) = tmp.to_str() else { return fail("The backup folder name has unusual characters.") };
            self.conn.execute("VACUUM INTO ?1", [tmp_text])?;
            if summary(&open_copy(&tmp)?)? != self.summary()? {
                return fail("The backup did not match the records, so it was not kept.");
            }
            fs::OpenOptions::new().write(true).open(&tmp)?.sync_all()?;
            fs::rename(&tmp, s.local_dir.join(&name))?;
            Ok(())
        })();
        if let Err(e) = done {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        let second_error = match &s.second_dir {
            Some(d) => copy_checked(&s.local_dir.join(&name), d, &name).err().map(|e| e.0),
            None => None,
        };
        thin(&s.local_dir);
        if let (Some(d), None) = (&s.second_dir, &second_error) {
            thin(d);
        }
        Ok(Outcome { at, revision: self.revision()?, file: name, second_error })
    }

    /// Replaces all records with a backup's. The current records are backed up
    /// first, and nothing changes unless that and the backup's own check succeed.
    pub fn restore(&mut self, s: &Settings, from: &Path) -> Result<Outcome> {
        if self.timer(0)?.is_some() {
            return fail("Save or discard the time on the timer before restoring.");
        }
        let expected = preview(from)?;
        let safety = self.backup(s, "before-restore")?;
        let source = open_copy(from)?;
        rusqlite::backup::Backup::new(&source, &mut self.conn)?.run_to_completion(256, std::time::Duration::ZERO, None)?;
        // A timer caught running in the backup stops at the last moment it was seen.
        self.conn.execute_batch(
            "UPDATE timer SET accum_ms = accum_ms + MAX(0, seen_ms - started_ms), started_ms = NULL WHERE started_ms IS NOT NULL",
        )?;
        check_file(&self.conn)?;
        self.upgrade()?;
        if self.summary()? != expected {
            return fail(format!("The restored records do not match the backup. Your earlier records are safe in {}.", safety.file));
        }
        crate::store::log(&self.conn, "", "backup restored", None::<&()>, Some(&from.display().to_string()))?;
        Ok(safety)
    }
}

/// For a records file that will not open: keeps the damaged file and starts from a backup.
pub fn recover(live: &Path, from: &Path) -> Result<Store> {
    preview(from)?;
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let tmp = live.with_extension("recovering");
    fs::copy(from, &tmp)?;
    for suffix in ["", "-journal"] {
        let f = PathBuf::from(format!("{}{suffix}", live.display()));
        if f.exists() {
            fs::rename(&f, format!("{}.damaged-{stamp}{suffix}", live.display()))?;
        }
    }
    fs::rename(&tmp, live)?;
    let store = Store::open(live)?;
    store.conn.execute_batch(
        "UPDATE timer SET accum_ms = accum_ms + MAX(0, seen_ms - started_ms), started_ms = NULL WHERE started_ms IS NOT NULL",
    )?;
    Ok(store)
}
