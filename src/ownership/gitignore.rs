//! Whether git ignores a path, by the repository's `.gitignore` files alone.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ignore::gitignore::{Gitignore, GitignoreBuilder};

/// The name of the file git reads its ignore patterns from.
const GITIGNORE_FILE: &str = ".gitignore";

/// The `.gitignore` files of a repository, read once each as they are asked about.
///
/// Like the walk, it consults only the `.gitignore` files below the root: not the global git
/// config, not `.git/info/exclude`, not parent directories of the root, and not `.driftwallignore`.
/// So the answer depends on the files of the repository, never on the machine, and never on
/// whether the ignored path exists.
pub struct GitIgnores {
    root: PathBuf,
    files: BTreeMap<PathBuf, Gitignore>,
}

impl GitIgnores {
    /// The ignore files of the repository at `root`.
    #[must_use]
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            files: BTreeMap::new(),
        }
    }

    /// Whether git ignores the repository-relative `path`, taken as a file when `is_dir` is false
    /// and as a directory otherwise: it, or a directory above it, matches an ignore pattern that no
    /// deeper `.gitignore` takes back. Nothing below an ignored directory can be taken back.
    pub fn ignores(&mut self, path: &Path, is_dir: bool) -> bool {
        let mut prefix = PathBuf::new();
        let mut components = path.components().peekable();
        while let Some(component) = components.next() {
            let last = components.peek().is_none();
            prefix.push(component);
            if self.matches(&prefix, !last || is_dir) {
                return true;
            }
        }
        false
    }

    /// Whether the ignore files, nearest first, decide that exactly `path` is ignored.
    fn matches(&mut self, path: &Path, is_dir: bool) -> bool {
        let absolute = self.root.join(path);
        for dir in path.parent().into_iter().flat_map(Path::ancestors) {
            let found = self.file(dir).matched(&absolute, is_dir);
            if found.is_whitelist() {
                return false;
            }
            if found.is_ignore() {
                return true;
            }
        }
        false
    }

    fn file(&mut self, dir: &Path) -> &Gitignore {
        self.files.entry(dir.to_path_buf()).or_insert_with(|| {
            let base = self.root.join(dir);
            let mut builder = GitignoreBuilder::new(&base);
            let _ = builder.add(base.join(GITIGNORE_FILE));
            builder.build().unwrap_or_else(|_| Gitignore::empty())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn repo(files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new().unwrap();
        for (path, contents) in files {
            let full = dir.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, contents).unwrap();
        }
        dir
    }

    fn ignored(dir: &TempDir, path: &str) -> bool {
        GitIgnores::new(dir.path()).ignores(Path::new(path), false)
    }

    #[test]
    fn a_directory_pattern_ignores_everything_below_it() {
        let dir = repo(&[("web/.gitignore", "gen/\n")]);
        assert!(ignored(&dir, "web/src/gen/user_pb"));
        assert!(ignored(&dir, "web/gen/a/b.ts"));
        assert!(!ignored(&dir, "web/src/user_pb"));
        assert!(!ignored(&dir, "api/gen/user_pb"));
    }

    #[test]
    fn a_directory_pattern_does_not_ignore_a_file_of_that_name() {
        let dir = repo(&[(".gitignore", "pkg/\n")]);
        assert!(!ignored(&dir, "pkg"));
        assert!(GitIgnores::new(dir.path()).ignores(Path::new("pkg"), true));
    }

    #[test]
    fn a_deeper_file_can_take_a_pattern_back_but_not_below_an_ignored_directory() {
        let dir = repo(&[
            (".gitignore", "*.gen.ts\nbuild/\n"),
            ("web/.gitignore", "!keep.gen.ts\n!build/\n"),
        ]);
        assert!(ignored(&dir, "api/a.gen.ts"));
        assert!(!ignored(&dir, "web/keep.gen.ts"));
        assert!(ignored(&dir, "web/other.gen.ts"));
        assert!(!ignored(&dir, "web/build/x.ts"));
        assert!(ignored(&dir, "build/x.ts"));
    }

    #[test]
    fn driftwallignore_and_a_missing_gitignore_ignore_nothing() {
        let dir = repo(&[(".driftwallignore", "gen/\n"), ("a/x.ts", "")]);
        assert!(!ignored(&dir, "gen/user_pb"));
        assert!(!ignored(&dir, "a/x.ts"));
    }
}
