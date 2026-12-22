//! Optional click-through, non-activating window. No game rendering hook.
use super::native::{foreground_game_rect, last_error, wide};
use std::{ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};
use witcher1_combo_assist::settings::{overlay_placement, OverlayPlacement, Preferences};

// Native STATIC control styles from WinUser.h.
const STATIC_CENTER: u32 = 0x0001;
const STATIC_CENTER_IMAGE: u32 = 0x0200;
const STATIC_NO_PREFIX: u32 = 0x0080;
const OPACITY: u8 = 240;
const FONT_BOLD: i32 = 700;
const DEFAULT_CHARSET_VALUE: u32 = 1;
const CLEARTYPE_QUALITY_VALUE: u32 = 5;

pub struct Overlay {
    hwnd: HWND,
    font: HFONT,
    placement: Option<OverlayPlacement>,
    last_text: String,
    visible: bool,
}

impl Overlay {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                wide("STATIC").as_ptr(), wide("").as_ptr(),
                WS_POPUP | WS_BORDER | STATIC_CENTER | STATIC_CENTER_IMAGE | STATIC_NO_PREFIX,
                0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null(),
            );
            if hwnd.is_null() { return Err(last_error("Create indicator window")); }
            let overlay = Self { hwnd, font: null_mut(), placement: None, last_text: String::new(), visible: false };
            if SetLayeredWindowAttributes(hwnd, 0, OPACITY, LWA_ALPHA) == 0 {
                return Err(last_error("Make indicator transparent"));
            }
            Ok(overlay)
        }
    }

    pub fn update(&mut self, text: &str, prefs: &Preferences) -> Result<(), String> {
        let Some(placement) = foreground_game_rect().and_then(|rect| overlay_placement(rect, prefs.corner, prefs.large_overlay)) else {
            self.hide(); return Ok(());
        };
        unsafe {
            if self.font.is_null() || self.placement.map(|p| p.font_height) != Some(placement.font_height) {
                let font = CreateFontW(-placement.font_height, 0, 0, 0, FONT_BOLD, 0, 0, 0,
                    DEFAULT_CHARSET_VALUE, 0, 0, CLEARTYPE_QUALITY_VALUE, 0, wide("Segoe UI").as_ptr());
                if font.is_null() { return Err(last_error("Create indicator font")); }
                SendMessageW(self.hwnd, WM_SETFONT, font as usize, 1);
                if !self.font.is_null() { DeleteObject(self.font); }
                self.font = font;
            }
            if self.last_text != text {
                if SetWindowTextW(self.hwnd, wide(text).as_ptr()) == 0 { return Err(last_error("Update indicator")); }
                self.last_text = text.to_owned();
            }
            if !self.visible || self.placement != Some(placement) {
                if SetWindowPos(self.hwnd, HWND_TOPMOST, placement.x, placement.y,
                    placement.width, placement.height, SWP_NOACTIVATE | SWP_SHOWWINDOW) == 0 {
                    return Err(last_error("Place indicator"));
                }
                self.visible = true;
                self.placement = Some(placement);
            }
        }
        Ok(())
    }

    pub fn hide(&mut self) {
        if self.visible {
            unsafe { SetWindowPos(self.hwnd, null_mut(), 0, 0, 0, 0,
                SWP_NOACTIVATE | SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER); }
            self.visible = false;
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            if !self.font.is_null() { DeleteObject(self.font); }
        }
    }
}
