//! Game mode and resource caps, on Windows.
//!
//! Every few seconds Aven looks at what runs in front of the person and at
//! what Aven itself uses (its own process and every WebView2 process under
//! it). While a game runs fullscreen, or while Aven is over the memory or
//! processor cap the person chose, Aven steps back:
//! - its hidden pages are put to sleep, through the same memory-pressure
//!   path Windows' own low-memory signal takes;
//! - its processes run at below-normal priority with Windows' efficiency mode
//!   (EcoQoS), so the game gets the processor first;
//! - the interface stops its animations;
//! - for a game, downloads and notifications wait until it is gone (`quiet`).
//!
//! Everything returns to normal on its own once the game closes. Nothing here
//! ends a process or touches any other application.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use aven_app::{Command, Handle};
use aven_core::ports::engine::MemoryPressure;
use aven_core::ports::store::Store;
use tauri::Manager;

const POLL: Duration = Duration::from_secs(3);
/// Polls in a row over or under the processor cap before Aven steps back or
/// comes back, so a short burst (opening a page) does not flip it.
const CPU_STREAK: u32 = 2;

pub(crate) const GAME_MODE: &str = "performance.game-mode";
pub(crate) const MEMORY_CAP: &str = "performance.memory-cap";
pub(crate) const CPU_CAP: &str = "performance.cpu-cap";
pub(crate) const BATTERY_SAVER: &str = "performance.battery-saver";

/// Whether Windows says the PC runs on its battery: the mains are off and
/// there is a battery. Unknown counts as plugged in.
fn runs_on_battery(ac_line_status: u8, battery_flag: u8) -> bool {
    // ACLineStatus 0 is offline; BatteryFlag 128 is "no system battery",
    // 255 "unknown".
    ac_line_status == 0 && battery_flag != 128 && battery_flag != 255
}

/// Whether Aven's processes go to efficiency mode: for a game whose profile
/// lets Aven slow down, under the processor cap, or on battery while the
/// person is in another app.
fn throttle_wanted(gaming: bool, cpu_throttled: bool, battery: bool, aven_in_front: bool) -> bool {
    gaming || cpu_throttled || (battery && !aven_in_front)
}

/// The games seen once `exe` was seen, when that changes the list stored.
fn seen_update(stored: Option<&str>, exe: &str) -> Option<String> {
    let seen = stored
        .and_then(aven_core::game_profiles::parse_seen)
        .unwrap_or_default();
    if seen.first().map(String::as_str) == Some(exe) {
        return None;
    }
    Some(aven_core::game_profiles::seen_value(
        &aven_core::game_profiles::seen_with(&seen, exe),
    ))
}

/// The system's memory state and what Aven asks for itself, as levels:
/// 0 normal, 1 warning, 2 critical. The shell gets the stronger of the two.
static SYSTEM: AtomicU8 = AtomicU8::new(0);
static OWN: AtomicU8 = AtomicU8::new(0);
static SENT: AtomicU8 = AtomicU8::new(0);

fn level(pressure: MemoryPressure) -> u8 {
    match pressure {
        MemoryPressure::Normal => 0,
        MemoryPressure::Warning => 1,
        MemoryPressure::Critical => 2,
    }
}

fn pressure(level: u8) -> MemoryPressure {
    match level {
        0 => MemoryPressure::Normal,
        1 => MemoryPressure::Warning,
        _ => MemoryPressure::Critical,
    }
}

/// Windows' own memory state, from the memory-pressure monitor.
pub(crate) fn set_system_pressure(shell: &Handle, tier: MemoryPressure) {
    SYSTEM.store(level(tier), Ordering::Release);
    publish(shell);
}

fn set_own_pressure(shell: &Handle, wanted: u8) {
    OWN.store(wanted, Ordering::Release);
    publish(shell);
}

fn publish(shell: &Handle) {
    let wanted = SYSTEM
        .load(Ordering::Acquire)
        .max(OWN.load(Ordering::Acquire));
    if SENT.swap(wanted, Ordering::AcqRel) != wanted {
        let _ = shell.dispatch(Command::SetMemoryPressure(pressure(wanted)));
    }
}

/// What the person chose in Settings › Performance.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Choices {
    game_mode: bool,
    /// What may wait for a game, by the two switches beside game mode.
    waits: crate::quiet::Waits,
    battery_saver: bool,
    profiles: Vec<aven_core::game_profiles::GameProfile>,
    memory_cap_mb: u64,
    cpu_cap_percent: u32,
}

fn choices() -> Choices {
    let read = |key: &str| {
        super::APP_STORE
            .get()
            .and_then(|store| store.app_setting(key))
    };
    let on = |key: &str| read(key).is_none_or(|value| value != "false");
    let game_mode = on(GAME_MODE);
    Choices {
        game_mode,
        waits: crate::quiet::Waits {
            downloads: game_mode && on(crate::quiet::DOWNLOADS),
            notifications: game_mode && on(crate::quiet::NOTIFICATIONS),
        },
        battery_saver: on(BATTERY_SAVER),
        profiles: read(aven_core::game_profiles::PROFILES_SETTING)
            .and_then(|value| aven_core::game_profiles::parse_profiles(&value))
            .unwrap_or_default(),
        memory_cap_mb: read(MEMORY_CAP)
            .and_then(|value| value.parse().ok())
            .unwrap_or(0),
        cpu_cap_percent: read(CPU_CAP)
            .and_then(|value| value.parse().ok())
            .unwrap_or(0),
    }
}

/// The memory level the cap asks for, with some room on each side so it
/// does not flicker around the line.
fn cap_level(used_mb: u64, cap_mb: u64, previous: u8) -> u8 {
    if cap_mb == 0 {
        return 0;
    }
    if used_mb * 100 > cap_mb * 115 {
        2
    } else if used_mb > cap_mb {
        1
    } else if used_mb * 100 < cap_mb * 90 {
        0
    } else {
        previous.min(1)
    }
}

/// Set when a window of Aven comes to the front, for the watch to give its
/// processes their speed back at once rather than at its next look.
static RETURNED: (std::sync::Mutex<bool>, std::sync::Condvar) =
    (std::sync::Mutex::new(false), std::sync::Condvar::new());

/// The person came back to Aven.
pub(crate) fn person_returned() {
    let (returned, bell) = &RETURNED;
    *returned
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
    bell.notify_one();
}

/// Waits until `until`, or until the person comes back to Aven: true for the
/// latter, once per return.
fn returned_before(until: Instant) -> bool {
    let (returned, bell) = &RETURNED;
    let mut back = returned
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    loop {
        if std::mem::take(&mut *back) {
            return true;
        }
        let Some(left) = until
            .checked_duration_since(Instant::now())
            .filter(|left| !left.is_zero())
        else {
            return false;
        };
        back = bell
            .wait_timeout(back, left)
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .0;
    }
}

/// Starts the watch. Windows only; elsewhere there is nothing to do.
pub(crate) fn install(app: &tauri::AppHandle) {
    let Some(shell) = app.try_state::<Handle>().map(|state| state.inner().clone()) else {
        return;
    };
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("game-mode".into())
        .spawn(move || watch(app, shell));
}

/// Aven's processes as last measured, for the task manager.
#[derive(Clone, Copy)]
pub(crate) struct Totals {
    /// What Aven's processes hold in memory that is their own: the figure
    /// Windows' Task Manager adds up, so the two agree.
    pub memory_mb: u64,
    pub cpu_percent: f64,
    pub processes: usize,
    pub game: bool,
    pub throttled: bool,
}

static LATEST: std::sync::Mutex<Option<Totals>> = std::sync::Mutex::new(None);

pub(crate) fn latest() -> Option<Totals> {
    *LATEST
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn watch(app: tauri::AppHandle, shell: Handle) {
    let own = std::process::id();
    let processors = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let mut cpu = HashMap::<u32, u64>::new();
    let mut last_poll = Instant::now();
    let mut cap = 0u8;
    let mut over = 0u32;
    let mut under = 0u32;
    let mut cpu_throttled = false;
    let mut throttled = HashSet::<u32>::new();
    let mut throttling = false;
    let mut shown: Option<(u64, bool, bool, bool)> = None;
    let mut told_gaming = false;
    let mut quiet = crate::quiet::Game::default();
    let mut told_battery = false;
    let mut told_network: Option<u32> = None;
    let mut noted_game: Option<String> = None;
    loop {
        let next_look = Instant::now() + POLL;
        while returned_before(next_look) {
            // Slowed for a game or the battery, Aven was so only while the
            // person was elsewhere. The processor cap holds either way.
            if throttling && !cpu_throttled {
                throttling = false;
                for pid in throttled.drain() {
                    native::set_efficiency(pid, false);
                }
            }
        }
        let (tree, capturing) = native::process_tree(own);
        // Streamer mode follows a recording or streaming program.
        crate::streamer::set_capturing(&app, capturing);
        let wanted = choices();
        let (used_mb, times) = native::measure(&tree);
        // Processor use since the last poll, as a share of the whole machine.
        let elapsed = last_poll.elapsed().as_secs_f64().max(0.001);
        last_poll = Instant::now();
        let busy: u64 = times
            .iter()
            .filter_map(|(pid, time)| cpu.get(pid).map(|before| time.saturating_sub(*before)))
            .sum();
        cpu = times;
        // FILETIME counts 100 ns steps.
        let cpu_percent = (busy as f64 / 1e7) / (elapsed * processors) * 100.0;
        if wanted.cpu_cap_percent > 0 {
            if cpu_percent > f64::from(wanted.cpu_cap_percent) {
                over += 1;
                under = 0;
            } else if cpu_percent < f64::from(wanted.cpu_cap_percent) * 0.8 {
                under += 1;
                over = 0;
            }
            if over >= CPU_STREAK {
                cpu_throttled = true;
            } else if under >= CPU_STREAK {
                cpu_throttled = false;
            }
        } else {
            cpu_throttled = false;
        }

        // The game in front, by its program, and what its profile asks.
        let in_front = wanted.game_mode && native::game_in_front(&tree);
        let game = in_front.then(native::foreground_exe).flatten();
        let effects = aven_core::game_profiles::effects(
            game.as_deref()
                .and_then(|exe| aven_core::game_profiles::find(&wanted.profiles, exe)),
        );
        let gaming = in_front && effects.active;
        // A new game goes to the list the person gives profiles from.
        if let Some(exe) = game
            .as_deref()
            .filter(|exe| noted_game.as_deref() != Some(*exe))
        {
            let stored = super::APP_STORE
                .get()
                .and_then(|store| store.app_setting(aven_core::game_profiles::SEEN_SETTING));
            if let Some(value) = seen_update(stored.as_deref(), exe) {
                let _ = shell.dispatch(Command::SetAppSetting {
                    key: aven_core::game_profiles::SEEN_SETTING.to_owned(),
                    value,
                });
            }
            noted_game = Some(exe.to_owned());
        }
        let network = effects.network_megabits.filter(|_| gaming);
        if network != told_network && shell.dispatch(Command::SetGameNetworkLimit(network)) {
            told_network = network;
        }
        cap = cap_level(used_mb, wanted.memory_cap_mb, cap);
        set_own_pressure(
            &shell,
            if gaming && effects.sleep_pages {
                2
            } else {
                cap
            },
        );
        // The shell holds pages to the network limit chosen for games.
        if gaming != told_gaming && shell.dispatch(Command::SetGameInFront(gaming)) {
            told_gaming = gaming;
        }
        // Downloads and notifications outlast a short look away from it.
        let waits = quiet.look(
            gaming.then_some(crate::quiet::Waits {
                downloads: effects.pause_downloads,
                notifications: effects.hold_notifications,
            }),
            wanted.waits,
            Instant::now(),
        );
        if waits.downloads != crate::quiet::holds_downloads()
            && shell.dispatch(Command::HoldDownloadsForGame(waits.downloads))
        {
            crate::quiet::told_downloads(waits.downloads);
        }
        crate::quiet::settle(waits.notifications);

        // On battery, with the saver on: hidden pages pause sooner, and the
        // processes step back while another app is in front.
        let battery = wanted.battery_saver && native::on_battery();
        if battery != told_battery && shell.dispatch(Command::SetOnBattery(battery)) {
            told_battery = battery;
        }
        let throttle = throttle_wanted(
            gaming && effects.slow_down,
            cpu_throttled,
            battery,
            native::aven_in_front(&tree),
        );
        if throttle != throttling {
            throttling = throttle;
            if !throttle {
                for pid in throttled.drain() {
                    native::set_efficiency(pid, false);
                }
            }
        }
        if throttle {
            // New processes (a page opened) join the others.
            for pid in &tree {
                if throttled.insert(*pid) {
                    native::set_efficiency(*pid, true);
                }
            }
            throttled.retain(|pid| tree.contains(pid));
        }

        *LATEST
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Totals {
            memory_mb: used_mb,
            cpu_percent,
            processes: tree.len(),
            game: gaming,
            throttled: throttle,
        });

        // The meter prints tens of MB below 1 GB and tenths of a GB above:
        // the interface is told when what it shows changes, not on every
        // step it would round away. Efficiency mode alone used to go untold.
        let step = if used_mb >= 1024 { 100 } else { 10 };
        let now = (used_mb / step * step, gaming, throttle, battery);
        if shown != Some(now) {
            shown = Some(now);
            if let Some(window) = app.get_webview_window(super::MAIN_LABEL) {
                let _ = window.eval(format!(
                    "window.dispatchEvent(new CustomEvent('aven:resources',{{detail:{{memory:{},game:{},throttled:{},battery:{}}}}}))",
                    now.0, gaming, throttle, battery
                ));
            }
        }
    }
}

mod native {
    use std::collections::{HashMap, HashSet};

    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
        PROCESS_MEMORY_COUNTERS_EX2,
    };
    use windows::Win32::System::Threading::{
        GetPriorityClass, GetProcessTimes, OpenProcess, ProcessPowerThrottling, SetPriorityClass,
        SetProcessInformation, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    };
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect,
        GetWindowThreadProcessId, IsZoomed, GWL_STYLE, WS_CAPTION,
    };

    /// Owns a process handle for the length of one call.
    struct Process(HANDLE);

    impl Drop for Process {
        fn drop(&mut self) {
            // SAFETY: the handle came from OpenProcess and is closed once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    fn open(
        pid: u32,
        access: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS,
    ) -> Option<Process> {
        // SAFETY: plain query; a refused or exited process yields an error.
        unsafe { OpenProcess(access, false, pid) }.ok().map(Process)
    }

    /// Aven's own process and every process under it (WebView2's browser,
    /// renderer, GPU and utility processes), and whether a program that
    /// records or broadcasts the screen runs: one walk of the system's
    /// processes for both. Of other programs only file names are looked at.
    pub(super) fn process_tree(root: u32) -> (HashSet<u32>, bool) {
        let mut children = HashMap::<u32, Vec<u32>>::new();
        let mut capturing = false;
        // SAFETY: a snapshot handle owned here and closed below.
        if let Ok(snapshot) = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) } {
            let snapshot = Process(snapshot);
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            // SAFETY: entry is sized and owned for the walk.
            let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
            while more {
                children
                    .entry(entry.th32ParentProcessID)
                    .or_default()
                    .push(entry.th32ProcessID);
                if !capturing {
                    let length = entry
                        .szExeFile
                        .iter()
                        .position(|unit| *unit == 0)
                        .unwrap_or(entry.szExeFile.len());
                    capturing = crate::streamer::is_capture_program(&String::from_utf16_lossy(
                        &entry.szExeFile[..length],
                    ));
                }
                // SAFETY: as above.
                more = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
            }
        }
        let mut tree = HashSet::from([root]);
        let mut queue = vec![root];
        while let Some(pid) = queue.pop() {
            let Some(born) = created(pid) else {
                continue;
            };
            for child in children.get(&pid).into_iter().flatten() {
                // Windows reuses process ids: an orphan whose long-gone
                // parent had the id one of ours has now is not ours, and
                // must not be slowed or counted. A real child is never older
                // than its parent. A recycled id cannot loop back either.
                if *child != 0
                    && !tree.contains(child)
                    && created(*child).is_some_and(|child_born| child_born >= born)
                {
                    tree.insert(*child);
                    queue.push(*child);
                }
            }
        }
        (tree, capturing)
    }

    /// When the process started, in FILETIME ticks; none for one that is
    /// gone or cannot be asked.
    fn created(pid: u32) -> Option<u64> {
        let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        let mut created = FILETIME::default();
        let mut exited = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: four FILETIMEs owned here.
        unsafe { GetProcessTimes(process.0, &mut created, &mut exited, &mut kernel, &mut user) }
            .ok()?;
        Some(filetime(created))
    }

    fn filetime(time: FILETIME) -> u64 {
        (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
    }

    /// What the process holds in memory that is its own, in bytes: its
    /// private working set, the figure Windows' Task Manager shows. None on
    /// a Windows too old to say.
    fn private_in_memory(process: &Process) -> Option<u64> {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2 {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
            ..Default::default()
        };
        // SAFETY: the counters are sized for the EX2 form and owned here.
        unsafe {
            GetProcessMemoryInfo(
                process.0,
                (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX2)
                    .cast::<PROCESS_MEMORY_COUNTERS>(),
                counters.cb,
            )
        }
        .ok()?;
        Some(counters.PrivateWorkingSetSize as u64)
    }

    /// Whether this Windows gives the private working set, for the tests.
    #[cfg(test)]
    pub(super) fn tells_private_memory() -> bool {
        open(std::process::id(), PROCESS_QUERY_LIMITED_INFORMATION)
            .is_some_and(|process| private_in_memory(&process).is_some())
    }

    /// What the process has asked the system to keep for it, in bytes, in
    /// memory or not: a graphics process asks for several times what it
    /// ever touches, so this overstates what Aven uses.
    fn private_commit(process: &Process) -> Option<u64> {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        // SAFETY: the counters are sized for the EX form and owned here.
        unsafe {
            GetProcessMemoryInfo(
                process.0,
                (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX)
                    .cast::<PROCESS_MEMORY_COUNTERS>(),
                counters.cb,
            )
        }
        .ok()?;
        Some(counters.PrivateUsage as u64)
    }

    /// What the tree holds in memory in MB, and each process's processor
    /// time. The memory is what Task Manager adds up for the same processes;
    /// where Windows cannot give that figure, what they asked for stands in.
    pub(super) fn measure(tree: &HashSet<u32>) -> (u64, HashMap<u32, u64>) {
        let mut bytes = 0u64;
        let mut times = HashMap::new();
        for pid in tree {
            let Some(process) = open(*pid, PROCESS_QUERY_LIMITED_INFORMATION) else {
                continue;
            };
            bytes += private_in_memory(&process)
                .or_else(|| private_commit(&process))
                .unwrap_or(0);
            let mut created = FILETIME::default();
            let mut exited = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            // SAFETY: four FILETIMEs owned here.
            if unsafe {
                GetProcessTimes(process.0, &mut created, &mut exited, &mut kernel, &mut user)
            }
            .is_ok()
            {
                times.insert(*pid, filetime(kernel) + filetime(user));
            }
        }
        (bytes / (1024 * 1024), times)
    }

    /// Whether Windows says the PC runs on its battery.
    pub(super) fn on_battery() -> bool {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: an owned out-struct.
        if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
            return false;
        }
        super::runs_on_battery(status.ACLineStatus, status.BatteryFlag)
    }

    /// The program file name of the window in front, as game mode notes it.
    pub(super) fn foreground_exe() -> Option<String> {
        use windows::Win32::System::Threading::{QueryFullProcessImageNameW, PROCESS_NAME_WIN32};
        // SAFETY: plain queries on the foreground window and its process,
        // into a buffer owned here.
        unsafe {
            let window = GetForegroundWindow();
            if window.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, Some(&mut pid));
            let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
            let mut buffer = [0u16; 1024];
            let mut size = buffer.len() as u32;
            QueryFullProcessImageNameW(
                process.0,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(buffer.as_mut_ptr()),
                &mut size,
            )
            .ok()?;
            let path = String::from_utf16_lossy(buffer.get(..size as usize)?);
            aven_core::game_profiles::exe_name(&path)
        }
    }

    /// Whether the window in front belongs to Aven.
    pub(super) fn aven_in_front(tree: &HashSet<u32>) -> bool {
        // SAFETY: plain queries on the current foreground window.
        unsafe {
            let window = GetForegroundWindow();
            if window.0.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, Some(&mut pid));
            tree.contains(&pid)
        }
    }

    /// Whether another application fills the screen in front: Windows' own
    /// answer (an exclusive fullscreen game, or a full-screen app), or a
    /// borderless window as large as its monitor. Aven itself never counts,
    /// so its own fullscreen video or F11 does not put it to sleep.
    pub(super) fn game_in_front(tree: &HashSet<u32>) -> bool {
        // SAFETY: plain window queries on the current foreground window.
        unsafe {
            let window = GetForegroundWindow();
            // Aven's own window in front (its fullscreen video, F11) or the
            // desktop never count.
            if !window.0.is_null() {
                let mut pid = 0u32;
                GetWindowThreadProcessId(window, Some(&mut pid));
                if tree.contains(&pid) || is_desktop(window) {
                    return false;
                }
            }
            // Windows' own answer holds even when the window in front is not
            // visible from here, as for some exclusive fullscreen games.
            if let Ok(state) = SHQueryUserNotificationState() {
                if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_BUSY {
                    return true;
                }
            }
            if window.0.is_null() {
                return false;
            }
            // A maximized window, or one with a title bar, is an application
            // at work: with the taskbar set to hide, it covers the screen
            // too. A borderless game has neither.
            let style = GetWindowLongW(window, GWL_STYLE) as u32;
            if IsZoomed(window).as_bool() || style & WS_CAPTION.0 == WS_CAPTION.0 {
                return false;
            }
            let mut rect = RECT::default();
            if GetWindowRect(window, &mut rect).is_err() {
                return false;
            }
            let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return false;
            }
            let screen = info.rcMonitor;
            rect.left <= screen.left
                && rect.top <= screen.top
                && rect.right >= screen.right
                && rect.bottom >= screen.bottom
        }
    }

    /// The desktop and the taskbar fill the screen too; they are not games.
    unsafe fn is_desktop(window: HWND) -> bool {
        let mut name = [0u16; 64];
        // SAFETY: the buffer is owned and sized for the call.
        let length = unsafe { GetClassNameW(window, &mut name) } as usize;
        let class = String::from_utf16_lossy(&name[..length.min(name.len())]);
        matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        )
    }

    /// Below-normal priority and Windows' efficiency mode, or back to normal.
    pub(super) fn set_efficiency(pid: u32, on: bool) {
        let Some(process) = open(
            pid,
            PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION,
        ) else {
            return;
        };
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: if on {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            } else {
                0
            },
            StateMask: if on {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            } else {
                0
            },
        };
        // Only between the two steps used here: WebView2 runs the processes
        // of hidden pages lower still, and neither step should raise them.
        let (from, to) = if on {
            (NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS)
        } else {
            (BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS)
        };
        // SAFETY: a live handle opened for these calls, and a valid, owned
        // PROCESS_POWER_THROTTLING_STATE.
        unsafe {
            if GetPriorityClass(process.0) == from.0 {
                let _ = SetPriorityClass(process.0, to);
            }
            let _ = SetProcessInformation(
                process.0,
                ProcessPowerThrottling,
                (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(),
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coming_back_wakes_the_watch_once_and_only_then() {
        let started = Instant::now();
        assert!(!returned_before(started + Duration::from_millis(40)));
        assert!(started.elapsed() >= Duration::from_millis(40));
        // Come back before the watch waits, or while it does: once each.
        person_returned();
        assert!(returned_before(Instant::now() + Duration::from_secs(20)));
        let ring = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(30));
            person_returned();
        });
        let waited = Instant::now();
        assert!(returned_before(waited + Duration::from_secs(20)));
        assert!(waited.elapsed() < Duration::from_secs(10));
        ring.join().unwrap();
        assert!(!returned_before(Instant::now()));
    }

    #[test]
    fn the_memory_figure_counts_what_is_held_not_what_is_asked_for() {
        const MB: usize = 1024 * 1024;
        let own = std::collections::HashSet::from([std::process::id()]);
        let held = || native::measure(&own).0 as i64;
        if !native::tells_private_memory() {
            // A Windows too old for the figure: what was asked for stands in.
            assert!(held() > 0);
            return;
        }
        let before = held();
        assert!(before > 0, "this process holds memory of its own");
        // Asked for and never touched: Windows keeps no memory behind it.
        let mut asked = Vec::<u8>::with_capacity(256 * MB);
        assert!(
            held() - before < 64,
            "256 MB asked for and untouched must not count as used"
        );
        // Touched, one byte a page: now it is held.
        // SAFETY: inside the capacity just reserved; every byte read below
        // was written here first.
        unsafe { asked.set_len(96 * MB) };
        for page in asked.chunks_mut(4096) {
            page[0] = 1;
        }
        let touched = held() - before;
        assert!(
            touched >= 64,
            "96 MB touched must count as used, counted {touched} MB"
        );
        assert_eq!(std::hint::black_box(&asked)[4096], 1);
    }

    #[test]
    fn the_battery_counts_only_when_the_mains_are_off_and_a_battery_is_there() {
        assert!(runs_on_battery(0, 1), "on battery, charge high");
        assert!(runs_on_battery(0, 8 | 2), "on battery, low");
        assert!(!runs_on_battery(1, 8), "plugged in, charging");
        assert!(!runs_on_battery(255, 1), "mains state unknown");
        assert!(!runs_on_battery(0, 128), "a desktop has no battery");
        assert!(!runs_on_battery(0, 255), "battery state unknown");
    }

    #[test]
    fn a_game_seen_goes_first_once_and_an_unchanged_list_is_not_written_again() {
        assert_eq!(seen_update(None, "a.exe").as_deref(), Some(r#"["a.exe"]"#));
        assert_eq!(
            seen_update(Some(r#"["b.exe","a.exe"]"#), "a.exe").as_deref(),
            Some(r#"["a.exe","b.exe"]"#)
        );
        assert_eq!(seen_update(Some(r#"["a.exe","b.exe"]"#), "a.exe"), None);
        assert_eq!(
            seen_update(Some("not json"), "a.exe").as_deref(),
            Some(r#"["a.exe"]"#),
            "a damaged list starts again"
        );
    }

    #[test]
    fn on_battery_aven_steps_back_only_while_another_app_is_in_front() {
        assert!(
            !throttle_wanted(false, false, true, true),
            "in front, on battery"
        );
        assert!(
            throttle_wanted(false, false, true, false),
            "behind, on battery"
        );
        assert!(
            !throttle_wanted(false, false, false, false),
            "behind, plugged in"
        );
        assert!(throttle_wanted(true, false, false, true), "a game always");
        assert!(
            throttle_wanted(false, true, false, true),
            "the processor cap always"
        );
    }

    #[test]
    fn the_memory_cap_holds_its_level_inside_the_margin() {
        assert_eq!(cap_level(500, 0, 2), 0, "no cap, no pressure");
        assert_eq!(cap_level(800, 1000, 0), 0);
        assert_eq!(cap_level(1050, 1000, 0), 1, "over the cap");
        assert_eq!(cap_level(1200, 1000, 0), 2, "well over the cap");
        assert_eq!(cap_level(950, 1000, 1), 1, "inside the margin, held");
        assert_eq!(cap_level(950, 1000, 0), 0, "inside the margin, held");
        assert_eq!(cap_level(850, 1000, 2), 0, "under the margin, released");
    }

    #[test]
    fn pressure_levels_round_trip() {
        for tier in [
            MemoryPressure::Normal,
            MemoryPressure::Warning,
            MemoryPressure::Critical,
        ] {
            assert_eq!(pressure(level(tier)), tier);
        }
    }
}
