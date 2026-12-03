//! Every sentence the core hands to the menu bar, to notifications, or to the
//! page.

/// Past this the badge would start stretching the menu bar, so it caps. The
/// tooltip still reports the real count.
const BADGE_CAP: usize = 99;

pub const LOADING: &str = "Loading processes…";
pub const SAVE_FAILED: &str = "Failed to save preferences.";
pub const LOGIN_ITEM_FAILED: &str = "Preferences saved, but the login item could not be set. You may need to grant permission in System Settings.";
pub const LOGIN_ITEM_FAILED_AT_LAUNCH: &str =
    "The login item could not be set. You may need to grant permission in System Settings.";
pub const PREFERENCES_RESET: &str =
    "Preferences could not be read. The file was kept as preferences.json.bak.";
pub const LIST_FAILED: &str = "The process list could not be read.";
pub const NOTIFICATION_FAILED: &str = "The last notification may not have been shown.";
pub const EXPRESSION_TOO_SLOW: &str =
    "The expression in Preferences takes too long, so it is ignored.";

pub const ENDED_TITLE: &str = "Process Ended";
pub const APP_TITLE: &str = "WatchMe";

pub fn tray_badge(count: usize) -> String {
    match count {
        0 => String::new(),
        1..=BADGE_CAP => count.to_string(),
        _ => format!("{BADGE_CAP}+"),
    }
}

pub fn tray_tooltip(count: usize) -> String {
    format!("WatchMe - Monitoring {}", processes(count))
}

pub fn ended_body(name: &str, pid: u32) -> String {
    format!("Process \"{name}\" (PID {pid}) has ended.")
}

pub fn invalid_expression(reason: &str) -> String {
    format!("Not a valid expression: {reason}")
}

pub fn watched(count: usize) -> String {
    format!("{count} watched")
}

/// Heading of the watched section. The total is always the real one: a filter
/// hides rows, it does not stop watching them.
pub fn watched_heading(shown: usize, total: usize) -> String {
    if shown == total {
        watched(total)
    } else {
        format!("{shown} of {}", watched(total))
    }
}

pub fn others_heading(filtered: bool) -> &'static str {
    if filtered {
        "Matches"
    } else {
        "All processes"
    }
}

pub fn status(shown: usize, total: usize, watching: usize) -> String {
    let mut text = if shown == total {
        processes(total)
    } else {
        format!("{shown} of {total} processes")
    };
    if watching > 0 {
        text.push_str("  ·  ");
        text.push_str(&watched(watching));
    }
    text
}

fn processes(count: usize) -> String {
    format!("{count} process{}", if count == 1 { "" } else { "es" })
}

/// Title and hint of the panel when no row is left to show.
pub fn empty_state(filter: &str, prefiltered: bool, total: usize) -> (&'static str, String) {
    if !filter.is_empty() {
        (
            "No matching processes",
            format!("Nothing in {total} running processes matches “{filter}”."),
        )
    } else if prefiltered {
        (
            "Everything is filtered out",
            "The expression in Preferences excludes every running process.".to_string(),
        )
    } else {
        (
            "No processes found",
            "Nothing is running that WatchMe can see.".to_string(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_badge_is_the_count_and_caps() {
        assert_eq!(tray_badge(0), "");
        assert_eq!(tray_badge(1), "1");
        assert_eq!(tray_badge(99), "99");
        assert_eq!(tray_badge(100), "99+");
        assert_eq!(tray_badge(4321), "99+");
    }

    #[test]
    fn the_tooltip_pluralises_and_never_caps() {
        assert_eq!(tray_tooltip(0), "WatchMe - Monitoring 0 processes");
        assert_eq!(tray_tooltip(1), "WatchMe - Monitoring 1 process");
        assert_eq!(tray_tooltip(150), "WatchMe - Monitoring 150 processes");
    }

    #[test]
    fn the_status_bar_keeps_its_wording() {
        assert_eq!(status(1, 1, 0), "1 process");
        assert_eq!(status(612, 612, 2), "612 processes  ·  2 watched");
        assert_eq!(status(1, 612, 0), "1 of 612 processes");
        assert_eq!(status(0, 1, 1), "0 of 1 processes  ·  1 watched");
    }

    #[test]
    fn a_hidden_watched_process_stays_in_the_heading() {
        assert_eq!(watched_heading(2, 2), "2 watched");
        assert_eq!(watched_heading(1, 2), "1 of 2 watched");
    }

    #[test]
    fn empty_states_put_the_filter_first() {
        assert_eq!(
            empty_state("zzz", true, 612),
            (
                "No matching processes",
                "Nothing in 612 running processes matches “zzz”.".to_string()
            )
        );
        assert_eq!(empty_state("", true, 612).0, "Everything is filtered out");
        assert_eq!(empty_state("", false, 0).0, "No processes found");
    }

    #[test]
    fn the_notification_names_the_process() {
        assert_eq!(
            ended_body("cargo", 8841),
            "Process \"cargo\" (PID 8841) has ended."
        );
    }
}
