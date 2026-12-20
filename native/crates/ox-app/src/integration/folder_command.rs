// SPDX-License-Identifier: AGPL-3.0-only
//! The command an empty-space click runs (Settings › Files & folders ›
//! Folder views, Dolphin's "Custom Command…"): the line typed in Settings,
//! split into arguments as a shell would split it (`g_shell_parse_argv`)
//! but never run by one, with `{path}` standing for the folder shown as an
//! argument of its own. It runs in that folder, with the folder in
//! `OX_FOLDER` too.
//!
//! A folder's name should never run as code. `{path}` only ever stands for
//! a whole argument, never for part of one, so `sh -c "cd {path}"` is
//! refused. As a best-effort guard against mistakes, `{path}` is also
//! refused where a known code runner (a shell, an interpreter such as
//! Python or Perl, awk, or a terminal's `-e`) would run it as code, also
//! behind wrappers such as `env`, `nice`, `sudo` or `xargs`. A shell gets
//! the path as an argument instead: `sh -c 'cd "$1" && make' sh {path}`.
//!
//! The program is found before it runs, on the host in the absolute
//! folders of `PATH` only, and the command gets that cleaned `PATH`, so
//! neither it nor a wrapper finds a program in the browsed folder through
//! an empty, `.` or relative entry. A relative program path such as
//! `bin/tool` is refused; `~/` stands for the home folder. Inside Flatpak a
//! bare name is left to the host's `PATH`, as `flatpak-spawn --host`
//! finds it.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use gtk::glib;
use ox_core::integration::{spawn_program_with, Sandbox, SYSTEM_PATH};

/// What stands for the folder shown in an empty-space click's command.
pub(crate) const FOLDER_PLACEHOLDER: &str = "{path}";

/// The variable that holds the folder an empty-space click's command runs
/// in.
pub(crate) const FOLDER_VARIABLE: &str = "OX_FOLDER";

/// Why `{path}` may not be part of a word.
const PATH_INSIDE_A_WORD: &str = crate::i18n::message_id(
    "Put {path} in the command as a word of its own, such as --working-directory {path}. The folder is \
     also in $OX_FOLDER, for a shell command such as sh -c 'cd \"$OX_FOLDER\" && make'",
);

/// Why `{path}` may not be code a program runs.
const PATH_AS_CODE: &str = crate::i18n::message_id(
    "{path} cannot be the code a shell or another program runs: a folder's name would run as \
     commands. Pass it as an argument: sh -c 'cd \"$1\" && make' sh {path}",
);

/// Why a program is not given by a path relative to the folder.
const RELATIVE_PROGRAM: &str = crate::i18n::message_id(
    "Give the program by its name or its full path, such as /usr/bin/tool or ~/bin/tool: a relative \
     path would run a program from the folder.",
);

/// Shells: with `-c` among their options, their first operand is code.
const SHELLS: [&str; 15] = [
    "sh", "bash", "rbash", "dash", "zsh", "ksh", "mksh", "fish", "ash", "csh", "tcsh", "yash", "nu", "xonsh",
    "elvish",
];

/// ssh's options that take a value, before the host.
const SSH_VALUE_OPTIONS: &str = "BbcDEeFIiJLlmOoPpQRSWw";

/// Terminals whose `-e` or `-x` runs the command line that follows.
const TERMINALS: [&str; 16] = [
    "xterm",
    "uxterm",
    "konsole",
    "urxvt",
    "rxvt",
    "alacritty",
    "xfce4-terminal",
    "mate-terminal",
    "terminator",
    "kitty",
    "foot",
    "wezterm",
    "gnome-terminal",
    "ptyxis",
    "kgx",
    "tilix",
];

/// Long options whose value is code, for any interpreter or terminal.
const CODE_LONG_OPTIONS: [&str; 7] = [
    "--command",
    "--eval",
    "--exec",
    "--execute",
    "--print",
    "--source",
    "--expression",
];

/// How a program at some word of a command reads code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Runner {
    /// A shell: `-c` makes its first operand code.
    Shell,
    /// awk: its first operand is the program unless `-f` or `-e` gave one.
    Awk,
    /// PowerShell: `-Command`, `-c` or `-EncodedCommand`, in any case and
    /// shortened, take code.
    PowerShell,
    /// An interpreter or terminal: the value of one of these short
    /// options (the last of a cluster, in any case) is code.
    Options(&'static str),
    /// `watch`: every word after it is part of the command it runs.
    Watch,
    /// ssh: every word after the host is part of the remote command.
    Ssh,
}

/// How the program `word` names reads code, if it is a known code runner.
fn runner(word: &str) -> Option<Runner> {
    let name = word.rsplit('/').next().unwrap_or(word);
    let is_python = name
        .strip_prefix("python")
        .is_some_and(|version| version.chars().all(|c| c.is_ascii_digit() || c == '.'));
    Some(match name {
        _ if SHELLS.contains(&name) => Runner::Shell,
        "awk" | "gawk" | "mawk" | "nawk" => Runner::Awk,
        "pwsh" | "powershell" => Runner::PowerShell,
        _ if is_python => Runner::Options("c"),
        "perl" | "ruby" | "lua" | "luajit" | "Rscript" => Runner::Options("e"),
        "node" | "nodejs" => Runner::Options("ep"),
        "php" => Runner::Options("rbe"),
        "su" | "runuser" | "script" | "expect" => Runner::Options("c"),
        "watch" => Runner::Watch,
        "ssh" => Runner::Ssh,
        _ if TERMINALS.contains(&name) => Runner::Options("ex"),
        _ => return None,
    })
}

/// The arguments the command `text` of an empty-space click runs with for
/// `folder`: `text` split as a shell would split it, but never run by
/// one, with every `{path}` that is a word of its own replaced by
/// `folder`'s path, as one argument whatever its name holds.
///
/// # Errors
///
/// The message to show: the line is empty or cannot be split, `{path}`
/// is part of a word, or it is code a known code runner would run.
pub(crate) fn folder_command_arguments(text: &str, folder: &Path) -> Result<Vec<OsString>, String> {
    if text.trim().is_empty() {
        return Err(ox_core::i18n::gettext(
            "Type the command to run in Settings > Files & folders > Folder views.",
        ));
    }
    let words: Vec<String> = glib::shell_parse_argv(text)
        .map_err(|error| error.message().to_owned())?
        .iter()
        // `text` is a Rust string, so every word is UTF-8.
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let is_path = |word: &String| word == FOLDER_PLACEHOLDER;
    if words
        .iter()
        .any(|word| !is_path(word) && word.contains(FOLDER_PLACEHOLDER))
    {
        return Err(ox_core::i18n::gettext_static(PATH_INSIDE_A_WORD).to_owned());
    }
    if (0..words.len()).any(|index| is_path(&words[index]) && runs_as_code(&words, index)) {
        return Err(ox_core::i18n::gettext_static(PATH_AS_CODE).to_owned());
    }
    Ok(words
        .iter()
        .map(|word| {
            if is_path(word) {
                folder.as_os_str().to_owned()
            } else {
                OsString::from(word)
            }
        })
        .collect())
}

/// Whether the word at `index` of `words` is code that a known code runner
/// before it runs, read from each such runner's word, so wrappers in front
/// (`nice`, `sudo`, `xargs -0`, `flatpak-spawn --host`) do not hide it;
/// or a word after `env -S`, which splits a line of its own.
fn runs_as_code(words: &[String], index: usize) -> bool {
    (0..index).any(|start| {
        if is_env_split(words, start) {
            return true;
        }
        runner(&words[start]).is_some_and(|runner| is_code_for(runner, words, start, index))
    })
}

/// Whether `env` at `start` splits its next argument again (`-S`).
fn is_env_split(words: &[String], start: usize) -> bool {
    if words[start].rsplit('/').next() != Some("env") {
        return false;
    }
    let mut index = start + 1;
    while let Some(word) = words.get(index) {
        match word.as_str() {
            "-S" | "--split-string" => return true,
            _ if word.starts_with("-S") || word.starts_with("--split-string=") => return true,
            "-u" | "--unset" | "-C" | "--chdir" | "-a" | "--argv0" => index += 2,
            _ if word.starts_with('-') || word.contains('=') => index += 1,
            _ => return false,
        }
    }
    false
}

/// Whether the word at `index` is code for `runner` at `start`.
fn is_code_for(runner: Runner, words: &[String], start: usize, index: usize) -> bool {
    match runner {
        Runner::Shell => shell_script(words, start) == Some(index),
        Runner::Watch => true,
        Runner::Ssh => ssh_host(words, start).is_some_and(|host| index > host),
        Runner::Awk => awk_program(words, start, index),
        Runner::PowerShell => {
            let before = words[index - 1].to_lowercase();
            let option = before.strip_prefix('-').unwrap_or_default();
            index > start + 1
                && !option.is_empty()
                && (option == "ec"
                    || "command".starts_with(option)
                    || ("encodedcommand".starts_with(option) && option.starts_with('e')))
        }
        Runner::Options(letters) => {
            let before = &words[index - 1];
            index > start + 1 && is_code_option(before, letters)
        }
    }
}

/// Whether `word` is an option whose value is code: a long one such as
/// `--command`, or a cluster of short ones whose last, in any case, is one
/// of `letters`.
fn is_code_option(word: &str, letters: &str) -> bool {
    if word.starts_with("--") {
        return CODE_LONG_OPTIONS.contains(&word);
    }
    word.strip_prefix('-')
        .filter(|flags| !flags.is_empty() && flags.chars().all(|flag| flag.is_ascii_alphabetic()))
        .and_then(|flags| flags.chars().last())
        .is_some_and(|last| letters.contains(last.to_ascii_lowercase()))
}

/// The index of the host ssh at `start` connects to: its first operand,
/// past its options and their values.
fn ssh_host(words: &[String], start: usize) -> Option<usize> {
    let mut index = start + 1;
    while let Some(word) = words.get(index) {
        if word == "--" {
            return words.get(index + 1).map(|_| index + 1);
        }
        let Some(flags) = word.strip_prefix('-').filter(|flags| !flags.is_empty()) else {
            return Some(index);
        };
        // A value-taking option takes the next word unless the value is
        // in the same word (`-p22`).
        let takes_next = flags
            .char_indices()
            .find(|(_, flag)| SSH_VALUE_OPTIONS.contains(*flag))
            .is_some_and(|(at, _)| at + 1 == flags.len());
        index += if takes_next { 2 } else { 1 };
    }
    None
}

/// The index of the script a shell at `start` runs: its first operand once
/// `-c` (or fish's `--command`) is among its options, which may go on
/// after `-c` (`-c -o errexit`) and end with `--`.
fn shell_script(words: &[String], start: usize) -> Option<usize> {
    let mut runs_command = false;
    let mut index = start + 1;
    while let Some(word) = words.get(index) {
        if word == "--" {
            index += 1;
            break;
        }
        if word == "--command" {
            return Some(index + 1);
        }
        if word.starts_with("--") {
            index += 1;
            continue;
        }
        let Some(flags) = word.strip_prefix('-').or_else(|| word.strip_prefix('+')) else {
            break;
        };
        if flags.is_empty() {
            break;
        }
        runs_command |= word.starts_with('-') && flags.to_ascii_lowercase().contains('c');
        // `-o pipefail` and `-O extglob` take the next word.
        if flags.contains(['o', 'O']) {
            index += 1;
        }
        index += 1;
    }
    runs_command.then_some(index)
}

/// Whether the word at `index` is the program awk at `start` runs: the
/// value of `-e` or `--source`, or its first operand when neither they nor
/// `-f` gave one.
fn awk_program(words: &[String], start: usize, index: usize) -> bool {
    let mut has_program = false;
    let mut position = start + 1;
    while let Some(word) = words.get(position) {
        if position == index {
            return !has_program;
        }
        match word.as_str() {
            "--" => {
                position += 1;
                let operand = position;
                return !has_program && operand == index;
            }
            "-f" | "--file" | "-e" | "--source" => {
                if position + 1 == index {
                    return word == "-e" || word == "--source";
                }
                has_program = true;
                position += 2;
                continue;
            }
            "-F" | "-v" | "-i" | "-l" | "--include" | "--load" | "--assign" | "--field-separator" => {
                if position + 1 == index {
                    return false;
                }
                position += 2;
                continue;
            }
            _ if word.starts_with('-') && word.len() > 1 => {}
            // The first operand is the program, or a file after it.
            _ => return false,
        }
        position += 1;
    }
    false
}

/// `arguments` with its program found before it runs: see
/// [`find_program`]. Inside Flatpak a bare name is left as it is, for the
/// host's `PATH`.
///
/// # Errors
///
/// The message to show: as [`find_program`].
pub(crate) fn resolved_command(
    mut arguments: Vec<OsString>,
    sandbox: Sandbox,
) -> Result<Vec<OsString>, String> {
    if let Some(program) = arguments.first_mut() {
        let path = std::env::var_os("PATH");
        *program = find_program(program, &glib::home_dir(), |name| match sandbox {
            Sandbox::Host => on_search_path(name, path.as_deref()),
            Sandbox::Flatpak => Some(PathBuf::from(name)),
        })?;
    }
    Ok(arguments)
}

/// The program `program` names, as the path it runs from: a full path as
/// it is, `~/` in the home folder `home`, and a bare name where `find`
/// finds it; never a path relative to the folder the command runs in.
///
/// # Errors
///
/// The message to show: a relative path, or a name `find` does not find.
fn find_program(
    program: &OsStr,
    home: &Path,
    find: impl Fn(&OsStr) -> Option<PathBuf>,
) -> Result<OsString, String> {
    let bytes = program.as_bytes();
    if let Some(inside_home) = bytes.strip_prefix(b"~/") {
        return Ok(home.join(OsStr::from_bytes(inside_home)).into_os_string());
    }
    if bytes.first() == Some(&b'/') {
        return Ok(program.to_owned());
    }
    if bytes.contains(&b'/') || bytes.is_empty() {
        return Err(ox_core::i18n::gettext_static(RELATIVE_PROGRAM).to_owned());
    }
    find(program).map(PathBuf::into_os_string).ok_or_else(|| {
        ox_core::i18n::format_message(
            "{program} was not found. Install it, or give its full path.",
            &[("program", &program.to_string_lossy())],
        )
    })
}

/// The absolute folders of `path`, a `PATH` value, in order; the system
/// folders without any. Its empty and relative folders, which mean a
/// working folder, are left out.
fn search_folders(path: Option<&OsStr>) -> Vec<PathBuf> {
    let folders: Vec<PathBuf> = path
        .map(|path| {
            std::env::split_paths(path)
                .filter(|folder| folder.is_absolute())
                .collect()
        })
        .unwrap_or_default();
    if folders.is_empty() {
        SYSTEM_PATH.iter().map(PathBuf::from).collect()
    } else {
        folders
    }
}

/// The first executable file called `name` in [`search_folders`] of
/// `path`.
fn on_search_path(name: &OsStr, path: Option<&OsStr>) -> Option<PathBuf> {
    search_folders(path)
        .into_iter()
        .map(|folder| folder.join(name))
        .find(|candidate| {
            std::fs::metadata(candidate)
                .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
        })
}

/// The variables the command gets for `folder`: the folder in `OX_FOLDER`
/// and `PWD`, and on the host `path` (the session's `PATH`) without its
/// empty and relative folders, so a wrapper such as `env`, `nice` or
/// `sudo` does not find a program in the folder either. Inside Flatpak
/// the host's own `PATH` stays.
fn folder_command_environment(
    folder: &Path,
    path: Option<&OsStr>,
    sandbox: Sandbox,
) -> Vec<(&'static str, OsString)> {
    let mut environment = vec![
        (FOLDER_VARIABLE, folder.as_os_str().to_owned()),
        ("PWD", folder.as_os_str().to_owned()),
    ];
    if sandbox == Sandbox::Host {
        let cleaned = std::env::join_paths(search_folders(path)).unwrap_or_default();
        environment.push(("PATH", cleaned));
    }
    environment
}

/// Starts `arguments`, whose program [`resolved_command`] found, in
/// `folder` without waiting for it, with [`folder_command_environment`];
/// on the host inside Flatpak.
///
/// # Errors
///
/// The message to show when the program did not start.
pub(crate) fn run_folder_command(arguments: &[OsString], folder: &Path) -> Result<(), String> {
    let sandbox = Sandbox::detect();
    let environment = folder_command_environment(folder, std::env::var_os("PATH").as_deref(), sandbox);
    let pairs: Vec<(&str, &OsStr)> = environment
        .iter()
        .map(|(name, value)| (*name, value.as_os_str()))
        .collect();
    spawn_program_with(arguments, folder, &pairs, sandbox).map_err(|error| {
        ox_core::i18n::format_message(
            "The command could not be started: {error}",
            &[("error", &error.to_string())],
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(arguments: &[OsString]) -> Vec<&str> {
        arguments
            .iter()
            .map(|argument| argument.to_str().unwrap())
            .collect()
    }

    /// An empty-space click's command is split as a shell splits it, and
    /// `{path}` becomes the folder as one argument, whatever the folder's
    /// name holds: spaces, quotes or what a shell would run.
    ///
    /// parity: VIEW-077
    #[test]
    fn the_folder_takes_the_place_of_path_as_one_argument() {
        let folder = Path::new("/home/anna/My \"odd\" folder; rm -rf ~ $(reboot)");
        let path = folder.to_str().unwrap();

        let plain = folder_command_arguments("code {path}", folder).unwrap();
        let quoted = folder_command_arguments(r#"'my tool' --dir '{path}' "a b" -x"#, folder).unwrap();
        let shell = folder_command_arguments(r#"sh -c 'cd "$1" && make' sh {path}"#, folder).unwrap();
        let without = folder_command_arguments("kitty --single-instance", folder).unwrap();

        assert_eq!(words(&plain), ["code", path]);
        assert_eq!(words(&quoted), ["my tool", "--dir", path, "a b", "-x"]);
        assert_eq!(words(&shell), ["sh", "-c", r#"cd "$1" && make"#, "sh", path]);
        assert_eq!(words(&without), ["kitty", "--single-instance"]);
        assert!(folder_command_arguments("  ", folder).is_err(), "nothing to run");
        assert!(
            folder_command_arguments("code 'unclosed", folder).is_err(),
            "a quote left open"
        );
    }

    /// `{path}` never becomes part of a word, nor, as far as a best-effort
    /// guard sees, the code a known code runner runs, also behind
    /// wrappers; other programs' options are left alone. The messages show
    /// the safe forms.
    ///
    /// parity: VIEW-077
    #[test]
    fn the_folder_is_never_code_a_known_runner_runs() {
        let folder = Path::new("/home/anna/x$(rm -rf ~)");
        let inside = Err(PATH_INSIDE_A_WORD.to_owned());
        let as_code = Err(PATH_AS_CODE.to_owned());
        for command in [
            r#"sh -c "cd {path} && make""#,
            "bash -c 'code {path}'",
            "tool --dir={path}",
            "tool {path}/sub",
            "gnome-terminal --working-directory={path}",
        ] {
            assert_eq!(folder_command_arguments(command, folder), inside, "{command}");
        }
        for command in [
            "sh -c {path}",
            "bash -lc {path}",
            "/usr/bin/zsh -ic {path}",
            "bash -cl {path}",
            "bash -o pipefail -c -- {path}",
            "env FOO=1 -u BAR dash -c {path}",
            "env -a name sh -c -- {path}",
            "env -S 'sh -c' {path}",
            "nohup setsid fish --command {path}",
            "busybox sh -c {path}",
            "nice bash -c -- {path}",
            "sudo sh -cx {path}",
            "timeout 5 bash -c -o errexit {path}",
            "xargs -0 sh -c -- {path}",
            "flatpak-spawn --host sh -c -- {path}",
            "rbash -c {path}",
            "nu -c {path}",
            "xonsh -c {path}",
            "elvish -c {path}",
            "su -c {path} anna",
            "su - anna -c {path}",
            "runuser -u anna -- sh -c {path}",
            "runuser -l anna -c {path}",
            "script -q -c {path} /dev/null",
            "script --command {path}",
            "expect -c {path}",
            "watch {path}",
            "watch -n 2 ls {path}",
            "ssh nas {path}",
            "ssh -p 22 -i ~/.ssh/key nas ls {path}",
            "ssh -p22 -t nas -- cd {path}",
            "python3 -c {path}",
            "python3.12 -Ic {path}",
            "perl -e {path}",
            "perl -E {path}",
            "perl -lne {path}",
            "ruby -e {path}",
            "node -p {path}",
            "node --print {path}",
            "node --eval {path}",
            "php -r {path}",
            "lua -e {path}",
            "Rscript -e {path}",
            "pwsh -Command {path}",
            "pwsh -c {path}",
            "pwsh -Com {path}",
            "pwsh -EncodedCommand {path}",
            "awk {path}",
            "gawk -F: {path}",
            "awk -v x=1 -- {path}",
            "gawk -e {path}",
            "xterm -e {path}",
            "konsole -e bash -c {path}",
            "xfce4-terminal -x {path}",
            "alacritty --command {path}",
        ] {
            assert_eq!(folder_command_arguments(command, folder), as_code, "{command}");
        }
        for command in [
            "sh -c 'ls \"$1\"' sh {path}",
            "sh -s {path}",
            "bash script.sh {path}",
            "env LANG=C konsole --workdir {path}",
            "du -sc {path}",
            "ls -lc {path}",
            "grep -rle x {path}",
            "wc -c {path}",
            "gdb -ex run {path}",
            "awk -f prog.awk {path}",
            "awk '{ print }' {path}",
            "python3 script.py {path}",
            "konsole --workdir {path} -e htop",
            "script -q typescript {path}",
            "scp {path} nas:backup/",
        ] {
            assert!(folder_command_arguments(command, folder).is_ok(), "{command}");
        }
        assert!(PATH_AS_CODE.contains(r#"sh -c 'cd "$1" && make' sh {path}"#));
        assert!(PATH_INSIDE_A_WORD.contains("--working-directory {path}"));
        assert!(PATH_INSIDE_A_WORD.contains("$OX_FOLDER"));
    }

    /// The program is found before it runs, never in the folder it runs
    /// in: only the absolute folders of `PATH` count, `~/` is the home
    /// folder, a full path stays, and a relative path is refused.
    ///
    /// parity: VIEW-077
    #[test]
    fn the_program_is_never_found_in_the_folder_it_runs_in() {
        let bin = tempfile::tempdir().expect("a folder for programs");
        let browsed = tempfile::tempdir().expect("a browsed folder");
        let executable = |path: PathBuf| {
            std::fs::write(&path, "#!/bin/sh\n").expect("a program");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("executable");
        };
        executable(browsed.path().join("ox-only-in-the-folder"));
        executable(browsed.path().join("tool"));
        executable(bin.path().join("tool"));
        std::fs::write(bin.path().join("plain"), "").expect("a file that does not run");
        let home = Path::new("/home/anna");
        let path_with = |folders: &[&str]| std::env::join_paths(folders).unwrap();
        let find = |program: &str, path: &OsStr| {
            find_program(OsStr::new(program), home, |name| on_search_path(name, Some(path)))
        };

        // "", "." and a relative folder mean the working folder, where the
        // browsed folder's tool would be found first; they are passed by.
        let working = std::env::current_dir().expect("a working folder");
        let up = "../".repeat(working.components().count() - 1);
        let relative = format!("{up}{}", browsed.path().strip_prefix("/").unwrap().display());
        assert!(
            Path::new(&relative).join("tool").is_file(),
            "the relative entry leads to the browsed folder"
        );
        let unsafe_path = path_with(&["", ".", &relative, bin.path().to_str().unwrap()]);
        assert_eq!(
            find("tool", &unsafe_path),
            Ok(bin.path().join("tool").into_os_string())
        );
        let only_working = path_with(&["", ".", &relative]);
        assert!(
            find("ox-only-in-the-folder", &only_working).is_err(),
            "the system folders only"
        );
        assert_eq!(
            find("plain", &unsafe_path),
            Err("plain was not found. Install it, or give its full path.".to_owned()),
            "a file without the right to run is no program"
        );
        assert_eq!(find("/opt/tool", &unsafe_path), Ok(OsString::from("/opt/tool")));
        assert_eq!(
            find("~/bin/tool", &unsafe_path),
            Ok(OsString::from("/home/anna/bin/tool"))
        );
        for relative in ["./tool", "bin/tool", "../tool"] {
            assert_eq!(
                find(relative, &unsafe_path),
                Err(RELATIVE_PROGRAM.to_owned()),
                "{relative}"
            );
        }

        // The command, and any wrapper in it, gets the cleaned PATH on the
        // host; inside Flatpak the host's own PATH stays, and a bare name
        // is left for it.
        let folder = Path::new("/home/anna/Projects");
        let host = folder_command_environment(folder, Some(&unsafe_path), Sandbox::Host);
        let cleaned = std::env::join_paths([bin.path()]).unwrap();
        assert!(host.contains(&("PATH", cleaned)), "{host:?}");
        assert!(host.contains(&("OX_FOLDER", folder.as_os_str().to_owned())));
        let flatpak = folder_command_environment(folder, Some(&unsafe_path), Sandbox::Flatpak);
        assert!(flatpak.iter().all(|(name, _)| *name != "PATH"), "{flatpak:?}");
        let bare = resolved_command(vec![OsString::from("my-tool")], Sandbox::Flatpak);
        assert_eq!(bare, Ok(vec![OsString::from("my-tool")]));
        assert_eq!(
            resolved_command(vec![OsString::from("bin/tool")], Sandbox::Flatpak),
            Err(RELATIVE_PROGRAM.to_owned())
        );
    }
}
