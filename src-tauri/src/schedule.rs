//! Automatic backups: the system runs `chronicle backup` at a regular interval, even when the
//! app is closed.
//!
//! - Linux: a systemd user timer, `chronicle-backup.timer`. If the user already has a
//!   `ludusavi-backup.timer`, that one is used, and only its interval is changed (drop-in file).
//! - Windows: a task named "Chronicle backup" in the Task Scheduler, for the current user.
//! - Elsewhere: not supported yet.
//!
//! A game can have its own interval. The system then wakes us up often enough for every
//! interval ("tick"), and `chronicle backup --scheduled` only backs up what is due.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

use ludusavi::{report::ApiOutput, resource::config::Config};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{CmdResult, blocking};

pub const MIN_MINUTES: u32 = 5;
/// 30 days: the Task Scheduler does not accept more than 31.
pub const MAX_MINUTES: u32 = 30 * 24 * 60;

const DEFAULT_MINUTES: u32 = 60;
/// Long intervals are checked at least this often, so that a PC that is often off or asleep
/// does not miss them.
const MAX_TICK: u32 = 60;
/// Interval of a game that is never backed up automatically.
const NEVER: u32 = 0;

/// What the user chose, in `schedule.json`. No file: Chronicle never set anything up.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
struct Settings {
    enabled: bool,
    minutes: u32,
    /// Games with their own interval, in minutes.
    games: BTreeMap<String, u32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { enabled: false, minutes: DEFAULT_MINUTES, games: BTreeMap::new() }
    }
}

impl Settings {
    /// Time between two wake-ups, in minutes: divides every interval in use.
    fn tick(&self) -> u32 {
        let gcd = |mut a: u32, mut b: u32| {
            while b != 0 {
                (a, b) = (b, a % b);
            }
            a
        };
        self.games.values().filter(|m| **m != NEVER).fold(gcd(self.minutes, MAX_TICK), |a, b| gcd(a, *b)).max(MIN_MINUTES)
    }
}

/// Start of the latest scheduled backups, in Unix time.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct Runs {
    all: Option<i64>,
    games: BTreeMap<String, i64>,
    /// Latest scan of the whole database.
    full: Option<i64>,
    /// Games found by that scan.
    known: BTreeSet<String>,
    /// Settings used by that scan: see `setup`.
    setup: String,
}

/// What a scheduled backup has to process.
#[derive(Debug, PartialEq)]
pub enum Due {
    AllExcept(Vec<String>),
    Only(Vec<String>),
}

fn file(name: &str) -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("ludusavi-ui").join(name)
}

fn read<T: DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(file(name)).ok()?).ok()
}

fn write_json<T: Serialize>(name: &str, value: &T) -> CmdResult<()> {
    let path = file(name);
    std::fs::create_dir_all(path.parent().unwrap()).map_err(crate::err)?;
    // In two steps: the app and the timer never see half a file.
    let new = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&new, serde_json::to_string_pretty(value).map_err(crate::err)?).map_err(crate::err)?;
    std::fs::rename(new, path).map_err(crate::err)
}

const SETTINGS: &str = "schedule.json";
const RUNS: &str = "schedule-runs.json";

/// First moment at which an interval is over. Wake-ups are not exact: half a tick early is fine.
fn due_at(last: Option<i64>, minutes: u32, tick: u32) -> i64 {
    last.map_or(0, |l| l + i64::from(minutes) * 60 - i64::from(tick) * 30)
}

fn is_due(last: Option<i64>, minutes: u32, tick: u32, now: i64) -> bool {
    // A date in the future means that the clock was changed.
    minutes != NEVER && (last.is_some_and(|l| l > now) || now >= due_at(last, minutes, tick))
}

fn select(settings: &Settings, runs: &Runs, now: i64) -> Due {
    let tick = settings.tick();
    let (due, waiting): (Vec<_>, Vec<_>) =
        settings.games.iter().partition(|(name, minutes)| is_due(runs.games.get(*name).copied(), **minutes, tick, now));
    let names = |list: Vec<(&String, &u32)>| list.into_iter().map(|(name, _)| name.clone()).collect();
    if is_due(runs.all, settings.minutes, tick, now) { Due::AllExcept(names(waiting)) } else { Due::Only(names(due)) }
}

/// What to back up now. Without settings (the user's own timer): everything.
pub fn due(now: i64) -> Due {
    match read::<Settings>(SETTINGS) {
        Some(settings) => select(&settings, &read(RUNS).unwrap_or_default(), now),
        None => Due::AllExcept(vec![]),
    }
}

/// A full scan tries the whole database, which takes minutes of processor time: once a day is
/// enough to find new games. In between, only the games already found are checked.
const FULL_SCAN: i64 = 24 * 3600 - 1800;

/// Settings that change which games are found.
fn setup(config: &Config) -> String {
    serde_json::to_string(&(&config.roots, &config.backup.filter, &config.manifest, &config.redirects)).unwrap_or_default()
}

/// Games to check now, or `None` if it is time for a full scan.
pub fn known_games(config: &Config, now: i64) -> Option<Vec<String>> {
    let runs: Runs = read(RUNS)?;
    let recent = runs.full.is_some_and(|x| (0..FULL_SCAN).contains(&(now - x)));
    if !recent || runs.setup != setup(config) {
        return None;
    }
    let mut known = runs.known;
    known.extend(config.custom_games.iter().map(|x| x.name.clone()));
    Some(known.into_iter().collect())
}

/// Remembers the games found by a full scan.
pub fn record_full_scan(config: &Config, output: &ApiOutput, now: i64) {
    let mut runs: Runs = read(RUNS).unwrap_or_default();
    runs.full = Some(now);
    runs.known = output.games.keys().cloned().collect();
    runs.setup = setup(config);
    let _ = write_json(RUNS, &runs);
}

/// Interval of a game, in minutes. `None`: no automatic backup.
pub fn interval_of(game: &str) -> Option<u32> {
    let settings = current();
    let minutes = settings.games.get(game).copied().unwrap_or(settings.minutes);
    (settings.enabled && minutes != NEVER).then_some(minutes)
}

/// Remembers a scheduled backup that started at `now`.
pub fn record(due: &Due, now: i64) {
    let settings = read::<Settings>(SETTINGS).unwrap_or_default();
    let mut runs: Runs = read(RUNS).unwrap_or_default();
    runs.games.retain(|name, _| settings.games.contains_key(name));
    match due {
        Due::AllExcept(except) => {
            runs.all = Some(now);
            runs.games.extend(settings.games.keys().filter(|x| !except.contains(x)).map(|x| (x.clone(), now)));
        }
        Due::Only(names) => runs.games.extend(names.iter().map(|x| (x.clone(), now))),
    }
    let _ = write_json(RUNS, &runs);
}

/// What the system says about our timer or task.
#[derive(Default, Debug)]
struct Status {
    supported: bool,
    enabled: bool,
    /// Time between two wake-ups.
    minutes: Option<u32>,
    /// Next wake-up, in Unix time.
    next: Option<i64>,
}

/// Program to run later. Inside an AppImage, the running file is a temporary mount.
#[cfg(any(windows, target_os = "linux"))]
fn program() -> CmdResult<String> {
    if let Some(path) = std::env::var_os("APPIMAGE") {
        return Ok(path.to_string_lossy().to_string());
    }
    Ok(std::env::current_exe().map_err(crate::err)?.to_string_lossy().to_string())
}

#[cfg(target_os = "linux")]
mod imp {
    use std::{path::PathBuf, process::Command};

    use super::*;
    use crate::err;

    pub(super) const LEGACY: &str = "ludusavi-backup";
    const OWN: &str = "chronicle-backup";

    fn systemctl(args: &[&str]) -> CmdResult<String> {
        let out = Command::new("systemctl").arg("--user").args(args).output().map_err(err)?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).to_string())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    fn unit() -> &'static str {
        if has_own_timer() { LEGACY } else { OWN }
    }

    /// The user already had a timer before Chronicle.
    pub fn has_own_timer() -> bool {
        systemctl(&["show", &format!("{LEGACY}.timer"), "-p", "LoadState", "--value"]).is_ok_and(|s| s.trim() == "loaded")
    }

    fn unit_dir() -> PathBuf {
        dirs::config_dir().unwrap_or_default().join("systemd/user")
    }

    /// D-Bus object name of a unit: everything but letters and digits is escaped.
    pub(super) fn object_name(unit: &str) -> String {
        unit.bytes()
            .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("_{b:02x}") })
            .collect()
    }

    fn property(unit: &str, name: &str) -> Option<String> {
        let out = Command::new("busctl")
            .args([
                "--user",
                "get-property",
                "org.freedesktop.systemd1",
                &format!("/org/freedesktop/systemd1/unit/{}", object_name(&format!("{unit}.timer"))),
                "org.freedesktop.systemd1.Timer",
                name,
            ])
            .output()
            .ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// `a(stt) 2 "OnUnitActiveUSec" 3600000000 640… "OnStartupUSec" …` → 60
    pub(super) fn parse_interval(property: &str) -> Option<u32> {
        let mut words = property.split_whitespace();
        words.find(|w| *w == "\"OnUnitActiveUSec\"")?;
        let usec: u64 = words.next()?.parse().ok()?;
        u32::try_from(usec / 60_000_000).ok().filter(|m| *m > 0)
    }

    fn next_run(unit: &str) -> Option<i64> {
        let real = systemctl(&["show", &format!("{unit}.timer"), "-p", "NextElapseUSecRealtime", "--value", "--timestamp=unix"]).ok()?;
        if let Some(t) = real.trim().strip_prefix('@').and_then(|s| s.parse().ok()) {
            return Some(t);
        }
        // Monotonic timer (OnUnitActiveSec): systemd gives no wall clock time, compute it.
        let usec: i64 = property(unit, "NextElapseUSecMonotonic")?.strip_prefix("t ")?.parse().ok()?;
        if usec <= 0 {
            return None;
        }
        let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: clock_gettime only writes to `ts`.
        if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) } != 0 {
            return None;
        }
        let now = ts.tv_sec as i64 * 1_000_000 + ts.tv_nsec as i64 / 1000;
        Some(chrono::Utc::now().timestamp() + (usec - now) / 1_000_000)
    }

    pub(super) fn status_of(unit: &str) -> Status {
        let Ok(state) = systemctl(&["show", &format!("{unit}.timer"), "-p", "ActiveState", "--value"]) else {
            return Status::default();
        };
        let enabled = state.trim() == "active";
        Status {
            supported: true,
            enabled,
            minutes: property(unit, "TimersMonotonic").and_then(|p| parse_interval(&p)),
            next: if enabled { next_run(unit) } else { None },
        }
    }

    pub fn status() -> Status {
        status_of(unit())
    }

    fn write(path: PathBuf, content: &str) -> CmdResult<()> {
        std::fs::create_dir_all(path.parent().unwrap()).map_err(err)?;
        std::fs::write(path, content).map_err(err)
    }

    pub(super) fn timer(minutes: u32) -> String {
        // The empty lines reset the values of an existing timer.
        format!("[Timer]\nOnStartupSec=\nOnUnitActiveSec=\nOnStartupSec=5min\nOnUnitActiveSec={minutes}min\n")
    }

    /// Our service, or our changes to the user's one.
    fn service_path(unit: &str) -> PathBuf {
        unit_dir().join(if unit == LEGACY { format!("{unit}.service.d/chronicle.conf") } else { format!("{unit}.service") })
    }

    pub(super) fn service(unit: &str, program: &str) -> String {
        let escaped = program.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%").replace('$', "$$");
        let exec = format!("ExecStart=\"{escaped}\" backup --scheduled\n");
        if unit == LEGACY {
            // The empty line removes the command of the existing service.
            format!("[Service]\nExecStart=\n{exec}")
        } else {
            // Condition: nothing to run, and no error, once Chronicle is uninstalled.
            let condition = program.replace('%', "%%");
            format!(
                "[Unit]\nDescription=Game save backup (Chronicle)\nConditionFileIsExecutable={condition}\n\n[Service]\nType=oneshot\n{exec}"
            )
        }
    }

    pub(super) fn enable(unit: &str, program: &str, minutes: u32) -> CmdResult<()> {
        let (timer_path, timer_text) = if unit == LEGACY {
            (unit_dir().join(format!("{unit}.timer.d/chronicle.conf")), timer(minutes))
        } else {
            let text = format!(
                "[Unit]\nDescription=Automatic game save backup (Chronicle)\n\n{}\n[Install]\nWantedBy=timers.target\n",
                timer(minutes)
            );
            (unit_dir().join(format!("{unit}.timer")), text)
        };
        let (service_path, service_text) = (service_path(unit), service(unit, program));
        let same = |path: &PathBuf, text: &str| std::fs::read_to_string(path).is_ok_and(|x| x == text);
        // Restarting the timer triggers a backup: only do it if something changed.
        if same(&timer_path, &timer_text) && same(&service_path, &service_text) && status_of(unit).enabled {
            return Ok(());
        }
        write(service_path, &service_text)?;
        write(timer_path, &timer_text)?;
        systemctl(&["daemon-reload"])?;
        systemctl(&["enable", &format!("{unit}.timer")])?;
        systemctl(&["restart", &format!("{unit}.timer")])?;
        Ok(())
    }

    pub(super) fn disable(unit: &str) -> CmdResult<()> {
        systemctl(&["disable", "--now", &format!("{unit}.timer")]).map(|_| ())
    }

    pub fn set(enabled: bool, minutes: u32) -> CmdResult<()> {
        if enabled { enable(unit(), &program()?, minutes) } else { disable(unit()) }
    }

    /// The program was moved (AppImage, portable build): point our service to the new place.
    pub fn repair() {
        for unit in [OWN, LEGACY] {
            let Ok(content) = std::fs::read_to_string(service_path(unit)) else { continue };
            let old = content.lines().find_map(|l| l.strip_prefix("ExecStart=\"")?.strip_suffix("\" backup --scheduled"));
            if let Some(old) = old
                && !old.contains(['\\', '%', '$'])
                && !std::path::Path::new(old).exists()
                && let Ok(new) = program()
                && write(service_path(unit), &service(unit, &new)).is_ok()
            {
                let _ = systemctl(&["daemon-reload"]);
            }
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::{os::windows::process::CommandExt, process::Command};

    use super::*;
    use crate::err;

    const TASK: &str = "Chronicle backup";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// What we registered. The Task Scheduler prints dates in the user's language, so the
    /// next run is computed from here instead of being read back.
    #[derive(Serialize, Deserialize)]
    struct Registered {
        minutes: u32,
        /// First run, Unix time in seconds.
        start: i64,
        program: String,
    }

    const STATE: &str = "schedule-task.json";

    pub fn has_own_timer() -> bool {
        false
    }

    fn schtasks(args: &[&str]) -> CmdResult<String> {
        let out = Command::new("schtasks").args(args).creation_flags(CREATE_NO_WINDOW).output().map_err(err)?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).replace('\0', ""))
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    pub fn status() -> Status {
        let state = read::<Registered>(STATE);
        let minutes = state.as_ref().map(|s| s.minutes);
        // The user may have removed or turned off the task in the Task Scheduler.
        let enabled = schtasks(&["/Query", "/TN", TASK, "/XML"]).is_ok_and(|xml| {
            // Wine answers "success" with no text, whether the task exists or not.
            if !xml.contains("<Task") {
                return false;
            }
            let settings = xml.split("<Settings>").nth(1).unwrap_or("");
            !settings.contains("<Enabled>false</Enabled>")
        });
        let next = state.filter(|_| enabled).map(|s| next_run(s.start, s.minutes, chrono::Utc::now().timestamp()));
        Status { supported: true, enabled, minutes, next }
    }

    fn register(state: &Registered) -> CmdResult<()> {
        let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
            (Ok(domain), Ok(name)) => format!("{domain}\\{name}"),
            (_, Ok(name)) => name,
            _ => return Err("USERNAME is not set".into()),
        };
        let start = chrono::DateTime::from_timestamp(state.start, 0)
            .unwrap_or_default()
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%dT%H:%M:%S")
            .to_string();
        let xml = task_xml(&user, &start, state.minutes, &state.program);
        // schtasks expects UTF-16 with a byte order mark.
        let bytes: Vec<u8> = std::iter::once(0xFEFF).chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
        let file = std::env::temp_dir().join(format!("chronicle-task-{}.xml", std::process::id()));
        std::fs::write(&file, bytes).map_err(err)?;
        let result = schtasks(&["/Create", "/TN", TASK, "/XML", &file.to_string_lossy(), "/F"]);
        let _ = std::fs::remove_file(&file);
        result?;
        write_json(STATE, state)
    }

    pub fn set(enabled: bool, minutes: u32) -> CmdResult<()> {
        if enabled {
            let program = program()?;
            if read::<Registered>(STATE).is_some_and(|s| s.minutes == minutes && s.program == program) && status().enabled {
                return Ok(());
            }
            register(&Registered { minutes, start: chrono::Utc::now().timestamp() + 60, program })
        } else if schtasks(&["/Query", "/TN", TASK]).is_ok() {
            schtasks(&["/Delete", "/TN", TASK, "/F"]).map(|_| ())
        } else {
            Ok(())
        }
    }

    /// The program was moved (portable build): point the task to the new place.
    pub fn repair() {
        if let Some(mut state) = read::<Registered>(STATE)
            && !std::path::Path::new(&state.program).exists()
            && status().enabled
            && let Ok(new) = program()
        {
            state.program = new;
            let _ = register(&state);
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;

    pub fn status() -> Status {
        Status::default()
    }

    pub fn has_own_timer() -> bool {
        false
    }

    pub fn set(_enabled: bool, _minutes: u32) -> CmdResult<()> {
        Err("Automatic backup is not available on this system".into())
    }

    pub fn repair() {}
}

/// First run after `now`, for a task that repeats every `minutes` from `start`.
fn next_run(start: i64, minutes: u32, now: i64) -> i64 {
    let step = i64::from(minutes.max(1)) * 60;
    if now < start { start } else { start + ((now - start) / step + 1) * step }
}

/// Task definition. Compared to the `schtasks` options, XML also allows catching up on missed
/// runs and running on battery power.
#[cfg(any(windows, test))]
fn task_xml(user: &str, start: &str, minutes: u32, program: &str) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Backs up game saves with Chronicle.</Description>
  </RegistrationInfo>
  <Triggers>
    <TimeTrigger>
      <Repetition>
        <Interval>PT{minutes}M</Interval>
        <StopAtDurationEnd>false</StopAtDurationEnd>
      </Repetition>
      <StartBoundary>{start}</StartBoundary>
      <Enabled>true</Enabled>
    </TimeTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <Enabled>true</Enabled>
    <ExecutionTimeLimit>PT12H</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{program}</Command>
      <Arguments>backup --scheduled</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        user = esc(user),
        program = esc(program),
    )
}

pub fn status_json() -> Value {
    let system = imp::status();
    let settings = read::<Settings>(SETTINGS);
    let runs: Runs = read(RUNS).unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    let tick = system.minutes.unwrap_or(DEFAULT_MINUTES);
    // Unknown while a backup is running.
    let wake = system.next.unwrap_or(now + i64::from(tick) * 60);
    let next = |last: Option<i64>, minutes: u32| {
        let due = due_at(last.filter(|l| *l <= now), minutes, tick);
        (system.enabled && minutes != NEVER).then(|| if due <= wake { wake } else { next_run(wake, tick, due - 1) })
    };
    let (minutes, games) = match &settings {
        Some(s) => (Some(s.minutes), s.games.clone()),
        None => (system.minutes, BTreeMap::new()),
    };
    let games: serde_json::Map<String, Value> = games
        .into_iter()
        .map(|(name, m)| {
            let next = next(runs.games.get(&name).copied(), m);
            (name, json!({ "minutes": m, "next": next }))
        })
        .collect();
    json!({
        "supported": system.supported,
        "enabled": system.enabled,
        "minutes": minutes,
        "next": next(runs.all.filter(|_| settings.is_some()), minutes.unwrap_or(tick)),
        "games": games,
    })
}

/// Current settings, or those of the user's own timer.
fn current() -> Settings {
    read(SETTINGS).unwrap_or_else(|| {
        let s = imp::status();
        Settings { enabled: s.enabled, minutes: s.minutes.unwrap_or(DEFAULT_MINUTES), ..Default::default() }
    })
}

fn apply(settings: &Settings) -> CmdResult<()> {
    // Written first: turning the timer on can start a backup at once, and it reads this file.
    let before = read::<Settings>(SETTINGS);
    write_json(SETTINGS, settings)?;
    imp::set(settings.enabled, settings.tick()).inspect_err(|_| {
        let _ = match &before {
            Some(x) => write_json(SETTINGS, x),
            None => std::fs::remove_file(file(SETTINGS)).map_err(crate::err),
        };
    })
}

/// Called when the app starts. Automatic backup is on by default: the first launch sets it up,
/// unless the user already has a timer. If they turn it off, it stays off.
pub fn init() {
    let test_run = cfg!(debug_assertions) || std::env::var_os("LUDUSAVI_CONFIG_DIR").is_some();
    if !test_run && !file(SETTINGS).exists() && imp::status().supported && !imp::has_own_timer() {
        if let Err(e) = apply(&Settings { enabled: true, ..Default::default() }) {
            eprintln!("Automatic backup: {e}");
        }
    }
    std::thread::spawn(imp::repair);
}

#[tauri::command]
pub async fn set_schedule(enabled: bool, minutes: u32) -> CmdResult<Value> {
    blocking(move || {
        apply(&Settings { enabled, minutes: minutes.clamp(MIN_MINUTES, MAX_MINUTES), ..current() })?;
        Ok(status_json())
    })
    .await
}

/// Interval of one game: `None` to follow the general setting, 0 for never.
#[tauri::command]
pub async fn set_game_schedule(game: String, minutes: Option<u32>) -> CmdResult<Value> {
    blocking(move || {
        let mut settings = current();
        match minutes {
            Some(NEVER) => settings.games.insert(game, NEVER),
            Some(m) => settings.games.insert(game, m.clamp(MIN_MINUTES, MAX_MINUTES)),
            None => settings.games.remove(&game),
        };
        apply(&settings)?;
        Ok(status_json())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_run_is_after_now() {
        assert_eq!(next_run(1000, 60, 500), 1000);
        assert_eq!(next_run(1000, 60, 1000), 4600);
        assert_eq!(next_run(1000, 60, 4599), 4600);
        assert_eq!(next_run(1000, 60, 4600), 8200);
    }

    fn settings(minutes: u32, games: &[(&str, u32)]) -> Settings {
        Settings { enabled: true, minutes, games: games.iter().map(|(n, m)| (n.to_string(), *m)).collect() }
    }

    #[test]
    fn tick_fits_every_interval() {
        assert_eq!(settings(60, &[]).tick(), 60);
        assert_eq!(settings(15, &[]).tick(), 15);
        assert_eq!(settings(1440, &[("a", 0)]).tick(), 60);
        assert_eq!(settings(60, &[("a", 45)]).tick(), 15);
        assert_eq!(settings(60, &[("a", 61)]).tick(), MIN_MINUTES);
    }

    #[test]
    fn selects_what_is_due() {
        let s = settings(180, &[("fast", 60), ("never", 0), ("slow", 1440)]);
        let min = 60;
        let runs = |all: i64, fast: i64, slow: i64| Runs {
            all: Some(all * min),
            games: [("fast".to_string(), fast * min), ("slow".to_string(), slow * min)].into(),
            ..Default::default()
        };
        let names = |x: &[&str]| x.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // First run: everything but the game that is turned off.
        assert_eq!(select(&s, &Runs::default(), 0), Due::AllExcept(names(&["never"])));
        // One hour later, one minute early.
        assert_eq!(select(&s, &runs(0, 0, 0), 59 * min), Due::Only(names(&["fast"])));
        assert_eq!(select(&s, &runs(0, 60, 0), 61 * min), Due::Only(vec![]));
        assert_eq!(select(&s, &runs(0, 120, 0), 180 * min), Due::AllExcept(names(&["never", "slow"])));
        assert_eq!(select(&s, &runs(1380, 1380, 0), 1440 * min), Due::Only(names(&["fast", "slow"])));
        // The clock went back: do not wait for years.
        assert_eq!(select(&settings(60, &[]), &Runs { all: Some(9_999_999), ..Default::default() }, 0), Due::AllExcept(vec![]));
    }

    #[test]
    fn task_xml_escapes_paths() {
        let xml = task_xml("PC\\Tom & Co", "2026-12-23T20:00:00", 180, r"C:\A & B\chronicle.exe");
        assert!(xml.contains("<Interval>PT180M</Interval>"));
        assert!(xml.contains(r"<Command>C:\A &amp; B\chronicle.exe</Command>"));
        assert!(xml.contains("<UserId>PC\\Tom &amp; Co</UserId>"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn systemd_values() {
        assert_eq!(imp::object_name("ludusavi-backup.timer"), "ludusavi_2dbackup_2etimer");
        assert_eq!(imp::parse_interval(r#"a(stt) 2 "OnUnitActiveUSec" 3600000000 64 "OnStartupUSec" 300000000 31"#), Some(60));
        assert_eq!(imp::parse_interval("a(stt) 0"), None);
    }

    /// Creates, changes and removes the real task, so not to be run where Chronicle is in use.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_task() {
        imp::set(true, 45).unwrap();
        let on = imp::status();
        imp::set(true, 1440).unwrap();
        let changed = imp::status();
        imp::set(false, 1440).unwrap();
        let off = imp::status();
        println!("{on:?}\n{changed:?}\n{off:?}");
        assert!(on.enabled && on.minutes == Some(45) && on.next.is_some());
        assert!(changed.enabled && changed.minutes == Some(1440));
        assert!(!off.enabled && off.next.is_none());
    }

    /// Files added next to a timer that the user already had.
    #[cfg(target_os = "linux")]
    #[test]
    fn existing_timer_is_only_extended() {
        assert_eq!(
            imp::service(imp::LEGACY, "/usr/bin/chronicle"),
            "[Service]\nExecStart=\nExecStart=\"/usr/bin/chronicle\" backup --scheduled\n"
        );
        assert_eq!(imp::timer(15), "[Timer]\nOnStartupSec=\nOnUnitActiveSec=\nOnStartupSec=5min\nOnUnitActiveSec=15min\n");
    }

    /// Creates a real systemd user timer under a test name, then removes it.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn real_timer() {
        let unit = format!("chronicle-test-{}", std::process::id());
        let dir = dirs::config_dir().unwrap().join("systemd/user");
        imp::enable(&unit, "/bin/true", 45).unwrap();
        let on = imp::status_of(&unit);
        imp::enable(&unit, "/bin/true", 1440).unwrap();
        let changed = imp::status_of(&unit);
        imp::disable(&unit).unwrap();
        let off = imp::status_of(&unit);
        for ext in ["service", "timer"] {
            std::fs::remove_file(dir.join(format!("{unit}.{ext}"))).unwrap();
        }
        println!("{on:?}\n{changed:?}\n{off:?}");
        assert!(on.enabled && on.minutes == Some(45));
        assert!(changed.enabled && changed.minutes == Some(1440));
        assert!(!off.enabled && off.next.is_none());
    }
}
