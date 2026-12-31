pub mod media_controls;
pub mod sleep;
#[cfg(windows)]
pub mod windows_taskbar;

#[derive(Debug, Clone, Copy)]
pub enum MediaAction {
    Play,
    Pause,
    TogglePlayPause,
    Next,
    Prev,
    Stop,
    SeekTo(u64),
}
