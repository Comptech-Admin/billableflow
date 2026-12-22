//! Updates arrive as a newer BillableFlow-Setup file, picked by hand or left in a folder.
use crate::{fail, Result};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub type Version = (u32, u32, u32);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Update {
    pub version: String,
    pub path: PathBuf,
}

pub fn parse(v: &str) -> Option<Version> {
    let mut p = v.split('.').map(|x| x.parse().ok());
    let v = (p.next()??, p.next()??, p.next()??);
    p.next().is_none().then_some(v)
}

/// Browsers rename repeat downloads to "... (1).exe", so that ending is allowed.
fn version_in_name(path: &Path) -> Option<(Version, String)> {
    let name = path.file_name()?.to_str()?;
    let v = name.strip_prefix("BillableFlow-Setup-")?.strip_suffix(".exe")?;
    let v = v.split(" (").next()?;
    Some((parse(v)?, v.to_string()))
}

/// The newest setup file in the folder that is newer than the running program.
pub fn find(dir: &Path, current: &str) -> Option<Update> {
    let now = parse(current)?;
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|f| version_in_name(&f.path()).map(|(v, version)| (v, Update { version, path: f.path() })))
        .filter(|(v, _)| *v > now)
        .max_by_key(|(v, _)| *v)
        .map(|(_, u)| u)
}

/// Catches a wrong, half-downloaded or older file. It does not prove who made the file.
pub fn check(path: &Path, current: &str) -> Result<Update> {
    let Some((v, version)) = version_in_name(path) else {
        return fail("That is not a BillableFlow update. Its name should look like BillableFlow-Setup-1.1.0.exe.");
    };
    if parse(current).is_some_and(|now| v < now) {
        return fail(format!("Version {version} is older than the one installed ({current})."));
    }
    let bytes = fs::read(path)?;
    let mark: Vec<u8> = "BillableFlow Setup".encode_utf16().flat_map(u16::to_le_bytes).collect();
    if !bytes.starts_with(b"MZ") || !bytes.windows(mark.len()).any(|w| w == mark) {
        return fail("That update file is damaged or incomplete. Copy it again.");
    }
    Ok(Update { version, path: path.to_owned() })
}
