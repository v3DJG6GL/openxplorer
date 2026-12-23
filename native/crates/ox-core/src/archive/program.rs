// SPDX-License-Identifier: AGPL-3.0-only
//! Running a program the system has to read an archive with, as nothing
//! that decodes untrusted data should run with the user's rights.
//!
//! A program runs in bubblewrap, with no network, no other process, none
//! of the user's files and no writable folder, seeing the archive only
//! through its standard input; and within `prlimit` and `nice`.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::OnceLock;

/// How much lower a [`Limits::is_nice`] program's priority is than the
/// app's.
const NICENESS: &str = "10";
/// The system folders the sandbox shows read-only, as the thumbnailers'
/// sandbox does: as links into `/usr` on a merged system.
const SYSTEM_FOLDERS: [&str; 5] = ["/bin", "/sbin", "/lib", "/lib32", "/lib64"];
/// The system files and folders shown read-only when this computer has
/// them: the linker's cache, Debian's alternatives and NixOS's store.
const SYSTEM_EXTRAS: [&str; 4] = [
    "/etc/ld.so.cache",
    "/etc/alternatives",
    "/nix/store",
    "/run/current-system",
];
/// Where a program may live to be run in the sandbox as it is.
const SYSTEM_PREFIXES: [&str; 3] = ["/usr/", "/nix/store/", "/run/current-system/"];
/// Where the system's own programs are, on a usual system and on NixOS.
const PROGRAM_FOLDERS: [&str; 3] = ["/usr/bin", "/bin", "/run/current-system/sw/bin"];

/// What a program may use.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    /// The most data memory, in bytes.
    pub(super) memory: u64,
    /// Whether it gives way to other programs, the app among them.
    pub(super) is_nice: bool,
}

/// A running program and its output.
pub(super) struct Running {
    pub(super) child: Child,
    pub(super) stdout: ChildStdout,
}

impl Drop for Running {
    fn drop(&mut self) {
        // The sandbox ends with bubblewrap (`--die-with-parent`); the
        // thread feeding it ends at its next write.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The program `name` in the system's own folders, never in one a `PATH`
/// adds, which may be the user's.
pub(super) fn system_program(name: &str) -> Option<PathBuf> {
    PROGRAM_FOLDERS
        .iter()
        .filter_map(|folder| Path::new(folder).join(name).canonicalize().ok())
        .find(|program| is_in_system(program) && program.is_file())
}

/// Whether `program` is in the system's folders, which the sandbox shows.
fn is_in_system(program: &Path) -> bool {
    let program = program.as_os_str().as_encoded_bytes();
    SYSTEM_PREFIXES
        .iter()
        .any(|prefix| program.starts_with(prefix.as_bytes()))
}

/// [`command`], or `None` where this computer cannot keep `program` in a
/// sandbox and within its memory limit.
pub(super) fn sandboxed_command(program: &Path, arguments: &[&OsStr], limits: Limits) -> Option<Command> {
    (sandbox().is_some() && limiters().prlimit.is_some()).then(|| command(program, arguments, limits))
}

/// The command that runs `program` with `arguments` in the sandbox,
/// within `limits`, with a clean environment.
pub(super) fn command(program: &Path, arguments: &[&OsStr], limits: Limits) -> Command {
    let mut words = limits.words();
    match sandbox() {
        Some(sandbox) => {
            words.extend(sandbox.arguments(program));
            words.push(program.as_os_str().to_owned());
        }
        None => words.push(program.as_os_str().to_owned()),
    }
    words.extend(arguments.iter().map(|word| (*word).to_owned()));
    let mut command = Command::new(&words[0]);
    command
        .args(&words[1..])
        .env_clear()
        .env("LC_ALL", "C.UTF-8")
        .env("PATH", "/usr/bin:/bin")
        .current_dir("/");
    command
}

/// The programs that set limits, when this computer has them.
struct Limiters {
    prlimit: Option<PathBuf>,
    nice: Option<PathBuf>,
}

fn limiters() -> &'static Limiters {
    static LIMITERS: OnceLock<Limiters> = OnceLock::new();
    LIMITERS.get_or_init(|| Limiters {
        prlimit: glib::find_program_in_path("prlimit"),
        nice: glib::find_program_in_path("nice"),
    })
}

impl Limits {
    /// The words that start the next program within `prlimit`'s and
    /// `nice`'s limits, when this computer has them: [`Self::memory`] of
    /// data, no core dump and a lower priority.
    fn words(self) -> Vec<OsString> {
        let mut words = Vec::new();
        if let Some(prlimit) = &limiters().prlimit {
            let hard = rustix::process::getrlimit(rustix::process::Resource::Data).maximum;
            let data = hard.map_or(self.memory, |hard| hard.min(self.memory));
            words.extend([
                prlimit.clone().into_os_string(),
                format!("--data={data}").into(),
                "--core=0".into(),
                "--".into(),
            ]);
        }
        if let Some(nice) = limiters().nice.as_ref().filter(|_| self.is_nice) {
            words.extend([
                nice.clone().into_os_string(),
                "-n".into(),
                NICENESS.into(),
                "--".into(),
            ]);
        }
        words
    }
}

/// bubblewrap, when it can make its sandbox here.
#[derive(Debug, Clone)]
struct Sandbox {
    bwrap: PathBuf,
}

impl Sandbox {
    /// bubblewrap's words before the program: the system read-only, a
    /// `/proc` and `/dev` of its own, every namespace unshared, ending
    /// with the app. The program is shown read-only where it is when it
    /// is not in the system's folders.
    fn arguments(&self, program: &Path) -> Vec<OsString> {
        let mut words: Vec<OsString> = vec![self.bwrap.clone().into_os_string()];
        let mut add = |items: &[&OsStr]| words.extend(items.iter().map(|item| (*item).to_owned()));
        let word = OsStr::new;
        add(&[word("--ro-bind"), word("/usr"), word("/usr")]);
        for extra in SYSTEM_EXTRAS {
            add(&[word("--ro-bind-try"), word(extra), word(extra)]);
        }
        for folder in SYSTEM_FOLDERS {
            if let Ok(target) = std::fs::read_link(folder) {
                add(&[word("--symlink"), target.as_os_str(), word(folder)]);
            } else if Path::new(folder).is_dir() {
                add(&[word("--ro-bind"), word(folder), word(folder)]);
            }
        }
        if !is_in_system(program) {
            add(&[word("--ro-bind"), program.as_os_str(), program.as_os_str()]);
        }
        add(&[
            word("--proc"),
            word("/proc"),
            word("--dev"),
            word("/dev"),
            word("--chdir"),
            word("/"),
            word("--unshare-all"),
            word("--die-with-parent"),
            word("--new-session"),
            word("--"),
        ]);
        words
    }
}

/// The sandbox of this computer, tried once with `true`, since a
/// container or a strict kernel may refuse the namespaces bubblewrap
/// needs; `None` runs the programs within their limits alone, as inside
/// a Flatpak, which is a sandbox itself.
fn sandbox() -> Option<Sandbox> {
    static SANDBOX: OnceLock<Option<Sandbox>> = OnceLock::new();
    SANDBOX
        .get_or_init(|| {
            let bwrap = glib::find_program_in_path("bwrap")?;
            let probe = glib::find_program_in_path("true")?.canonicalize().ok()?;
            let sandbox = Sandbox { bwrap };
            let mut words = sandbox.arguments(&probe);
            words.push(probe.into_os_string());
            let works = Command::new(&words[0])
                .args(&words[1..])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success());
            if !works {
                glib::g_warning!(
                    crate::LOG_DOMAIN,
                    "bubblewrap cannot make its sandbox here: a program that reads RAR archives runs without it"
                );
            }
            works.then_some(sandbox)
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the system's own folders count, not one whose name starts the
    /// same and none of the user's.
    ///
    /// parity: ARC-024
    #[test]
    fn a_system_program_is_in_the_systems_folders() {
        for program in ["/usr/bin/zstd", "/nix/store/abc-zstd/bin/zstd"] {
            assert!(is_in_system(Path::new(program)), "{program}");
        }
        for program in [
            "/home/demo/bin/zstd",
            "/usrlocal/zstd",
            "/tmp/usr/bin/zstd",
            "zstd",
        ] {
            assert!(!is_in_system(Path::new(program)), "{program}");
        }
        assert_eq!(system_program("no-such-program"), None);
        assert!(system_program("sh").is_some());
    }

    /// What a program sees in the sandbox: neither the user's folders nor
    /// the network, and no other process.
    ///
    /// parity: ARC-005
    #[test]
    fn a_program_sees_no_user_files_and_no_network() {
        let limits = Limits {
            memory: 1 << 28,
            is_nice: false,
        };
        let shell = system_program("sh").expect("a shell");
        let script = OsStr::new("ls -A /; echo; readlink /proc/self/ns/net; echo /proc/[0-9]*");
        let Some(mut command) = sandboxed_command(&shell, &[OsStr::new("-c"), script], limits) else {
            eprintln!("there is no sandbox here: nothing is checked");
            return;
        };
        let output = command.output().expect("runs");
        let output = String::from_utf8(output.stdout).expect("text");
        let (folders, rest) = output.split_once("\n\n").expect("the folders");

        let seen: Vec<&str> = folders.lines().collect();
        assert!(seen.contains(&"usr"), "{seen:?}");
        for hidden in ["home", "root", "tmp", "var", "mnt", "media", "srv"] {
            assert!(!seen.contains(&hidden), "{seen:?}");
        }
        let (network, processes) = rest.split_once('\n').expect("the network");
        let own = std::fs::read_link("/proc/self/ns/net").expect("the app's network");
        assert!(network.starts_with("net:"), "{network}");
        assert_ne!(Path::new(network), own);
        assert!(processes.split_whitespace().count() <= 3, "{processes}");
    }

    /// A program gets none of the app's environment, which may hold the
    /// user's secrets or change what it does (`XZ_OPT`), and is in a
    /// session of its own, so that it cannot type into the app's terminal.
    ///
    /// parity: ARC-005
    #[test]
    fn a_program_gets_a_clean_environment_and_its_own_session() {
        let limits = Limits {
            memory: 1 << 28,
            is_nice: false,
        };
        assert!(std::env::vars_os().any(|(name, _)| name == "HOME"));
        let shell = system_program("sh").expect("a shell");
        let script = OsStr::new("cut -d ' ' -f 6 /proc/self/stat; env");
        let arguments = [OsStr::new("-c"), script];
        let output = command(&shell, &arguments, limits).output().expect("runs");
        let output = String::from_utf8(output.stdout).expect("text");
        let (session, variables) = output.split_once('\n').expect("the session");

        let names = variables.lines().filter_map(|line| line.split_once('='));
        for (name, value) in names {
            // The shell and the sandbox set the last three.
            assert!(
                ["LC_ALL", "PATH", "PWD", "SHLVL", "_"].contains(&name),
                "{name}={value}"
            );
        }
        assert!(variables.contains("LC_ALL=C.UTF-8"), "{variables}");
        // A session from outside the sandbox is 0 in it.
        if sandbox().is_some() {
            assert_ne!(session, "0");
        }
    }
}
