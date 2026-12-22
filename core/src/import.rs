//! Brings in records from the HTML version: its "Export CSV" file, or the
//! "Back Up" file made by the corrected copy.
use crate::store::{log, write_entry, Entry, Store};
use crate::{fail, Error, Result};
use chrono::NaiveDate;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
struct File {
    app: String,
    #[serde(default)]
    projects: Vec<OldProject>,
    #[serde(default)]
    entries: Vec<OldEntry>,
    #[serde(default)]
    damaged: bool,
}
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct OldProject {
    id: String,
    name: String,
    client: String,
    rate: f64,
    budget_hours: Option<f64>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldEntry {
    id: String,
    date: String,
    project_id: String,
    task: String,
    minutes: f64,
    billable: bool,
    /// Only a CSV lists a rate on each entry.
    #[serde(skip)]
    rate: Option<f64>,
}

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Plan {
    pub projects: usize,
    pub entries: usize,
    pub minutes: i64,
    pub amount_cents: i64,
    /// The sample entries that came with the HTML version, left out.
    pub samples: usize,
    /// Already in the program from an earlier import, left out.
    pub already: usize,
    /// Billable entries whose project was deleted, so their rate is unknown.
    pub no_rate: usize,
}

const SAMPLES: [(&str, &str, f64); 8] = [
    ("ent-1", "Checkout flow UX wireframes & responsive prototype", 210.0),
    ("ent-2", "Internal sprint planning & ticket triage", 60.0),
    ("ent-3", "REST API data pipeline integration & caching", 270.0),
    ("ent-4", "Client status sync & documentation notes", 45.0),
    ("ent-5", "Logo typography refinements & color palette", 180.0),
    ("ent-6", "Email correspondence & scope review", 45.0),
    ("ent-7", "Product detail page frontend implementation", 240.0),
    ("ent-8", "SQL query optimization for dashboard widgets", 195.0),
];
const SAMPLE_PROJECTS: [(&str, &str); 3] =
    [("proj-1", "Northstar Retail"), ("proj-2", "Meridian Data"), ("proj-3", "Solstice Coffee")];
const ORPHAN: &str = "imported-deleted-project";
const ORPHAN_CLIENT: &str = "Unknown client";
const ORPHAN_NAME: &str = "Deleted project (from HTML version)";
const CSV_HEADER: [&str; 8] =
    ["Date", "Project", "Client", "Task Description", "Hours", "Status", "Hourly Rate ($)", "Billable Amount ($)"];

type Key = (String, String, String, String, i64);
fn key(date: &str, client: &str, project: &str, work: &str, minutes: i64) -> Key {
    let t = |s: &str| s.trim().to_lowercase();
    (date.into(), t(client), t(project), t(work), minutes)
}

/// A steady id made from the text (FNV-1a), so the same file always gives the same ids.
fn text_id(prefix: &str, text: &str) -> String {
    let h = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{prefix}-{h:016x}")
}

impl Store {
    /// With `apply` false, only reports what would happen.
    pub fn import_html(&mut self, bytes: &[u8], apply: bool) -> Result<Plan> {
        // Excel can re-save a CSV in the older Windows encoding.
        let text = match std::str::from_utf8(bytes) {
            Ok(t) => t.to_string(),
            Err(_) => bytes.iter().map(|b| *b as char).collect(),
        };
        let text = text.trim_start_matches('\u{feff}');
        let f: File = if text.trim_start().starts_with('{') { serde_json::from_str(text)? } else { self.read_csv(text)? };
        if f.app != "BillableFlow" {
            return fail("That is not a backup from the HTML version.");
        }
        if f.damaged {
            return fail("The HTML version marked this file as damaged. Nothing was imported.");
        }
        let mut plan = Plan::default();
        let olds: HashMap<&str, &OldProject> = f.projects.iter().map(|p| (p.id.as_str(), p)).collect();
        let have_projects: HashSet<String> = self.projects()?.into_iter().map(|p| p.id).collect();
        let tx = self.conn.transaction()?;
        // The same work can arrive once as a CSV and once as a backup, under different ids.
        // Entries already here under other ids each account for one matching entry in the file.
        let ids: HashSet<&str> = f.entries.iter().map(|e| e.id.as_str()).collect();
        let mut here: HashMap<Key, usize> = HashMap::new();
        {
            let mut q = tx.prepare("SELECT e.id, e.date, p.client, p.name, e.work, e.minutes FROM entries e JOIN projects p ON p.id = e.project_id")?;
            let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, key(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?, &r.get::<_, String>(3)?, &r.get::<_, String>(4)?, r.get(5)?))))?;
            for row in rows {
                let (id, k) = row?;
                if !ids.contains(id.as_str()) {
                    *here.entry(k).or_default() += 1;
                }
            }
        }
        let mut used = HashSet::new();
        let mut add = vec![];
        for e in &f.entries {
            if SAMPLES.iter().any(|(id, t, m)| e.id == *id && e.task == *t && e.minutes == *m) {
                plan.samples += 1;
                continue;
            }
            let exists: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM entries WHERE id = ?1)", [&e.id], |r| r.get(0))?;
            if exists {
                plan.already += 1;
                continue;
            }
            let minutes = e.minutes.round() as i64;
            if NaiveDate::parse_from_str(&e.date, "%Y-%m-%d").is_err() || minutes < 1 || e.id.is_empty() {
                return fail(format!("The entry \"{}\" on {} has a bad date or time. Nothing was imported.", e.task, e.date));
            }
            let old = olds.get(e.project_id.as_str());
            let (client, name) = old.map_or((ORPHAN_CLIENT, ORPHAN_NAME), |p| (p.client.as_str(), p.name.as_str()));
            if let Some(n) = here.get_mut(&key(&e.date, client, name, &e.task, minutes)).filter(|n| **n > 0) {
                *n -= 1;
                plan.already += 1;
                continue;
            }
            let rate = e.rate.or(old.map(|p| p.rate)).unwrap_or(0.0);
            if !(0.0..=100_000.0).contains(&rate) {
                return fail(format!("The entry \"{}\" on {} has a bad rate. Nothing was imported.", e.task, e.date));
            }
            let rate_cents = cents(rate);
            let project_id = if old.is_some() { e.project_id.clone() } else { ORPHAN.into() };
            if old.is_none() && e.billable {
                plan.no_rate += 1;
            }
            used.insert(project_id.clone());
            plan.entries += 1;
            plan.minutes += minutes;
            if e.billable {
                plan.amount_cents += crate::amount_cents(minutes, rate_cents);
            }
            add.push(Entry {
                id: e.id.clone(),
                project_id,
                date: e.date.clone(),
                work: if e.task.trim().is_empty() { "Imported entry".into() } else { e.task.trim().into() },
                minutes,
                rate_cents,
                billable: e.billable,
                ..Default::default()
            });
        }
        let insert = "INSERT INTO projects (id, client, name, rate_cents, budget_minutes, archived) VALUES (?1,?2,?3,?4,?5,?6)";
        for p in &f.projects {
            let sample = SAMPLE_PROJECTS.iter().any(|(id, c)| p.id == *id && p.client == *c);
            if have_projects.contains(&p.id) || (sample && !used.contains(&p.id)) {
                continue;
            }
            if !(0.0..=100_000.0).contains(&p.rate) {
                return fail(format!("The project \"{}\" has a bad rate. Nothing was imported.", p.name));
            }
            plan.projects += 1;
            let budget = p.budget_hours.filter(|h| *h > 0.0).map(|h| (h * 60.0).round() as i64);
            tx.execute(insert, params![p.id, p.client, p.name, cents(p.rate), budget, false])?;
        }
        if used.contains(ORPHAN) && !have_projects.contains(ORPHAN) {
            plan.projects += 1;
            tx.execute(insert, params![ORPHAN, ORPHAN_CLIENT, ORPHAN_NAME, 0, None::<i64>, false])?;
        }
        for e in &add {
            write_entry(&tx, e)?;
            log(&tx, &e.id, "imported from HTML version", None::<&Entry>, Some(e))?;
        }
        if apply {
            tx.commit()?;
        }
        Ok(plan)
    }
}

impl Store {
    fn read_csv(&self, text: &str) -> Result<File> {
        let bad = |line: usize, what: &str| Error(format!("Line {line} of that file has a bad {what}. Nothing was imported."));
        let mut r = csv::ReaderBuilder::new().from_reader(text.as_bytes());
        let header = r.headers().map_err(|_| Error("That file is not a CSV from the HTML version.".into()))?;
        if header.iter().map(str::trim).ne(CSV_HEADER) {
            return fail("That file is not a CSV from the HTML version. Use the file made by its Export CSV button.");
        }
        let known: HashMap<(String, String), String> =
            self.projects()?.into_iter().map(|p| ((p.client.to_lowercase(), p.name.to_lowercase()), p.id)).collect();
        let mut projects: Vec<OldProject> = vec![];
        let mut entries = vec![];
        let mut seen: HashMap<String, usize> = HashMap::new();
        for (i, row) in r.records().enumerate() {
            let line = i + 2;
            let row = row.map_err(|_| bad(line, "layout"))?;
            let [date, name, client, task, hours, status, rate, _] = std::array::from_fn(|n| row[n].trim());
            // Excel rewrites dates in the US style when it saves the file.
            let date = NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .or_else(|_| NaiveDate::parse_from_str(date, "%m/%d/%Y"))
                .map_err(|_| bad(line, "date"))?;
            if !(2000..2100).contains(&chrono::Datelike::year(&date)) {
                return Err(bad(line, "date"));
            }
            let date = date.to_string();
            let hours: f64 = hours.parse().map_err(|_| bad(line, "time"))?;
            // Hours have two decimals, which is fine enough to give back the exact minute.
            let minutes = (hours * 60.0).round();
            let rate: f64 = rate.replace(['$', ','], "").parse().map_err(|_| bad(line, "rate"))?;
            let billable = match status {
                "Billable" => true,
                "Non-Billable" => false,
                _ => return Err(bad(line, "status")),
            };
            let deleted = client.is_empty() && name == "Deleted Project";
            let project_id = if deleted {
                String::new()
            } else {
                let k = (client.to_lowercase(), name.to_lowercase());
                known.get(&k).cloned().unwrap_or_else(|| text_id("csv-project", &format!("{}\n{}", k.0, k.1)))
            };
            if !deleted && !projects.iter().any(|p| p.id == project_id) {
                projects.push(OldProject { id: project_id.clone(), name: name.into(), client: client.into(), rate, budget_hours: None });
            }
            let sample = SAMPLES.iter().find(|(_, t, m)| task == *t && minutes == *m);
            let base = format!("{date}\n{client}\n{name}\n{task}\n{minutes}\n{billable}");
            let nth = seen.entry(base.clone()).or_default();
            *nth += 1;
            let id = sample.map_or_else(|| text_id("csv", &format!("{base}\n{nth}")), |s| s.0.into());
            entries.push(OldEntry { id, date, project_id, task: task.into(), minutes, billable, rate: (!deleted).then_some(rate) });
        }
        // Projects that only held the sample entries are not hers.
        projects.retain(|p| {
            !SAMPLE_PROJECTS.iter().any(|(_, c)| p.client == *c)
                || entries.iter().any(|e| e.project_id == p.id && !SAMPLES.iter().any(|s| s.0 == e.id))
        });
        Ok(File { app: "BillableFlow".into(), projects, entries, damaged: false })
    }
}

fn cents(dollars: f64) -> i64 {
    (dollars * 100.0).round() as i64
}
