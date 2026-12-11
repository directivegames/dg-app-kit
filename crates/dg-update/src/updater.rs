//! The update offer that every app shows the same way: what to say and
//! which buttons to show at each step, and the threads that check, download
//! and install.
//!
//! An app makes one [`Updater`] with a `notify` callback that redraws it,
//! and draws [`Updater::line`] where it shows updates (its status bar, say).
//! A click on one of the line's [`Action`]s goes to [`Updater::run`].
//!
//! The rules:
//!
//! - Builds that check ([`AppSpec::checks_enabled`]) check at start and
//!   every [`AppSpec::recheck`] after, without showing that they do. A check
//!   that fails, or finds nothing newer, stays quiet: no network is normal.
//! - A check the user asks for shows that it is checking, and what it found:
//!   the latest version (for a few seconds), or why it failed.
//! - A newer release is offered. Update downloads it, and Restart to update
//!   installs it and starts the new version.
//! - A copy that cannot update itself (a development build, say) offers the
//!   release page instead, with the reason.
//! - An automatic check never replaces a download, a ready update or a
//!   failure on screen.

use std::ffi::OsString;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use crate::{AppSpec, Error, Install, Release, Setup, Staged};

/// How long "is the latest version" stays before the line goes back to the
/// version.
const LATEST_SHOWN_FOR: Duration = if cfg!(test) {
    Duration::from_millis(50)
} else {
    Duration::from_secs(6)
};

/// Where the updater is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Nothing to say.
    Idle,
    /// A check the user asked for.
    Checking,
    /// The user asked, and there is nothing newer.
    UpToDate,
    /// A newer release.
    Available(Release),
    /// Bytes downloaded of the total.
    Downloading {
        /// The release being downloaded.
        release: Release,
        /// Bytes so far.
        done: u64,
        /// All its bytes, or 0 if unknown.
        total: u64,
    },
    /// Downloaded and checked; a restart installs it.
    Ready(Release),
    /// A check the user asked for failed.
    CheckFailed(String),
    /// Downloading or installing `release` failed.
    UpdateFailed {
        /// The release it tried.
        release: Release,
        /// Why.
        error: String,
    },
}

/// A button on the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Check for updates now.
    Check,
    /// Download the release offered.
    Update,
    /// Open the release's page, for its notes.
    WhatsNew,
    /// Open the release's page, to download it by hand.
    ReleasePage,
    /// Install the downloaded release and start it.
    Restart,
    /// Do again what failed.
    TryAgain,
}

impl Action {
    /// The button's label.
    pub fn label(self) -> &'static str {
        match self {
            Action::Check => "Check for updates",
            Action::Update => "Update",
            Action::WhatsNew => "What's new",
            Action::ReleasePage => "Release page",
            Action::Restart => "Restart to update",
            Action::TryAgain => "Try again",
        }
    }

    /// Whether it is the step the line is waiting for, drawn as the main
    /// button.
    pub fn is_primary(self) -> bool {
        matches!(self, Action::Update | Action::Restart)
    }
}

/// How the line's text looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Quiet: the version, a check or a download under way.
    Muted,
    /// News: a release to install.
    Normal,
    /// Something failed.
    Danger,
}

/// What to show: a sentence and its buttons, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The sentence: "Grit 0.9.0 is available".
    pub text: String,
    /// How the sentence looks.
    pub tone: Tone,
    /// Something is under way: show a spinner.
    pub busy: bool,
    /// How far a download is, from 0 to 1.
    pub progress: Option<f32>,
    /// The buttons, in order.
    pub actions: Vec<Action>,
    /// More about the line, for a tooltip: why this copy cannot update
    /// itself.
    pub hint: Option<String>,
}

/// What the app does after [`Updater::run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// Nothing: the updater carries on and calls `notify`.
    Nothing,
    /// Open this page in the browser.
    Open(String),
    /// Ask the user if needed, then call [`Updater::restart`].
    Restart,
}

/// Checks, downloads and installs, for an app's UI. Cheap to clone; every
/// clone is the same updater. Everything blocking runs on threads of its
/// own, and `notify` is called on them whenever the line changes.
#[derive(Clone)]
pub struct Updater {
    inner: Arc<Inner>,
}

struct Inner {
    spec: &'static AppSpec,
    title: String,
    /// The installed copy an update replaces, or why this one cannot update.
    target: Result<Install, String>,
    backend: Box<dyn Backend>,
    notify: Box<dyn Fn() + Send + Sync>,
    shared: Mutex<Shared>,
}

struct Shared {
    state: State,
    /// The download a restart installs.
    staged: Option<Staged>,
    /// Counts state changes, so that a delayed step can tell whether the
    /// state is still the one it was for.
    changes: u64,
}

/// What the updater does over the network and on disk: [`Real`], or a fake
/// in the tests.
trait Backend: Send + Sync {
    fn check(&self, spec: &AppSpec) -> Result<Option<Release>, Error>;
    fn download(
        &self,
        spec: &AppSpec,
        release: &Release,
        target: &Install,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<Staged, Error>;
    fn relaunch(
        &self,
        spec: &AppSpec,
        target: &Install,
        staged: &Staged,
        setup: &Setup,
        args: &[OsString],
    ) -> Result<(), Error>;
}

struct Real;

impl Backend for Real {
    fn check(&self, spec: &AppSpec) -> Result<Option<Release>, Error> {
        crate::check(spec)
    }

    fn download(
        &self,
        spec: &AppSpec,
        release: &Release,
        target: &Install,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<Staged, Error> {
        crate::download(spec, release, target, &crate::user_downloads(), progress)
    }

    fn relaunch(
        &self,
        spec: &AppSpec,
        target: &Install,
        staged: &Staged,
        setup: &Setup,
        args: &[OsString],
    ) -> Result<(), Error> {
        crate::relaunch(spec, target, staged, setup, args)
    }
}

impl Updater {
    /// The updater of the app `spec` describes, called `title` on screen
    /// ("Grit", "Model Viewer"). It finds the installed copy and deletes
    /// what an earlier update left behind. Call [`Updater::start`] to begin
    /// checking.
    pub fn new(
        spec: &'static AppSpec,
        title: impl Into<String>,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let target = crate::locate(spec).map_err(|e| e.to_string());
        if let Ok(target) = &target {
            crate::cleanup(spec, target, &crate::user_downloads());
        }
        Self::with(spec, title.into(), target, Box::new(Real), Box::new(notify))
    }

    fn with(
        spec: &'static AppSpec,
        title: String,
        target: Result<Install, String>,
        backend: Box<dyn Backend>,
        notify: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                spec,
                title,
                target,
                backend,
                notify,
                shared: Mutex::new(Shared {
                    state: State::Idle,
                    staged: None,
                    changes: 0,
                }),
            }),
        }
    }

    /// Starts the automatic checks, for builds that make them: one now, and
    /// one every [`AppSpec::recheck`] for as long as the updater lives.
    pub fn start(&self) {
        if !self.inner.spec.checks_enabled() {
            return;
        }
        let weak = Arc::downgrade(&self.inner);
        let every = self.inner.spec.recheck;
        spawn(move || {
            loop {
                match weak.upgrade() {
                    Some(inner) => Inner::check(&inner, false),
                    None => return,
                }
                match every {
                    Some(every) => std::thread::sleep(every),
                    None => return,
                }
            }
        });
    }

    /// Where the updater is.
    pub fn state(&self) -> State {
        self.inner.lock().state.clone()
    }

    /// Whether this copy can install updates itself; if not, why.
    pub fn can_install(&self) -> Result<(), &str> {
        self.inner.target.as_ref().map(drop).map_err(String::as_str)
    }

    /// The app's name on screen.
    pub fn title(&self) -> &str {
        &self.inner.title
    }

    /// What to show now.
    pub fn line(&self) -> Line {
        let title = &self.inner.title;
        let line = |text: String, tone: Tone, actions: Vec<Action>| Line {
            text,
            tone,
            busy: false,
            progress: None,
            actions,
            hint: None,
        };
        match self.state() {
            State::Idle => line(
                format!("{title} {}", self.inner.spec.current_version()),
                Tone::Muted,
                vec![Action::Check],
            ),
            State::Checking => Line {
                busy: true,
                ..line("Checking for updates…".into(), Tone::Muted, vec![])
            },
            State::UpToDate => line(
                format!(
                    "{title} {} is the latest version.",
                    self.inner.spec.current_version()
                ),
                Tone::Muted,
                vec![],
            ),
            State::Available(release) => {
                let text = format!("{title} {} is available", release.version);
                match &self.inner.target {
                    Ok(_) => line(text, Tone::Normal, vec![Action::Update, Action::WhatsNew]),
                    Err(why) => Line {
                        hint: Some(why.clone()),
                        ..line(text, Tone::Normal, vec![Action::ReleasePage])
                    },
                }
            }
            State::Downloading {
                release,
                done,
                total,
            } => {
                let progress = if total > 0 {
                    (done as f32 / total as f32).min(1.0)
                } else {
                    0.0
                };
                Line {
                    busy: true,
                    progress: Some(progress),
                    ..line(
                        format!(
                            "Downloading {title} {}… {}%",
                            release.version,
                            (progress * 100.0) as u32
                        ),
                        Tone::Muted,
                        vec![],
                    )
                }
            }
            State::Ready(release) => line(
                format!("{title} {} is ready", release.version),
                Tone::Normal,
                vec![Action::Restart],
            ),
            State::CheckFailed(error) => line(
                format!("Could not check for updates: {error}"),
                Tone::Danger,
                vec![Action::TryAgain],
            ),
            State::UpdateFailed { release, error } => line(
                format!("Could not update to {title} {}: {error}", release.version),
                Tone::Danger,
                vec![Action::TryAgain, Action::ReleasePage],
            ),
        }
    }

    /// Does what a button on the line says. The app opens a page or
    /// restarts when the answer says so.
    pub fn run(&self, action: Action) -> Next {
        match action {
            Action::Check => {
                self.check();
                Next::Nothing
            }
            Action::Update => {
                if let State::Available(release) = self.state() {
                    Inner::download(&self.inner, release);
                }
                Next::Nothing
            }
            Action::WhatsNew | Action::ReleasePage => Next::Open(self.page()),
            Action::Restart => Next::Restart,
            Action::TryAgain => {
                match self.state() {
                    State::UpdateFailed { release, .. } => Inner::download(&self.inner, release),
                    _ => self.check(),
                }
                Next::Nothing
            }
        }
    }

    /// Checks now, as the user asked: the line says that it is checking and
    /// what it found. Does nothing while a check or a download is under way.
    pub fn check(&self) {
        {
            let mut s = self.inner.lock();
            if matches!(s.state, State::Checking | State::Downloading { .. }) {
                return;
            }
            self.inner.set(&mut s, State::Checking);
        }
        self.inner.changed();
        let inner = self.inner.clone();
        spawn(move || Inner::check(&inner, true));
    }

    /// The page of the release on the line, or of the latest release.
    pub fn page(&self) -> String {
        match self.state() {
            State::Available(r)
            | State::Downloading { release: r, .. }
            | State::Ready(r)
            | State::UpdateFailed { release: r, .. } => r.page_url,
            _ => format!(
                "https://github.com/{}/releases/latest",
                self.inner.spec.repo
            ),
        }
    }

    /// Installs the downloaded release and starts it with `args`. `setup`:
    /// how the Windows setup runs, and what it passes on to the new version.
    /// Returns `true` when the app should quit now; on `false` the line says
    /// what failed.
    pub fn restart(&self, setup: &Setup, args: &[OsString]) -> bool {
        let inner = &self.inner;
        let (release, staged) = {
            let s = inner.lock();
            match (&s.state, &s.staged) {
                (State::Ready(release), Some(staged)) => (release.clone(), staged.clone()),
                _ => return false,
            }
        };
        let result = match &inner.target {
            Ok(target) => inner
                .backend
                .relaunch(inner.spec, target, &staged, setup, args)
                .map_err(|e| e.to_string()),
            Err(why) => Err(why.clone()),
        };
        match result {
            Ok(()) => true,
            Err(error) => {
                {
                    let mut s = inner.lock();
                    s.staged = None;
                    inner.set(&mut s, State::UpdateFailed { release, error });
                }
                inner.changed();
                false
            }
        }
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Changes the state. The caller then lets go of the lock and calls
    /// [`Inner::changed`].
    fn set(&self, s: &mut Shared, state: State) {
        s.state = state;
        s.changes += 1;
    }

    /// Redraws the app. Never called with the lock held: the app may ask
    /// for the line straight away.
    fn changed(&self) {
        (self.notify)();
    }

    /// Asks GitHub, on the calling thread. `asked`: the user asked, so the
    /// line already says it is checking, and says what was found.
    fn check(this: &Arc<Self>, asked: bool) {
        let result = this.backend.check(this.spec);
        let mut s = this.lock();
        if asked {
            // Something else took over the line meanwhile.
            if s.state != State::Checking {
                return;
            }
            let state = match result {
                Ok(Some(release)) => State::Available(release),
                Ok(None) => State::UpToDate,
                Err(error) => State::CheckFailed(error.to_string()),
            };
            let latest = state == State::UpToDate;
            this.set(&mut s, state);
            let change = s.changes;
            drop(s);
            this.changed();
            if latest {
                Self::clear_later(this, change);
            }
        } else if let Ok(Some(release)) = result
            && matches!(
                s.state,
                State::Idle | State::UpToDate | State::Available(_) | State::CheckFailed(_)
            )
            && s.state != State::Available(release.clone())
        {
            this.set(&mut s, State::Available(release));
            drop(s);
            this.changed();
        }
    }

    /// Puts the version back on the line after a while, unless something
    /// else has been shown since.
    fn clear_later(this: &Arc<Self>, change: u64) {
        let weak: Weak<Self> = Arc::downgrade(this);
        spawn(move || {
            std::thread::sleep(LATEST_SHOWN_FOR);
            if let Some(this) = weak.upgrade() {
                let mut s = this.lock();
                if s.changes == change {
                    this.set(&mut s, State::Idle);
                    drop(s);
                    this.changed();
                }
            }
        });
    }

    /// Downloads `release` on a thread of its own.
    fn download(this: &Arc<Self>, release: Release) {
        let Ok(target) = this.target.clone() else {
            return;
        };
        {
            let mut s = this.lock();
            if matches!(s.state, State::Downloading { .. }) {
                return;
            }
            s.staged = None;
            let total = release.asset.size;
            this.set(
                &mut s,
                State::Downloading {
                    release: release.clone(),
                    done: 0,
                    total,
                },
            );
        }
        this.changed();
        let this = this.clone();
        spawn(move || {
            // Redraw at each whole percent, not at every read.
            let mut shown = 0;
            let result = this
                .backend
                .download(this.spec, &release, &target, &mut |done, total| {
                    let percent = (done * 100).checked_div(total).unwrap_or(0);
                    if percent != shown {
                        shown = percent;
                        let mut s = this.lock();
                        this.set(
                            &mut s,
                            State::Downloading {
                                release: release.clone(),
                                done,
                                total,
                            },
                        );
                        drop(s);
                        this.changed();
                    }
                });
            {
                let mut s = this.lock();
                match result {
                    Ok(staged) => {
                        s.staged = Some(staged);
                        this.set(&mut s, State::Ready(release));
                    }
                    Err(error) => {
                        let error = error.to_string();
                        this.set(&mut s, State::UpdateFailed { release, error });
                    }
                }
            }
            this.changed();
        });
    }
}

fn spawn(f: impl FnOnce() + Send + 'static) {
    if let Err(err) = std::thread::Builder::new().name("updates".into()).spawn(f) {
        eprintln!("could not start a thread for updates: {err}");
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    use super::*;
    use crate::{Asset, Version};

    static SPEC: AppSpec = crate::app_spec! {
        name: "demo",
        env: "DG_UPDATE_DEMO",
        bundle: "demo.app",
        inno_app_id: "{00000000-0000-0000-0000-000000000000}",
    };

    fn release(version: &str) -> Release {
        Release {
            version: Version::parse(version).unwrap(),
            page_url: format!("https://example.com/{version}"),
            asset: Asset {
                name: format!("demo-{version}.exe"),
                url: "https://example.com/demo.exe".into(),
                size: 100,
            },
            sums_url: "https://example.com/SHA256SUMS.txt".into(),
        }
    }

    /// Answers with what the test queued; a download waits for the test.
    struct Fake {
        checks: Mutex<Vec<Result<Option<Release>, Error>>>,
        download: Mutex<Option<mpsc::Receiver<Result<(), Error>>>>,
        relaunched: AtomicUsize,
    }

    impl Backend for Arc<Fake> {
        fn check(&self, _: &AppSpec) -> Result<Option<Release>, Error> {
            self.checks.lock().unwrap().remove(0)
        }

        fn download(
            &self,
            _: &AppSpec,
            release: &Release,
            _: &Install,
            progress: &mut dyn FnMut(u64, u64),
        ) -> Result<Staged, Error> {
            progress(50, 100);
            let rx = self.download.lock().unwrap().take().unwrap();
            rx.recv().unwrap()?;
            Ok(Staged {
                version: release.version.to_string(),
                path: PathBuf::from("demo.exe"),
                sha256: "00".into(),
            })
        }

        fn relaunch(
            &self,
            _: &AppSpec,
            _: &Install,
            _: &Staged,
            _: &Setup,
            _: &[OsString],
        ) -> Result<(), Error> {
            self.relaunched.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    struct Harness {
        updater: Updater,
        fake: Arc<Fake>,
        changed: mpsc::Receiver<()>,
    }

    fn harness(target: Result<Install, String>) -> Harness {
        let fake = Arc::new(Fake {
            checks: Mutex::new(Vec::new()),
            download: Mutex::new(None),
            relaunched: AtomicUsize::new(0),
        });
        let (tx, changed) = mpsc::channel();
        let tx = Mutex::new(tx);
        let updater = Updater::with(
            &SPEC,
            "Demo".into(),
            target,
            Box::new(fake.clone()),
            Box::new(move || {
                let _ = tx.lock().unwrap().send(());
            }),
        );
        Harness {
            updater,
            fake,
            changed,
        }
    }

    fn installed() -> Result<Install, String> {
        Ok(Install::Folder(PathBuf::from("demo")))
    }

    impl Harness {
        /// Waits until the state is `want`.
        fn wait_for(&self, want: impl Fn(&State) -> bool) -> State {
            loop {
                let state = self.updater.state();
                if want(&state) {
                    return state;
                }
                self.changed
                    .recv_timeout(Duration::from_secs(5))
                    .expect("the state did not change");
            }
        }
    }

    #[test]
    fn the_line_starts_with_the_version_and_a_check_button() {
        let h = harness(installed());
        let line = h.updater.line();
        assert_eq!(line.text, format!("Demo {}", SPEC.current_version()));
        assert_eq!(line.actions, [Action::Check]);
    }

    #[test]
    fn an_asked_check_says_it_is_the_latest_and_then_goes_quiet() {
        let h = harness(installed());
        h.fake.checks.lock().unwrap().push(Ok(None));
        h.updater.run(Action::Check);
        h.wait_for(|s| *s == State::UpToDate);
        assert!(h.updater.line().text.ends_with("is the latest version."));
        h.wait_for(|s| *s == State::Idle);
    }

    #[test]
    fn an_automatic_check_that_fails_stays_quiet() {
        let h = harness(installed());
        h.fake
            .checks
            .lock()
            .unwrap()
            .push(Err(Error::Offline("no network".into())));
        Inner::check(&h.updater.inner, false);
        assert_eq!(h.updater.state(), State::Idle);
    }

    #[test]
    fn an_asked_check_that_fails_says_why_and_can_try_again() {
        let h = harness(installed());
        h.fake.checks.lock().unwrap().push(Err(Error::RateLimited));
        h.updater.run(Action::Check);
        h.wait_for(|s| matches!(s, State::CheckFailed(_)));
        let line = h.updater.line();
        assert!(line.text.starts_with("Could not check for updates: "));
        assert_eq!(line.tone, Tone::Danger);
        assert_eq!(line.actions, [Action::TryAgain]);
    }

    #[test]
    fn a_release_is_downloaded_and_installed_by_a_restart() {
        let h = harness(installed());
        h.fake.checks.lock().unwrap().push(Ok(Some(release("9.0.0"))));
        Inner::check(&h.updater.inner, false);
        let line = h.updater.line();
        assert_eq!(line.text, "Demo 9.0.0 is available");
        assert_eq!(line.actions, [Action::Update, Action::WhatsNew]);
        assert_eq!(
            h.updater.run(Action::WhatsNew),
            Next::Open("https://example.com/9.0.0".into())
        );

        let (tx, rx) = mpsc::channel();
        *h.fake.download.lock().unwrap() = Some(rx);
        h.updater.run(Action::Update);
        h.wait_for(|s| matches!(s, State::Downloading { done: 50, .. }));
        assert_eq!(h.updater.line().text, "Downloading Demo 9.0.0… 50%");

        // A check while downloading changes nothing.
        h.fake.checks.lock().unwrap().push(Ok(Some(release("9.1.0"))));
        Inner::check(&h.updater.inner, false);
        assert!(matches!(h.updater.state(), State::Downloading { .. }));

        tx.send(Ok(())).unwrap();
        h.wait_for(|s| matches!(s, State::Ready(_)));
        assert_eq!(h.updater.line().actions, [Action::Restart]);
        assert_eq!(h.updater.run(Action::Restart), Next::Restart);
        assert!(h.updater.restart(&Setup::default(), &[]));
        assert_eq!(h.fake.relaunched.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_failed_download_says_why_and_tries_the_same_release_again() {
        let h = harness(installed());
        h.fake.checks.lock().unwrap().push(Ok(Some(release("9.0.0"))));
        Inner::check(&h.updater.inner, false);
        let (tx, rx) = mpsc::channel();
        *h.fake.download.lock().unwrap() = Some(rx);
        h.updater.run(Action::Update);
        tx.send(Err(Error::NotListed {
            name: "demo-9.0.0.exe".into(),
        }))
        .unwrap();
        h.wait_for(|s| matches!(s, State::UpdateFailed { .. }));
        let line = h.updater.line();
        assert!(line.text.starts_with("Could not update to Demo 9.0.0: "));
        assert_eq!(line.actions, [Action::TryAgain, Action::ReleasePage]);

        // An automatic check leaves the failure on screen.
        h.fake.checks.lock().unwrap().push(Ok(Some(release("9.1.0"))));
        Inner::check(&h.updater.inner, false);
        assert!(matches!(h.updater.state(), State::UpdateFailed { .. }));

        let (tx, rx) = mpsc::channel();
        *h.fake.download.lock().unwrap() = Some(rx);
        h.updater.run(Action::TryAgain);
        tx.send(Ok(())).unwrap();
        let state = h.wait_for(|s| matches!(s, State::Ready(_)));
        assert_eq!(state, State::Ready(release("9.0.0")));
    }

    #[test]
    fn a_copy_that_cannot_update_itself_offers_the_release_page() {
        let h = harness(Err("a development build".into()));
        h.fake.checks.lock().unwrap().push(Ok(Some(release("9.0.0"))));
        Inner::check(&h.updater.inner, false);
        let line = h.updater.line();
        assert_eq!(line.actions, [Action::ReleasePage]);
        assert_eq!(line.hint.as_deref(), Some("a development build"));
        assert_eq!(h.updater.can_install(), Err("a development build"));
    }
}
