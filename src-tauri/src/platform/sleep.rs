use std::sync::mpsc::{self, Sender};
use std::thread;

enum SleepCmd {
    SetEnabled(bool),
    SetLocalPlaying(bool),
    SetCastPlaying(bool),
}

/// Keeps the OS awake while music is playing (locally or via Cast).
/// Uses a dedicated persistent thread because Win32 `SetThreadExecutionState`
/// is tracked per thread.
pub struct SleepInhibitor {
    tx: Sender<SleepCmd>,
}

impl SleepInhibitor {
    pub fn new(initial_enabled: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("era-sleep-inhibitor".to_string())
            .spawn(move || inhibitor_loop(rx, initial_enabled))
            .expect("Failed to spawn sleep inhibitor thread");
        Self { tx }
    }

    pub fn set_enabled(&self, enabled: bool) {
        let _ = self.tx.send(SleepCmd::SetEnabled(enabled));
    }

    pub fn set_local_playing(&self, playing: bool) {
        let _ = self.tx.send(SleepCmd::SetLocalPlaying(playing));
    }

    pub fn set_cast_playing(&self, playing: bool) {
        let _ = self.tx.send(SleepCmd::SetCastPlaying(playing));
    }
}

fn inhibitor_loop(rx: mpsc::Receiver<SleepCmd>, mut enabled: bool) {
    let mut local_playing = false;
    let mut cast_playing = false;
    let mut held = false;
    let mut guard = InhibitGuard::new();

    while let Ok(cmd) = rx.recv() {
        match cmd {
            SleepCmd::SetEnabled(e) => enabled = e,
            SleepCmd::SetLocalPlaying(p) => local_playing = p,
            SleepCmd::SetCastPlaying(p) => cast_playing = p,
        }
        let want = enabled && (local_playing || cast_playing);
        if want != held {
            guard.set(want);
            held = want;
        }
    }

    if held {
        guard.set(false);
    }
}

#[cfg(windows)]
struct InhibitGuard;

#[cfg(windows)]
impl InhibitGuard {
    fn new() -> Self {
        Self
    }

    fn set(&mut self, prevent: bool) {
        use windows::Win32::System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
        };
        unsafe {
            if prevent {
                let _ = SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
            } else {
                let _ = SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
    }
}

#[cfg(target_os = "linux")]
struct InhibitGuard {
    child: Option<std::process::Child>,
}

#[cfg(target_os = "linux")]
impl InhibitGuard {
    fn new() -> Self {
        Self { child: None }
    }

    fn set(&mut self, prevent: bool) {
        use std::process::{Command, Stdio};
        if prevent {
            if self.child.is_none() {
                self.child = Command::new("systemd-inhibit")
                    .args([
                        "--what=idle:sleep",
                        "--who=Era",
                        "--why=Playing audio",
                        "--mode=block",
                        "sleep",
                        "infinity",
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok();
            }
        } else if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for InhibitGuard {
    fn drop(&mut self) {
        self.set(false);
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
struct InhibitGuard;

#[cfg(not(any(windows, target_os = "linux")))]
impl InhibitGuard {
    fn new() -> Self {
        Self
    }

    fn set(&mut self, _prevent: bool) {}
}
