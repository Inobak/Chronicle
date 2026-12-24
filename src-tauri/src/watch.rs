//! While the app is open (window or tray), the system tells us when a save file changes.
//!
//! - The window is told at once, and scans only the games concerned.
//! - The game is backed up once it has stopped writing for a few minutes, but not more often than
//!   its automatic backup interval: a game that saves all the time would otherwise push the older
//!   backups out of the retention limit.
//!
//! The timer stays useful when the app is closed, and for what could be missed here.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

use ludusavi::{
    api::{Finality, Ludusavi, parameters},
    report::{ApiGame, ApiOutput},
    scan::OperationStepDecision,
};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher, event::ModifyKind};
use tauri::{AppHandle, Emitter, Manager};

use crate::{AppState, failure, schedule};

/// A game often writes several files in a row: wait for the end, but not forever.
const SETTLE: Duration = Duration::from_secs(3);
const SETTLE_MAX: Duration = Duration::from_secs(10);
/// Least time between two scans of the same game.
const SCAN_EVERY: Duration = Duration::from_secs(60);
/// Silence after which a game can be backed up.
const QUIET: Duration = Duration::from_secs(3 * 60);

enum Message {
    /// Folders that hold the saves of each game. `true`: these are all the games.
    Folders(HashMap<String, HashSet<PathBuf>>, bool),
    Event(notify::Result<Event>),
}

static SENDER: OnceLock<Sender<Message>> = OnceLock::new();

pub fn start(app: AppHandle) {
    let (sender, receiver) = channel();
    let events = sender.clone();
    let watcher = notify::recommended_watcher(move |event| {
        let _ = events.send(Message::Event(event));
    });
    match watcher {
        Ok(watcher) => {
            let _ = SENDER.set(sender);
            std::thread::spawn(move || run(app, watcher, receiver));
        }
        Err(e) => eprintln!("Save folders are not watched: {e}"),
    }
}

/// Takes the folders to watch from a scan. `requested`: the scanned games, `None` for all.
pub fn update(requested: Option<&[String]>, output: &ApiOutput) {
    let Some(sender) = SENDER.get() else { return };
    let mut folders: HashMap<_, _> = requested.unwrap_or_default().iter().map(|x| (x.clone(), HashSet::new())).collect();
    folders.extend(output.games.iter().map(|(name, game)| (name.clone(), folders_of(game))));
    let _ = sender.send(Message::Folders(folders, requested.is_none()));
}

fn folders_of(game: &ApiGame) -> HashSet<PathBuf> {
    match game {
        ApiGame::Operative { decision, files, .. } if *decision != OperationStepDecision::Ignored => {
            files.keys().filter_map(|x| Path::new(x).parent()).map(Path::to_path_buf).collect()
        }
        _ => HashSet::new(),
    }
}

/// Reading a file, or a change of its access time, is not a change of the save.
fn is_change(kind: &EventKind) -> bool {
    match kind {
        EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_)) => false,
        EventKind::Any | EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) | EventKind::Other => true,
    }
}

struct Activity {
    first: Instant,
    last: Instant,
    /// The window does not know about the latest change yet.
    unseen: bool,
    scanned: Option<Instant>,
    /// The latest change is not backed up; earliest time to try.
    backup_after: Option<Instant>,
}

impl Activity {
    fn new(now: Instant) -> Self {
        Self { first: now, last: now, unseen: false, scanned: None, backup_after: None }
    }

    fn touch(&mut self, now: Instant) {
        if !self.unseen {
            self.first = now;
        }
        self.last = now;
        self.unseen = true;
        self.backup_after = Some(self.backup_after.unwrap_or(now).max(now + QUIET));
    }

    fn should_scan(&self, now: Instant) -> bool {
        self.unseen
            && (now - self.last >= SETTLE || now - self.first >= SETTLE_MAX)
            && self.scanned.is_none_or(|x| now - x >= SCAN_EVERY)
    }

    fn should_back_up(&self, now: Instant) -> bool {
        self.backup_after.is_some_and(|x| now >= x)
    }
}

fn run(app: AppHandle, mut watcher: RecommendedWatcher, receiver: Receiver<Message>) {
    let mut folders: HashMap<String, HashSet<PathBuf>> = HashMap::new();
    let mut watched: HashSet<PathBuf> = HashSet::new();
    let mut games: HashMap<String, Activity> = HashMap::new();

    loop {
        match receiver.recv_timeout(Duration::from_secs(1)) {
            Ok(Message::Folders(new, all)) => {
                if all {
                    folders = new;
                } else {
                    folders.extend(new);
                }
                let wanted: HashSet<PathBuf> = folders.values().flatten().cloned().collect();
                for path in watched.difference(&wanted) {
                    let _ = watcher.unwatch(path);
                }
                watched.retain(|x| wanted.contains(x));
                for path in wanted {
                    if !watched.contains(&path) {
                        match watcher.watch(&path, RecursiveMode::NonRecursive) {
                            Ok(()) => {
                                watched.insert(path);
                            }
                            Err(e) => eprintln!("{}: not watched: {e}", path.display()),
                        }
                    }
                }
            }
            Ok(Message::Event(Ok(event))) => {
                let now = Instant::now();
                // The system lost events: any game may have changed.
                let all = event.need_rescan();
                if !all && !is_change(&event.kind) {
                    continue;
                }
                for (name, dirs) in &folders {
                    let hit = event.paths.iter().any(|x| dirs.contains(x) || x.parent().is_some_and(|p| dirs.contains(p)));
                    if all || hit {
                        games.entry(name.clone()).or_insert_with(|| Activity::new(now)).touch(now);
                    }
                }
                // A deleted folder is no longer watched, even if the game creates it again. The
                // scan that follows adds it back.
                for path in &event.paths {
                    if watched.contains(path) && !path.exists() {
                        let _ = watcher.unwatch(path);
                        watched.remove(path);
                    }
                }
            }
            Ok(Message::Event(Err(e))) => eprintln!("Save folders: {e}"),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        let now = Instant::now();
        let mut changed = vec![];
        for (name, activity) in &mut games {
            if activity.should_scan(now) {
                activity.unseen = false;
                activity.scanned = Some(now);
                changed.push(name.clone());
            }
        }
        if !changed.is_empty() {
            let _ = app.emit("saves-changed", changed);
        }
        for (name, activity) in &mut games {
            if activity.should_back_up(now) {
                activity.backup_after = back_up(&app, name).map(|wait| now + wait);
            }
        }
        games.retain(|_, x| x.unseen || x.backup_after.is_some() || x.scanned.is_some_and(|s| now - s < SCAN_EVERY));
    }
}

/// Backs up a game if its interval is over. Otherwise, returns the time left.
fn back_up(app: &AppHandle, name: &str) -> Option<Duration> {
    let minutes = schedule::interval_of(name)?;
    let config = crate::load_config().ok()?;
    // A missing folder can be a drive that is not connected: leave it to the timer to complain.
    if !config.is_game_enabled_for_backup(name) || !config.backup.path.exists() {
        return None;
    }
    let manifest = crate::manifest(&app.state::<AppState>(), &config);
    if !manifest.0.contains_key(name) {
        return None;
    }

    let _lock = crate::backup_lock();
    let mut engine = Ludusavi::new(config, manifest);
    let latest = engine
        .list_backups(parameters::ListBackups { games: vec![name.to_string()] })
        .ok()
        .and_then(|x| match x.games.into_values().next() {
            Some(ApiGame::Stored { backups, .. }) => backups.iter().map(|x| x.when.timestamp()).max(),
            _ => None,
        });
    let left = latest.map_or(0, |x| x + i64::from(minutes) * 60 - chrono::Utc::now().timestamp());
    if let Ok(left @ 1..) = u64::try_from(left) {
        return Some(Duration::from_secs(left));
    }

    match engine.back_up(parameters::BackUp {
        games: vec![name.to_string()],
        finality: Finality::Final,
        ..Default::default()
    }) {
        Ok(output) if !output.errors.as_ref().is_some_and(|x| x.some_games_failed.is_some()) => {
            failure::solve([&name.to_string()]);
            let _ = app.emit("game-backed-up", name);
        }
        Ok(_) => {
            failure::report(vec![name.to_string()], None);
            let _ = app.emit("backup-failed", name);
        }
        Err(e) => {
            let message = crate::api_err(e);
            eprintln!("{name}: {message}");
            failure::report(vec![name.to_string()], Some(message));
            let _ = app.emit("backup-failed", name);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_the_game_to_settle() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut a = Activity::new(start);
        a.touch(start);
        assert!(!a.should_scan(at(1)));
        assert!(a.should_scan(at(3)));
        // Writes all the time: shown after 10 seconds anyway, but not backed up.
        for s in 1..=10 {
            a.touch(at(s));
        }
        assert!(a.should_scan(at(10)));
        (a.unseen, a.scanned) = (false, Some(at(10)));
        a.touch(at(12));
        assert!(!a.should_scan(at(20)));
        assert!(a.should_scan(at(70)));
        assert!(!a.should_back_up(at(180)));
        assert!(a.should_back_up(at(192)));
    }

    #[test]
    fn a_new_change_keeps_the_interval() {
        let now = Instant::now();
        let mut a = Activity::new(now);
        let later = now + Duration::from_secs(3000);
        a.backup_after = Some(later);
        a.touch(now);
        assert_eq!(a.backup_after, Some(later));
    }

    #[test]
    fn reading_is_not_a_change() {
        use notify::event::{AccessKind, DataChange, MetadataKind};
        assert!(!is_change(&EventKind::Access(AccessKind::Any)));
        assert!(!is_change(&EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any))));
        assert!(is_change(&EventKind::Modify(ModifyKind::Data(DataChange::Any))));
        assert!(is_change(&EventKind::Modify(ModifyKind::Any)));
    }
}
