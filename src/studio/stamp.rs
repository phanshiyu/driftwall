//! A cheap fingerprint of the repository's files, recomputed in the background, so an edit to the
//! code changes the version the page polls.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use crate::lint;
use crate::views::EMPTY_CONTRACT;

use super::disk;
use super::token::fnv;

/// How long [`Stamp::settle`] waits at most, in polls of [`SETTLE_POLL`].
const SETTLE_POLLS: u32 = 400;
const SETTLE_POLL: Duration = Duration::from_millis(5);

/// How often the fingerprint is recomputed.
const EVERY: Duration = Duration::from_secs(2);

/// The latest fingerprint, kept current by a background thread until the process ends.
#[derive(Debug, Clone)]
pub struct Stamp {
    value: Arc<AtomicU64>,
    // why: a pass holds it from reading the contract to storing, so a caller that measures after a write cannot be overwritten by a pass that read the old text.
    pass: Arc<Mutex<()>>,
    root: PathBuf,
    contract: PathBuf,
}

impl Stamp {
    /// Starts the thread. The value is 0 until its first pass is done.
    pub fn start(root: PathBuf, contract: PathBuf) -> Self {
        let stamp = Self {
            value: Arc::new(AtomicU64::new(0)),
            pass: Arc::new(Mutex::new(())),
            root,
            contract,
        };
        let background = stamp.clone();
        thread::spawn(move || {
            loop {
                background.remeasure();
                thread::sleep(EVERY);
            }
        });
        stamp
    }

    /// Measures now and keeps the result.
    pub fn remeasure(&self) {
        let _pass = self.pass.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(now) = measure(&self.root, &self.contract) {
            self.value.store(now, Ordering::Relaxed);
        }
    }

    /// Waits, for a little, until the first pass has a value.
    pub fn settle(&self) {
        for _ in 0..SETTLE_POLLS {
            if self.get() != 0 {
                return;
            }
            thread::sleep(SETTLE_POLL);
        }
    }

    /// The fingerprint as of the last pass.
    pub fn get(&self) -> u64 {
        self.value.load(Ordering::Relaxed)
    }
}

/// The fingerprint of the files a lint of `root` reads: how many there are and when the newest was
/// written. The contract's own text is not in it: the version hashes that. `None` when the walk fails, so the last good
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
        .max()
        .unwrap_or_default();
    let count = u64::try_from(files.len()).unwrap_or(u64::MAX);
    Some(fnv(&[&count.to_le_bytes(), &newest.to_le_bytes()]))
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
