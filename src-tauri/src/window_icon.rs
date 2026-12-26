//! Gives the main window its title bar and taskbar icons at the sizes its display needs. Tauri sets
//! one image, which Windows would shrink for both.

use std::sync::Mutex;

use windows_sys::Win32::{
    Foundation::HWND,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        WindowsAndMessaging::{
            DestroyIcon, LoadImageW, SendMessageW, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON,
            SM_CXSMICON, WM_SETICON,
        },
    },
};

/// The resource ID `tauri-build` gives `icon.ico` in the executable.
const APP_ICON: u16 = 32512;
/// Side of a taskbar button's icon at 96 DPI. The system's large icon size is 32, and the taskbar
/// blurs an icon of that size by shrinking it.
const TASKBAR_ICON: u32 = 24;

/// Sets the icons now and again whenever the window's scaling changes.
pub fn keep_sized(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    let handle = window.hwnd()?.0 as isize;
    // The handles this module loaded and the window still uses: small, then large.
    let loaded = Mutex::new([0isize; 2]);
    set(handle as HWND, &loaded);
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::ScaleFactorChanged { .. }) {
            set(handle as HWND, &loaded);
        }
    });
    Ok(())
}

/// The large icon is set too because the taskbar would otherwise stretch the small one. A size that
/// fails to load leaves that icon as it was.
fn set(window: HWND, loaded: &Mutex<[isize; 2]>) {
    let mut loaded = loaded.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: `window` is the main window, alive while it delivers events.
    let (dpi, small) = unsafe {
        let dpi = GetDpiForWindow(window);
        (dpi, GetSystemMetricsForDpi(SM_CXSMICON, dpi))
    };
    let taskbar = ((TASKBAR_ICON * dpi + 48) / 96) as i32;
    for (slot, which, side) in [(0, ICON_SMALL, small), (1, ICON_BIG, taskbar)] {
        // SAFETY: `window` is the main window, alive while it delivers events, and the resource
        // name is an integer ID, not a pointer. Without `LR_SHARED` each call makes a new handle,
        // which this module owns; the one destroyed is its own, already replaced on the window.
        // Tauri's handle, returned by the first `WM_SETICON`, is left alone.
        unsafe {
            let icon = LoadImageW(
                GetModuleHandleW(std::ptr::null()),
                APP_ICON as usize as *const u16,
                IMAGE_ICON,
                side,
                side,
                0,
            );
            if icon.is_null() {
                continue;
            }
            SendMessageW(window, WM_SETICON, which as usize, icon as isize);
            let old = std::mem::replace(&mut loaded[slot], icon as isize);
            if old != 0 {
                DestroyIcon(old as HICON);
            }
        }
    }
}
