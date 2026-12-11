//! What can go wrong while updating.

use std::fmt;
use std::path::PathBuf;

/// Why a check, download or install failed. Apps decide what to show by the
/// variant: an automatic check stays quiet when it is [`Error::Offline`] or
/// [`Error::RateLimited`], but shows [`Error::Damaged`].
///
/// The `Display` texts of [`Error::NoRelease`], [`Error::RateLimited`] and
/// [`Error::NoAssetForPlatform`] are part of the crate's contract: release
/// workflows match them to skip the self-update test before a first release.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The repository has no published release yet (or is private).
    NoRelease,
    /// GitHub refused the request, usually its rate limit.
    RateLimited,
    /// GitHub could not be reached.
    Offline(String),
    /// GitHub answered something this crate does not understand.
    BadReply(String),
    /// The latest release has no file for this platform.
    NoAssetForPlatform {
        /// The release's version.
        version: String,
    },
    /// The latest release has no `SHA256SUMS.txt`.
    NoChecksums {
        /// The release's version.
        version: String,
    },
    /// `SHA256SUMS.txt` does not list the file.
    NotListed {
        /// The release file.
        name: String,
    },
    /// A release file is not on an https address.
    NotHttps {
        /// The address.
        url: String,
    },
    /// A download failed.
    Download {
        /// The release file.
        name: String,
        /// What went wrong.
        reason: String,
    },
    /// A download is larger than any installer should be.
    TooLarge {
        /// The release file.
        name: String,
        /// Its size in bytes.
        size: u64,
    },
    /// The download does not match its checksum.
    Damaged {
        /// SHA-256 of what arrived.
        actual: String,
        /// SHA-256 from `SHA256SUMS.txt`.
        expected: String,
    },
    /// A saved download changed before it was installed.
    ChangedOnDisk(PathBuf),
    /// This copy cannot update itself; the text says why and what to do.
    NotInstalled(String),
    /// Releases are not built for this system.
    Unsupported,
    /// A file operation failed.
    Io {
        /// What was being done, naming the path.
        action: String,
        /// The error.
        source: std::io::Error,
    },
    /// A program the update runs (hdiutil, ditto, tar, sh) failed.
    Command {
        /// The program.
        program: String,
        /// Its error output.
        output: String,
    },
}

impl Error {
    /// Whether this only means the update cannot be checked right now, so an
    /// automatic check should stay quiet.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            Error::NoRelease | Error::RateLimited | Error::Offline(_)
        )
    }

    pub(crate) fn io(action: impl Into<String>) -> impl FnOnce(std::io::Error) -> Error {
        let action = action.into();
        move |source| Error::Io { action, source }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoRelease => f.write_str("no release has been published yet"),
            Error::RateLimited => {
                f.write_str("GitHub refused the request (rate limit); try again later")
            }
            Error::Offline(e) => write!(f, "could not reach GitHub: {e}"),
            Error::BadReply(e) => write!(f, "unexpected reply from GitHub: {e}"),
            Error::NoAssetForPlatform { version } => {
                write!(f, "release {version} has no download for this platform")
            }
            Error::NoChecksums { version } => {
                write!(f, "release {version} has no SHA256SUMS.txt")
            }
            Error::NotListed { name } => write!(f, "SHA256SUMS.txt does not list {name}"),
            Error::NotHttps { url } => write!(f, "a release download is not https: {url}"),
            Error::Download { name, reason } => write!(f, "could not download {name}: {reason}"),
            Error::TooLarge { name, size } => write!(f, "{name} is too large ({size} bytes)"),
            Error::Damaged { actual, expected } => write!(
                f,
                "the download is damaged (SHA-256 {actual}, expected {expected})"
            ),
            Error::ChangedOnDisk(path) => {
                write!(f, "{} changed after it was downloaded", path.display())
            }
            Error::NotInstalled(why) => f.write_str(why),
            Error::Unsupported => f.write_str("updates are not available on this system"),
            Error::Io { action, source } => write!(f, "{action}: {source}"),
            Error::Command { program, output } => write!(f, "{program} failed: {output}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Release workflows grep for these words; changing them is a breaking
    /// change.
    #[test]
    fn the_messages_release_workflows_match_stay_the_same() {
        assert_eq!(
            Error::NoRelease.to_string(),
            "no release has been published yet"
        );
        assert!(Error::RateLimited.to_string().contains("rate limit"));
        let none = Error::NoAssetForPlatform {
            version: "1.0.0".into(),
        };
        assert!(none.to_string().contains("no download for this platform"));
    }

    #[test]
    fn only_network_trouble_is_transient() {
        assert!(Error::Offline("x".into()).is_transient());
        assert!(Error::RateLimited.is_transient());
        assert!(
            !Error::Damaged {
                actual: "a".into(),
                expected: "b".into()
            }
            .is_transient()
        );
    }
}
