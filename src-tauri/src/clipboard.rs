//! Reading text from the Windows clipboard, so "Paste & Analyze" can fill the
//! box even when the input does not have focus. Win32 directly keeps the app
//! dependency-free (the official clipboard plugin drags in an image stack for
//! a feature we do not use).

/// Whatever text is on the clipboard. Unknown/blocked clipboard → empty string.
#[cfg(windows)]
pub fn read_text() -> Result<String, String> {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;

    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { CloseClipboard() };
        }
    }

    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
            return Ok(String::new());
        }
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("The clipboard is busy — try again.".into());
        }
        let _guard = Guard;

        let handle = GetClipboardData(CF_UNICODETEXT);
        if handle.is_null() {
            return Ok(String::new());
        }
        let ptr = GlobalLock(handle) as *const u16;
        if ptr.is_null() {
            return Ok(String::new());
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
            if len > 1_000_000 {
                break;
            }
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        GlobalUnlock(handle);
        Ok(text)
    }
}

#[cfg(not(windows))]
pub fn read_text() -> Result<String, String> {
    Ok(String::new())
}

/// Puts `text` on the clipboard (used by "Copy transcript").
///
/// Same idea as `read_text`: a handful of Win32 calls instead of a plugin that
/// would pull image decoding into the binary for a text-only feature.
#[cfg(windows)]
pub fn write_text(text: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    const CF_UNICODETEXT: u32 = 13;

    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { CloseClipboard() };
        }
    }

    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("The clipboard is busy — try again.".into());
        }
        let _guard = Guard;
        EmptyClipboard();

        // UTF-16, NUL-terminated, moveable global memory: the clipboard owns it
        // after SetClipboardData, so it must not be freed on success.
        let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = units.len() * std::mem::size_of::<u16>();
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if handle.is_null() {
            return Err("Windows refused to allocate clipboard memory.".into());
        }
        let ptr = GlobalLock(handle) as *mut u16;
        if ptr.is_null() {
            GlobalFree(handle);
            return Err("Cannot write to clipboard memory.".into());
        }
        std::ptr::copy_nonoverlapping(units.as_ptr(), ptr, units.len());
        GlobalUnlock(handle);

        if SetClipboardData(CF_UNICODETEXT, handle).is_null() {
            GlobalFree(handle);
            return Err("Windows refused the clipboard text.".into());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn write_text(_text: &str) -> Result<(), String> {
    Err("Clipboard is only implemented on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only runs where a clipboard exists (developer machine); skipped silently
    /// in CI, where opening the clipboard fails. Set `VOLT_CLIP_TEST` to also
    /// compare the text with what the shell put on the clipboard.
    #[test]
    fn reads_what_is_there() {
        let Ok(text) = read_text() else { return };
        assert!(text.chars().all(|c| !c.is_control() || c == '\n' || c == '\r'));
        if let Ok(expected) = std::env::var("VOLT_CLIP_TEST") {
            assert_eq!(text.trim(), expected.trim());
        }
    }
}
