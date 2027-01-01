use std::ptr;

use windows_sys::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory,
    WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};

/// False if Windows does not say.
pub(crate) fn screen_is_locked() -> bool {
    let mut buffer = ptr::null_mut();
    let mut bytes = 0;
    // SAFETY: both pointers are valid for writes during the call.
    let ok = unsafe {
        WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        )
    };
    if ok == 0 || buffer.is_null() {
        return false;
    }
    let mut locked = false;
    if bytes as usize >= size_of::<WTSINFOEXW>() {
        // SAFETY: Windows wrote a whole WTSINFOEXW, as `bytes` says. The read does not assume
        // its alignment. Level 1 is the only one, and means that this member of the union is set.
        unsafe {
            let info = ptr::read_unaligned(buffer.cast::<WTSINFOEXW>());
            locked = info.Level == 1
                && info.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
        }
    }
    // SAFETY: Windows allocated the buffer, and nothing uses it after this.
    unsafe { WTSFreeMemory(buffer.cast()) };
    locked
}
