//! A cheap fingerprint of the repository's files, recomputed in the background, so an edit to the
//! code changes the version the page polls.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use crate::lint;
use crate::views::EMPTY_CONTRACT;

use super::disk;
use super::token::fnv;

/// How often the fingerprint is recomputed.
const EVERY: Duration = Duration::from_secs(2);

/// The latest fingerprint, kept current by a background thread until the process ends.
#[derive(Debug, Clone)]
pub struct Stamp(Arc<AtomicU64>);

impl Stamp {
    /// Starts the thread. The value is 0 until its first pass is done.
    pub fn start(root: PathBuf, contract: PathBuf) -> Self {
        let value = Arc::new(AtomicU64::new(0));
        let shared = Arc::clone(&value);
        thread::spawn(move || {
            loop {
                if let Some(now) = measure(&root, &contract) {
                    shared.store(now, Ordering::Relaxed);
                }
                thread::sleep(EVERY);
            }
        });
        Self(value)
    }

    /// The fingerprint as of the last pass.
    pub fn get(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

/// The fingerprint of the files a lint of `root` reads: how many there are and when the newest was
/// written, with the contract's own size and time. `None` when the walk fails, so the last good
/// value stays.
fn measure(root: &Path, contract: &Path) -> Option<u64> {
    let path = root.join(contract);
    // why: the walk's rules come from the contract, so the file on disk decides which files count.
    let text = disk::read(&path)
        .ok()?
        .unwrap_or_else(|| EMPTY_CONTRACT.to_owned());
    let parsed = lint::parse_contract(&text, contract).ok()?;
    let found = lint::scan_ownership(root, contract, &parsed).ok()?;
    let files: BTreeSet<&PathBuf> = found
        .owners
        .keys()
        .chain(&found.unmapped)
        .chain(found.asset_owners.keys())
        .chain(&found.asset_unmapped)
        .chain(found.excluded.values().flatten())
        .chain(found.unread.values().flatten())
        .chain(&found.folded)
        .collect();
    let newest = files
        .iter()
        .filter_map(|file| modified(&root.join(file)))
        .chain(modified(&path))
        .max()
        .unwrap_or_default();
    let contract_size = fs::metadata(&path).map_or(0, |meta| meta.len());
    let count = u64::try_from(files.len()).unwrap_or(u64::MAX);
    Some(fnv(&[
        &count.to_le_bytes(),
        &newest.to_le_bytes(),
        &contract_size.to_le_bytes(),
    ]))
}

/// When `file` was last written, in nanoseconds since the epoch.
fn modified(file: &Path) -> Option<u128> {
    let time = fs::metadata(file).ok()?.modified().ok()?;
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_nanos())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fingerprint_moves_when_a_file_is_added() {
        let dir = std::env::temp_dir().join(format!("driftwall-stamp-{}", std::process::id()));
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(
            dir.join("architecture.mmd"),
            "flowchart LR\n  a\n  %% map a: src/\n",
        )
        .unwrap();
        fs::write(dir.join("src/a.rs"), "").unwrap();
        let contract = Path::new("architecture.mmd");
        let before = measure(&dir, contract).unwrap();
        assert_eq!(measure(&dir, contract), Some(before));
        fs::write(dir.join("src/b.rs"), "").unwrap();
        assert_ne!(measure(&dir, contract), Some(before));
        fs::remove_dir_all(&dir).unwrap();
    }
}
