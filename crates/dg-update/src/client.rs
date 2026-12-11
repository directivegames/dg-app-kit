//! Checking, downloading and the command-line flow.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use semver::Version;

use crate::install::{self, Install, Setup, Staged, cleanup, locate};
use crate::{AppSpec, Error, Platform, Release, github};

impl AppSpec {
    /// The running version. `<env>_FAKE_VERSION` overrides it, to test
    /// updating against a real release.
    pub fn current_version(&self) -> Version {
        self.version_or_fake(std::env::var(self.var("FAKE_VERSION")).ok())
    }

    fn version_or_fake(&self, fake: Option<String>) -> Version {
        fake.and_then(|v| Version::parse(&v).ok())
            .unwrap_or_else(|| Version::parse(self.version).expect("the app's version is semver"))
    }
}

/// Where a downloaded installer waits, for a program a user runs. A service
/// passes its own folder to [`download`] instead.
pub fn user_downloads() -> PathBuf {
    std::env::temp_dir()
}

fn agent(spec: &AppSpec) -> ureq::Agent {
    // The operating system's certificate store, so that company proxies with
    // their own certificate authority work.
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(300)))
        // Redirects too: a download must not fall back to plain http.
        .https_only(true)
        .user_agent(format!("{}/{}", spec.name, spec.version))
        .build()
        .into()
}

/// Asks GitHub for the latest release. `Some` if it is newer than
/// [`AppSpec::current_version`] and has an installer for this platform.
pub fn check(spec: &AppSpec) -> Result<Option<Release>, Error> {
    let platform = Platform::current().ok_or(Error::Unsupported)?;
    let url = format!("https://api.github.com/repos/{}/releases/latest", spec.repo);
    let mut response = agent(spec)
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            // Also what a private repository answers without a token.
            ureq::Error::StatusCode(404) => Error::NoRelease,
            ureq::Error::StatusCode(403 | 429) => Error::RateLimited,
            e => Error::Offline(e.to_string()),
        })?;
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| Error::Offline(e.to_string()))?;
    github::parse_latest(
        &body,
        &spec.current_version(),
        &spec.asset_suffixes(platform),
    )
}

/// Downloads `release`'s installer and the checksums, checks them, and saves
/// the installer in `downloads` until it is installed over `target`.
/// `progress` gets the bytes downloaded so far and the total.
pub fn download(
    spec: &AppSpec,
    release: &Release,
    target: &Install,
    downloads: &Path,
    mut progress: impl FnMut(u64, u64),
) -> Result<Staged, Error> {
    let agent = agent(spec);
    let failed = |name: &str| {
        let name = name.to_string();
        move |e: ureq::Error| Error::Download {
            name,
            reason: e.to_string(),
        }
    };
    let sums = agent
        .get(&release.sums_url)
        .call()
        .and_then(|mut r| r.body_mut().read_to_string())
        .map_err(failed("SHA256SUMS.txt"))?;
    let name = &release.asset.name;
    let expected =
        github::checksum_for(&sums, name).ok_or_else(|| Error::NotListed { name: name.clone() })?;

    let mut response = agent.get(&release.asset.url).call().map_err(failed(name))?;
    let total = response
        .body()
        .content_length()
        .unwrap_or(release.asset.size);
    if total > install::MAX_DOWNLOAD {
        return Err(Error::TooLarge {
            name: name.clone(),
            size: total,
        });
    }
    let mut bytes = Vec::with_capacity(total as usize);
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(install::MAX_DOWNLOAD)
        .reader();
    let mut chunk = vec![0; 64 * 1024];
    loop {
        let read = reader.read(&mut chunk).map_err(|e| Error::Download {
            name: name.clone(),
            reason: e.to_string(),
        })?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        progress(bytes.len() as u64, total);
    }

    install::stage(
        spec,
        target,
        downloads,
        &release.version.to_string(),
        &bytes,
        &expected,
    )
}

/// `--update` on the command line: check, and install if newer. It prints
/// what it does. On Windows the setup finishes after this program exits.
pub fn update_cli(spec: &AppSpec) -> Result<(), Error> {
    let current = spec.current_version();
    println!(
        "{} {current}: asking {} for the latest release...",
        spec.name, spec.repo
    );
    let Some(release) = check(spec)? else {
        println!("Up to date.");
        return Ok(());
    };
    println!("Version {} is out: {}", release.version, release.page_url);
    let target = locate(spec)?;
    let downloads = user_downloads();
    cleanup(spec, &target, &downloads);
    println!("Downloading {}...", release.asset.name);
    let staged = download(spec, &release, &target, &downloads, |_, _| {})?;
    match install::install(spec, &target, &staged, &Setup::default())? {
        Some(_) => println!("The installer is installing {}.", release.version),
        None => {
            let _ = std::fs::remove_file(&staged.path);
            println!("Installed {}.", release.version);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: AppSpec = crate::app_spec! {
        name: "dgtest",
        env: "DG_UPDATE_CLIENT_TEST",
        bundle: "dgtest.app",
        inno_app_id: "{00000000-0000-0000-0000-000000000000}",
    };

    #[test]
    fn a_fake_version_pretends_to_be_older() {
        assert_eq!(SPEC.version_or_fake(None).to_string(), SPEC.version);
        assert_eq!(
            SPEC.version_or_fake(Some("0.0.1".into())),
            Version::new(0, 0, 1)
        );
        assert_eq!(
            SPEC.version_or_fake(Some("junk".into())).to_string(),
            SPEC.version
        );
    }
}
