//! The pictures that this program shares with the window server. A picture is written into memory that
//! both can read, and only where it changed: nobody has to copy all of it.

use std::ffi::c_void;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSDictionary, NSNumber, NSString, ns_string};

use crate::draw::{Canvas, Place, join};

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {}

struct Page {
    /// An `IOSurface`.
    surface: Retained<AnyObject>,
    /// What changed since this page was written.
    old: Vec<Place>,
}

/// The window server still reads the page that it shows, so the next picture goes on another one.
#[derive(Default)]
pub struct Pages {
    size: (i32, i32),
    all: Vec<Page>,
    /// The page on the screen.
    shown: usize,
}

impl Pages {
    /// A page with this picture on it. `None` when macOS has no memory for it.
    pub fn write(&mut self, c: &Canvas) -> Option<&AnyObject> {
        if self.size != c.size() {
            self.all.clear();
            self.size = c.size();
        }
        for page in &mut self.all {
            c.news().iter().for_each(|&part| join(&mut page.old, part));
        }
        let shown = self.shown;
        let others = || (0..self.all.len()).filter(|&n| n != shown);
        let free = others().find(|&n| unsafe { !msg_send![&*self.all[n].surface, isInUse] });
        let next = match free {
            Some(n) => n,
            None if self.all.len() < 3 => {
                let (w, h) = self.size;
                self.all.push(Page { surface: surface(self.size)?, old: vec![[0, 0, w, h]] });
                self.all.len() - 1
            }
            None => others().next()?,
        };
        let page = &mut self.all[next];
        unsafe {
            let failed: i32 = msg_send![&*page.surface, lockWithOptions: 0_u32, seed: std::ptr::null_mut::<u32>()];
            if failed != 0 {
                return None;
            }
            let start: *mut c_void = msg_send![&*page.surface, baseAddress];
            let stride: isize = msg_send![&*page.surface, bytesPerRow];
            let wide = self.size.0 as usize;
            for [left, top, right, end] in page.old.drain(..) {
                for y in top..end {
                    let row = &c.px[y as usize * wide + left as usize..y as usize * wide + right as usize];
                    let to = start.cast::<u8>().offset(y as isize * stride).cast::<u32>().add(left as usize);
                    // Both are rows of this picture, and the surface has room for its size.
                    std::ptr::copy_nonoverlapping(row.as_ptr(), to, row.len());
                }
            }
            let _: i32 = msg_send![&*page.surface, unlockWithOptions: 0_u32, seed: std::ptr::null_mut::<u32>()];
        }
        self.shown = next;
        Some(&self.all[next].surface)
    }
}

fn surface((w, h): (i32, i32)) -> Option<Retained<AnyObject>> {
    let keys = [
        ns_string!("IOSurfaceWidth"),
        ns_string!("IOSurfaceHeight"),
        ns_string!("IOSurfaceBytesPerElement"),
        ns_string!("IOSurfacePixelFormat"),
    ];
    let values = [w, h, 4, i32::from_be_bytes(*b"BGRA")].map(NSNumber::new_i32);
    let what: Retained<NSDictionary<NSString, NSNumber>> = NSDictionary::from_retained_objects(&keys, &values);
    unsafe {
        let new: Allocated<AnyObject> = msg_send![class!(IOSurface), alloc];
        msg_send![new, initWithProperties: &*what]
    }
}
