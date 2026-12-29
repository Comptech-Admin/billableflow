//! Decides when to remind her that she is drawing with no timer running.
use serde::Serialize;

/// Drawing this long with no timer brings up the reminder.
pub const REMIND_AFTER_MS: i64 = 2 * 60 * 1000;
/// Away from CAD this long, and the count starts again.
const BREAK_MS: i64 = 15 * 60 * 1000;

const KNOWN: [(&str, &str); 24] = [
    ("acad", "AutoCAD"),
    ("acadlt", "AutoCAD LT"),
    ("revit", "Revit"),
    ("sketchup", "SketchUp"),
    ("layout", "SketchUp LayOut"),
    ("softplan", "SoftPlan"),
    ("draftsight", "DraftSight"),
    ("bricscad", "BricsCAD"),
    ("zwcad", "ZWCAD"),
    ("gcad", "GstarCAD"),
    ("progecad", "progeCAD"),
    ("icad", "IntelliCAD"),
    ("ncad", "nanoCAD"),
    ("corelcad", "CorelCAD"),
    ("archicad", "Archicad"),
    ("vectorworks", "Vectorworks"),
    ("microstation", "MicroStation"),
    ("ustation", "MicroStation"),
    ("sldworks", "SOLIDWORKS"),
    ("inventor", "Inventor"),
    ("librecad", "LibreCAD"),
    ("qcad", "QCAD"),
    ("freecad", "FreeCAD"),
    ("turbocad", "TurboCAD"),
];

/// A readable name if this program file is CAD, either known or added by her.
pub fn cad_name(exe: &str, added: &[String]) -> Option<String> {
    let lower = exe.to_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    if let Some((_, name)) = KNOWN.iter().find(|(k, _)| *k == stem) {
        return Some(name.to_string());
    }
    if stem.starts_with("chief architect") {
        return Some("Chief Architect".into());
    }
    added.iter().any(|a| a.to_lowercase() == lower).then(|| exe[..stem.len()].to_string())
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Reminder {
    pub program: String,
    /// When she began drawing without a timer.
    pub since: i64,
}

#[derive(Default)]
pub struct Watch {
    since: Option<i64>,
    last_used: i64,
    used_ms: i64,
    asked: bool,
    /// "Ask in 30 minutes". Using the timer ends this early.
    later: i64,
    /// "Do not ask again today". Only she ends this early.
    today: i64,
    /// The CAD program last seen in use, and when.
    seen: Option<(String, i64)>,
}

/// What Settings shows, so she can tell why no reminder is coming.
#[derive(Debug, PartialEq, Serialize)]
pub struct Status {
    pub quiet_until: Option<i64>,
    pub seen: Option<(String, i64)>,
}

impl Watch {
    /// Call every few seconds. `using` names the CAD program she is working in right now.
    pub fn tick(&mut self, now: i64, using: Option<&str>, timing: bool) -> Option<Reminder> {
        self.tick_after(now, using, timing, REMIND_AFTER_MS)
    }

    pub fn tick_after(&mut self, now: i64, using: Option<&str>, timing: bool, after: i64) -> Option<Reminder> {
        if let Some(program) = using {
            self.seen = Some((program.into(), now));
        }
        if timing {
            *self = Watch { today: self.today, seen: self.seen.take(), ..Default::default() };
            return None;
        }
        if self.since.is_some() && now - self.last_used > BREAK_MS {
            self.since = None;
            self.used_ms = 0;
            self.asked = false;
        }
        let program = using?;
        if self.since.is_some() {
            // Time spent in another program between looks at CAD does not count.
            self.used_ms += (now - self.last_used).clamp(0, 30_000);
        } else {
            self.since = Some(now);
        }
        self.last_used = now;
        if self.asked || self.used_ms < after || now < self.later.max(self.today) {
            return None;
        }
        self.asked = true;
        self.since.map(|since| Reminder { program: program.into(), since })
    }

    /// Stay quiet until then, and ask again if she is still drawing.
    pub fn snooze(&mut self, until: i64) {
        self.later = until;
        self.asked = false;
    }

    /// Stay quiet until then, even if she uses the timer in between.
    pub fn quiet(&mut self, until: i64) {
        self.today = until;
        self.asked = false;
    }

    /// Forget both, and ask as usual.
    pub fn wake(&mut self) {
        self.later = 0;
        self.today = 0;
    }

    pub fn status(&self, now: i64) -> Status {
        Status { quiet_until: Some(self.later.max(self.today)).filter(|t| *t > now), seen: self.seen.clone() }
    }
}
