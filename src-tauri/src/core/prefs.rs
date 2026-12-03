//! The preferences: their defaults, how whatever is on disk becomes a complete
//! set, and how a set reaches the disk without ever being half written.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::filter::js_trim;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub auto_launch: bool,
    pub prefilter_regex: String,
    pub desktop_notifications: bool,
    pub notification_sound: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            auto_launch: false,
            prefilter_regex: String::new(),
            desktop_notifications: true,
            notification_sound: true,
        }
    }
}

/// A partial change: an absent key keeps its value.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreferencePatch {
    pub auto_launch: Option<bool>,
    pub prefilter_regex: Option<String>,
    pub desktop_notifications: Option<bool>,
    pub notification_sound: Option<bool>,
}

impl Preferences {
    pub fn with(&self, patch: PreferencePatch) -> Self {
        Self {
            auto_launch: patch.auto_launch.unwrap_or(self.auto_launch),
            prefilter_regex: patch
                .prefilter_regex
                .map_or_else(|| self.prefilter_regex.clone(), |s| js_trim(&s).to_string()),
            desktop_notifications: patch
                .desktop_notifications
                .unwrap_or(self.desktop_notifications),
            notification_sound: patch.notification_sound.unwrap_or(self.notification_sound),
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Loaded {
    pub preferences: Preferences,
    /// The current file exists but could not be read.
    pub unreadable: bool,
    /// False when `auto_launch` is a guess. The login item is left alone then:
    /// a damaged file must not remove it.
    pub login_item_known: bool,
}

/// Reads the first usable file. `candidates[0]` is the current one, the others
/// are where earlier versions kept theirs.
pub fn load(candidates: &[PathBuf]) -> Loaded {
    let mut unreadable = false;
    for (index, path) in candidates.iter().enumerate() {
        match read(path) {
            Ok(stored) => {
                let (preferences, login_item_known) = complete(&stored);
                return Loaded {
                    preferences,
                    unreadable,
                    login_item_known: login_item_known && !unreadable,
                };
            }
            Err(error) if index == 0 && error.kind() != io::ErrorKind::NotFound => {
                unreadable = true;
                // Best effort: without a copy the next save would erase it.
                let _ = fs::copy(path, backup_path(path));
            }
            Err(_) => {}
        }
    }
    Loaded {
        preferences: Preferences::default(),
        unreadable,
        login_item_known: !unreadable,
    }
}

fn read(path: &Path) -> io::Result<Map<String, Value>> {
    let value: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    // Flat today; nested under "preferences" in the Electron versions.
    let stored = match value {
        Value::Object(mut map) => map.remove("preferences").unwrap_or(Value::Object(map)),
        other => other,
    };
    match stored {
        Value::Object(map) => Ok(map),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

/// Defaults first, stored on top. A missing key has to mean "the behaviour you
/// already had"; a key of the wrong type costs that key only. The flag says
/// whether the login item setting is what the user chose.
fn complete(stored: &Map<String, Value>) -> (Preferences, bool) {
    let default = Preferences::default();
    let flag =
        |key: &str, default: bool| stored.get(key).and_then(Value::as_bool).unwrap_or(default);
    let preferences = Preferences {
        auto_launch: flag("autoLaunch", default.auto_launch),
        prefilter_regex: stored
            .get("prefilterRegex")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        desktop_notifications: flag("desktopNotifications", default.desktop_notifications),
        notification_sound: flag("notificationSound", default.notification_sound),
    };
    let login_item_known = stored.get("autoLaunch").is_none_or(Value::is_boolean);
    (preferences, login_item_known)
}

/// Writes beside the file, then renames over it: an interruption leaves either
/// the old preferences or the new ones.
pub fn save(path: &Path, preferences: &Preferences) -> io::Result<()> {
    #[derive(Serialize)]
    struct Stored<'a> {
        version: u32,
        #[serde(flatten)]
        preferences: &'a Preferences,
    }

    // A symbolic link stays one; what it points to is what gets replaced.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some(directory) = target.parent() {
        fs::create_dir_all(directory)?;
    }
    let mut contents = serde_json::to_string_pretty(&Stored {
        version: 1,
        preferences,
    })?;
    contents.push('\n');

    let temporary = with_suffix(&target, ".tmp");
    let written = File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(contents.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&temporary, &target));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

pub fn backup_path(path: &Path) -> PathBuf {
    with_suffix(path, ".bak")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Never the user's own files: each test gets a directory of its own.
    struct Directory(PathBuf);

    impl Directory {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "watchme-prefs-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn current(&self) -> PathBuf {
            self.0.join("preferences.json")
        }

        fn old(&self) -> PathBuf {
            self.0.join("config.json")
        }

        fn load(&self) -> Loaded {
            load(&[self.current(), self.old()])
        }

        fn load_from(&self, contents: &str) -> Loaded {
            fs::write(self.current(), contents).unwrap();
            self.load()
        }
    }

    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sound(contents: &str) -> Loaded {
        Directory::new().load_from(contents)
    }

    #[test]
    fn no_file_means_the_defaults() {
        let loaded = Directory::new().load();
        assert_eq!(loaded.preferences, Preferences::default());
        assert!(!loaded.unreadable);
        assert!(loaded.login_item_known);
        let defaults = loaded.preferences;
        assert!(!defaults.auto_launch);
        assert!(defaults.desktop_notifications);
        assert!(defaults.notification_sound);
        assert_eq!(defaults.prefilter_regex, "");
    }

    #[test]
    fn a_complete_flat_file_is_read_as_is() {
        let loaded = sound(
            r#"{"autoLaunch":true,"prefilterRegex":"^node","desktopNotifications":false,"notificationSound":false}"#,
        );
        assert_eq!(
            loaded.preferences,
            Preferences {
                auto_launch: true,
                prefilter_regex: "^node".into(),
                desktop_notifications: false,
                notification_sound: false,
            }
        );
    }

    #[test]
    fn settings_absent_from_an_older_file_default_to_on() {
        let loaded = sound(r#"{"autoLaunch":true,"prefilterRegex":"^node"}"#);
        assert!(loaded.preferences.auto_launch);
        assert!(loaded.preferences.desktop_notifications);
        assert!(loaded.preferences.notification_sound);
    }

    #[test]
    fn an_electron_file_is_unwrapped() {
        let directory = Directory::new();
        fs::write(
            directory.old(),
            r#"{"preferences":{"autoLaunch":true,"prefilterRegex":"cargo"}}"#,
        )
        .unwrap();
        let loaded = directory.load();
        assert!(loaded.preferences.auto_launch);
        assert_eq!(loaded.preferences.prefilter_regex, "cargo");
        assert!(loaded.login_item_known);
    }

    #[test]
    fn a_broken_file_is_kept_aside_and_the_login_item_left_alone() {
        let directory = Directory::new();
        let broken = r#"{"autoLaunch":tr"#;
        let loaded = directory.load_from(broken);
        assert_eq!(loaded.preferences, Preferences::default());
        assert!(loaded.unreadable);
        assert!(!loaded.login_item_known);
        assert_eq!(
            fs::read_to_string(backup_path(&directory.current())).unwrap(),
            broken
        );
    }

    #[test]
    fn a_broken_file_still_falls_back_to_the_older_one() {
        let directory = Directory::new();
        fs::write(directory.old(), r#"{"prefilterRegex":"cargo"}"#).unwrap();
        for broken in ["", "[]", "null", r#"{"preferences":3}"#] {
            let loaded = directory.load_from(broken);
            assert_eq!(loaded.preferences.prefilter_regex, "cargo", "{broken}");
            assert!(loaded.unreadable);
            assert!(!loaded.login_item_known);
        }
        assert!(directory.old().exists());
    }

    #[test]
    fn a_wrong_type_costs_its_own_key_only() {
        let loaded = sound(
            r#"{"autoLaunch":"yes","prefilterRegex":"^node","notificationSound":false,"desktopNotifications":0}"#,
        );
        assert_eq!(
            loaded.preferences,
            Preferences {
                prefilter_regex: "^node".into(),
                notification_sound: false,
                ..Preferences::default()
            }
        );
        assert!(!loaded.unreadable);
        assert!(!loaded.login_item_known, "autoLaunch is a guess here");
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let loaded = sound(r#"{"theme":"dark","version":9,"notificationSound":false}"#);
        assert!(!loaded.preferences.notification_sound);
        assert!(loaded.login_item_known);
    }

    #[test]
    fn an_expression_the_regex_crate_would_refuse_survives() {
        let loaded = sound(r#"{"prefilterRegex":"^(?!.*Helper).*node"}"#);
        assert_eq!(loaded.preferences.prefilter_regex, "^(?!.*Helper).*node");
    }

    #[test]
    fn saving_keeps_the_file_readable_by_0_12() {
        let directory = Directory::new();
        let path = directory.0.join("new").join("preferences.json");
        let preferences = Preferences {
            auto_launch: true,
            prefilter_regex: "a|b".into(),
            ..Preferences::default()
        };
        save(&path, &preferences).unwrap();
        let contents = fs::read_to_string(&path).unwrap();
        assert_eq!(
            contents,
            "{\n  \"version\": 1,\n  \"autoLaunch\": true,\n  \"prefilterRegex\": \"a|b\",\n  \"desktopNotifications\": true,\n  \"notificationSound\": true\n}\n"
        );
        assert_eq!(load(std::slice::from_ref(&path)).preferences, preferences);
        assert!(!with_suffix(&path, ".tmp").exists());
    }

    #[test]
    fn a_failed_save_leaves_the_previous_file() {
        let directory = Directory::new();
        fs::write(directory.current(), "before").unwrap();
        // The temporary name is taken by a directory, so it cannot be written.
        fs::create_dir(with_suffix(
            &fs::canonicalize(directory.current()).unwrap(),
            ".tmp",
        ))
        .unwrap();
        assert!(save(&directory.current(), &Preferences::default()).is_err());
        assert_eq!(fs::read_to_string(directory.current()).unwrap(), "before");
    }

    #[test]
    fn a_symbolic_link_stays_one() {
        let directory = Directory::new();
        let real = directory.0.join("dotfiles.json");
        fs::write(&real, "{}").unwrap();
        std::os::unix::fs::symlink(&real, directory.current()).unwrap();
        save(&directory.current(), &Preferences::default()).unwrap();
        assert!(fs::symlink_metadata(directory.current())
            .unwrap()
            .is_symlink());
        assert!(fs::read_to_string(&real).unwrap().contains("autoLaunch"));
    }

    #[test]
    fn a_patch_changes_only_what_it_names() {
        let base = Preferences {
            prefilter_regex: "x".into(),
            ..Preferences::default()
        };
        let patched = base.with(PreferencePatch {
            notification_sound: Some(false),
            ..PreferencePatch::default()
        });
        assert_eq!(patched.prefilter_regex, "x");
        assert!(!patched.notification_sound);
        let trimmed = base.with(PreferencePatch {
            prefilter_regex: Some("  node \u{feff}".into()),
            ..PreferencePatch::default()
        });
        assert_eq!(trimmed.prefilter_regex, "node");
    }
}
