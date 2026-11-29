//! The only file the studio writes: the contract, replaced whole and atomically.

use std::fs;
use std::io;
use std::path::Path;

/// The text of `path`, or `None` when there is no such file.
///
/// # Errors
/// Any read failure other than the file being absent.
pub fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Replaces `path` with `text`: a temporary file next to it, then a rename, so a reader sees the
/// old text or the new text and never half of one. `text` is written byte for byte, so the line
/// ends it carries are the line ends the file gets.
///
/// # Errors
/// The directory cannot be created or written, or the rename fails.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let temporary = path.with_file_name(format!(".{name}.studio-{}.tmp", std::process::id()));
    let result = fs::write(&temporary, text)
        .and_then(|()| {
            fs::metadata(path).map_or(Ok(()), |old| {
                fs::set_permissions(&temporary, old.permissions())
            })
        })
        .and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        // why: a failed write must not leave its temporary file in the repository.
        drop(fs::remove_file(&temporary));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_replaces_the_file_and_keeps_crlf_and_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("driftwall-disk-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.mmd");
        assert_eq!(read(&file).unwrap(), None);
        write(&file, "one\r\ntwo\r\n").unwrap();
        write(&file, "x\r\ny\r\n").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"x\r\ny\r\n");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
