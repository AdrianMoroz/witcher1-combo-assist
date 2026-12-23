//! Thin Win32 boundary. Resources are owned on the main Windows message thread.
use std::{ffi::c_void, io, mem::{size_of, zeroed}, ptr::{null, null_mut}, slice};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::Threading::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use witcher1_combo_assist::{engine::Target, settings::*};

const GAME_EXECUTABLE: &str = "witcher.exe";
const SESSION_MUTEX: &str = "Local\\OpenWitcherComboAssistSession";
const MAX_PROCESS_PATH: usize = 32768;
const KEY_DOWN_MASK: u16 = 0x8000;
const INVALID_GDI_HANDLE: isize = -1;
const BITMAP_PLANES: u16 = 1;
const BITMAP_BITS_PER_PIXEL: u16 = 32;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn last_error(context: &str) -> String {
    format!("{context}: {}", io::Error::last_os_error())
}

pub fn down(key: i32) -> bool {
    unsafe { (GetAsyncKeyState(key) as u16 & KEY_DOWN_MASK) != 0 }
}

pub fn function_key(number: u8) -> i32 { i32::from(VK_F1) + i32::from(number) - 1 }
pub fn left_down() -> bool { down(i32::from(VK_LBUTTON)) }

pub fn canceled() -> bool {
    [VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2, VK_ESCAPE, VK_TAB, VK_SPACE, VK_SHIFT, VK_CONTROL, VK_MENU]
        .into_iter().any(|key| down(i32::from(key)))
        || (b'0'..=b'9').chain(b'A'..=b'Z').any(|key| down(i32::from(key)))
}

#[link(name = "user32")]
extern "system" {
    fn MessageBeep(u_type: u32) -> i32;
}

pub fn sound(enabled: bool) {
    // MessageBeep is asynchronous. System sound scheme controls audibility.
    unsafe { MessageBeep(if enabled { MB_ICONASTERISK } else { MB_ICONEXCLAMATION }); }
}

fn witcher_pid(hwnd: HWND) -> Option<u32> {
    if hwnd.is_null() { return None; }
    unsafe {
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, &mut pid) == 0 { return None; }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() { return None; }
        let mut buffer = vec![0u16; MAX_PROCESS_PATH];
        let mut len = buffer.len() as u32;
        let found = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut len) != 0;
        CloseHandle(process);
        if !found { return None; }
        let path = String::from_utf16_lossy(buffer.get(..len as usize)?);
        let mut current_pid = 0;
        if GetWindowThreadProcessId(hwnd, &mut current_pid) == 0 || current_pid != pid { return None; }
        path.rsplit('\\').next().is_some_and(|name| name.eq_ignore_ascii_case(GAME_EXECUTABLE)).then_some(pid)
    }
}

fn client_rect(hwnd: HWND) -> Option<ClientRect> {
    unsafe {
        let mut rect: RECT = zeroed();
        let mut origin: POINT = zeroed();
        if GetClientRect(hwnd, &mut rect) == 0 || ClientToScreen(hwnd, &mut origin) == 0 {
            return None;
        }
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        (width > 0 && height > 0).then_some(ClientRect { x: origin.x, y: origin.y, width, height })
    }
}

/// For overlay placement only. The actual input guard also checks the pointer.
pub fn foreground_game_rect() -> Option<ClientRect> {
    let hwnd = unsafe { GetForegroundWindow() };
    witcher_pid(hwnd)?;
    client_rect(hwnd)
}

pub fn target() -> Option<Target> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let pid = witcher_pid(hwnd)?;
        let bounds = client_rect(hwnd)?;
        let mut point: POINT = zeroed();
        if GetCursorPos(&mut point) == 0
            || point.x < bounds.x || point.y < bounds.y
            || point.x >= bounds.x.saturating_add(bounds.width)
            || point.y >= bounds.y.saturating_add(bounds.height)
            || GetAncestor(WindowFromPoint(point), GA_ROOT) != hwnd
            || GetForegroundWindow() != hwnd
        {
            return None;
        }
        Some(Target { window: hwnd as usize, process_id: pid, x: point.x, y: point.y })
    }
}

fn mouse_event(flags: u32) -> INPUT {
    let mut event: INPUT = unsafe { zeroed() };
    event.r#type = INPUT_MOUSE;
    event.Anonymous.mi = MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    event
}

pub fn swapped_buttons() -> bool { unsafe { GetSystemMetrics(SM_SWAPBUTTON) != 0 } }

/// Recheck position, foreground and physical controls immediately before input.
/// SendInput itself is not transactional with focus changes; a tiny race remains.
pub fn click(expected: Target, prefs: &Preferences) -> bool {
    if swapped_buttons() || target() != Some(expected) || left_down() || canceled()
        || down(function_key(prefs.exit_key)) || down(function_key(prefs.toggle_key))
    {
        return false;
    }
    let events = [mouse_event(MOUSEEVENTF_LEFTDOWN), mouse_event(MOUSEEVENTF_LEFTUP)];
    unsafe {
        let accepted = SendInput(events.len() as u32, events.as_ptr(), size_of::<INPUT>() as i32);
        if accepted == 1 {
            let release = mouse_event(MOUSEEVENTF_LEFTUP);
            SendInput(1, &release, size_of::<INPUT>() as i32);
        }
        accepted == events.len() as u32
    }
}

/// Prevent parallel Rust/Python v0.6+ sessions by sharing the same named object.
pub struct SessionLock(HANDLE);

impl SessionLock {
    pub fn acquire() -> Result<Self, String> {
        unsafe {
            SetLastError(0);
            let handle = CreateMutexW(null(), 0, wide(SESSION_MUTEX).as_ptr());
            let code = GetLastError();
            if handle.is_null() { return Err(last_error("Session lock")); }
            if code == ERROR_ALREADY_EXISTS {
                CloseHandle(handle);
                return Err("Another Combo Assist session is running. Stop it first.".into());
            }
            Ok(Self(handle))
        }
    }
}

impl Drop for SessionLock {
    fn drop(&mut self) { unsafe { CloseHandle(self.0); } }
}

pub fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    let mut info: BITMAPINFO = unsafe { zeroed() };
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = -height; // Top-down, matching Python.
    info.bmiHeader.biPlanes = BITMAP_PLANES;
    info.bmiHeader.biBitCount = BITMAP_BITS_PER_PIXEL;
    info.bmiHeader.biCompression = BI_RGB;
    info
}

/// Owns a private 80x80 top-down DIB and its selected memory DC.
pub struct CursorCapture {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut u8,
}

impl CursorCapture {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let mut capture = Self {
                dc: CreateCompatibleDC(null_mut()),
                bitmap: null_mut(),
                previous: null_mut(),
                pixels: null_mut(),
            };
            if capture.dc.is_null() { return Err(last_error("CreateCompatibleDC")); }
            let info = bitmap_info(CAPTURE_SIZE as i32, CAPTURE_SIZE as i32);
            let mut bits: *mut c_void = null_mut();
            capture.bitmap = CreateDIBSection(capture.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if capture.bitmap.is_null() || bits.is_null() { return Err(last_error("CreateDIBSection")); }
            let previous = SelectObject(capture.dc, capture.bitmap);
            if previous.is_null() || previous as isize == INVALID_GDI_HANDLE {
                return Err(last_error("SelectObject"));
            }
            capture.previous = previous;
            capture.pixels = bits.cast();
            Ok(capture)
        }
    }

    /// The cursor handle is never used as a classifier feature.
    pub fn capture(&mut self) -> Option<Vec<u8>> {
        unsafe {
            let mut info: CURSORINFO = zeroed();
            info.cbSize = size_of::<CURSORINFO>() as u32;
            if GetCursorInfo(&mut info) == 0 || info.hCursor.is_null() || info.flags != CURSOR_SHOWING {
                return None;
            }
            if GdiFlush() == 0 { return None; }
            // Do not retain a Rust slice across GDI writes to the same memory.
            {
                let pixels = slice::from_raw_parts_mut(self.pixels, CAPTURE_SIZE * CAPTURE_SIZE * BGRA_CHANNELS);
                for pixel in pixels.chunks_exact_mut(BGRA_CHANNELS) {
                    pixel.copy_from_slice(&[BACKGROUND_GRAY, BACKGROUND_GRAY, BACKGROUND_GRAY, BACKGROUND_ALPHA]);
                }
            }
            if DrawIconEx(self.dc, DRAW_OFFSET, DRAW_OFFSET, info.hCursor, 0, 0,
                ANIMATION_FRAME, null_mut(), DI_NORMAL) == 0 || GdiFlush() == 0 {
                return None;
            }
            // GdiFlush completed; the DIB remains owned by this capture.
            let pixels = slice::from_raw_parts(self.pixels, CAPTURE_SIZE * CAPTURE_SIZE * BGRA_CHANNELS);
            let mut rgb = Vec::with_capacity(RGB_LEN);
            for pixel in pixels.chunks_exact(BGRA_CHANNELS) {
                rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
            }
            Some(rgb)
        }
    }
}

impl Drop for CursorCapture {
    fn drop(&mut self) {
        unsafe {
            if !self.dc.is_null() && !self.previous.is_null() { SelectObject(self.dc, self.previous); }
            // Delete the DC first so a failed reselection cannot leave the bitmap selected.
            if !self.dc.is_null() { DeleteDC(self.dc); }
            if !self.bitmap.is_null() { DeleteObject(self.bitmap); }
        }
    }
}
