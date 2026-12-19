pub mod ask;
pub mod chunk;
pub mod cite;
pub mod doc;
pub mod download;
pub mod email;
#[cfg(feature = "local-models")]
pub mod embed;
pub mod export;
pub mod gdocs;
pub mod http;
pub mod index;
pub mod notebook;
pub mod ocr;
pub mod pdf;
pub mod pptx;
pub mod report;
pub mod retrieve;
pub mod retry;
pub mod search;
pub mod secrets;
pub mod settings;
pub mod study;
pub mod transcript;
pub mod web;
pub mod youtube;
pub mod zipdoc;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("{0}")]
    Pdf(String),
    #[error("{0}")]
    Http(String),
    #[error("{0}")]
    Model(String),
    #[error("notebook.toml is invalid: {0}")]
    Toml(String),
    #[error("{0}")]
    Invalid(String),
    /// A PDF of page images with no text layer; its text comes from OCR.
    #[error("MaddyLab is reading the scanned pages of this PDF.")]
    Scanned,
}

pub type Result<T> = std::result::Result<T, Error>;

/// The first set, non-empty value among `names`, in the order given. Commands
/// pass the current name first and the older `STUDYBOT_*` one second, so a
/// renamed variable still reads a host that has not been updated.
pub fn env_var(names: &[&str]) -> Option<std::ffi::OsString> {
    names
        .iter()
        .find_map(|name| std::env::var_os(name).filter(|value| !value.is_empty()))
}

/// `base/new`, or `base/old` when only the old folder exists, so a renamed
/// default keeps finding data an earlier version wrote.
pub(crate) fn folder_in(base: &std::path::Path, new: &str, old: &str) -> std::path::PathBuf {
    let new = base.join(new);
    if new.exists() || !base.join(old).exists() {
        new
    } else {
        base.join(old)
    }
}

/// Whether the tests that call an outside service or download a model may run.
/// They stay offline unless `MADDYLAB_LIVE=1` (or the older `STUDYBOT_LIVE=1`)
/// is set, which CI never does.
pub fn live_tests() -> bool {
    ["MADDYLAB_LIVE", "STUDYBOT_LIVE"]
        .iter()
        .any(|name| std::env::var(name).as_deref() == Ok("1"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_renamed_variable_reads_its_old_name() {
        let new = "MADDYLAB_TEST_ENV_NEW_WINS";
        let old = "MADDYLAB_TEST_ENV_OLD_FALLBACK";
        // SAFETY: these names belong to this test alone, so no other thread
        // reads them.
        unsafe {
            std::env::remove_var(new);
            std::env::set_var(old, "old");
            assert_eq!(
                env_var(&[new, old]).as_deref(),
                Some(std::ffi::OsStr::new("old"))
            );
            std::env::set_var(new, "new");
            assert_eq!(
                env_var(&[new, old]).as_deref(),
                Some(std::ffi::OsStr::new("new"))
            );
            std::env::set_var(new, "");
            assert_eq!(
                env_var(&[new, old]).as_deref(),
                Some(std::ffi::OsStr::new("old"))
            );
            std::env::remove_var(new);
            std::env::remove_var(old);
        }
    }

    #[test]
    fn a_renamed_folder_still_finds_the_old_one() {
        let base = std::env::temp_dir().join(format!("maddylab-folders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(
            folder_in(&base, "MaddyLab", "StudyBot"),
            base.join("MaddyLab")
        );
        std::fs::create_dir_all(base.join("StudyBot")).unwrap();
        assert_eq!(
            folder_in(&base, "MaddyLab", "StudyBot"),
            base.join("StudyBot")
        );
        std::fs::create_dir_all(base.join("MaddyLab")).unwrap();
        assert_eq!(
            folder_in(&base, "MaddyLab", "StudyBot"),
            base.join("MaddyLab")
        );
        std::fs::remove_dir_all(&base).unwrap();
    }
}
