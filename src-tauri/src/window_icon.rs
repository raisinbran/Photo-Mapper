//! Gives the main window its title bar icon at the title bar's own size. Tauri sets one image, at
//! the large size, which Windows then halves for the title bar.

use windows_sys::Win32::{
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        GetSystemMetrics, LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, SM_CXICON,
        SM_CXSMICON, SM_CYICON, SM_CYSMICON, WM_SETICON,
    },
};

/// The resource ID `tauri-build` gives `icon.ico` in the executable.
const APP_ICON: u16 = 32512;

/// Sets the small (title bar) and large (taskbar) icons. The large one is set too because the
/// taskbar would otherwise stretch the small one. A size that fails to load keeps Tauri's icon.
pub fn set(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    let handle = window.hwnd()?.0;
    for (which, width, height) in [
        (ICON_SMALL, SM_CXSMICON, SM_CYSMICON),
        (ICON_BIG, SM_CXICON, SM_CYICON),
    ] {
        // SAFETY: `handle` belongs to the live window borrowed here, and the resource name is an
        // integer ID, not a pointer. Without `LR_SHARED` each size is loaded separately; the two
        // handles live as long as the window, which is as long as the process.
        unsafe {
            let icon = LoadImageW(
                GetModuleHandleW(std::ptr::null()),
                APP_ICON as usize as *const u16,
                IMAGE_ICON,
                GetSystemMetrics(width),
                GetSystemMetrics(height),
                0,
            );
            if !icon.is_null() {
                SendMessageW(handle, WM_SETICON, which as usize, icon as isize);
            }
        }
    }
    Ok(())
}
