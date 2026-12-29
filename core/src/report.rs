use crate::store::{Entry, Store};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Filter {
    pub from: Option<String>,
    pub to: Option<String>,
    pub client: Option<String>,
    pub project_id: Option<String>,
    /// "unbilled", "billed", "nonbillable" or none for all
    pub status: Option<String>,
}

#[derive(Debug, Default, Serialize, Clone, PartialEq)]
pub struct Line {
    pub client: String,
    pub project: String,
    /// The revision or work type, in those breakdowns.
    pub label: String,
    pub billable_minutes: i64,
    pub nonbillable_minutes: i64,
    pub amount_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub entries: Vec<Entry>,
    pub projects: Vec<Line>,
    /// Empty when no entry in the report has a revision (or, below, a work type).
    pub revisions: Vec<Line>,
    pub work_types: Vec<Line>,
    pub total: Line,
}

fn add(l: &mut Line, e: &Entry) {
    if e.billable {
        l.billable_minutes += e.minutes;
        l.amount_cents += e.amount_cents;
    } else {
        l.nonbillable_minutes += e.minutes;
    }
}

fn group<K: Ord>(entries: &[Entry], key: impl Fn(&Entry) -> K, new: impl Fn(&Entry) -> Line) -> Vec<Line> {
    let mut by: BTreeMap<K, Line> = BTreeMap::new();
    for e in entries {
        add(by.entry(key(e)).or_insert_with(|| new(e)), e);
    }
    by.into_values().collect()
}

/// Original first, then Rev 2 before Rev 10, then time with no revision.
fn rank(revision: &str) -> (u32, String) {
    let n = match revision {
        "" => u32::MAX,
        "Original" => 0,
        r => r.strip_prefix("Rev ").and_then(|n| n.parse().ok()).unwrap_or(u32::MAX - 1),
    };
    (n, revision.to_lowercase())
}

impl Store {
    pub fn report(&self, f: &Filter) -> Result<Report> {
        let mut entries = self.entries()?;
        entries.retain(|e| {
            f.from.as_ref().is_none_or(|d| &e.date >= d)
                && f.to.as_ref().is_none_or(|d| &e.date <= d)
                && f.client.as_ref().is_none_or(|c| &e.client == c)
                && f.project_id.as_ref().is_none_or(|p| &e.project_id == p)
                && match f.status.as_deref() {
                    Some("unbilled") => e.billable && e.billed_at.is_none(),
                    Some("billed") => e.billed_at.is_some(),
                    Some("nonbillable") => !e.billable,
                    _ => true,
                }
        });
        entries.reverse(); // oldest first, the order a client reads
        let mut total = Line::default();
        for e in &entries {
            add(&mut total, e);
        }
        let place = |e: &Entry| (e.client.to_lowercase(), e.project.to_lowercase(), e.project_id.clone());
        let line = |e: &Entry, label: &str| Line { client: e.client.clone(), project: e.project.clone(), label: label.into(), ..Default::default() };
        let projects = group(&entries, place, |e| line(e, ""));
        let mut revisions = group(&entries, |e| (place(e), rank(&e.revision)), |e| line(e, &e.revision));
        if entries.iter().all(|e| e.revision.is_empty()) {
            revisions.clear();
        }
        let mut work_types = group(
            &entries,
            |e| (e.work_type.is_empty(), e.work_type.to_lowercase()),
            |e| Line { label: e.work_type.clone(), ..Default::default() },
        );
        if entries.iter().all(|e| e.work_type.is_empty()) {
            work_types.clear();
        }
        Ok(Report { entries, projects, revisions, work_types, total })
    }
}

pub fn dollars(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

pub fn csv(r: &Report) -> String {
    // Quotes every text cell, and stops Excel from running text that looks like a formula.
    let q = |s: &str| {
        let guard = if s.starts_with(['=', '+', '-', '@']) { "'" } else { "" };
        format!("\"{guard}{}\"", s.replace('"', "\"\""))
    };
    let mut out = String::from("\u{feff}Date,Client,Project,Work,Minutes,Hours,Rate,Amount,Status,Work type,Revision,Requested by,Priced\r\n");
    for e in &r.entries {
        let status = match (e.billable, &e.billed_at) {
            (false, _) => "Non-billable",
            (_, Some(_)) => "Billed",
            _ => "Unbilled",
        };
        out += &format!(
            "{},{},{},{},{},{:.2},{},{},{},{},{},{},{}\r\n",
            e.date, q(&e.client), q(&e.project), q(&e.work), e.minutes, e.minutes as f64 / 60.0,
            if e.flat_cents.is_some() { String::new() } else { dollars(e.rate_cents) }, dollars(e.amount_cents), status, q(&e.work_type), q(&e.revision), q(&e.requested_by),
            if !e.billable { "" } else if e.flat_cents.is_some() { "Flat" } else { "Hourly" }
        );
    }
    out
}
