use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWERBROADCAST_SETTING, PowerSettingRegisterNotification,
};
use windows_sys::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory,
    WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use windows_sys::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows_sys::Win32::UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_POWERSETTINGCHANGE};

static OFF: AtomicBool = AtomicBool::new(false);

/// Windows says when the monitors turn off or on, and once at the start.
pub(crate) struct Monitors;

impl Monitors {
    pub(crate) fn new() -> Self {
        let subscription = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(display_changed),
            Context: ptr::null_mut(),
        };
        let mut registration = ptr::null_mut();
        // SAFETY: Windows copies both structures during the call. The function it calls later
        // lives as long as the program. If this fails, the screen counts as on.
        unsafe {
            PowerSettingRegisterNotification(
                &GUID_CONSOLE_DISPLAY_STATE,
                DEVICE_NOTIFY_CALLBACK,
                (&raw const subscription).cast_mut().cast(),
                &mut registration,
            );
        }
        Self
    }

    pub(crate) fn are_off(&self) -> bool {
        OFF.load(Ordering::Relaxed)
    }
}

unsafe extern "system" fn display_changed(_: *const c_void, kind: u32, to: *const c_void) -> u32 {
    if kind == PBT_POWERSETTINGCHANGE && !to.is_null() {
        // SAFETY: for this kind of message Windows passes a setting. This one holds a number,
        // whose first byte is 0 for off, 1 for on and 2 for dimmed.
        let setting = unsafe { ptr::read_unaligned(to.cast::<POWERBROADCAST_SETTING>()) };
        OFF.store(setting.DataLength > 0 && setting.Data[0] == 0, Ordering::Relaxed);
    }
    0
}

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
