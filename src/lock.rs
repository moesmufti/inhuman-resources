//! A window in front of the lock screen.
//!
//! macOS has no public call for this. The window server puts each window in a space, and each space
//! has a level; the lock screen has 300. These are private calls, so each one can be gone after an
//! update: then nothing happens. The window never gets the keyboard or the mouse: a password goes to
//! macOS, and this program cannot see it.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSWindow;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};

const ABOVE_THE_LOCK: c_int = 400;
/// One space for all the times that the Mac is locked.
static SPACE: OnceLock<u64> = OnceLock::new();

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn CGEventSourceSecondsSinceLastEventType(source: c_int, kind: u32) -> f64;
    fn CGSessionCopyCurrentDictionary() -> *mut NSDictionary<NSString, AnyObject>;
}

/// Is the lock screen there? macOS gives this key only while it is.
pub fn locked() -> bool {
    let session = unsafe { Retained::from_raw(CGSessionCopyCurrentDictionary()) };
    let value = session.and_then(|s| s.objectForKey(&NSString::from_str("CGSSessionScreenIsLocked")));
    value.and_then(|v| v.downcast::<NSNumber>().ok()).is_some_and(|n| n.boolValue())
}

/// Seconds since somebody pressed a key or a mouse button. A mouse that moves does not count.
pub fn idle() -> f64 {
    const HARDWARE: c_int = 1;
    let (left, right, key, shift) = (1, 3, 10, 12);
    let since = |kind| unsafe { CGEventSourceSecondsSinceLastEventType(HARDWARE, kind) };
    [left, right, key, shift].map(since).into_iter().fold(f64::MAX, f64::min)
}

/// Put this window in front of the lock screen. False when this macOS cannot do it.
pub fn raise(window: &NSWindow) -> bool {
    type Connection = unsafe extern "C" fn() -> c_int;
    type Create = unsafe extern "C" fn(c_int, c_int, usize) -> u64;
    type SetLevel = unsafe extern "C" fn(c_int, u64, c_int) -> c_int;
    type Show = unsafe extern "C" fn(c_int, *const NSArray<NSNumber>) -> c_int;
    type Add = unsafe extern "C" fn(c_int, u64, *const NSArray<NSNumber>, c_int) -> c_int;

    let path = c"/System/Library/PrivateFrameworks/SkyLight.framework/Versions/A/SkyLight";
    let library = unsafe { dlopen(path.as_ptr(), 2) };
    if library.is_null() {
        return false;
    }
    let find = |name: &CStr| Some(unsafe { dlsym(library, name.as_ptr()) }).filter(|f| !f.is_null());
    let (Some(connection), Some(create), Some(level), Some(show), Some(add)) = (
        find(c"SLSMainConnectionID"),
        find(c"SLSSpaceCreate"),
        find(c"SLSSpaceSetAbsoluteLevel"),
        find(c"SLSShowSpaces"),
        find(c"SLSSpaceAddWindowsAndRemoveFromSpaces"),
    ) else {
        return false;
    };
    unsafe {
        let me = std::mem::transmute::<*mut c_void, Connection>(connection)();
        let space = *SPACE.get_or_init(|| std::mem::transmute::<*mut c_void, Create>(create)(me, 1, 0));
        if space == 0 || std::mem::transmute::<*mut c_void, SetLevel>(level)(me, space, ABOVE_THE_LOCK) != 0 {
            return false;
        }
        let spaces = NSArray::from_retained_slice(&[NSNumber::new_u64(space)]);
        std::mem::transmute::<*mut c_void, Show>(show)(me, &*spaces);
        let windows = NSArray::from_retained_slice(&[NSNumber::new_isize(window.windowNumber())]);
        std::mem::transmute::<*mut c_void, Add>(add)(me, space, &*windows, 7);
    }
    true
}
