use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFString, CFType};
use objc2_core_graphics::{CGDisplayIsAsleep, CGMainDisplayID, CGSessionCopyCurrentDictionary};

pub(crate) struct Monitors;

impl Monitors {
    pub(crate) fn new() -> Self {
        Self
    }

    /// macOS puts all of them to sleep together.
    pub(crate) fn are_off(&self) -> bool {
        CGDisplayIsAsleep(CGMainDisplayID())
    }
}

/// False if macOS does not say. Apple does not document this key, but it has been there for
/// many versions.
pub(crate) fn screen_is_locked() -> bool {
    let Some(session) = CGSessionCopyCurrentDictionary() else { return false };
    // SAFETY: the keys of this dictionary are strings, and every value is a CFType.
    let session = unsafe { session.cast_unchecked::<CFString, CFType>() };
    let session: &CFDictionary<CFString, CFType> = session;
    let Some(value) = session.get(&CFString::from_static_str("CGSSessionScreenIsLocked")) else {
        return false;
    };
    match value.downcast_ref::<CFBoolean>() {
        Some(locked) => locked.as_bool(),
        None => value.downcast_ref::<CFNumber>().and_then(CFNumber::as_i64) == Some(1),
    }
}
