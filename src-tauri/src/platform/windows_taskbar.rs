#![cfg(windows)]

use crate::platform::MediaAction;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    DefSubclassProc, ITaskbarList3, SetWindowSubclass, TaskbarList, THBF_ENABLED, THBN_CLICKED,
    THUMBBUTTON, THB_FLAGS, THB_ICON, THB_TOOLTIP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, RegisterWindowMessageW, HICON, ICONINFO,
};

const BTN_PREV: u32 = 9001;
const BTN_PLAY_PAUSE: u32 = 9002;
const BTN_NEXT: u32 = 9003;
const SUBCLASS_ID: usize = 0xE8A01;

static TASKBAR_DISPATCH: OnceLock<Arc<dyn Fn(MediaAction) + Send + Sync>> = OnceLock::new();
static TASKBAR_INSTANCE: OnceLock<Arc<Mutex<WindowsTaskbarToolbar>>> = OnceLock::new();
static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static CURRENT_PLAYING: AtomicBool = AtomicBool::new(false);
static USE_ENGLISH: AtomicBool = AtomicBool::new(false);

pub struct WindowsTaskbarToolbar {
    hwnd: HWND,
    taskbar: ITaskbarList3,
    icon_prev: HICON,
    icon_play: HICON,
    icon_pause: HICON,
    icon_next: HICON,
    added: bool,
    last_playing: Option<bool>,
}

unsafe impl Send for WindowsTaskbarToolbar {}

impl WindowsTaskbarToolbar {
    pub fn init(
        hwnd_raw: isize,
        dispatch: Arc<dyn Fn(MediaAction) + Send + Sync>,
        english: bool,
    ) -> Result<Arc<Mutex<Self>>, String> {
        let _ = TASKBAR_DISPATCH.set(dispatch);
        USE_ENGLISH.store(english, Ordering::Relaxed);
        let hwnd = HWND(hwnd_raw as *mut _);
        unsafe {
            let wm = RegisterWindowMessageW(w!("TaskbarButtonCreated"));
            WM_TASKBAR_CREATED.store(wm, Ordering::Release);

            let taskbar: ITaskbarList3 =
                CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("ITaskbarList3 create failed: {e}"))?;
            taskbar
                .HrInit()
                .map_err(|e| format!("ITaskbarList3 HrInit failed: {e}"))?;

            let icon_prev = create_glyph_icon(IconGlyph::Prev);
            let icon_play = create_glyph_icon(IconGlyph::Play);
            let icon_pause = create_glyph_icon(IconGlyph::Pause);
            let icon_next = create_glyph_icon(IconGlyph::Next);

            let _ = SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0);

            let mut toolbar = Self {
                hwnd,
                taskbar,
                icon_prev,
                icon_play,
                icon_pause,
                icon_next,
                added: false,
                last_playing: None,
            };
            toolbar.try_add_buttons(false);
            let arc = Arc::new(Mutex::new(toolbar));
            let _ = TASKBAR_INSTANCE.set(arc.clone());
            Ok(arc)
        }
    }

    fn make_button(id: u32, icon: HICON, tooltip: &str) -> THUMBBUTTON {
        let mut tip = [0u16; 260];
        for (i, ch) in tooltip.encode_utf16().take(259).enumerate() {
            tip[i] = ch;
        }
        THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            iId: id,
            iBitmap: 0,
            hIcon: icon,
            szTip: tip,
            dwFlags: THBF_ENABLED,
        }
    }

    unsafe fn try_add_buttons(&mut self, playing: bool) {
        let en = USE_ENGLISH.load(Ordering::Relaxed);
        let mid_icon = if playing {
            self.icon_pause
        } else {
            self.icon_play
        };
        let (prev_tip, mid_tip, next_tip) = if en {
            ("Previous", if playing { "Pause" } else { "Play" }, "Next")
        } else {
            ("Предыдущий", if playing { "Пауза" } else { "Воспроизвести" }, "Следующий")
        };
        let buttons = [
            Self::make_button(BTN_PREV, self.icon_prev, prev_tip),
            Self::make_button(BTN_PLAY_PAUSE, mid_icon, mid_tip),
            Self::make_button(BTN_NEXT, self.icon_next, next_tip),
        ];
        if self.taskbar.ThumbBarAddButtons(self.hwnd, &buttons).is_ok() {
            self.added = true;
            self.last_playing = Some(playing);
        }
    }

    pub fn ensure_buttons(&mut self) {
        if !self.added {
            unsafe {
                self.try_add_buttons(CURRENT_PLAYING.load(Ordering::Relaxed));
            }
        }
    }

    pub fn reset_and_add(&mut self) {
        self.added = false;
        self.last_playing = None;
        unsafe {
            self.try_add_buttons(CURRENT_PLAYING.load(Ordering::Relaxed));
        }
    }

    pub fn update_playing(&mut self, playing: bool) {
        CURRENT_PLAYING.store(playing, Ordering::Relaxed);
        unsafe {
            if !self.added {
                self.try_add_buttons(playing);
                return;
            }
            if self.last_playing == Some(playing) {
                return;
            }
            let mid_icon = if playing {
                self.icon_pause
            } else {
                self.icon_play
            };
            let mid_tip = if USE_ENGLISH.load(Ordering::Relaxed) {
                if playing { "Pause" } else { "Play" }
            } else if playing {
                "Пауза"
            } else {
                "Воспроизвести"
            };
            let btn = [Self::make_button(BTN_PLAY_PAUSE, mid_icon, mid_tip)];
            if self.taskbar.ThumbBarUpdateButtons(self.hwnd, &btn).is_ok() {
                self.last_playing = Some(playing);
            }
        }
    }
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    _ref_data: usize,
) -> LRESULT {
    const WM_COMMAND: u32 = 0x0111;
    let wm_tb = WM_TASKBAR_CREATED.load(Ordering::Acquire);
    if wm_tb != 0 && msg == wm_tb {
        if let Some(tb_arc) = TASKBAR_INSTANCE.get() {
            if let Some(mut tb) = tb_arc.try_lock() {
                tb.reset_and_add();
            }
        }
    } else if msg == WM_COMMAND {
        let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
        let id = (wparam.0 & 0xFFFF) as u32;
        if code == THBN_CLICKED {
            if let Some(dispatch) = TASKBAR_DISPATCH.get() {
                match id {
                    BTN_PREV => dispatch(MediaAction::Prev),
                    BTN_PLAY_PAUSE => dispatch(MediaAction::TogglePlayPause),
                    BTN_NEXT => dispatch(MediaAction::Next),
                    _ => {}
                }
            }
            return LRESULT(0);
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

#[derive(Clone, Copy)]
enum IconGlyph {
    Prev,
    Play,
    Pause,
    Next,
}

unsafe fn create_glyph_icon(glyph: IconGlyph) -> HICON {
    const SIZE: i32 = 24;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let color_bmp: HBITMAP =
        CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0).unwrap_or_default();
    if !color_bmp.is_invalid() && !bits_ptr.is_null() {
        let pixels = std::slice::from_raw_parts_mut(bits_ptr as *mut u32, (SIZE * SIZE) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let on = match glyph {
                    IconGlyph::Play => {
                        let dy = (y - 12).abs() as f32;
                        x >= 7 && x <= 18 && dy <= (18 - x) as f32 * 0.65
                    }
                    IconGlyph::Pause => {
                        y >= 5 && y <= 18 && ((x >= 6 && x <= 9) || (x >= 14 && x <= 17))
                    }
                    IconGlyph::Prev => {
                        let bar = x >= 5 && x <= 7 && y >= 5 && y <= 18;
                        let dy = (y - 12).abs() as f32;
                        let tri = x >= 9 && x <= 18 && dy <= (x - 9) as f32 * 0.72;
                        bar || tri
                    }
                    IconGlyph::Next => {
                        let bar = x >= 16 && x <= 18 && y >= 5 && y <= 18;
                        let dy = (y - 12).abs() as f32;
                        let tri = x >= 5 && x <= 14 && dy <= (14 - x) as f32 * 0.72;
                        bar || tri
                    }
                };
                // Crisp pure-white ARGB glyph on transparent background
                pixels[(y * SIZE + x) as usize] = if on { 0xFFFFFFFF } else { 0x00000000 };
            }
        }
    }

    // Explicitly initialize 1-bit mask bitmap to all zeros (per-pixel alpha comes from 32-bit color DIB)
    let zero_mask = [0u8; ((SIZE * SIZE) / 8) as usize];
    let mask_bmp: HBITMAP = CreateBitmap(SIZE, SIZE, 1, 1, Some(zero_mask.as_ptr() as *const _));
    let icon_info = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };
    let hicon = CreateIconIndirect(&icon_info).unwrap_or_default();
    let _ = DeleteObject(color_bmp);
    let _ = DeleteObject(mask_bmp);
    hicon
}
