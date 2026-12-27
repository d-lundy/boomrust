//! Starting at login, with a file in the folder that all desktops know.

use std::path::{Path, PathBuf};

use super::{bus::APP_ID, system};
use crate::core::files;

fn file() -> PathBuf {
    let folder = system::config_folder().join("autostart");
    folder.join(format!("{APP_ID}.desktop"))
}

pub fn is_on() -> bool {
    std::fs::read_to_string(file()).is_ok_and(|text| is_active(&text))
}

/// Desktops do not delete the file when the user turns it off in their settings.
fn is_active(text: &str) -> bool {
    let is_off = |line: &str| {
        let line = line.replace(' ', "").to_ascii_lowercase();
        line == "hidden=true" || line == "x-gnome-autostart-enabled=false"
    };
    !text.lines().any(is_off)
}

pub fn set(on: bool) -> Result<(), String> {
    let file = file();
    if !on {
        return match std::fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(files::reason(&error))
            }
            _ => Ok(()),
        };
    }
    let program = std::env::current_exe().map_err(|error| files::reason(&error))?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|error| files::reason(&error))?;
    }
    files::replace(&file, entry(&program)?.as_bytes())
}

fn entry(program: &Path) -> Result<String, String> {
    let program = program.to_str().filter(|path| !path.contains(['\n', '\r']));
    let program = program.ok_or("boomrust is in a folder with a name that can't be used here.")?;
    // The rules for `Exec`, and then those for every text in such a file.
    let mut quoted = String::new();
    for letter in program.chars() {
        match letter {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', letter]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(letter),
        }
    }
    let quoted = quoted.replace('\\', "\\\\");
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=boomrust\nIcon={APP_ID}\nExec=\"{quoted}\" --at-login\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_starts_this_program() {
        let text = entry(Path::new("/opt/a b/$c%/boomrust")).unwrap();
        assert!(
            text.contains("Exec=\"/opt/a b/\\\\$c%%/boomrust\" --at-login\n"),
            "{text}"
        );
        assert!(is_active(&text));
        assert!(!is_active(&format!("{text}Hidden = true\n")));
        assert!(!is_active(&format!(
            "{text}X-GNOME-Autostart-enabled=false"
        )));
        assert!(entry(Path::new("/a\nb")).is_err());
    }
}
