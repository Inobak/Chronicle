//! Automatic backups run without a window: a failure is kept in `failure.json` until a later
//! backup succeeds, shown by the app, and announced once by a desktop notification.

use std::{collections::BTreeSet, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Failure {
    /// Latest failure, in Unix time.
    pub at: i64,
    /// Games that could not be backed up.
    pub games: BTreeSet<String>,
    /// Why nothing could run at all (backup folder unreachable, unreadable config...).
    pub message: Option<String>,
}

impl Failure {
    /// Adds a failure. Returns whether it says something new.
    fn add(&mut self, games: impl IntoIterator<Item = String>, message: Option<String>, now: i64) -> bool {
        let mut new = false;
        for game in games {
            new |= self.games.insert(game);
        }
        if message.is_some() && message != self.message {
            self.message = message;
            new = true;
        }
        self.at = now;
        new
    }

    /// Games that are now backed up. The engine ran, so the general error is over too.
    /// Returns whether nothing is left.
    fn solve<'a>(&mut self, games: impl IntoIterator<Item = &'a String>) -> bool {
        for game in games {
            self.games.remove(game);
        }
        self.message = None;
        self.games.is_empty()
    }
}

fn file() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("ludusavi-ui").join("failure.json")
}

pub fn current() -> Option<Failure> {
    serde_json::from_str(&std::fs::read_to_string(file()).ok()?).ok()
}

fn save(failure: &Failure) {
    let path = file();
    let Ok(text) = serde_json::to_string_pretty(failure) else { return };
    // In two steps: the app and the timer never see half a file.
    let new = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = std::fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| std::fs::write(&new, text))
        .and_then(|_| std::fs::rename(&new, &path));
    if let Err(e) = result {
        eprintln!("{}: {e}", path.display());
    }
}

pub fn clear() {
    let _ = std::fs::remove_file(file());
}

pub fn solve<'a>(games: impl IntoIterator<Item = &'a String>) {
    let Some(mut failure) = current() else { return };
    if failure.solve(games) {
        clear();
    } else {
        save(&failure);
    }
}

pub fn report(games: Vec<String>, message: Option<String>) {
    let mut failure = current().unwrap_or_default();
    let new = failure.add(games, message, chrono::Utc::now().timestamp());
    save(&failure);
    // The timer can fail every hour for the same reason: say it once.
    if new {
        notify(&failure);
    }
}

fn notify(failure: &Failure) {
    let title = if crate::tray::is_french() { "Sauvegarde automatique en échec" } else { "Automatic backup failed" };
    let body = match &failure.message {
        Some(message) => message.clone(),
        None => failure.games.iter().cloned().collect::<Vec<_>>().join(", "),
    };
    let result = notify_rust::Notification::new().appname("Chronicle").summary(title).body(&body).icon("chronicle").show();
    if let Err(e) = result {
        eprintln!("Notification: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announces_only_what_is_new_and_forgets_what_is_solved() {
        let game = |x: &str| x.to_string();
        let mut f = Failure::default();
        assert!(f.add([game("A")], None, 1));
        assert!(!f.add([game("A")], None, 2));
        assert!(f.add([game("B")], None, 3));
        assert!(f.add([], Some(game("no drive")), 4));
        assert!(!f.add([], Some(game("no drive")), 5));
        assert!(!f.solve([&game("A")]));
        assert_eq!(f.message, None);
        assert!(f.solve([&game("B")]));
    }
}
