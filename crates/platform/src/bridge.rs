//! How the shell and the file explorer reach each other: a window to find and a message to send.
use crate::util::data_dir;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The windows of the file explorer.
pub const EXPLORER: PCWSTR = w!("SmoothFileExplorer");
/// The window of the shell that listens. Its title is the folder of its data.
pub const SHELL: PCWSTR = w!("SmoothShellHost");
/// What to ask the shell for, to see the settings of the file explorer. A shell that does not know it shows its first page.
pub const EXPLORER_PAGE: usize = 3;

pub fn shell_call() -> u32 {
    unsafe { RegisterWindowMessageW(w!("SmoothShellCall")) }
}
/// Tells the file explorer to read the settings again.
pub fn changed() -> u32 {
    static NO: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *NO.get_or_init(|| unsafe { RegisterWindowMessageW(w!("SmoothExplorerSettings")) })
}
pub fn tell_explorers() {
    unsafe {
        let mut last = None;
        while let Ok(h) = FindWindowExW(None, last, EXPLORER, None) {
            let _ = PostMessageW(Some(h), changed(), WPARAM(0), LPARAM(0));
            last = Some(h);
        }
    }
}
/// Whether there is a shell that could be asked.
pub fn show_settings() -> bool {
    unsafe {
        let Ok(h) = FindWindowW(SHELL, &HSTRING::from(data_dir().as_os_str())) else { return false };
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(Some(h), shell_call(), WPARAM(EXPLORER_PAGE), LPARAM(0)).is_ok()
    }
}
