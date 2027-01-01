//! The bits of Windows that WinUI doesn't cover: opening files, the window's icon, where
//! the pointer is, and the caret in text boxes.

use crate::gfx::Pt;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle,
    Win32WindowHandle, WindowHandle,
};
use std::cell::RefCell;
use std::num::NonZeroIsize;
use std::path::Path;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect, ScreenToClient};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationTextPattern, TextPatternRangeEndpoint_End,
    TextPatternRangeEndpoint_Start, TreeScope_Descendants, UIA_NamePropertyId, UIA_TextPatternId,
};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, ICON_BIG, ICON_SMALL, IMAGE_ICON, KillTimer, LR_SHARED, LoadImageW, SM_CXICON,
    SM_CXSMICON, SW_SHOWNORMAL, SendMessageW, SetTimer, WM_CLOSE, WM_SETICON, WM_TIMER,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Opens a file or folder in the program for it.
pub fn open(path: &Path) -> bool {
    let file = HSTRING::from(path.as_os_str());
    let r = unsafe { ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL) };
    r.0 as isize > 32
}

/// Gives the window the program's icon, for the taskbar and Alt+Tab.
pub fn set_icon(hwnd: isize) {
    let hwnd = HWND(hwnd as *mut _);
    unsafe {
        let Ok(exe) = GetModuleHandleW(None) else {
            return;
        };
        let dpi = GetDpiForWindow(hwnd).max(96);
        for (kind, size) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let px = GetSystemMetricsForDpi(size, dpi);
            // build.rs puts it in as number 1.
            let id = PCWSTR(std::ptr::without_provenance(1));
            if let Ok(icon) = LoadImageW(Some(exe.into()), id, IMAGE_ICON, px, px, LR_SHARED) {
                let (kind, icon) = (WPARAM(kind as usize), LPARAM(icon.0 as isize));
                SendMessageW(hwnd, WM_SETICON, Some(kind), Some(icon));
            }
        }
    }
}

/// Is any of this (in screen pixels) on a screen that's connected?
pub fn on_screen([x, y, w, h]: [i32; 4]) -> bool {
    let r = RECT {
        left: x + 40,
        top: y + 10,
        right: x + w - 40,
        bottom: y + h.min(60),
    };
    unsafe { !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() }
}

/// Where the pointer is in the window, in the window's units.
pub fn pointer_in(hwnd: isize) -> Option<Pt> {
    let hwnd = HWND(hwnd as *mut _);
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p).ok()?;
        if !ScreenToClient(hwnd, &mut p).as_bool() {
            return None;
        }
        let k = GetDpiForWindow(hwnd).max(1) as f64 / 96.0;
        Some((p.x as f64 / k, p.y as f64 / k))
    }
}

/// Selects all the text of the window's box called `name`, or puts the caret at its end.
/// WinUI for Rust has no way to, so it's asked as a screen reader would: through UI
/// Automation, which has to come from another thread.
pub fn caret(hwnd: isize, name: &'static str, all: bool) {
    std::thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let go = || -> windows::core::Result<()> {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let window = uia.ElementFromHandle(HWND(hwnd as *mut _))?;
            let called = uia.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(name))?;
            let text: IUIAutomationTextPattern = window
                .FindFirst(TreeScope_Descendants, &called)?
                .GetCurrentPatternAs(UIA_TextPatternId)?;
            let r = text.DocumentRange()?;
            if !all {
                r.MoveEndpointByRange(
                    TextPatternRangeEndpoint_Start,
                    &r,
                    TextPatternRangeEndpoint_End,
                )?;
            }
            r.Select()
        };
        // A box that's only just there may take a moment to be found.
        for _ in 0..10 {
            if go().is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        CoUninitialize();
    });
}

/// The window, for the file dialogs to belong to.
pub struct Parent(pub isize);

impl HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let h = NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
        // It's the app's only window, which is there as long as the app is.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(h))) })
    }
}

impl HasDisplayHandle for Parent {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::windows())
    }
}

thread_local! {
    static BEFORE_CLOSE: RefCell<Option<Box<dyn Fn() -> bool>>> = const { RefCell::new(None) };
}

/// Asks `f` before the window closes. When it says it still has a dialog to put away, the
/// window closes a moment later: WinUI crashes when a window goes while showing a dialog
/// that was opened from a menu.
pub fn before_close(hwnd: isize, f: impl Fn() -> bool + 'static) {
    BEFORE_CLOSE.with(|b| *b.borrow_mut() = Some(Box::new(f)));
    unsafe {
        let _ = SetWindowSubclass(HWND(hwnd as _), Some(closing), CLOSE_LATER, 0);
    }
}

const CLOSE_LATER: usize = 0x524D;

unsafe extern "system" fn closing(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_CLOSE && BEFORE_CLOSE.with(|b| b.borrow().as_ref().is_some_and(|f| f())) {
            SetTimer(Some(hwnd), CLOSE_LATER, 350, None);
            return LRESULT(0);
        }
        if msg == WM_TIMER && w.0 == CLOSE_LATER {
            let _ = KillTimer(Some(hwnd), CLOSE_LATER);
            return DefSubclassProc(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}
