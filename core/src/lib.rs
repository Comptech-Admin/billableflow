//! Records, timer, billing math and backups for BillableFlow.
//! Money is whole cents and time is whole minutes everywhere in storage.

pub mod backup;
pub mod cad;
pub mod import;
pub mod online;
pub mod report;
pub mod store;
pub mod timer;
pub mod update;

#[derive(Debug)]
pub struct Error(pub String);
pub type Result<T> = std::result::Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error(format!("The records file reported a problem: {e}"))
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(format!("File problem: {e}"))
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error(format!("Could not read that file: {e}"))
    }
}
pub fn fail<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error(msg.into()))
}

/// The one rounding rule: each entry is rounded to the nearest cent, half up.
/// Totals are always sums of these rounded amounts.
pub fn amount_cents(minutes: i64, rate_cents: i64) -> i64 {
    (minutes * rate_cents + 30) / 60
}
