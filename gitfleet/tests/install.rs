//! Runs the real installer of this system against releases that each test makes in a folder of its own.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const PROGRAMS: [&str; 2] = ["gitfleet", "gf"];

const NO_PROGRAM: &str = if cfg!(windows) {
    "This is not a program."
} else {
    "#!/nowhere/sh\n"
};

struct Release {
    folder: TempDir,
    files: PathBuf,
    prefix: PathBuf,
    temporary: PathBuf,
}

impl Release {
    /// Every path in it has spaces, because the folders of people have them too.
    fn new() -> Self {
        Self::with_programs(&released_program())
    }

    fn with_programs(program: &[u8]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let files = folder.path().join("the release");
        let prefix = folder.path().join("a home").join("programs");
        let temporary = folder.path().join("for a while");
        let package = files.join(package_name());

        fs::create_dir_all(&package).unwrap();
        fs::create_dir_all(&temporary).unwrap();

        for name in PROGRAMS {
            write_program(&package.join(file_name(name)), program);
        }

        fs::write(package.join("LICENSE"), "MIT").unwrap();
        pack(&package);
        fs::remove_dir_all(&package).unwrap();

        let release = Self {
            folder,
            files,
            prefix,
            temporary,
        };

        release.write_checksums();
        release
    }

    fn archive(&self) -> PathBuf {
        self.files.join(archive_name())
    }

    fn write_checksums(&self) {
        let line = format!("{}  {}\n", checksum(&self.archive()), archive_name());

        fs::write(self.files.join("SHA256SUMS"), line).unwrap();
    }

    fn installed(&self, name: &str) -> PathBuf {
        self.prefix.join("bin").join(file_name(name))
    }

    /// The variables of whoever runs the tests stay out, and so does their home.
    fn prepare(&self, mut command: Command) -> Command {
        command
            .env_remove("GITFLEET_VERSION")
            .env("GITFLEET_PREFIX", &self.prefix)
            .env("GITFLEET_RELEASE_BASE", file_url(&self.files))
            .env("HOME", self.folder.path().join("a home"))
            .env("TMPDIR", &self.temporary)
            .env("TEMP", &self.temporary)
            .env("TMP", &self.temporary)
            // Windows PowerShell cannot load the modules of the newer one, which starts the tests in CI.
            .env_remove("PSModulePath")
            .stdin(Stdio::null());

        command
    }

    fn installer(&self) -> Command {
        self.prepare(run_script(&installer_path()))
    }

    fn install(&self) -> Output {
        self.installer().output().unwrap()
    }

    fn assert_installed(&self) {
        let program = released_program();

        for name in PROGRAMS {
            assert_eq!(fs::read(self.installed(name)).unwrap(), program);

            let answer = Command::new(self.installed(name))
                .arg("--version")
                .output()
                .unwrap();

            assert_eq!(text(&answer.stdout).trim(), format!("gitfleet {VERSION}"));
        }

        self.assert_nothing_is_left(PROGRAMS.len());
    }

    /// They answer as the released ones do, but their files differ.
    fn write_older_programs(&self) -> Vec<u8> {
        let mut program = released_program();

        program.extend(b"# An older one.\n");

        for name in PROGRAMS {
            write_program(&self.installed(name), &program);
        }

        program
    }

    fn assert_programs(&self, content: &[u8]) {
        for name in PROGRAMS {
            assert_eq!(fs::read(self.installed(name)).unwrap(), content);
        }

        self.assert_nothing_is_left(PROGRAMS.len());
    }

    fn kept_file(&self, ending: &str) -> PathBuf {
        fs::read_dir(self.prefix.join("bin"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.to_str().unwrap().ends_with(ending))
            .unwrap()
    }

    fn assert_nothing_is_left(&self, programs: usize) {
        assert_eq!(count(&self.prefix.join("bin")), programs);
        assert_eq!(count(&self.temporary), 0);
    }
}

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn installer_path() -> PathBuf {
    repository_root().join(if cfg!(windows) {
        "install.ps1"
    } else {
        "install.sh"
    })
}

fn run_script(script: &Path) -> Command {
    let mut command;

    if cfg!(windows) {
        command = Command::new("powershell");
        command.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ]);
    } else {
        command = Command::new("sh");
    }

    command.arg(script);
    command
}

fn target() -> String {
    let system = match std::env::consts::OS {
        "linux" => "unknown-linux-gnu",
        "macos" => "apple-darwin",
        "windows" => "pc-windows-msvc",
        other => panic!("there is no release for {other}"),
    };

    format!("{}-{system}", std::env::consts::ARCH)
}

fn package_name() -> String {
    format!("gitfleet-v{VERSION}-{}", target())
}

fn archive_name() -> String {
    let ending = if cfg!(windows) { "zip" } else { "tar.gz" };

    format!("{}.{ending}", package_name())
}

fn file_name(program: &str) -> String {
    format!("{program}{}", std::env::consts::EXE_SUFFIX)
}

/// Windows starts only real programs, and elsewhere a script is enough and faster to pack.
fn released_program() -> Vec<u8> {
    if cfg!(windows) {
        fs::read(env!("CARGO_BIN_EXE_gitfleet")).unwrap()
    } else {
        format!("#!/bin/sh\necho 'gitfleet {VERSION}'\n").into_bytes()
    }
}

fn other_program() -> Vec<u8> {
    if cfg!(windows) {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());

        fs::read(system.join("System32").join("hostname.exe")).unwrap()
    } else {
        b"#!/bin/sh\necho 'something else'\n".to_vec()
    }
}

fn write_program(path: &Path, content: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

fn pack(package: &Path) {
    let folder = package.parent().unwrap();

    let mut command = if cfg!(windows) {
        let mut command = Command::new("powershell");

        command
            .env_remove("PSModulePath")
            .env("PACKAGE", package)
            .env("ARCHIVE", folder.join(archive_name()))
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Add-Type -AssemblyName System.IO.Compression.FileSystem; \
                 [IO.Compression.ZipFile]::CreateFromDirectory(\
                 $env:PACKAGE, $env:ARCHIVE, 'Fastest', $true)",
            ]);

        command
    } else {
        let mut command = Command::new("tar");

        command
            .arg("-czf")
            .arg(folder.join(archive_name()))
            .arg("-C")
            .arg(folder)
            .arg(package_name());

        command
    };

    assert!(command.status().unwrap().success());
}

fn checksum(file: &Path) -> String {
    let (mut command, line) = if cfg!(windows) {
        let mut command = Command::new("certutil");

        command.arg("-hashfile").arg(file).arg("SHA256");
        (command, 1)
    } else if cfg!(target_os = "macos") {
        let mut command = Command::new("shasum");

        command.args(["-a", "256"]).arg(file);
        (command, 0)
    } else {
        let mut command = Command::new("sha256sum");

        command.arg(file);
        (command, 0)
    };

    let output = command.output().unwrap();

    text(&output.stdout)
        .lines()
        .nth(line)
        .and_then(|line| line.split_whitespace().next())
        .unwrap()
        .to_string()
}

fn file_url(path: &Path) -> String {
    let path = path
        .to_str()
        .unwrap()
        .replace('\\', "/")
        .replace(' ', "%20");

    if path.starts_with('/') {
        format!("file://{path}")
    } else {
        format!("file:///{path}")
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn count(folder: &Path) -> usize {
    fs::read_dir(folder).map_or(0, Iterator::count)
}

fn assert_succeeded(output: &Output) {
    assert!(output.status.success(), "{}", text(&output.stderr));
}

fn assert_refused(output: &Output, reason: &str) {
    let message = text(&output.stderr);

    assert_eq!(output.status.code(), Some(2), "{message}");
    assert!(message.contains(reason), "{message}");
}

#[test]
fn a_fresh_installation_needs_no_version() {
    let release = Release::new();
    let output = release.install();
    let message = text(&output.stdout);

    assert_succeeded(&output);
    assert!(message.contains(&format!("Installed Gitfleet {VERSION} in ")));
    assert!(message.contains("open a new terminal"));

    release.assert_installed();
}

#[test]
fn a_folder_in_the_path_needs_no_advice() {
    let release = Release::new();
    let mut folders = vec![release.prefix.join("bin")];

    folders.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));

    let path = std::env::join_paths(folders).unwrap();
    let prefix = release.prefix.to_str().unwrap();

    for prefix in [prefix.to_string(), format!("{prefix}/")] {
        let output = release
            .installer()
            .env("PATH", &path)
            .env("GITFLEET_PREFIX", prefix)
            .output()
            .unwrap();

        assert_succeeded(&output);
        assert!(!text(&output.stdout).contains("open a new terminal"));
    }
}

#[test]
fn an_update_replaces_both_programs() {
    let release = Release::new();

    release.write_older_programs();

    let output = release
        .installer()
        .env("GITFLEET_VERSION", VERSION)
        .output()
        .unwrap();

    assert_succeeded(&output);
    release.assert_installed();
}

#[test]
fn a_changed_archive_is_not_installed() {
    let release = Release::new();
    let mut content = fs::read(release.archive()).unwrap();

    content.extend(b"more");
    fs::write(release.archive(), content).unwrap();

    assert_refused(&release.install(), "is not the file that was released");
    release.assert_nothing_is_left(0);
}

#[test]
fn half_an_archive_is_not_installed() {
    let release = Release::new();
    let content = fs::read(release.archive()).unwrap();

    fs::write(release.archive(), &content[..content.len() / 2]).unwrap();

    assert_refused(&release.install(), "is not the file that was released");
    release.assert_nothing_is_left(0);
}

#[test]
fn an_archive_that_cannot_be_unpacked_is_explained() {
    let release = Release::new();

    fs::write(release.archive(), "This is not an archive.").unwrap();
    release.write_checksums();

    let output = release.install();

    assert_refused(&output, "Cannot unpack");
    assert!(text(&output.stderr).contains("to another folder"));
    release.assert_nothing_is_left(0);
}

#[test]
fn a_missing_archive_is_reported() {
    let release = Release::new();

    fs::remove_file(release.archive()).unwrap();

    assert_refused(&release.install(), "Cannot download");

    fs::write(release.files.join("SHA256SUMS"), "").unwrap();

    assert_refused(&release.install(), "This release has no Gitfleet for");

    fs::remove_file(release.files.join("SHA256SUMS")).unwrap();

    assert_refused(&release.install(), "Check the connection");
    release.assert_nothing_is_left(0);
}

#[test]
fn a_program_of_somebody_else_stays() {
    let release = Release::new();

    for name in PROGRAMS {
        let installed = release.installed(name);

        write_program(&installed, &other_program());

        assert_refused(&release.install(), "does not answer as Gitfleet");
        assert_eq!(fs::read(&installed).unwrap(), other_program());

        release.assert_nothing_is_left(1);
        fs::remove_file(installed).unwrap();
    }
}

#[test]
fn a_program_that_does_not_start_replaces_nothing() {
    let release = Release::with_programs(NO_PROGRAM.as_bytes());
    let fresh = release.install();

    assert_refused(&fresh, "does not start on this system");
    assert!(text(&fresh.stderr).contains("cargo install"));
    release.assert_nothing_is_left(0);

    for name in PROGRAMS {
        write_program(&release.installed(name), &released_program());
    }

    assert_refused(&release.install(), "does not start on this system");
    release.assert_installed();
}

#[test]
fn a_version_or_place_that_cannot_be_is_refused() {
    let release = Release::new();

    for version in ["latest", "1.0", "1.0.0/../.."] {
        let output = release
            .installer()
            .env("GITFLEET_VERSION", version)
            .output()
            .unwrap();

        assert_refused(&output, "is no version of Gitfleet");
    }

    for (name, value, reason) in [
        ("GITFLEET_VERSION", "99.0.0", "This release has no"),
        ("GITFLEET_PREFIX", "here", "has to be a full path"),
        (
            "GITFLEET_RELEASE_BASE",
            "http://example.com",
            "must begin with https://",
        ),
    ] {
        let output = release.installer().env(name, value).output().unwrap();

        assert_refused(&output, reason);
    }

    release.assert_nothing_is_left(0);
}

#[test]
fn help_installs_nothing() {
    let release = Release::new();
    let output = release.installer().arg("--help").output().unwrap();

    assert_succeeded(&output);
    assert!(text(&output.stdout).contains("GITFLEET_PREFIX"));
    release.assert_nothing_is_left(0);
}

#[test]
fn half_an_installer_does_nothing() {
    let release = Release::new();
    let whole = fs::read_to_string(installer_path()).unwrap();
    let end = whole.trim_end().rfind('\n').unwrap();
    let half = release
        .folder
        .path()
        .join(if cfg!(windows) { "half.ps1" } else { "half.sh" });

    fs::write(&half, &whole[..end]).unwrap();

    let output = release.prepare(run_script(&half)).output().unwrap();

    assert_eq!(text(&output.stdout), "");
    release.assert_nothing_is_left(0);
}

#[cfg(windows)]
#[test]
fn another_system_is_refused() {
    let release = Release::new();
    let output = release
        .installer()
        .env("OS", "Something_Else")
        .output()
        .unwrap();

    assert_refused(&output, "use install.sh");
    release.assert_nothing_is_left(0);
}

#[cfg(windows)]
mod windows {
    use super::*;

    impl Release {
        /// Runs it where moves of the files that match the pattern fail.
        fn install_without_moves(&self, pattern: &str) -> Output {
            let script = "function Move-Item {
                    param([switch] $Force, [string] $LiteralPath, [string] $Destination)

                    if ($LiteralPath -match $env:NO_MOVE) { throw 'It is locked.' }

                    Microsoft.PowerShell.Management\\Move-Item @PSBoundParameters
                }

                & $env:INSTALLER
                exit $LASTEXITCODE";

            let mut command = Command::new("powershell");

            command
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    script,
                ])
                .env("INSTALLER", installer_path())
                .env("NO_MOVE", pattern);

            self.prepare(command).output().unwrap()
        }
    }

    #[test]
    fn a_failed_move_keeps_both_programs() {
        let release = Release::new();

        assert_refused(
            &release.install_without_moves(r"new\.gitfleet\.exe$"),
            "Cannot write to",
        );

        release.assert_nothing_is_left(0);

        let old = release.write_older_programs();

        assert_refused(
            &release.install_without_moves(r"new\.gitfleet\.exe$"),
            "Cannot write to",
        );

        release.assert_programs(&old);
    }

    #[test]
    fn a_program_that_cannot_be_put_back_is_kept() {
        let release = Release::new();

        for name in PROGRAMS {
            write_program(&release.installed(name), &released_program());
        }

        let output = release.install_without_moves(r"(new|old)\.gitfleet\.exe$");

        assert_refused(&output, "The one from before is");
        assert!(!release.installed("gitfleet").exists());

        let kept = release.kept_file(".old.gitfleet.exe");

        assert_eq!(fs::read(kept).unwrap(), released_program());

        assert_succeeded(&release.install());
        release.assert_installed();
    }
}

#[cfg(unix)]
mod unix {
    use super::*;

    /// Moves everything but the main program, as when another one keeps its name.
    const NO_SECOND_MOVE: &str = r#"
        case "$3" in
            */gitfleet) exit 1 ;;
            *) exec /bin/mv "$@" ;;
        esac"#;

    impl Release {
        /// Runs it where the given commands answer in place of those of the system.
        fn install_with_commands(&self, commands: &[(&str, &str)]) -> Output {
            let folder = self.folder.path().join("commands");

            for (name, script) in commands {
                write_program(
                    &folder.join(name),
                    format!("#!/bin/sh\n{script}\n").as_bytes(),
                );
            }

            let mut folders = vec![folder];

            folders.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));

            self.installer()
                .env("PATH", std::env::join_paths(folders).unwrap())
                .output()
                .unwrap()
        }
    }

    #[test]
    fn it_goes_to_the_home_when_nothing_else_is_said() {
        let release = Release::new();
        let output = release
            .installer()
            .env_remove("GITFLEET_PREFIX")
            .output()
            .unwrap();

        assert_succeeded(&output);

        for name in PROGRAMS {
            let home = release.folder.path().join("a home");

            assert!(home.join(".local/bin").join(name).is_file());
        }
    }

    #[test]
    fn a_failed_move_keeps_both_programs() {
        let release = Release::new();

        assert_refused(
            &release.install_with_commands(&[("mv", NO_SECOND_MOVE)]),
            "Cannot write to",
        );

        release.assert_nothing_is_left(0);

        let old = release.write_older_programs();

        assert_refused(
            &release.install_with_commands(&[("mv", NO_SECOND_MOVE)]),
            "Cannot write to",
        );

        release.assert_programs(&old);
    }

    #[test]
    fn an_interrupted_move_keeps_both_programs() {
        let release = Release::new();
        let old = release.write_older_programs();

        let stop = NO_SECOND_MOVE.replace("exit 1", "kill -TERM $PPID");
        let output = release.install_with_commands(&[("mv", &stop)]);

        assert_eq!(output.status.code(), Some(130));

        release.assert_programs(&old);
    }

    #[test]
    fn an_interruption_does_not_stop_the_way_back() {
        let release = Release::new();
        let old = release.write_older_programs();

        // Ctrl+C reaches the installer and the command that it runs.
        let mv = r#"
            case "$2" in
                *.gf.*.old) kill -TERM $PPID $$ ;;
                *.gitfleet.*) exit 1 ;;
            esac

            exec /bin/mv "$@""#;

        assert_refused(
            &release.install_with_commands(&[("mv", mv)]),
            "Cannot write to",
        );

        release.assert_programs(&old);
    }

    #[test]
    fn an_alias_that_cannot_be_put_back_is_kept() {
        let release = Release::new();
        let old = release.write_older_programs();

        // The first move works, and neither the second one nor the way back does.
        let mv = r#"
            case "$2" in
                *.gf.*.new) exec /bin/mv "$@" ;;
                *) exit 1 ;;
            esac"#;

        let output = release.install_with_commands(&[("mv", mv)]);

        assert_refused(&output, "The gf from before is");

        let kept = release.kept_file(".old");

        assert!(text(&output.stderr).contains(kept.to_str().unwrap()));
        assert_eq!(fs::read(kept).unwrap(), old);
        assert_eq!(fs::read(release.installed("gitfleet")).unwrap(), old);
    }

    #[test]
    fn a_missing_temporary_folder_is_explained() {
        let release = Release::new();
        let output = release
            .installer()
            .env("TMPDIR", release.folder.path().join("nowhere"))
            .output()
            .unwrap();

        assert_refused(&output, "Set TMPDIR to a folder that you can write to");
        assert!(!text(&output.stderr).contains("mktemp"));
        release.assert_nothing_is_left(0);
    }

    /// Without a command that copies, nothing gets into the real folder.
    #[test]
    fn the_root_of_the_system_can_be_the_prefix() {
        let release = Release::new();
        let folder = release.folder.path().join("commands");

        for name in ["cp", "mv"] {
            write_program(&folder.join(name), b"#!/bin/sh\nexit 1\n");
        }

        let mut folders = vec![folder];

        folders.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));

        let output = release
            .installer()
            .env("GITFLEET_PREFIX", "/")
            .env("PATH", std::env::join_paths(folders).unwrap())
            .output()
            .unwrap();

        assert_refused(&output, "Cannot write to /bin.");
    }

    #[test]
    fn an_unknown_system_is_refused() {
        let release = Release::new();

        let system = "[ \"$1\" = -m ] && echo x86_64 || echo Plan9";
        let processor = "[ \"$1\" = -m ] && echo riscv64 || echo Linux";
        let linux = "[ \"$1\" = -m ] && echo x86_64 || echo Linux";
        let musl = "echo 'musl libc (x86_64)' >&2; exit 1";

        assert_refused(
            &release.install_with_commands(&[("uname", system)]),
            "on Linux and macOS",
        );

        assert_refused(
            &release.install_with_commands(&[("uname", processor)]),
            "no build for the processor riscv64",
        );

        assert_refused(
            &release.install_with_commands(&[("uname", linux), ("ldd", musl)]),
            "no build for systems with musl",
        );

        release.assert_nothing_is_left(0);
    }

    #[test]
    fn an_interrupted_download_keeps_what_was_there() {
        let release = Release::new();

        for name in PROGRAMS {
            write_program(&release.installed(name), &released_program());
        }

        // It writes the checksums, but leaves the archive after a few bytes, as a lost connection does.
        let curl = r#"
            for argument; do last=$argument; done

            case "$last" in
                */SHA256SUMS) cp "$RELEASE/SHA256SUMS" "$last" ;;
                *) printf 'half' >"$last"; exit 18 ;;
            esac"#
            .replace("$RELEASE", release.files.to_str().unwrap());

        let output = release.install_with_commands(&[("curl", &curl)]);

        assert_refused(&output, "so nothing was installed");
        release.assert_installed();
    }

    #[test]
    fn an_old_glibc_is_explained() {
        let program = "#!/bin/sh\n\
            echo \"$0: libc.so.6: version \\`GLIBC_2.39' not found\" >&2\n\
            echo \"$0: libc.so.6: version \\`GLIBC_2.4' not found\" >&2\n\
            exit 1\n";

        let newest = Release::with_programs(program.replace("2.39", "2.28").as_bytes());
        let output = newest.install();

        assert_refused(&output, "needs glibc 2.28 or newer");
        assert!(text(&output.stderr).contains("No release runs with an older one"));
        assert!(text(&output.stderr).contains("cargo install"));
        assert!(!text(&output.stderr).contains("Releases after"));

        let release = Release::with_programs(program.as_bytes());
        let output = release.install();

        assert_refused(&output, "needs glibc 2.39 or newer");
        assert!(text(&output.stderr).contains("Releases after 0.2.0"));
        assert!(text(&output.stderr).contains("cargo install"));
        release.assert_nothing_is_left(0);
    }
}
