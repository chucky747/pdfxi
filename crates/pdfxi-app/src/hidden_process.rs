//! Background helper programs that must not show a console window (BUG-211).
//!
//! The viewer has no console of its own, so Windows opens a new one for every
//! console program it starts, even when the output is redirected. Start such
//! programs only through [`hidden_command`]. Programs the user asked to see,
//! such as File Explorer, are started directly.

use std::ffi::OsStr;
use std::process::Command;

/// The Windows `CREATE_NO_WINDOW` process creation flag.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A command for `program` that never shows a console window.
pub(crate) fn hidden_command(program: impl AsRef<OsStr>) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::Path;

    /// Count direct process launches in the shipped part of every source file.
    fn launches(folder: &Path, root: &Path, found: &mut BTreeMap<String, usize>) {
        for entry in std::fs::read_dir(folder).expect("read the sources") {
            let path = entry.expect("source entry").path();
            if path.is_dir() {
                launches(&path, root, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let text = std::fs::read_to_string(&path).expect("read a source file");
                let count = text
                    .lines()
                    .take_while(|line| !line.starts_with("mod tests"))
                    .filter(|line| {
                        line.contains(" Command::new(") || line.contains(":Command::new(")
                    })
                    .count();
                if count > 0 {
                    let name = path.strip_prefix(root).expect("below the root");
                    found.insert(name.to_string_lossy().replace('\\', "/"), count);
                }
            }
        }
    }

    /// A new direct launch has to be judged here: hidden, or meant to be seen.
    #[test]
    fn background_programs_are_started_without_a_console_window() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = BTreeMap::new();
        launches(&root, &root, &mut found);
        let expected = BTreeMap::from([
            ("hidden_process.rs".to_owned(), 1),
            // The file manager is a window the user asked for.
            ("ui.rs".to_owned(), 1),
            // The mail program openers of macOS and Linux.
            ("shell/sign_request.rs".to_owned(), 2),
        ]);
        assert_eq!(found, expected);
    }

    /// The child reports its own console window: there is none.
    #[cfg(windows)]
    #[test]
    fn a_hidden_child_has_no_console_window() {
        let script = "$t = Add-Type -PassThru -Name W -Namespace P -MemberDefinition \
                      '[DllImport(\"kernel32.dll\")] public static extern System.IntPtr GetConsoleWindow();'; \
                      $t::GetConsoleWindow().ToInt64()";
        let output = super::hidden_command("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .output()
            .expect("run the hidden child");
        assert!(output.status.success(), "{output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "0");
    }
}
