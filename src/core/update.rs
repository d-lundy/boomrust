//! Finds out whether there is a newer boomrust, and downloads it.
//!
//! Each release has a file `update.txt` with its version and the checksums of its files. It is
//! signed with a key that only the release workflow has. Nothing in it is believed, and nothing it
//! names is used, before that signature is checked. Without that, whoever controls the connection
//! or the page could run any program here.

use std::{
    fmt,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};

use super::files;

/// Where the releases are. Another place and key can be built in to try an update.
const PAGE: &str = match option_env!("BOOMRUST_UPDATE_PAGE") {
    Some(page) => page,
    None => "https://github.com/d-lundy/boomrust/releases",
};
const KEY: &str = match option_env!("BOOMRUST_UPDATE_KEY") {
    Some(key) => key,
    None => include_str!("../../packaging/update.pub"),
};

/// It has less than 1 KB now.
const MOST_ABOUT: u64 = 64 << 10;
/// Far more than any boomrust, and little enough to not fill a disk.
const MOST_DOWNLOADED: u64 = 100 << 20;

/// How the file that updates this system ends. The others are updated by hand.
const FILE: Option<&str> = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("macos-arm64.dmg")
} else if cfg!(all(windows, target_arch = "x86_64")) {
    Some("windows-x64-setup.exe")
} else if cfg!(all(windows, target_arch = "aarch64")) {
    Some("windows-arm64-setup.exe")
} else {
    None
};

/// What the windows and the menu show about updates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Quiet,
    Looking,
    /// The user asked, and there is nothing newer.
    Newest,
    /// Whether boomrust can put it in place itself. Else its page opens.
    Found(Version, bool),
    /// In percent.
    Getting(Version, u8),
    /// Waits until nothing is open that a restart would close.
    Ready(Version),
    Failed(String),
}

impl Stage {
    /// The line in the menu, and whether it can be chosen. Without an update there is none.
    pub fn menu_line(&self) -> Option<(String, bool)> {
        Some(match self {
            Self::Found(version, true) => (format!("Update to boomrust {version}"), true),
            Self::Found(version, false) => (format!("Download boomrust {version}…"), true),
            Self::Getting(version, _) => (format!("Getting boomrust {version}…"), false),
            Self::Ready(version) => (format!("Waiting to Update to {version}"), false),
            _ => return None,
        })
    }

    pub fn to_line(&self) -> String {
        match self {
            Self::Quiet => "quiet".into(),
            Self::Looking => "looking".into(),
            Self::Newest => "newest".into(),
            Self::Found(version, true) => format!("found {version} itself"),
            Self::Found(version, false) => format!("found {version} page"),
            Self::Getting(version, percent) => format!("getting {version} {percent}"),
            Self::Ready(version) => format!("ready {version}"),
            Self::Failed(reason) => format!("failed {reason}"),
        }
    }

    pub fn from_line(line: &str) -> Option<Self> {
        if let Some(reason) = line.strip_prefix("failed ") {
            return Some(Self::Failed(reason.into()));
        }
        let words: Vec<&str> = line.split(' ').collect();
        Some(match words[..] {
            ["quiet"] => Self::Quiet,
            ["looking"] => Self::Looking,
            ["newest"] => Self::Newest,
            ["found", version, how @ ("itself" | "page")] => {
                Self::Found(Version::parse(version)?, how == "itself")
            }
            ["getting", version, percent] => {
                let percent = percent.parse().ok().filter(|percent| *percent <= 100)?;
                Self::Getting(Version::parse(version)?, percent)
            }
            ["ready", version] => Self::Ready(Version::parse(version)?),
            _ => return None,
        })
    }
}

/// What the user wants done about an update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Look,
    /// The one click: get it, or open its page.
    Update,
    Cancel,
    /// Opens the page that tells what is new.
    News,
}

impl Wish {
    pub const ALL: [Self; 4] = [Self::Look, Self::Update, Self::Cancel, Self::News];

    pub fn key(self) -> &'static str {
        match self {
            Self::Look => "look",
            Self::Update => "update",
            Self::Cancel => "cancel",
            Self::News => "news",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|wish| wish.key() == key)
    }
}

#[derive(Debug)]
pub enum Problem {
    Cancelled,
    /// Only on Linux. The other systems come with it.
    NoCurl,
    NotReached,
    /// Not signed by us, or not what we signed.
    NotOurs,
    Io(io::Error),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Cancelled."),
            Self::NoCurl => f.write_str("To look for updates, install the program \"curl\"."),
            Self::NotReached => f.write_str("No usable answer from GitHub. Try again later."),
            Self::NotOurs => {
                f.write_str("The update is damaged or not from boomrust, so it was not used.")
            }
            Self::Io(error) => write!(f, "The update could not be saved: {}", files::reason(error)),
        }
    }
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

type Result<T> = std::result::Result<T, Problem>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    /// `1.2.3` and nothing else.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| {
            let is_number = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            is_number.then(|| part.parse().ok()).flatten()
        });
        let version = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Self(version))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

/// A release that is signed by us.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// Size and SHA-256 of the file for this system, if there is one.
    file: Option<(u64, String)>,
}

impl Release {
    /// Reads `update.txt`: the signature, an empty line, and what was signed. Lines that a later
    /// version may add are ignored.
    fn parse(text: &str, key: &PublicKey) -> Option<Self> {
        let (signature, signed) = text.split_once("\n\n")?;
        let signature = Signature::decode(signature).ok()?;
        key.verify(signed.as_bytes(), &signature, false).ok()?;
        let lines = || signed.lines().filter_map(|line| line.split_once('='));
        let value =
            |wanted: &str| lines().find_map(|(name, value)| (name == wanted).then_some(value));
        // The same key may sign other apps.
        if value("app")? != "boomrust" {
            return None;
        }
        let version = Version::parse(value("version")?)?;
        let wanted = FILE.map(|ending| format!("boomrust-{version}-{ending}"));
        let files = lines().filter(|(name, _)| *name == "file");
        let file = files
            .filter_map(|(_, value)| {
                let mut words = value.split(' ');
                let is_it = words.next() == wanted.as_deref();
                let (size, sum) = (words.next()?.parse().ok()?, words.next()?);
                (is_it && size <= MOST_DOWNLOADED).then(|| (size, sum.to_owned()))
            })
            .next();
        Some(Self { version, file })
    }

    /// Whether `download` can get it.
    pub fn has_file(&self) -> bool {
        self.file.is_some()
    }
}

/// Lets the user stop a download, and hears how much of it is there, in percent.
pub struct Watch<'a> {
    pub is_cancelled: &'a AtomicBool,
    pub progress: &'a dyn Fn(u8),
}

/// Where updates come from.
#[derive(Clone)]
pub struct Source {
    page: String,
    key: PublicKey,
    /// What is running now. Only newer ones are updates.
    current: Version,
}

impl Source {
    /// `None` if this boomrust was built without a key.
    pub fn standard() -> Option<Self> {
        Self::new(PAGE, KEY, env!("CARGO_PKG_VERSION"))
    }

    pub fn new(page: &str, key: &str, current: &str) -> Option<Self> {
        Some(Self {
            page: page.to_owned(),
            key: PublicKey::decode(key).ok()?,
            current: Version::parse(current)?,
        })
    }

    pub fn current(&self) -> Version {
        self.current
    }

    /// The page that tells people what is new.
    pub fn page(&self, version: Version) -> String {
        format!("{}/tag/v{version}", self.page)
    }

    /// The newest release, if it is newer than this one. `folder` is for a temporary file.
    pub fn look(&self, folder: &Path) -> Result<Option<Release>> {
        let to = folder.join("update.txt");
        let address = format!("{}/latest/download/update.txt", self.page);
        let watch = Watch {
            is_cancelled: &AtomicBool::new(false),
            progress: &|_| {},
        };
        self.fetch(&address, &to, MOST_ABOUT, &watch)?;
        let mut text = String::new();
        File::open(&to)?
            .take(MOST_ABOUT)
            .read_to_string(&mut text)
            .map_err(|_| Problem::NotOurs)?;
        let release = Release::parse(&text, &self.key).ok_or(Problem::NotOurs)?;
        // Never back to an old one, which may have a problem that is known by now.
        Ok(Some(release).filter(|release| release.version > self.current))
    }

    /// Gets the file for this system into `folder`. It is what was signed, or an error.
    pub fn download(&self, release: &Release, folder: &Path, watch: &Watch) -> Result<PathBuf> {
        let (Some(ending), Some((size, sum))) = (FILE, &release.file) else {
            return Err(Problem::NotReached);
        };
        let version = release.version;
        let name = format!("boomrust-{version}-{ending}");
        let to = folder.join(&name);
        let address = format!("{}/download/v{version}/{name}", self.page);
        let done = self.fetch(&address, &to, *size, watch);
        let done = done.and_then(|()| match is_what_was_signed(&to, *size, sum)? {
            true => Ok(()),
            false => Err(Problem::NotOurs),
        });
        // What is there of a refused one is of no use.
        done.inspect_err(|_| {
            let _ = fs::remove_file(&to);
        })?;
        Ok(to)
    }

    /// Downloads with `curl`, which macOS and Windows come with. A library for this would be a
    /// large part of boomrust. It sends the address and "boomrust", and nothing else.
    fn fetch(&self, address: &str, to: &Path, most: u64, watch: &Watch) -> Result<()> {
        // `https` only, also after GitHub sends us on. Tests use files.
        let kind = self.page.split(':').next().unwrap_or("https");
        let kind = format!("={kind}");
        let mut curl = Command::new(curl());
        // Without a file of the user's own settings.
        curl.args(["--disable", "--silent", "--fail", "--location"])
            .args(["--max-redirs", "5", "--user-agent", "boomrust"])
            .args(["--connect-timeout", "15"])
            .args(["--speed-limit", "1", "--speed-time", "30"])
            .args(["--proto", &kind, "--proto-redir", &kind])
            .args(["--max-filesize", &most.to_string()])
            .arg("--output")
            .arg(to)
            .args(["--url", address])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const NO_WINDOW: u32 = 0x0800_0000;
            curl.creation_flags(NO_WINDOW);
        }
        let mut curl = Running(curl.spawn().map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => Problem::NoCurl,
            _ => Problem::Io(error),
        })?);
        let mut told = 0;
        loop {
            let status = curl.0.try_wait()?;
            let now = fs::metadata(to).map_or(0, |file| file.len());
            // Not every curl keeps to its limit when it isn't told the size.
            if now > most {
                return Err(Problem::NotOurs);
            }
            let percent = (now * 100 / most.max(1)) as u8;
            if percent > told {
                told = percent;
                (watch.progress)(percent);
            }
            match status {
                Some(status) if status.success() => return Ok(()),
                // It is larger than it may be.
                Some(status) if status.code() == Some(63) => return Err(Problem::NotOurs),
                Some(_) => return Err(Problem::NotReached),
                None => {}
            }
            if watch.is_cancelled.load(Ordering::Relaxed) {
                return Err(Problem::Cancelled);
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

fn is_what_was_signed(file: &Path, size: u64, sum: &str) -> Result<bool> {
    let mut file = File::open(file)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 64 << 10];
    loop {
        match file.read(&mut buffer)? {
            0 => break,
            count => hash.update(&buffer[..count]),
        }
    }
    let found: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(file.metadata()?.len() == size && found == sum)
}

/// Stops when nobody waits for it any more.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The system's own, not one that lies somewhere in the search path.
fn curl() -> PathBuf {
    if cfg!(target_os = "macos") {
        "/usr/bin/curl".into()
    } else if cfg!(windows) {
        let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        Path::new(&system).join("System32\\curl.exe")
    } else {
        "curl".into()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use proptest::prelude::*;

    use super::*;

    const TEST_KEY: &str = include_str!("../../tests/samples/updates/key.pub");
    const NEW: &str = include_str!("../../tests/samples/updates/new.txt");
    const OTHER_APP: &str = include_str!("../../tests/samples/updates/other-app.txt");
    const ODD_VERSION: &str = include_str!("../../tests/samples/updates/odd-version.txt");
    const CONTENTS: &str = "a new boomrust\n";

    #[test]
    fn versions_are_compared_as_numbers() {
        let version = |text| Version::parse(text).unwrap();
        assert!(version("0.10.0") > version("0.9.9") && version("1.0.0") > version("0.99.99"));
        assert_eq!(version("0.2.0").to_string(), "0.2.0");
        for odd in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1.2.+3",
            "v1.2.3",
            "1..3",
            "1.2.99999999999",
        ] {
            assert_eq!(Version::parse(odd), None, "{odd}");
        }
    }

    #[test]
    fn stages_survive_the_way_to_a_window() {
        let version = Version([1, 20, 3]);
        for stage in [
            Stage::Quiet,
            Stage::Looking,
            Stage::Newest,
            Stage::Found(version, true),
            Stage::Found(version, false),
            Stage::Getting(version, 100),
            Stage::Ready(version),
            Stage::Failed("no  luck".into()),
        ] {
            assert_eq!(Stage::from_line(&stage.to_line()), Some(stage));
        }
        for odd in [
            "",
            "found 1.2.3",
            "getting 1.2.3 101",
            "ready 1.2",
            "found 1.2.3 both",
        ] {
            assert_eq!(Stage::from_line(odd), None, "{odd}");
        }
    }

    #[test]
    fn only_what_we_signed_is_believed() {
        let key = PublicKey::decode(TEST_KEY).unwrap();
        let release = Release::parse(NEW, &key).unwrap();
        assert_eq!(release.version.to_string(), "9.9.9");
        assert_eq!(release.has_file(), FILE.is_some());
        assert_eq!(Release::parse(OTHER_APP, &key), None);
        assert_eq!(Release::parse(ODD_VERSION, &key), None);
        // A valid key, but not ours.
        let other = "x\nRWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        assert_eq!(
            Release::parse(NEW, &PublicKey::decode(other).unwrap()),
            None
        );
        // Not one byte may change, in the signature or in what it is for. Only the first comment
        // isn't signed, and it isn't used.
        let start = NEW.find('\n').unwrap() + 1;
        for at in start..NEW.len() {
            let mut bytes = NEW.as_bytes().to_vec();
            bytes[at] ^= 1;
            let changed = String::from_utf8(bytes).unwrap();
            assert_eq!(Release::parse(&changed, &key), None, "{at}");
        }
        for cut in 0..NEW.len() {
            assert_eq!(Release::parse(&NEW[..cut], &key), None, "{cut}");
        }
        assert_eq!(Release::parse(&format!("{NEW}version=1.0.0\n"), &key), None);
    }

    proptest! {
        #[test]
        fn broken_input_never_panics(text in "\\PC{0,200}", at in 0..NEW.len()) {
            let key = PublicKey::decode(TEST_KEY).unwrap();
            prop_assert_eq!(Release::parse(&text, &key), None);
            let mixed = format!("{}{text}\n\n{}", &NEW[..at], &NEW[at..]);
            prop_assert_eq!(Release::parse(&mixed, &key), None);
            let _ = Stage::from_line(&text);
        }
    }

    /// The releases page as a folder. `curl` reads it as it would read the real one.
    struct Page(tempfile::TempDir);

    impl Page {
        fn new(about: &str, contents: &str) -> Self {
            let page = Self(tempfile::tempdir().unwrap());
            let latest = page.path("latest/download");
            let files = page.path("download/v9.9.9");
            fs::create_dir_all(&latest).unwrap();
            fs::create_dir_all(&files).unwrap();
            fs::create_dir(page.path("to")).unwrap();
            fs::write(latest.join("update.txt"), about).unwrap();
            if let Some(ending) = FILE {
                fs::write(files.join(format!("boomrust-9.9.9-{ending}")), contents).unwrap();
            }
            page
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.path().join(name)
        }

        fn source(&self, current: &str) -> Source {
            let folder = self.0.path().to_str().unwrap().replace('\\', "/");
            let page = format!("file:///{}", folder.trim_start_matches('/'));
            Source::new(&page, TEST_KEY, current).unwrap()
        }

        fn look(&self, current: &str) -> Result<Option<Release>> {
            self.source(current).look(&self.path("to"))
        }

        fn get(
            &self,
            release: &Release,
            is_cancelled: bool,
            progress: &dyn Fn(u8),
        ) -> Result<PathBuf> {
            let watch = Watch {
                is_cancelled: &AtomicBool::new(is_cancelled),
                progress,
            };
            self.source("0.2.0")
                .download(release, &self.path("to"), &watch)
        }
    }

    #[test]
    fn only_a_newer_one_is_an_update() {
        let page = Page::new(NEW, CONTENTS);
        assert!(page.look("0.2.0").unwrap().is_some());
        assert!(page.look("9.9.8").unwrap().is_some());
        assert!(page.look("9.9.9").unwrap().is_none());
        assert!(page.look("10.0.0").unwrap().is_none());

        let changed = NEW.replace("version=9.9.9", "version=9.9.7");
        let page = Page::new(&changed, CONTENTS);
        assert!(matches!(page.look("0.2.0"), Err(Problem::NotOurs)));
        let page = Page::new("<html>Sign in to this network</html>", CONTENTS);
        assert!(matches!(page.look("0.2.0"), Err(Problem::NotOurs)));
        let page = Page::new(&"a".repeat(MOST_ABOUT as usize + 1), CONTENTS);
        assert!(page.look("0.2.0").is_err());
        fs::remove_file(page.path("latest/download/update.txt")).unwrap();
        assert!(matches!(page.look("0.2.0"), Err(Problem::NotReached)));
    }

    #[test]
    fn a_download_is_what_was_signed() {
        let page = Page::new(NEW, CONTENTS);
        let release = page.look("0.2.0").unwrap().unwrap();
        if FILE.is_none() {
            let result = page.get(&release, false, &|_| {});
            assert!(matches!(result, Err(Problem::NotReached)));
            return;
        }
        let told = RefCell::new(Vec::new());
        let file = page.get(&release, false, &|percent| told.borrow_mut().push(percent));
        assert_eq!(fs::read_to_string(file.unwrap()).unwrap(), CONTENTS);
        assert_eq!(told.borrow().last(), Some(&100));
        // Another file of the same size, one that is cut off, and one that never ends.
        let longer = format!("{CONTENTS}x");
        let endless = CONTENTS.repeat(100_000);
        for contents in ["a bad boomrust\n", "a new", "", &longer, &endless] {
            let page = Page::new(NEW, contents);
            let result = page.get(&release, false, &|_| {});
            let bytes = contents.len();
            assert!(matches!(result, Err(Problem::NotOurs)), "{bytes} bytes");
            let left = fs::read_dir(page.path("to")).unwrap().count();
            assert_eq!(left, 0, "{bytes} bytes");
        }
    }

    /// The real page may only be reached safely, wherever it sends us.
    #[test]
    fn other_ways_to_the_page_are_refused() {
        assert!(PAGE.starts_with("https://") || option_env!("BOOMRUST_UPDATE_PAGE").is_some());
        let page = Page::new(NEW, CONTENTS);
        let mut source = page.source("0.2.0");
        let address = format!("{}/latest/download/update.txt", source.page);
        source.page = "https://example.invalid".into();
        let to = page.path("to/update.txt");
        let watch = Watch {
            is_cancelled: &AtomicBool::new(false),
            progress: &|_| {},
        };
        let result = source.fetch(&address, &to, MOST_ABOUT, &watch);
        assert!(matches!(result, Err(Problem::NotReached)) && !to.exists());
    }

    /// A server that answers but never sends anything. Only the user ends that at once.
    #[test]
    fn a_download_can_be_cancelled() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let page = format!("http://{}", server.local_addr().unwrap());
        let source = Source::new(&page, TEST_KEY, "0.2.0").unwrap();
        let folder = tempfile::tempdir().unwrap();
        let is_cancelled = AtomicBool::new(false);
        let started = std::time::Instant::now();
        let result = thread::scope(|scope| {
            scope.spawn(|| {
                let _connection = server.accept();
                is_cancelled.store(true, Ordering::Relaxed);
                thread::sleep(Duration::from_millis(500));
            });
            let watch = Watch {
                is_cancelled: &is_cancelled,
                progress: &|_| {},
            };
            source.fetch(&page, &folder.path().join("file"), 1000, &watch)
        });
        assert!(matches!(result, Err(Problem::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
