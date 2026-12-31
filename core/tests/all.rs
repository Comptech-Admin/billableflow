use billableflow_core::{amount_cents, backup::*, report::*, store::*};
use std::fs;
use billableflow_core::{cad::*, timer::Job};
use tempfile::TempDir;

const MIN: i64 = 60_000;
const T0: i64 = 1_798_000_000_000;

fn setup() -> (TempDir, Store, Settings, Project) {
    let d = TempDir::new().unwrap();
    let mut s = Store::open(&d.path().join("records.db")).unwrap();
    fs::create_dir(d.path().join("drive")).unwrap();
    let set = Settings { local_dir: d.path().join("backups"), second_dir: Some(d.path().join("drive")), ..Default::default() };
    let p = s
        .save_project(Project { id: "".into(), client: "Harlan".into(), name: "Lot 14".into(), rate_cents: 8500, budget_minutes: None, archived: false })
        .unwrap();
    (d, s, set, p)
}
fn entry(p: &Project, date: &str, minutes: i64, rate: i64, billable: bool) -> Entry {
    Entry { id: "".into(), project_id: p.id.clone(), date: date.into(), work: "Footings".into(), minutes, rate_cents: rate, billable, ..Default::default() }
}
fn job(p: &Project, work: &str, rate_cents: i64, billable: bool) -> Job {
    Job { project_id: p.id.clone(), work: work.into(), rate_cents, billable, ..Default::default() }
}

#[test]
fn money_is_exact() {
    assert_eq!(amount_cents(190, 8500), 26917); // 269.1666
    assert_eq!(amount_cents(80, 9500), 12667);
    assert_eq!(amount_cents(1, 30), 1); // exactly half a cent rounds up
    assert_eq!(amount_cents(60, 8501), 8501);
    // compare with exact fractions over a wide range
    for m in 1..=600 {
        for r in [1, 33, 4999, 8500, 10001, 12345] {
            let twice = 2 * m * r;
            let a = amount_cents(m, r);
            assert!((2 * a * 60 - twice).abs() <= 60, "{m} {r}");
        }
    }
}

#[test]
fn rate_change_keeps_past_amounts() {
    let (_d, mut s, _, mut p) = setup();
    let e = s.save_entry(entry(&p, "2026-12-21", 190, p.rate_cents, true)).unwrap();
    p.rate_cents = 12000;
    p.archived = true;
    s.save_project(p).unwrap();
    assert_eq!(s.entry(&e.id).unwrap().amount_cents, 26917);
}

#[test]
fn billed_is_locked_and_history_kept() {
    let (_d, mut s, _, p) = setup();
    let e = s.save_entry(entry(&p, "2026-12-21", 60, 8500, true)).unwrap();
    let n = s.save_entry(entry(&p, "2026-12-21", 60, 8500, false)).unwrap();
    assert_eq!(s.set_billed(&[e.id.clone(), n.id], true).unwrap(), 1);
    assert!(s.save_entry(Entry { minutes: 5, ..s.entry(&e.id).unwrap() }).is_err());
    assert!(s.delete_entry(&e.id).is_err());
    s.set_billed(&[e.id.clone()], false).unwrap();
    s.save_entry(Entry { minutes: 5, ..s.entry(&e.id).unwrap() }).unwrap();
    s.delete_entry(&e.id).unwrap();
    assert_eq!(s.entries().unwrap().len(), 1);
    s.undelete_entry(&e.id).unwrap();
    assert_eq!(s.entry(&e.id).unwrap().minutes, 5);
    assert_eq!(s.history(&e.id).unwrap().len(), 6);
}

#[test]
fn rejects_bad_entries() {
    let (_d, mut s, _, p) = setup();
    assert!(s.save_entry(entry(&p, "2026-02-30", 60, 1, true)).is_err());
    assert!(s.save_entry(entry(&p, "2026-12-01", 0, 1, true)).is_err());
    assert!(s.save_entry(entry(&p, "2026-12-01", 5, -1, true)).is_err());
    assert_eq!(s.entries().unwrap().len(), 0);
}

#[test]
fn timer_three_hours_with_no_ticks_lost() {
    let (d, mut s, _, p) = setup();
    s.timer_start(job(&p, "CAD", 9000, true), T0, T0).unwrap();
    // awake but only seen every 4 minutes
    for i in 1..=45 {
        s.timer_heartbeat(T0 + i * 4 * MIN).unwrap();
    }
    // program killed and reopened at once
    drop(s);
    let mut s = Store::open(&d.path().join("records.db")).unwrap();
    let e = s.timer_stop(T0 + 180 * MIN).unwrap();
    assert_eq!((e.minutes, e.rate_cents, e.amount_cents), (180, 9000, 27000));
    assert!(s.timer(T0).unwrap().is_none());
}

#[test]
fn timer_asks_about_gaps() {
    for keep in [true, false] {
        let (_d, mut s, _, p) = setup();
        s.timer_start(job(&p, "CAD", 8500, true), T0, T0).unwrap();
        s.timer_heartbeat(T0 + 4 * MIN).unwrap();
        let back = T0 + 64 * MIN;
        s.timer_heartbeat(back).unwrap(); // must not hide the gap
        let t = s.timer(back).unwrap().unwrap();
        assert_eq!((t.gap, t.elapsed_ms), (Some((T0 + 4 * MIN, back)), 4 * MIN));
        assert!(s.timer_stop(back).is_err());
        s.timer_gap(keep, back).unwrap();
        assert_eq!(s.timer_stop(back + MIN).unwrap().minutes, if keep { 65 } else { 5 });
    }
}

#[test]
fn timer_pause_resume() {
    let (_d, mut s, _, p) = setup();
    s.timer_start(job(&p, "", 8500, true), T0, T0).unwrap();
    s.timer_pause(T0 + 3 * MIN).unwrap();
    assert!(s.timer(T0 + 600 * MIN).unwrap().unwrap().gap.is_none());
    s.timer_resume(T0 + 600 * MIN).unwrap();
    assert!(s.timer_stop(T0 + 602 * MIN).is_err(), "needs a description");
    s.timer_edit(job(&p, "Slab", 7000, false)).unwrap();
    let e = s.timer_stop(T0 + 602 * MIN).unwrap();
    assert_eq!((e.minutes, e.amount_cents, e.work.as_str()), (5, 0, "Slab"));
}

#[test]
fn report_totals_equal_lines() {
    let (_d, mut s, _, p) = setup();
    for i in 1..=9 {
        s.save_entry(entry(&p, &format!("2026-12-0{i}"), 20, 10001, i % 3 != 0)).unwrap();
    }
    let r = s.report(&Filter { from: Some("2026-12-02".into()), to: Some("2026-12-08".into()), ..Default::default() }).unwrap();
    assert_eq!(r.entries.len(), 7);
    assert_eq!(r.total.amount_cents, r.entries.iter().map(|e| e.amount_cents).sum::<i64>());
    assert_eq!(r.total.amount_cents, 5 * 3334);
    assert_eq!(r.total.nonbillable_minutes, 40);
    let mut e = entry(&p, "2026-12-10", 90, 8500, true);
    e.work = "=HYPERLINK(\"x\"), a".into();
    s.save_entry(e).unwrap();
    let text = csv(&s.report(&Filter::default()).unwrap());
    assert!(text.contains("\"'=HYPERLINK(\"\"x\"\"), a\",90,1.50,85.00,127.50,Unbilled,\"\",\"\",\"\""), "{text}");
}

#[test]
fn backup_restore_round_trip() {
    let (d, mut s, set, p) = setup();
    let e = s.save_entry(entry(&p, "2026-12-21", 190, 8500, true)).unwrap();
    let before = (s.entries().unwrap(), s.projects().unwrap());
    let o = s.backup(&set, "manual").unwrap();
    assert_eq!(o.second_error, None);
    assert!(d.path().join("drive").join(&o.file).exists());
    s.delete_entry(&e.id).unwrap();
    s.save_entry(entry(&p, "2026-12-22", 5, 1, true)).unwrap();
    let changed = s.entries().unwrap();
    let safety = s.restore(&set, &set.local_dir.join(&o.file)).unwrap();
    assert_eq!((s.entries().unwrap(), s.projects().unwrap()), before);
    // the restore itself can be undone
    s.restore(&set, &set.local_dir.join(&safety.file)).unwrap();
    assert_eq!(s.entries().unwrap(), changed);
    drop(s);
    Store::open(&d.path().join("records.db")).unwrap();
}

#[test]
fn missing_drive_warns_but_local_backup_works() {
    let (_d, s, mut set, _) = setup();
    set.second_dir = Some("/no/such/drive".into());
    let o = s.backup(&set, "auto").unwrap();
    assert!(o.second_error.unwrap().contains("not found"));
    assert_eq!(list(&set).len(), 1);
}

#[test]
fn damaged_backup_refused_and_records_untouched() {
    let (_d, mut s, set, p) = setup();
    for i in 0..200 {
        s.save_entry(entry(&p, "2026-12-21", 10 + i, 8500, true)).unwrap();
    }
    let o = s.backup(&set, "manual").unwrap();
    let f = set.local_dir.join(&o.file);
    let good = fs::read(&f).unwrap();
    let mut b = good.clone();
    for x in &mut b[8192..14000] {
        *x = 0x5a;
    }
    fs::write(&f, &b).unwrap();
    let before = s.entries().unwrap();
    assert!(s.restore(&set, &f).is_err());
    fs::write(&f, &good[..good.len() / 2]).unwrap();
    assert!(s.restore(&set, &f).is_err());
    fs::write(&f, b"hello").unwrap();
    assert!(s.restore(&set, &f).is_err());
    assert_eq!(s.entries().unwrap(), before);
}

#[test]
fn damaged_records_are_kept_and_recovered() {
    let (d, mut s, set, p) = setup();
    s.save_entry(entry(&p, "2026-12-21", 190, 8500, true)).unwrap();
    let before = s.entries().unwrap();
    let o = s.backup(&set, "auto").unwrap();
    drop(s);
    let live = d.path().join("records.db");
    fs::write(&live, vec![7u8; 9000]).unwrap();
    assert!(Store::open(&live).is_err());
    assert_eq!(fs::read(&live).unwrap(), vec![7u8; 9000], "damaged file must not be replaced");
    let s = recover(&live, &set.local_dir.join(&o.file)).unwrap();
    assert_eq!(s.entries().unwrap(), before);
    assert!(fs::read_dir(d.path()).unwrap().flatten().any(|f| f.file_name().to_string_lossy().contains(".damaged-")));
}

#[test]
fn thinning_keeps_manual_daily_and_monthly() {
    let (_d, s, set, _) = setup();
    fs::create_dir_all(&set.local_dir).unwrap();
    let day0 = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    for i in 0..200 {
        for t in ["090000", "170000"] {
            fs::write(set.local_dir.join(format!("BillableFlow-{}-{t}-auto.bfbackup", day0 + chrono::Duration::days(i))), "x").unwrap();
        }
    }
    fs::write(set.local_dir.join("BillableFlow-2026-01-05-120000-manual.bfbackup"), "x").unwrap();
    fs::write(set.local_dir.join("her own file.txt"), "x").unwrap();
    s.backup(&set, "auto").unwrap();
    let l = list(&set);
    assert!(l.iter().any(|f| f.kind == "manual"));
    assert!(set.local_dir.join("her own file.txt").exists());
    assert!(l.iter().any(|f| f.name.starts_with("BillableFlow-2026-01-31-170000")));
    assert!(!l.iter().any(|f| f.name.starts_with("BillableFlow-2026-01-30")));
    assert!((60..=70).contains(&l.len()), "{}", l.len());
}

#[test]
fn restoring_a_running_timer_pauses_it() {
    let (_d, mut s, set, p) = setup();
    s.timer_start(job(&p, "CAD", 8500, true), T0, T0).unwrap();
    s.timer_heartbeat(T0 + 4 * MIN).unwrap();
    let o = s.backup(&set, "manual").unwrap();
    assert!(s.restore(&set, &set.local_dir.join(&o.file)).is_err(), "refuse while timing");
    s.timer_discard().unwrap();
    s.restore(&set, &set.local_dir.join(&o.file)).unwrap();
    let t = s.timer(T0 + 9999 * MIN).unwrap().unwrap();
    assert_eq!((t.running, t.elapsed_ms, t.gap), (false, 4 * MIN, None));
}

#[test]
fn imports_html_backup_once() {
    let (_d, mut s, _, _) = setup();
    let json = r#"{"app":"BillableFlow","version":1,"projects":[
      {"id":"proj-1","name":"E-Commerce Redesign","client":"Northstar Retail","rate":145,"budgetHours":40},
      {"id":"proj-9","name":"Plan \"A\"","client":"Builder","rate":85.5,"budgetHours":null}],
     "entries":[{"id":"ent-1","date":"2026-12-22","projectId":"proj-1","task":"Checkout flow UX wireframes & responsive prototype","minutes":210,"billable":true},
      {"id":"ent-a","date":"2026-12-20","projectId":"proj-9","task":"Slab","minutes":95,"billable":true},
      {"id":"ent-b","date":"2026-12-19","projectId":"gone","task":"Old","minutes":30,"billable":true}]}"#;
    let plan = s.import_html(json.as_bytes(), false).unwrap();
    assert_eq!(s.entries().unwrap().len(), 0, "preview changes nothing");
    assert_eq!((plan.entries, plan.projects, plan.samples, plan.no_rate, plan.amount_cents), (2, 2, 1, 1, 13538));
    assert_eq!(s.import_html(json.as_bytes(), true).unwrap(), plan);
    assert_eq!(s.summary().unwrap().unbilled_cents, 13538);
    let again = s.import_html(json.as_bytes(), true).unwrap();
    assert_eq!((again.entries, again.already, again.projects), (0, 2, 0));
    assert!(s.import_html(b"{\"app\":\"x\"}", true).is_err());
}

#[test]
fn updates_are_found_and_checked() {
    use billableflow_core::update::{check, find};
    let d = TempDir::new().unwrap();
    let mut good = b"MZ....".to_vec();
    good.extend("BillableFlow Setup".encode_utf16().flat_map(u16::to_le_bytes));
    for n in ["BillableFlow-Setup-0.9.0.exe", "BillableFlow-Setup-1.0.0.exe", "BillableFlow-Setup-1.2.0.exe", "BillableFlow-Setup-1.10.0 (1).exe", "other.exe", "BillableFlow-Setup-9.exe"] {
        fs::write(d.path().join(n), &good).unwrap();
    }
    assert_eq!(find(d.path(), "1.0.0").unwrap().version, "1.10.0");
    assert!(find(d.path(), "1.10.0").is_none());
    assert!(find(&d.path().join("none"), "1.0.0").is_none());
    assert!(check(&d.path().join("BillableFlow-Setup-1.2.0.exe"), "1.0.0").is_ok());
    assert!(check(&d.path().join("BillableFlow-Setup-0.9.0.exe"), "1.0.0").is_err());
    assert!(check(&d.path().join("other.exe"), "1.0.0").is_err());
    fs::write(d.path().join("BillableFlow-Setup-1.2.0.exe"), "MZ cut off").unwrap();
    assert!(check(&d.path().join("BillableFlow-Setup-1.2.0.exe"), "1.0.0").is_err());
}

/// tests/offer.json was made by sign-update.sh from a test key and the 12 bytes "MZ test file".
#[test]
fn online_updates_must_be_genuine() {
    use billableflow_core::online::{Offer, KEY};
    let json = include_str!("offer.json");
    let key = include_str!("offer.key").trim();
    let o = Offer::read(json.as_bytes(), key, "1.2.3").unwrap().unwrap();
    assert_eq!((o.version.as_str(), o.size), ("9.0.0", 12));
    o.matches(b"MZ test file").unwrap();
    assert!(o.matches(b"MZ test filE").is_err());
    assert!(o.matches(b"MZ test fil").is_err());
    // not newer
    assert!(Offer::read(json.as_bytes(), key, "9.0.0").unwrap().is_none());
    assert!(Offer::read(json.as_bytes(), key, "10.0.0").unwrap().is_none());
    // signed by someone else, changed after signing, or not an offer at all
    assert!(Offer::read(json.as_bytes(), KEY, "1.2.3").is_err());
    for (a, b) in [("9.0.0", "9.0.1"), ("example.com", "example.org"), (": 12", ": 13"), (&o.sha256[..8], "00000000"), ("Better", "Worse"), (&o.signature[..4], "zz\u{e9}")] {
        assert!(json.contains(a));
        assert!(Offer::read(json.replacen(a, b, 1).as_bytes(), key, "1.2.3").is_err(), "{a}");
    }
    assert!(Offer::read(b"<html>404</html>", key, "1.2.3").is_err());
}

const HEAD: &str = "Date,Project,Client,Task Description,Hours,Status,Hourly Rate ($),Billable Amount ($)\n";

/// tests/original-export.csv and .json hold the same records: the CSV was made by
/// the original HTML's own Export CSV button, in a browser.
#[test]
fn imports_the_original_csv() {
    let csv = include_bytes!("original-export.csv");
    let json = include_bytes!("original-export.json");
    let (_d, mut s, _, _) = setup();
    let plan = s.import_html(csv, true).unwrap();
    let from_csv = s.entries().unwrap();
    assert_eq!((plan.samples, plan.already, plan.no_rate), (8, 0, 1));
    assert_eq!(s.projects().unwrap().iter().filter(|p| p.client == "Northstar Retail").count(), 0);
    // again, and as the other kind of file: nothing is added twice
    let again = s.import_html(csv, true).unwrap();
    assert_eq!((again.entries, again.projects, again.already), (0, 0, plan.entries));
    let other = s.import_html(json, false).unwrap();
    assert_eq!((other.entries, other.already), (0, plan.entries));
    // both kinds of file give the same records
    let (_d2, mut t, _, _) = setup();
    t.import_html(json, true).unwrap();
    assert_eq!(t.import_html(csv, false).unwrap().entries, 0);
    let facts = |v: Vec<Entry>| {
        let mut v: Vec<_> = v.into_iter().map(|e| (e.date, e.client, e.project, e.work, e.minutes, e.rate_cents, e.billable, e.amount_cents)).collect();
        v.sort();
        v
    };
    assert_eq!(facts(from_csv), facts(t.entries().unwrap()));
}

#[test]
fn every_minute_survives_the_csv() {
    let (_d, mut s, _, _) = setup();
    let mut text = HEAD.to_string();
    for m in 1..=1500 {
        text += &format!("2026-12-01,\"P\",\"C\",\"t{m}\",{:.2},Billable,85.00,0\n", m as f64 / 60.0);
    }
    s.import_html(text.as_bytes(), true).unwrap();
    assert!(s.entries().unwrap().iter().all(|e| e.work == format!("t{}", e.minutes)));
    assert_eq!(s.entries().unwrap().len(), 1500);
}

#[test]
fn csv_saved_by_excel_and_bad_csv() {
    let (_d, mut s, _, _) = setup();
    // US dates, trimmed zeros, old encoding, and two identical entries that are both real
    let mut b = HEAD.replace('\n', "\r\n").into_bytes();
    for _ in 0..2 {
        b.extend(b"12/5/2026,Caf\xe9 slab,\"Smith, Jo\",Plan,1.5,Billable,85,127.5\r\n");
    }
    let p = s.import_html(&b, true).unwrap();
    assert_eq!((p.entries, p.projects, p.amount_cents), (2, 1, 25500));
    let e = &s.entries().unwrap()[0];
    assert_eq!((e.date.as_str(), e.project.as_str(), e.client.as_str()), ("2026-12-05", "Caf\u{e9} slab", "Smith, Jo"));
    let before = s.entries().unwrap();
    for bad in ["x,P,C,t,1,Billable,85,85", "12/5/26,P,C,t,1,Billable,85,85", "2026-12-05,P,C,t,abc,Billable,85,85", "2026-12-05,P,C,t,1,Maybe,85,85", "2026-12-05,P,C"] {
        assert!(s.import_html(format!("{HEAD}2026-12-01,P,C,ok,1,Billable,85,85\n{bad}\n").as_bytes(), true).is_err(), "{bad}");
    }
    assert!(s.import_html(b"Date,Client\n1,2\n", true).is_err());
    assert_eq!(s.entries().unwrap(), before);
}

/// tests/records-v1.db was written by version 1.0.1.
#[test]
fn version_1_records_upgrade_unchanged() {
    let d = TempDir::new().unwrap();
    let live = d.path().join("records.db");
    fs::copy("tests/records-v1.db", &live).unwrap();
    let raw = |p: &std::path::Path| -> Vec<(String, String, i64, i64, bool, Option<String>, Option<String>)> {
        let c = rusqlite::Connection::open(p).unwrap();
        let mut q = c.prepare("SELECT id, work, minutes, rate_cents, billable, billed_at, deleted_at FROM entries ORDER BY id").unwrap();
        let v = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))).unwrap();
        v.map(|r| r.unwrap()).collect()
    };
    let old = raw(&live);
    assert!(old.len() > 5);
    let s = Store::open(&live).unwrap();
    assert_eq!(s.work_types().unwrap().len(), 5);
    assert!(s.work_types().unwrap().iter().all(|t| t.rate_cents.is_none()));
    assert!(s.entries().unwrap().iter().all(|e| e.work_type.is_empty() && e.revision.is_empty()));
    let sum = s.summary().unwrap();
    drop(s);
    assert_eq!(raw(&live), old);
    let kept = d.path().join("records.before-v3.db");
    assert_eq!(fs::read(&kept).unwrap(), fs::read("tests/records-v1.db").unwrap());
    // opening again does not upgrade twice
    assert_eq!(Store::open(&live).unwrap().summary().unwrap(), sum);
}

/// tests/records-v2.db was written by version 1.1.0.
#[test]
fn version_2_records_upgrade_unchanged() {
    let d = TempDir::new().unwrap();
    let live = d.path().join("records.db");
    fs::copy("tests/records-v2.db", &live).unwrap();
    let old = preview(&live).unwrap();
    assert_eq!((old.entries, old.minutes, old.unbilled_cents), (3, 275, 3958));
    let mut s = Store::open(&live).unwrap();
    assert_eq!(s.summary().unwrap(), old);
    assert_eq!(fs::read(d.path().join("records.before-v3.db")).unwrap(), fs::read("tests/records-v2.db").unwrap());
    let all = s.entries().unwrap();
    assert!(all.iter().all(|e| e.flat_cents.is_none() && !e.no_charge));
    assert_eq!(all.iter().filter(|e| e.billed_at.is_some()).count(), 1);
    assert!(all.iter().any(|e| (e.revision.as_str(), e.requested_by.as_str()) == ("Rev 1", "Sam Ortiz")));
    assert_eq!(s.work_types().unwrap()[0].rate_cents, Some(9500));
    let t = s.timer(0).unwrap().unwrap();
    assert_eq!((t.job.work.as_str(), t.elapsed_ms, t.job.flat_cents), ("Pier notes", 60_000, None));
    s.timer_stop(0).unwrap();
}

#[test]
fn flat_prices_and_work_with_no_charge() {
    let (d, mut s, set, p) = setup();
    let flat = |m, f| Entry { flat_cents: Some(f), ..entry(&p, "2026-12-21", m, 0, true) };
    let e = s.save_entry(flat(60, 25_000)).unwrap();
    assert_eq!(e.amount_cents, 25_000);
    // the price does not follow the time
    assert_eq!(s.save_entry(Entry { minutes: 600, ..e.clone() }).unwrap().amount_cents, 25_000);
    s.save_entry(entry(&p, "2026-12-21", 60, 8500, true)).unwrap();
    assert!(s.save_entry(flat(60, -1)).is_err());
    assert!(s.save_entry(flat(60, 100_000_001)).is_err());
    // saving with no charge is allowed, and can be marked as right
    let free = s.save_entry(entry(&p, "2026-12-21", 30, 8500, false)).unwrap();
    let empty = s.save_entry(flat(30, 0)).unwrap();
    assert_eq!((free.amount_cents, empty.amount_cents, free.no_charge), (0, 0, false));
    let free = s.save_entry(Entry { no_charge: true, ..free }).unwrap();
    assert!(free.no_charge);
    // a charge added later clears the mark, and non-billable work keeps no price
    assert!(!s.save_entry(Entry { billable: true, ..free }).unwrap().no_charge);
    assert_eq!(s.save_entry(Entry { billable: false, ..flat(5, 900) }).unwrap().flat_cents, None);
    let r = s.report(&Filter::default()).unwrap();
    assert_eq!(r.total.amount_cents, 25_000 + 8500 + 4250);
    assert_eq!(s.summary().unwrap().unbilled_cents, r.total.amount_cents);
    let text = csv(&r);
    assert!(text.contains(",10.00,,250.00,Unbilled,") && text.contains(",Flat\r\n") && text.contains(",Hourly\r\n"));
    // through a backup and back
    let o = s.backup(&set, "manual").unwrap();
    let want = s.entries().unwrap();
    s.delete_entry(&e.id).unwrap();
    s.restore(&set, &d.path().join("backups").join(&o.file)).unwrap();
    assert_eq!(s.entries().unwrap(), want);
    // and from the timer
    s.timer_start(Job { flat_cents: Some(40_000), ..job(&p, "Measure", 0, true) }, T0, T0).unwrap();
    s.timer_edit(Job { flat_cents: Some(45_000), ..job(&p, "Measure", 0, true) }).unwrap();
    s.timer_pause(T0 + MIN).unwrap();
    s.timer_resume(T0 + MIN).unwrap();
    assert_eq!(s.timer_stop(T0 + 3 * MIN).unwrap().amount_cents, 45_000);
}

#[test]
fn version_1_backup_restores_into_this_version() {
    let (d, mut s, set, _) = setup();
    let old = d.path().join("BillableFlow-2026-12-22-100000-manual.bfbackup");
    fs::copy("tests/records-v1.db", &old).unwrap();
    let want = preview(&old).unwrap();
    s.restore(&set, &old).unwrap();
    assert_eq!(s.summary().unwrap(), want);
    assert_eq!(s.work_types().unwrap().len(), 5);
    let p = s.projects().unwrap()[0].clone();
    s.save_entry(Entry { revision: "Rev 1".into(), ..entry(&p, "2026-12-22", 5, 100, true) }).unwrap();
    // and a damaged live file can start again from the old backup
    drop(s);
    let live = d.path().join("records.db");
    fs::write(&live, "junk").unwrap();
    assert_eq!(recover(&live, &old).unwrap().summary().unwrap(), want);
}

#[test]
fn work_types_and_revisions() {
    let (_d, mut s, _, p) = setup();
    let t = |n: &str, r| WorkType { name: n.into(), rate_cents: r };
    s.save_work_types(&[t("Redlines", Some(9500)), t(" Rush ", None)]).unwrap();
    assert_eq!(s.work_types().unwrap()[1].name, "Rush");
    assert!(s.save_work_types(&[t("Rush", None), t("rush", None)]).is_err());
    assert!(s.save_work_types(&[t("", None)]).is_err());
    assert_eq!(s.work_types().unwrap().len(), 2);
    for (rev, kind, by, m) in [("Rev 10", "Redlines", "Sam", 10), ("Rev 2", "Redlines", "Sam", 20), ("Original", "Drafting", "nobody", 60), ("", "", "", 5), ("Rev 2", "Rush", "Jo", 30)] {
        s.save_entry(Entry { revision: rev.into(), work_type: kind.into(), requested_by: by.into(), ..entry(&p, "2026-12-21", m, 6000, true) }).unwrap();
    }
    assert!(s.entries().unwrap().iter().all(|e| e.requested_by != "nobody"), "only revisions have a requester");
    let r = s.report(&Filter::default()).unwrap();
    let got: Vec<_> = r.revisions.iter().map(|l| (l.label.as_str(), l.billable_minutes)).collect();
    assert_eq!(got, [("Original", 60), ("Rev 2", 50), ("Rev 10", 10), ("", 5)]);
    let got: Vec<_> = r.work_types.iter().map(|l| (l.label.as_str(), l.billable_minutes)).collect();
    assert_eq!(got, [("Drafting", 60), ("Redlines", 30), ("Rush", 30), ("", 5)]);
    for lines in [&r.projects, &r.revisions, &r.work_types] {
        assert_eq!(lines.iter().map(|l| l.amount_cents).sum::<i64>(), r.total.amount_cents);
    }
    assert!(csv(&r).contains("Unbilled,\"Rush\",\"Rev 2\",\"Jo\""));
}

#[test]
fn timer_carries_revision_and_can_start_earlier() {
    let (_d, mut s, _, p) = setup();
    let j = Job { work_type: "Redlines".into(), revision: "Rev 2".into(), requested_by: "Sam".into(), ..job(&p, "Fix piers", 9500, true) };
    assert!(s.timer_start(j.clone(), T0 + 1, T0).is_err());
    assert!(s.timer_start(j.clone(), T0 - 13 * 60 * MIN, T0).is_err());
    s.timer_start(j, T0 - 20 * MIN, T0).unwrap();
    assert!(s.timer(T0).unwrap().unwrap().gap.is_none());
    let e = s.timer_stop(T0 + 2 * MIN).unwrap();
    assert_eq!((e.minutes, e.work_type.as_str(), e.revision.as_str(), e.requested_by.as_str()), (22, "Redlines", "Rev 2", "Sam"));
}

#[test]
fn knows_cad_programs() {
    for (exe, name) in [("acad.exe", "AutoCAD"), ("ACADLT.EXE", "AutoCAD LT"), ("Chief Architect Premier X16.exe", "Chief Architect"), ("Revit.exe", "Revit"), ("DraftSight.exe", "DraftSight")] {
        assert_eq!(cad_name(exe, &[]).as_deref(), Some(name));
    }
    assert_eq!(cad_name("notepad.exe", &[]), None);
    assert_eq!(cad_name("MyCad.exe", &["mycad.exe".into()]).as_deref(), Some("MyCad"));
}

#[test]
fn reminds_after_two_minutes_of_cad_without_a_timer() {
    let mut w = Watch::default();
    let step = 15_000;
    let run = |w: &mut Watch, from: i64, n: i64, using: bool, timing: bool| (0..n).find_map(|i| w.tick(from + i * step, using.then_some("AutoCAD"), timing));
    assert!(run(&mut w, T0, 8, true, false).is_none(), "not before two minutes");
    let r = run(&mut w, T0 + 8 * step, 2, true, false).unwrap();
    assert_eq!((r.program.as_str(), r.since), ("AutoCAD", T0));
    // no second reminder while the first is unanswered, nor for 30 minutes after "Not now"
    assert!(run(&mut w, T0 + 10 * step, 40, true, false).is_none());
    let t = T0 + 50 * step;
    w.snooze(t + 30 * MIN);
    assert!(run(&mut w, t, 119, true, false).is_none());
    assert!(run(&mut w, t + 120 * step, 3, true, false).is_some());
    // using the timer ends "Ask in 30 minutes", but not "Do not ask again today"
    let t = t + 200 * step;
    w.snooze(t + 30 * MIN);
    assert_eq!(w.status(t).quiet_until, Some(t + 30 * MIN));
    run(&mut w, t, 2, true, true);
    assert_eq!(w.status(t).quiet_until, None);
    assert!(run(&mut w, t + 2 * step, 10, true, false).is_some());
    let t = t + 20 * step;
    w.quiet(t + 300 * MIN);
    run(&mut w, t, 2, true, true);
    assert!(run(&mut w, t + 2 * step, 500, true, false).is_none());
    assert_eq!(w.status(t).seen.unwrap().0, "AutoCAD");
    w.wake();
    assert!(run(&mut w, t + 502 * step, 2, true, false).is_some());
    // left unanswered over a break, it asks again with the new start time
    let back = t + 504 * step + 60 * MIN;
    assert_eq!(run(&mut w, back, 20, true, false).unwrap().since, back);
    // never while timing, and time before the timer stopped is not offered again
    let mut w = Watch::default();
    assert!(run(&mut w, T0, 100, true, true).is_none());
    let r = run(&mut w, T0 + 100 * step, 20, true, false).unwrap();
    assert_eq!(r.since, T0 + 100 * step);
    // CAD open but not being used
    let mut w = Watch::default();
    assert!(run(&mut w, T0, 500, false, false).is_none());
    // a long break starts the count again
    let mut w = Watch::default();
    run(&mut w, T0, 5, true, false);
    let later = T0 + 60 * MIN;
    assert_eq!(run(&mut w, later, 20, true, false).unwrap().since, later);
}
