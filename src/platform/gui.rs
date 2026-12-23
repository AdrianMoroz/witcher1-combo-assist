//! Native Win32 control panel, calibration and session lifecycle.
//! WM_TIMER polls on the UI thread; no hooks, injected DLLs or global input worker.
use super::{native::{self, wide, CursorCapture, SessionLock}, overlay::Overlay, storage::Storage};
use std::{
    cell::RefCell, collections::VecDeque, ffi::c_void, mem::zeroed,
    ptr::{null, null_mut}, slice, time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use witcher1_combo_assist::{
    calibration::{Calibration, Frame, Label},
    engine::{submit_cue, Controller, Controls},
    profile::Profile,
    settings::*,
};

const WINDOW_CLASS: &str = "WitcherComboAssistRust";
const WINDOW_TITLE: &str = "Witcher 1 Combo Assist - Rust";
const CLIENT_WIDTH: i32 = 740;
const CLIENT_HEIGHT: i32 = 680;
const TIMER_ID: usize = 1;
const TIMER_MS: u32 = 16;
const LOG_LINES: usize = 80;
const PREVIEW_SIZE: i32 = 160;
const DEFAULT_DPI: i32 = 96;
// Native STATIC / BUTTON constants (WinUser.h).
const STATIC_BITMAP: u32 = 0x000e;
const STATIC_CENTER: u32 = 0x0001;
const STATIC_CENTER_IMAGE: u32 = 0x0200;
const STATIC_SET_IMAGE: u32 = 0x0172;
const BUTTON_CHECKED: usize = 1;
const BUTTON_UNCHECKED: usize = 0;
const CLICK_NOTIFICATION: usize = 0;
const COMBO_ERR: isize = -1;
const EDIT_TEXT_LIMIT: usize = 64;
// Standard EDIT control messages from WinUser.h. The bindings expose
// other edit styles but not these message constants in WindowsAndMessaging.
const EDIT_SET_SELECTION: u32 = 0x00B1;
const EDIT_SCROLL_CARET: u32 = 0x00B7;
const EDIT_SET_LIMIT_TEXT: u32 = 0x00C5;

#[derive(Clone, Copy)]
#[repr(u16)]
enum Id {
    Dry = 100, Live, Stop, Record, Toggle, Exit, Movement, Sound, DefaultProfile,
    Indicator, Corner, LargeIndicator, PrevClip, NextClip, PrevTen, Prev, Next, NextTen,
    Flame, Other, Unlabel, SaveProfile, ClearSamples,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn text(hwnd: HWND, value: &str) {
    unsafe { SetWindowTextW(hwnd, wide(value).as_ptr()); }
}

fn read_text(hwnd: HWND) -> String {
    let mut buffer = vec![0u16; EDIT_TEXT_LIMIT + 1];
    let length = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) }.max(0);
    String::from_utf16_lossy(&buffer[..length as usize])
}

fn checked(hwnd: HWND) -> bool {
    unsafe { SendMessageW(hwnd, BM_GETCHECK, 0, 0) as usize == BUTTON_CHECKED }
}

fn check(hwnd: HWND, value: bool) {
    unsafe { SendMessageW(hwnd, BM_SETCHECK, if value { BUTTON_CHECKED } else { BUTTON_UNCHECKED }, 0); }
}

fn combo_add(hwnd: HWND, item: &str) {
    unsafe { SendMessageW(hwnd, CB_ADDSTRING, 0, wide(item).as_ptr() as isize); }
}

fn combo_select(hwnd: HWND, index: usize) {
    unsafe { SendMessageW(hwnd, CB_SETCURSEL, index, 0); }
}

fn selected(hwnd: HWND) -> usize {
    let index = unsafe { SendMessageW(hwnd, CB_GETCURSEL, 0, 0) };
    if index == COMBO_ERR { 0 } else { index as usize }
}

fn error_dialog(hwnd: HWND, message: &str) {
    unsafe { MessageBoxW(hwnd, wide(message).as_ptr(), wide(WINDOW_TITLE).as_ptr(), MB_OK | MB_ICONERROR); }
}

struct Builder { parent: HWND, dpi: i32 }

impl Builder {
    fn scaled(&self, n: i32) -> i32 { (n * self.dpi + DEFAULT_DPI / 2) / DEFAULT_DPI }

    fn control(&self, class: &str, title: &str, id: Option<Id>, style: u32,
        rect: (i32, i32, i32, i32)) -> Result<HWND, String> {
        let (x, y, width, height) = rect;
        unsafe {
            let hwnd = CreateWindowExW(
                0, wide(class).as_ptr(), wide(title).as_ptr(), WS_CHILD | WS_VISIBLE | style,
                self.scaled(x), self.scaled(y), self.scaled(width), self.scaled(height),
                self.parent, id.map_or(null_mut(), |id| id as usize as HMENU),
                GetModuleHandleW(null()), null(),
            );
            if hwnd.is_null() { return Err(native::last_error("Create panel control")); }
            SendMessageW(hwnd, WM_SETFONT, GetStockObject(DEFAULT_GUI_FONT) as usize, 1);
            Ok(hwnd)
        }
    }

    fn label(&self, title: &str, rect: (i32,i32,i32,i32)) -> Result<HWND,String> {
        self.control("STATIC", title, None, 0, rect)
    }
    fn button(&self, title: &str, id: Id, rect: (i32,i32,i32,i32)) -> Result<HWND,String> {
        self.control("BUTTON", title, Some(id), WS_TABSTOP | BS_PUSHBUTTON as u32, rect)
    }
    fn checkbox(&self, title: &str, id: Id, rect: (i32,i32,i32,i32)) -> Result<HWND,String> {
        self.control("BUTTON", title, Some(id), WS_TABSTOP | BS_AUTOCHECKBOX as u32, rect)
    }
    fn edit(&self, title: &str, id: Id, rect: (i32,i32,i32,i32)) -> Result<HWND,String> {
        let hwnd = self.control("EDIT", title, Some(id), WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32, rect)?;
        unsafe { SendMessageW(hwnd, EDIT_SET_LIMIT_TEXT, EDIT_TEXT_LIMIT, 0); }
        Ok(hwnd)
    }
    fn combo(&self, id: Id, rect: (i32,i32,i32,i32)) -> Result<HWND,String> {
        self.control("COMBOBOX", "", Some(id), WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32, rect)
    }
}

struct ControlsPanel {
    status: HWND,
    instructions: HWND,
    profile: HWND,
    activity: HWND,
    toggle: HWND,
    exit: HWND,
    movement: HWND,
    sound: HWND,
    default_profile: HWND,
    indicator: HWND,
    corner: HWND,
    large: HWND,
    preview: HWND,
    frame_info: HWND,
    sample_count: HWND,
    stop: HWND,
    session_starts: Vec<HWND>,
    options: Vec<HWND>,
    label_buttons: Vec<HWND>,
    preview_pixels: i32,
}

impl ControlsPanel {
    fn new(b: &Builder, prefs: &Preferences) -> Result<Self,String> {
        b.label("Witcher 1 Combo Assist | Rust preview", (20, 12, 700, 22))?;
        let status = b.label("Stopped | Assist OFF", (20, 40, 700, 24))?;
        let instructions = b.label("Start a dry run, switch to the game, press F8, then click an enemy.", (20, 70, 700, 38))?;
        let dry = b.button("Start dry run", Id::Dry, (20, 112, 145, 31))?;
        let live = b.button("Start live mode", Id::Live, (175, 112, 145, 31))?;
        let stop = b.button("Stop session", Id::Stop, (330, 112, 145, 31))?;
        let record = b.button("Record samples", Id::Record, (485, 112, 145, 31))?;
        b.label("Toggle key", (20, 158, 95, 22))?;
        let toggle = b.combo(Id::Toggle, (115, 154, 80, 240))?;
        b.label("Exit key", (216, 158, 75, 22))?;
        let exit = b.combo(Id::Exit, (290, 154, 80, 240))?;
        b.label("Movement (px)", (390, 158, 120, 22))?;
        let movement = b.edit(&format!("{}", prefs.movement_pixels), Id::Movement, (510, 154, 120, 26))?;
        let sound = b.checkbox("Toggle sounds", Id::Sound, (20, 192, 160, 24))?;
        let default_profile = b.checkbox("Always use built-in calibration", Id::DefaultProfile, (210, 192, 280, 24))?;
        let indicator = b.checkbox("In-game indicator (windowed)", Id::Indicator, (20, 228, 260, 24))?;
        let corner = b.combo(Id::Corner, (285, 226, 145, 160))?;
        let large = b.checkbox("Large indicator", Id::LargeIndicator, (450, 228, 180, 24))?;
        let profile = b.label("", (20, 265, 700, 32))?;
        b.label("Activity (copy text with Ctrl+C)", (20, 306, 350, 22))?;
        b.label("Optional calibration | cursor preview", (402, 306, 320, 22))?;
        let activity = b.control("EDIT", "", None, WS_TABSTOP | WS_BORDER | WS_VSCROLL
            | ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32, (20, 331, 365, 290))?;
        let preview = b.control("STATIC", "", None, WS_BORDER | STATIC_BITMAP | STATIC_CENTER | STATIC_CENTER_IMAGE,
            (476, 333, PREVIEW_SIZE + 2, PREVIEW_SIZE + 2))?;
        let frame_info = b.label("No recording yet.", (402, 500, 315, 22))?;
        let sample_count = b.label("Flame: 0 | Other: 0", (402, 524, 315, 22))?;
        let buttons = [
            b.button("Clip -", Id::PrevClip, (402, 552, 64, 26))?,
            b.button("<< 10", Id::PrevTen, (468, 552, 58, 26))?,
            b.button("<", Id::Prev, (528, 552, 39, 26))?,
            b.button(">", Id::Next, (569, 552, 39, 26))?,
            b.button("10 >>", Id::NextTen, (610, 552, 58, 26))?,
            b.button("Clip +", Id::NextClip, (670, 552, 55, 26))?,
            b.button("Flame", Id::Flame, (402, 583, 94, 29))?,
            b.button("Other", Id::Other, (502, 583, 104, 29))?,
            b.button("Unlabel", Id::Unlabel, (612, 583, 113, 29))?,
            b.button("Save profile", Id::SaveProfile, (402, 618, 155, 32))?,
            b.button("Clear samples", Id::ClearSamples, (570, 618, 155, 32))?,
        ];
        b.label("F6 captures 6 seconds; F7 stops recording. Samples stay in memory.", (20, 640, 365, 32))?;

        for key in 1..=12 {
            combo_add(toggle, &format!("F{key}"));
            combo_add(exit, &format!("F{key}"));
        }
        combo_select(toggle, usize::from(prefs.toggle_key - 1));
        combo_select(exit, usize::from(prefs.exit_key - 1));
        for position in ["Top left", "Top right", "Bottom left", "Bottom right"] { combo_add(corner, position); }
        combo_select(corner, match prefs.corner { Corner::TopLeft => 0, Corner::TopRight => 1, Corner::BottomLeft => 2, Corner::BottomRight => 3 });
        check(sound, prefs.sounds);
        check(default_profile, prefs.use_default_profile);
        check(indicator, prefs.overlay);
        check(large, prefs.large_overlay);
        Ok(Self {
            status, instructions, profile, activity, toggle, exit, movement, sound, default_profile,
            indicator, corner, large, preview, frame_info, sample_count, stop,
            session_starts: vec![dry,live,record], options: vec![toggle, exit, movement, sound, default_profile, indicator, corner, large],
            label_buttons: buttons.to_vec(), preview_pixels: b.scaled(PREVIEW_SIZE),
        })
    }

    fn preferences(&self) -> Result<Preferences, String> {
        let prefs = Preferences {
            toggle_key: (selected(self.toggle) + 1) as u8,
            exit_key: (selected(self.exit) + 1) as u8,
            movement_pixels: read_text(self.movement).trim().parse().map_err(|_| "Enter a positive movement allowance.")?,
            sounds: checked(self.sound),
            use_default_profile: checked(self.default_profile),
            overlay: checked(self.indicator),
            corner: match selected(self.corner) { 1 => Corner::TopRight, 2 => Corner::BottomLeft, 3 => Corner::BottomRight, _ => Corner::TopLeft },
            large_overlay: checked(self.large),
        };
        prefs.validate()?;
        Ok(prefs)
    }

    fn running(&self, active: bool, samples: bool) {
        unsafe {
            for &hwnd in self.session_starts.iter().chain(&self.options) { EnableWindow(hwnd, (!active) as i32); }
            for &hwnd in &self.label_buttons { EnableWindow(hwnd, (!active && samples) as i32); }
            EnableWindow(self.stop, active as i32);
        }
    }
}

struct ActiveSession {
    _lock: SessionLock,
    capture: CursorCapture,
    prefs: Preferences,
    began: Instant,
    last_poll: Instant,
    mode: Mode,
}

enum Mode {
    Assist { live: bool, controller: Controller, profile: Profile },
    Record { prior_record_key: bool, clip_start: Option<Instant>, clip_window: Option<usize>, frames: Vec<Frame> },
}

struct App {
    hwnd: HWND,
    controls: ControlsPanel,
    storage: Storage,
    session: Option<ActiveSession>,
    calibration: Calibration,
    preview_bitmap: HBITMAP,
    overlay: Option<Overlay>,
    logs: VecDeque<String>,
    last_status: String,
}

impl App {
    fn log(&mut self, message: impl Into<String>) {
        self.logs.push_back(message.into());
        while self.logs.len() > LOG_LINES { self.logs.pop_front(); }
        let joined = self.logs.iter().map(String::as_str).collect::<Vec<_>>().join("\r\n");
        text(self.controls.activity, &joined);
        unsafe {
            SendMessageW(self.controls.activity, EDIT_SET_SELECTION, usize::MAX, -1);
            SendMessageW(self.controls.activity, EDIT_SCROLL_CARET, 0, 0);
        }
    }

    fn status(&mut self, value: &str) {
        if self.last_status != value {
            text(self.controls.status, value);
            self.last_status = value.into();
        }
    }

    fn refresh_profile(&mut self) {
        let message = match self.storage.load_profile(checked(self.controls.default_profile)) {
            Ok((p, source)) => format!("Calibration: {source} ({} flame fingerprints). Dry run first.", p.counts().0),
            Err(error) => format!("Profile error: {error} Choose built-in calibration or recalibrate."),
        };
        text(self.controls.profile, &message);
    }

    fn start(&mut self, mode: Id) -> Result<(), String> {
        if self.session.is_some() { return Err("Stop the current session first.".into()); }
        if matches!(mode, Id::Live) && native::swapped_buttons() {
            return Err("Live mode currently requires the standard left-primary mouse layout. Dry run is available.".into());
        }
        let prefs = self.controls.preferences()?;
        let selected_mode = match mode {
            Id::Record => {
                if self.calibration.total() + MAX_CLIP_FRAMES > MAX_STORED_FRAMES {
                    return Err("Clear samples before recording again.".into());
                }
                Mode::Record { prior_record_key: native::down(i32::from(VK_F6)), clip_start: None, clip_window: None, frames: Vec::new() }
            }
            Id::Dry | Id::Live => {
                let (profile, source) = self.storage.load_profile(prefs.use_default_profile)?;
                self.log(format!("Using {source}."));
                Mode::Assist {
                    live: matches!(mode, Id::Live),
                    controller: Controller::new(&prefs, native::down(native::function_key(prefs.toggle_key)), native::left_down()),
                    profile,
                }
            }
            _ => return Err("Invalid mode.".into()),
        };
        let lock = SessionLock::acquire()?;
        let capture = CursorCapture::new()?;
        if let Err(error) = self.storage.save_preferences(&prefs) { self.log(format!("Settings not saved: {error}")); }
        self.controls.running(true, self.calibration.total() > 0);
        self.status("Starting session | Assist OFF");
        if matches!(&selected_mode, Mode::Record { .. }) {
            text(self.controls.instructions, "Switch to the game. F6 records six seconds of cursor images. F7 stops.");
            self.log("Recorder ready. Samples remain in RAM, not on disk.");
        } else {
            text(self.controls.instructions, &format!("Focus game. F{} enables/disables; F{} stops. Click each enemy normally.", prefs.toggle_key, prefs.exit_key));
            self.log(format!("Starts OFF. F{} toggle | F{} stop | movement {} px.", prefs.toggle_key, prefs.exit_key, prefs.movement_pixels));
        }
        let began = Instant::now();
        self.session = Some(ActiveSession { _lock: lock, capture, prefs, began, last_poll: began, mode: selected_mode });
        Ok(())
    }

    fn finish_clip(&mut self, frames: &mut Vec<Frame>) {
        if frames.is_empty() { return; }
        let count = frames.len();
        match self.calibration.append(std::mem::take(frames)) {
            Ok(()) => self.log(format!("Captured {count} cursor frames. Label the flame and ordinary sword images.")),
            Err(error) => self.log(error),
        }
        self.refresh_preview();
    }

    fn stop(&mut self) {
        if let Some(mut session) = self.session.take() {
            if let Mode::Record { frames, .. } = &mut session.mode { self.finish_clip(frames); }
            // Drop capture and mutex before re-enabling controls.
            drop(session);
        }
        self.overlay = None;
        self.status("Stopped | Assist OFF");
        text(self.controls.instructions, "Start a dry run, focus the game and use your selected toggle key.");
        self.controls.running(false, self.calibration.total() > 0);
        self.refresh_profile();
        self.log("Session stopped. Assistance OFF.");
    }

    fn update_overlay(&mut self, value: &str, prefs: &Preferences) -> bool {
        if !prefs.overlay { return true; }
        if self.overlay.is_none() {
            match Overlay::new() {
                Ok(overlay) => self.overlay = Some(overlay),
                Err(error) => { self.log(format!("Indicator unavailable: {error}")); return false; }
            }
        }
        if let Some(overlay) = self.overlay.as_mut() {
            if let Err(error) = overlay.update(value, prefs) {
                self.overlay = None;
                self.log(format!("Indicator error: {error}"));
                return false;
            }
        }
        true
    }

    fn timer(&mut self) {
        let Some(mut session) = self.session.take() else { return; };
        let now = Instant::now();
        // WM_TIMER is best effort; never assume a guaranteed frame rate.
        if now.duration_since(session.last_poll) < POLL_INTERVAL.saturating_sub(Duration::from_millis(2)) {
            self.session = Some(session);
            return;
        }
        session.last_poll = now;
        let elapsed = now.duration_since(session.began);
        let mut stop = false;
        match &mut session.mode {
            Mode::Assist { live, controller, profile } => {
                if native::down(native::function_key(session.prefs.exit_key)) || (*live && native::swapped_buttons()) {
                    stop = true;
                } else {
                    let target = native::target();
                    let controls = Controls {
                        target, toggle: native::down(native::function_key(session.prefs.toggle_key)),
                        mouse: target.is_some() && native::left_down(),
                        cancel: target.is_some() && native::canceled(),
                    };
                    let prior = controller.enabled;
                    let mut messages = Vec::new();
                    if controller.tick(controls, elapsed, &mut messages) {
                        if let Some(rgb) = session.capture.capture() {
                            if let Some(expected) = target {
                                submit_cue(controller, profile.matches(&rgb), elapsed, *live,
                                    || native::click(expected, &session.prefs), &mut messages);
                            }
                        } else {
                            controller.end_chain("Win32 cursor capture failed", &mut messages);
                        }
                    }
                    if prior != controller.enabled && session.prefs.sounds { native::sound(controller.enabled); }
                    for message in messages { self.log(message); }
                    let value = controller.status(*live);
                    self.status(&format!("{value} | chain clicks: {}", controller.clicks));
                    if !self.update_overlay(&value, &session.prefs) {
                        session.prefs.overlay = false;
                    }
                }
            }
            Mode::Record { prior_record_key, clip_start, clip_window, frames } => {
                let record = native::down(i32::from(VK_F6));
                if native::down(i32::from(VK_F7)) {
                    stop = true;
                } else {
                    let target = native::target();
                    if record && !*prior_record_key && clip_start.is_none() {
                        if let Some(target) = target {
                            if self.calibration.total() + MAX_CLIP_FRAMES <= MAX_STORED_FRAMES {
                                *clip_start = Some(now);
                                *clip_window = Some(target.window);
                                self.log("Recording cursor samples...");
                            } else { self.log("Sample limit reached; stop recorder and clear samples."); }
                        }
                    }
                    *prior_record_key = record;
                    if let Some(start) = *clip_start {
                        if target.map(|t| t.window) != *clip_window
                            || now.duration_since(start) >= RECORD_DURATION || frames.len() >= MAX_CLIP_FRAMES {
                            *clip_start = None;
                            *clip_window = None;
                            self.finish_clip(frames);
                            self.status("Recorder ready | F6 record / F7 stop");
                        } else {
                            frames.push(Frame { rgb: session.capture.capture(),
                                elapsed_ms: now.duration_since(start).as_millis() as u64, label: None });
                            self.status(&format!("Recording... {} frames", frames.len()));
                        }
                    } else { self.status("Recorder ready | F6 record / F7 stop"); }
                }
            }
        }
        self.session = Some(session);
        if stop { self.stop(); }
    }

    fn refresh_preview(&mut self) {
        let (flame, other) = self.calibration.counts();
        text(self.controls.sample_count, &format!("Flame: {flame} | Other: {other}"));
        let (description, rgb) = if let Some(frame) = self.calibration.current() {
            let label = match frame.label { Some(Label::Flame) => "Flame", Some(Label::Other) => "Other", None => "Unlabelled" };
            (format!("Frame {}/{} | {:.2}s | {label}{}", self.calibration.index + 1,
                self.calibration.total(), frame.elapsed_ms as f64 / 1000.0, if frame.rgb.is_none() { " | Draw failed" } else { "" }),
                frame.rgb.as_deref())
        } else { ("No samples recorded.".into(), None) };
        text(self.controls.frame_info, &description);
        let bitmap = preview_bitmap(rgb, self.controls.preview_pixels);
        unsafe {
            let old = SendMessageW(self.controls.preview, STATIC_SET_IMAGE, IMAGE_BITMAP as usize, bitmap as isize) as HBITMAP;
            // Windows can return a copied handle for alpha bitmaps; delete both only if distinct.
            if !old.is_null() && old != self.preview_bitmap { DeleteObject(old); }
            if !self.preview_bitmap.is_null() { DeleteObject(self.preview_bitmap); }
        }
        self.preview_bitmap = bitmap;
    }

    fn command(&mut self, id: u16) -> Result<(), String> {
        match id {
            x if x == Id::Dry as u16 => self.start(Id::Dry)?,
            x if x == Id::Live as u16 => {
                let response = unsafe { MessageBoxW(self.hwnd,
                    wide("Live mode can send mouse clicks inside The Witcher. Test dry run first. Continue?").as_ptr(),
                    wide(WINDOW_TITLE).as_ptr(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) };
                if response == IDYES { self.start(Id::Live)?; }
            }
            x if x == Id::Record as u16 => self.start(Id::Record)?,
            x if x == Id::Stop as u16 => self.stop(),
            x if x == Id::DefaultProfile as u16 => self.refresh_profile(),
            _ if self.session.is_some() => {}
            x if x == Id::Prev as u16 => { self.calibration.navigate(-1); self.refresh_preview(); }
            x if x == Id::Next as u16 => { self.calibration.navigate(1); self.refresh_preview(); }
            x if x == Id::PrevTen as u16 => { self.calibration.navigate(-10); self.refresh_preview(); }
            x if x == Id::NextTen as u16 => { self.calibration.navigate(10); self.refresh_preview(); }
            x if x == Id::PrevClip as u16 => { self.calibration.navigate_clip(-1); self.refresh_preview(); }
            x if x == Id::NextClip as u16 => { self.calibration.navigate_clip(1); self.refresh_preview(); }
            x if x == Id::Flame as u16 => { self.calibration.mark(Some(Label::Flame))?; self.refresh_preview(); }
            x if x == Id::Other as u16 => { self.calibration.mark(Some(Label::Other))?; self.refresh_preview(); }
            x if x == Id::Unlabel as u16 => { self.calibration.mark(None)?; self.refresh_preview(); }
            x if x == Id::SaveProfile as u16 => {
                let profile = self.calibration.train()?;
                self.storage.save_profile(&profile)?;
                check(self.controls.default_profile, false);
                self.log(format!("Saved {} distinct flame fingerprints. Test dry run.", profile.counts().0));
                self.refresh_profile();
            }
            x if x == Id::ClearSamples as u16 => {
                let response = unsafe { MessageBoxW(self.hwnd, wide("Clear all temporary recordings and labels? Saved calibration is retained.").as_ptr(),
                    wide(WINDOW_TITLE).as_ptr(), MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) };
                if response == IDYES {
                    self.calibration.clear();
                    self.refresh_preview();
                    self.controls.running(false, false);
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.session = None;
        self.overlay = None;
        if !self.preview_bitmap.is_null() { unsafe { DeleteObject(self.preview_bitmap); } }
    }
}

/// A nearest-neighbour enlarged bitmap for the native STATIC image control.
fn preview_bitmap(rgb: Option<&[u8]>, side: i32) -> HBITMAP {
    let Some(rgb) = rgb.filter(|v| v.len() == RGB_LEN) else { return null_mut(); };
    unsafe {
        let mut raw: *mut c_void = null_mut();
        let info = native::bitmap_info(side, side);
        let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut raw, null_mut(), 0);
        if bitmap.is_null() || raw.is_null() {
            if !bitmap.is_null() { DeleteObject(bitmap); }
            return null_mut();
        }
        let pixels = slice::from_raw_parts_mut(raw.cast::<u8>(), side as usize * side as usize * BGRA_CHANNELS);
        for (index, pixel) in pixels.chunks_exact_mut(BGRA_CHANNELS).enumerate() {
            let x = index % side as usize * CAPTURE_SIZE / side as usize;
            let y = index / side as usize * CAPTURE_SIZE / side as usize;
            let src = (y * CAPTURE_SIZE + x) * RGB_CHANNELS;
            // No alpha channel for the STATIC preview.
            pixel.copy_from_slice(&[rgb[src+2], rgb[src+1], rgb[src], 0]);
        }
        bitmap
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // Native controls may synchronously send notifications while being built
    // or updated. Ignore nested messages that would re-enter the application.
    match message {
        WM_COMMAND if (wparam >> 16) == CLICK_NOTIFICATION && lparam != 0 => {
            APP.with(|cell| {
                if let Ok(mut app) = cell.try_borrow_mut() {
                    if let Some(app) = app.as_mut() {
                        if let Err(error) = app.command((wparam & 0xffff) as u16) {
                            app.log(error.clone());
                            error_dialog(hwnd, &error);
                        }
                    }
                }
            });
            0
        }
        WM_TIMER if wparam == TIMER_ID => {
            APP.with(|cell| {
                if let Ok(mut app) = cell.try_borrow_mut() {
                    if let Some(app) = app.as_mut() { app.timer(); }
                }
            });
            0
        }
        WM_CLOSE => {
            // A modal dialog can dispatch nested messages while App is borrowed.
            // Do not destroy its HWND/control handles until the outer callback returns.
            let can_close = APP.with(|cell| {
                if let Ok(mut app) = cell.try_borrow_mut() {
                    if let Some(app) = app.as_mut() {
                        if app.session.is_some() { app.stop(); }
                        if let Ok(prefs) = app.controls.preferences() {
                            let _ = app.storage.save_preferences(&prefs);
                        }
                    }
                    true
                } else { false }
            });
            if can_close { DestroyWindow(hwnd); }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, TIMER_ID);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn create_panel() -> Result<(), String> {
    let storage = Storage::new()?;
    let (prefs, settings_error) = match storage.load_preferences() {
        Ok(prefs) => (prefs, None),
        Err(error) => (Preferences::default(), Some(error)),
    };
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let dpi = (GetDpiForSystem() as i32).max(DEFAULT_DPI);
        let instance = GetModuleHandleW(null());
        let class_name = wide(WINDOW_CLASS);
        let mut class: WNDCLASSW = zeroed();
        class.lpfnWndProc = Some(window_proc);
        class.hInstance = instance;
        class.lpszClassName = class_name.as_ptr();
        class.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        class.hbrBackground = (COLOR_WINDOW + 1) as usize as HBRUSH;
        if RegisterClassW(&class) == 0 { return Err(native::last_error("Register window class")); }
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = RECT { left: 0, top: 0, right: CLIENT_WIDTH * dpi / DEFAULT_DPI, bottom: CLIENT_HEIGHT * dpi / DEFAULT_DPI };
        AdjustWindowRectEx(&mut rect, style, 0, WS_EX_CONTROLPARENT);
        let hwnd = CreateWindowExW(WS_EX_CONTROLPARENT, class_name.as_ptr(), wide(WINDOW_TITLE).as_ptr(),
            style, CW_USEDEFAULT, CW_USEDEFAULT, rect.right - rect.left, rect.bottom - rect.top,
            null_mut(), null_mut(), instance, null());
        if hwnd.is_null() { return Err(native::last_error("Create main window")); }
        let controls = match ControlsPanel::new(&Builder { parent: hwnd, dpi }, &prefs) {
            Ok(controls) => controls,
            Err(error) => { DestroyWindow(hwnd); return Err(error); }
        };
        let mut app = App {
            hwnd, controls, storage, session: None, calibration: Calibration::default(),
            preview_bitmap: null_mut(), overlay: None, logs: VecDeque::new(), last_status: String::new(),
        };
        app.controls.running(false, false);
        app.refresh_profile();
        app.log(format!("Local settings: {}", app.storage.location()));
        if let Some(error) = settings_error { app.log(format!("Invalid settings; defaults restored: {error}")); }
        APP.with(|cell| *cell.borrow_mut() = Some(app));
        if SetTimer(hwnd, TIMER_ID, TIMER_MS, None) == 0 {
            let error = native::last_error("Start polling timer");
            DestroyWindow(hwnd);
            APP.with(|cell| { cell.borrow_mut().take(); });
            return Err(error);
        }
        ShowWindow(hwnd, SW_SHOW);
        APP.with(|cell| {
            if let Some(app) = cell.borrow().as_ref() { SetFocus(app.controls.session_starts[0]); }
        });
        let mut msg: MSG = zeroed();
        loop {
            let result = GetMessageW(&mut msg, null_mut(), 0, 0);
            if result <= 0 {
                let error = (result < 0).then(|| native::last_error("Message loop"));
                if error.is_some() { DestroyWindow(hwnd); }
                APP.with(|cell| { cell.borrow_mut().take(); });
                if let Some(error) = error { return Err(error); }
                break;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    Ok(())
}

pub fn launch() {
    if let Err(error) = create_panel() { error_dialog(null_mut(), &error); }
}
