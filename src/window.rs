//! The macOS window. On a large display the picture has fewer pixels than the screen, and the window
//! server scales it up.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Instant;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate,
    NSBackingStoreType, NSButton, NSColor, NSCursor, NSEvent, NSEventModifierFlags, NSEventType, NSImage,
    NSImageSymbolConfiguration, NSImageSymbolScale, NSMenu, NSMenuItem, NSPasteboard, NSPasteboardTypePNG, NSScreen,
    NSView, NSWindow, NSWindowCollectionBehavior, NSWindowDelegate, NSWindowOcclusionState, NSWindowStyleMask,
    NSWindowTitleVisibility, NSWorkspace, NSWorkspaceScreensDidSleepNotification,
    NSWorkspaceScreensDidWakeNotification,
};
use objc2_foundation::{
    NSActivityOptions, NSArray, NSContainsRect, NSData, NSDistributedNotificationCenter, NSNotification,
    NSObjectProtocol, NSPoint, NSPointInRect, NSProcessInfo, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString,
    NSTimer, NSURL, NSUserDefaults,
};
use objc2_quartz_core::{CALayer, CATransaction, kCAFilterLinear, kCAFilterNearest};

use crate::draw::{Canvas, Rgb, WHITE};
use crate::feed::Snapshot;
use crate::lock;
use crate::office::{Office, STEPS_PER_SECOND, Style};
use crate::pages::Pages;
use crate::share::{Film, Shot};
use crate::unix_now;

/// Gives the newest state, when there is one.
pub type News = Box<dyn FnMut() -> Option<Snapshot>>;
/// Called with true when the window can be seen, with false when not.
pub type Seen = Box<dyn Fn(bool)>;

pub struct Stage {
    office: Office,
    canvas: Canvas,
    news: News,
    seen: Seen,
    /// The timer, and the steps of the office for each picture.
    timer: Option<(Retained<NSTimer>, u64)>,
    /// Show the picture also when it is the same one.
    again: bool,
    /// The place and the scale of the window when it got the last picture.
    placed: (NSSize, f64),
    pages: Pages,
    layer: Retained<CALayer>,
    /// Set as long as the Mac is locked.
    locked: Option<Locked>,
    /// The mouse is a hand: a click opens a thread.
    hand: bool,
    /// The buttons in the corner: one for a picture, one for a film. They are not a part of the picture.
    buttons: Vec<Button>,
    camera: Option<Camera>,
    /// Which button did its work, if it went well, and when.
    did: Option<(usize, bool, Instant)>,
    /// Is the display on?
    awake: bool,
    /// Set as long as this program keeps the displays on.
    keeps_on: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

struct Button {
    view: Retained<Shutter>,
    /// The sign on it with its colour, and how much of it you see.
    looks: ((&'static str, Rgb), f64),
}

/// For each button: its sign, and what it does.
const BUTTONS: [(&str, &str); 2] = [("camera", "Copy a picture"), ("film", "Copy a film of 4 seconds")];
const FILM: usize = 1;
/// Seconds of a film.
const FILM_LASTS: f32 = 4.0;
/// The side of a button, and its place from the corner, in points.
const SIDE: f64 = 26.0;
const EDGE: f64 = 7.0;
/// How long a button says that it is ready.
const SAYS: f32 = 1.6;

/// Somebody clicked on a button. Another thread makes the file, so that the office goes on.
struct Camera {
    button: usize,
    start: Instant,
    /// It has no picture yet.
    empty: bool,
    /// The size of the window in pixels, and its style: the film stops when these change.
    of: ((i32, i32), Style),
    /// Takes the pictures with their times, and at the end only a time. Gone after that.
    film: Option<mpsc::Sender<(Option<Shot>, f32)>>,
    /// The memory of pictures that are ready.
    spare: mpsc::Receiver<Vec<Rgb>>,
    work: JoinHandle<std::io::Result<Ready>>,
}

/// What goes to the clipboard. Programs take a picture as it is, but a film only as a file.
enum Ready {
    Picture(Vec<u8>),
    Film(PathBuf),
}

impl Camera {
    fn new(button: usize, of: ((i32, i32), Style)) -> Self {
        let (film, shots) = mpsc::channel::<(Option<Shot>, f32)>();
        let (back, spare) = mpsc::channel();
        let work = std::thread::spawn(move || {
            let (mut film, mut end) = (Film::default(), 0.0);
            for (shot, at) in shots {
                match shot {
                    Some(shot) if button != FILM => return shot.png(of.0).map(Ready::Picture),
                    Some(shot) => {
                        film.add(&shot, of.0, at);
                        _ = back.send(shot.px);
                    }
                    None => end = at,
                }
            }
            // Always the same file: there is never more than one.
            let file = std::env::temp_dir().join("Inhuman Resources.gif");
            std::fs::write(&file, film.gif(end)).map(|()| Ready::Film(file))
        });
        Self { button, start: Instant::now(), empty: true, of, film: Some(film), spare, work }
    }

    /// Take the picture that the office shows, when it is a new one.
    fn look(&mut self, office: &Office, canvas: &Canvas, size: (i32, i32), new: bool) {
        let (at, plan) = (self.start.elapsed().as_secs_f32(), office.plan());
        let Some(film) = &self.film else { return };
        let same = self.of == (size, plan.style);
        if same && (new || self.empty) && at < FILM_LASTS {
            _ = film.send((Some(Shot::of(canvas, plan, self.spare.try_recv().unwrap_or_default())), at));
            self.empty = false;
        }
        if !same || self.button != FILM || at >= FILM_LASTS {
            _ = film.send((None, at));
            self.film = None;
        }
    }
}

/// Put it on the clipboard. Says if that went well.
fn copy(what: &Ready) -> bool {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    match what {
        Ready::Picture(png) => board.setData_forType(Some(&NSData::with_bytes(png)), unsafe { NSPasteboardTypePNG }),
        Ready::Film(file) => {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
            board.writeObjects(&NSArray::from_retained_slice(&[ProtocolObject::from_retained(url)]))
        }
    }
}

/// The office on the lock screen: it moves to a window of its own, and back.
struct Locked {
    cover: Retained<NSWindow>,
    home: Retained<NSWindow>,
    /// macOS itself said that it is locked.
    sure: bool,
}

/// How long the office stays away from the password field after a key or a click.
const COVER_AFTER: f64 = 6.0;

impl Locked {
    /// True when the Mac is open again. The message of macOS about that can get lost, and then the
    /// office would stay in front of all windows.
    fn over(&mut self) -> bool {
        let locked = lock::locked();
        self.sure |= locked;
        self.sure && !locked
    }

    /// macOS asks for the password on the main display: the one at (0, 0), or the only one. There the
    /// office makes room when you press a key or click. On another display it always stays.
    fn make_room(&self) {
        let screen = self.cover.screen().or_else(|| self.home.screen()).map(|s| s.frame());
        if let Some(frame) = screen.filter(|f| *f != self.cover.frame()) {
            self.cover.setFrame_display(frame, false); // The displays changed.
        }
        let asks = screen.is_none_or(|f| f.origin == NSPoint::ZERO);
        self.cover.setAlphaValue(if asks && lock::idle() < COVER_AFTER { 0.0 } else { 1.0 });
    }
}

define_class!(
    /// A button that also works when a different program has the focus.
    #[unsafe(super(NSButton))]
    #[thread_kind = MainThreadOnly]
    struct Shutter;

    impl Shutter {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }
    }
);

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Stage>]
    struct OfficeView;

    impl OfficeView {
        #[unsafe(method(tick:))]
        fn tick(&self, _: &NSTimer) {
            let steps = self.ivars().borrow().timer.as_ref().map_or(0, |t| t.1);
            self.look_at_lock();
            self.frame(steps);
        }

        #[unsafe(method(lock:))]
        fn lock(&self, _: &NSNotification) {
            self.cover();
        }

        #[unsafe(method(unlock:))]
        fn unlock(&self, _: &NSNotification) {
            self.uncover();
        }

        #[unsafe(method(displaySleeps:))]
        fn display_sleeps(&self, _: &NSNotification) {
            self.display_is(false);
        }

        #[unsafe(method(displayWakes:))]
        fn display_wakes(&self, _: &NSNotification) {
            self.display_is(true);
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        /// One click is enough, also when a different program has the focus.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        /// A click on somebody opens the thread in T3 Code. The count is 0 after a drag.
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let Some(window) = self.window().filter(|_| event.clickCount() == 1) else { return };
            if self.on_buttons(event.locationInWindow()) {
                return; // A bit beside one of them.
            }
            let Ok(mut stage) = self.ivars().try_borrow_mut() else { return };
            stage.office.mouse = Some(self.pixel(&window, event.locationInWindow()));
            let link = stage.office.link();
            drop(stage);
            if let Some(url) = link.and_then(|l| NSURL::URLWithString(&NSString::from_str(&l))) {
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
        }

        #[unsafe(method(shoot:))]
        fn shoot(&self, button: &NSButton) {
            {
                let Ok(mut stage) = self.ivars().try_borrow_mut() else { return };
                if stage.camera.is_some() || stage.locked.is_some() {
                    return;
                }
                let Some(size) = self.window().map(|w| self.pixels(&w)) else { return };
                let style = stage.office.plan().style;
                (stage.camera, stage.did) = (Some(Camera::new(button.tag() as usize, (size, style))), None);
            }
            self.frame(0); // The first picture, without a card.
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if event.isARepeat() {
                return;
            }
            let key = event.charactersIgnoringModifiers().map(|s| s.to_string()).unwrap_or_default();
            if let Some(w) = self.window().filter(|_| key == "f") {
                w.toggleFullScreen(None);
            }
            if key == "s" {
                self.next_style();
            }
        }

        #[unsafe(method(nextStyle:))]
        fn next_style_in_menu(&self, _: Option<&AnyObject>) {
            let event = NSApplication::sharedApplication(self.mtm()).currentEvent();
            // Not again while somebody holds the keys. Only an event of a key can answer that.
            if !event.is_some_and(|e| e.r#type() == NSEventType::KeyDown && e.isARepeat()) {
                self.next_style();
            }
        }

        #[unsafe(method(chooseStyle:))]
        fn choose_style(&self, item: &NSMenuItem) {
            if let Some((style, ..)) = Style::ALL.get(item.tag() as usize) {
                self.new_style(*style);
            }
        }

        /// macOS asks this before it shows a menu: the style of now gets a check mark.
        #[unsafe(method(validateMenuItem:))]
        fn is_ready(&self, item: &NSMenuItem) -> bool {
            if item.action() == Some(sel!(chooseStyle:)) {
                let now = self.ivars().borrow().office.plan().style;
                item.setState((now as isize == item.tag()) as isize);
            }
            true
        }
    }

    unsafe impl NSObjectProtocol for OfficeView {}

    unsafe impl NSApplicationDelegate for OfficeView {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn close_means_quit(&self, _: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSWindowDelegate for OfficeView {
        #[unsafe(method(windowDidChangeOcclusionState:))]
        fn seen_or_not(&self, _: &NSNotification) {
            self.set_pace();
        }

        #[unsafe(method(windowDidResize:))]
        fn resized(&self, _: &NSNotification) {
            self.show_again();
        }

        #[unsafe(method(windowDidChangeScreenProfile:))]
        fn other_colours(&self, _: &NSNotification) {
            self.show_again();
        }
    }
);

impl OfficeView {
    fn new(mtm: MainThreadMarker, frame: NSRect, stage: Stage) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RefCell::new(stage));
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // One above the other at the left: nobody sits there.
        for (n, (_, what)) in BUTTONS.iter().enumerate() {
            let up = EDGE + (BUTTONS.len() - 1 - n) as f64 * SIDE;
            let place = NSRect::new(NSPoint::new(EDGE, up), NSSize::new(SIDE, SIDE));
            let view = Shutter::alloc(mtm).set_ivars(());
            let view: Retained<Shutter> = unsafe { msg_send![super(view), initWithFrame: place] };
            view.setBordered(false);
            view.setTitle(&NSString::new());
            view.setToolTip(Some(&NSString::from_str(what)));
            view.setRefusesFirstResponder(true); // The keys are for the office.
            view.setTag(n as isize);
            view.setAlphaValue(0.0);
            unsafe {
                view.setTarget(Some(&this));
                view.setAction(Some(sel!(shoot:)));
            }
            this.addSubview(&view);
            this.ivars().borrow_mut().buttons.push(Button { view, looks: (("", 0), 0.0) });
        }
        this
    }

    fn next_style(&self) {
        let style = self.ivars().borrow().office.plan().style.next();
        self.new_style(style);
    }

    /// This style, also the next time. Not on the lock screen: that has no keys.
    fn new_style(&self, style: Style) {
        if self.ivars().borrow().locked.is_none() {
            let name = NSString::from_str(style.name());
            unsafe {
                NSUserDefaults::standardUserDefaults().setObject_forKey(Some(&name), &NSString::from_str(STYLE));
            }
            self.set_style(style);
        }
    }

    fn set_style(&self, style: Style) {
        {
            let mut stage = self.ivars().borrow_mut();
            stage.office.set_style(style);
            let filter = if style == Style::Pixel { unsafe { kCAFilterNearest } } else { unsafe { kCAFilterLinear } };
            stage.layer.setMagnificationFilter(filter);
        }
        if let Some(window) = self.window() {
            window.setBackgroundColor(Some(&colour(style.wall())));
        }
        self.show_again();
    }

    /// The Mac is locked: go to a window in front of the lock screen, on the same display.
    fn cover(&self) {
        let Some(home) = self.window().filter(|w| !w.isMiniaturized()) else { return };
        let Some(screen) = home.screen().filter(|_| self.ivars().borrow().locked.is_none()) else { return };
        let cover = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(self.mtm()),
                screen.frame(),
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { cover.setReleasedWhenClosed(false) };
        cover.setIgnoresMouseEvents(true);
        cover.setHasShadow(false);
        cover.setBackgroundColor(Some(&NSColor::blackColor()));
        cover.setAlphaValue(0.0);
        cover.setFrame_display(screen.frame(), false);
        cover.orderFrontRegardless();
        if !lock::raise(&cover) {
            return cover.orderOut(None);
        }
        self.ivars().borrow_mut().locked = Some(Locked { cover: cover.clone(), home, sure: false });
        cover.setContentView(Some(self));
        self.show_again();
    }

    /// The Mac is open again: go back to the window.
    fn uncover(&self) {
        let locked = self.ivars().borrow_mut().locked.take();
        if let Some(l) = locked {
            l.cover.orderOut(None);
            l.home.setContentView(Some(self));
            l.home.makeFirstResponder(Some(self));
            self.show_again();
        }
    }

    fn look_at_lock(&self) {
        if self.ivars().borrow_mut().locked.as_mut().is_some_and(Locked::over) {
            self.uncover();
        }
        if let Some(l) = &self.ivars().borrow().locked {
            l.make_room();
        }
    }

    fn display_is(&self, awake: bool) {
        self.ivars().borrow_mut().awake = awake;
        self.look_at_lock(); // Before the first picture: somebody wants to unlock.
        self.set_pace();
    }

    /// Run the timer as fast as the office needs, and not at all when nobody looks.
    fn set_pace(&self) {
        let (Some(window), Ok(mut stage)) = (self.window(), self.ivars().try_borrow_mut()) else { return };
        let visible = match stage.locked {
            Some(_) => stage.awake,
            None => window.occlusionState().contains(NSWindowOcclusionState::Visible),
        } || stage.camera.is_some(); // A film goes on to its end.
        // On the lock screen the office is all that there is to see, so the displays stay on while
        // somebody works. In the window macOS decides: this must not stop the lock of an idle Mac.
        let keep = visible && stage.locked.is_some() && stage.office.somebody_works();
        if keep != stage.keeps_on.is_some() {
            let me = NSProcessInfo::processInfo();
            let why = NSString::from_str("An agent works, and the office is on the lock screen");
            match stage.keeps_on.take() {
                Some(on) => unsafe { me.endActivity(&on) },
                None => {
                    let on = me.beginActivityWithOptions_reason(NSActivityOptions::IdleDisplaySleepDisabled, &why);
                    stage.keeps_on = Some(on);
                }
            }
        }
        // A film has all steps: then it is smooth.
        let pace = visible.then(|| if stage.camera.is_some() { 1 } else { stage.office.pace() });
        if stage.timer.as_ref().map(|t| t.1) == pace {
            return;
        }
        if stage.timer.is_some() != visible {
            (stage.seen)(visible);
        }
        if let Some((old, _)) = stage.timer.take() {
            old.invalidate();
        }
        stage.timer = pace.map(|steps| {
            let seconds = steps as f64 / STEPS_PER_SECOND as f64;
            let timer = unsafe {
                NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(seconds, self, sel!(tick:), None, true)
            };
            timer.setTolerance(seconds / 8.0);
            unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
            (timer, steps)
        });
    }

    /// Show the picture again: its place or its colours changed.
    fn show_again(&self) {
        if let Ok(mut stage) = self.ivars().try_borrow_mut() {
            stage.again = true;
        }
        self.frame(0);
    }

    /// Let the office make some steps, and show it.
    fn frame(&self, steps: u64) {
        let Some(window) = self.window() else { return };
        {
            let Ok(mut stage) = self.ivars().try_borrow_mut() else { return };
            let Stage { office, news, .. } = &mut *stage;
            if let Some(n) = news() {
                office.update(n);
            }
            let (size, scale) = (self.bounds().size, window.backingScaleFactor());
            let pixels = self.pixels(&window);
            office.resize(pixels.0, pixels.1);
            let now = unix_now();
            (0..steps).for_each(|_| office.tick(now));
            let over = self.look_at_mouse(&mut stage, &window);
            let Stage { office, canvas, hand, .. } = &mut *stage;
            // The window takes the arrow back by itself at its edges, so say it again each time.
            let link = office.link().is_some();
            if link {
                NSCursor::pointingHandCursor().set();
            } else if *hand {
                NSCursor::arrowCursor().set();
            }
            *hand = link;
            let new = office.paint(canvas, unix_now());
            if new || stage.again || stage.placed != (size, scale) {
                self.show(&mut stage, (size, scale));
            }
            let Stage { office, canvas, camera, .. } = &mut *stage;
            if let Some(camera) = camera {
                camera.look(office, canvas, pixels, new);
            }
            if let Some(camera) = camera.take_if(|c| c.work.is_finished()) {
                let ready = camera.work.join().is_ok_and(|made| made.is_ok_and(|what| copy(&what)));
                stage.did = Some((camera.button, ready, Instant::now()));
            }
            self.dress_buttons(&mut stage, over);
        }
        self.set_pace();
    }

    /// Tell the office where the mouse is: only when no other window is in front of it there, and never
    /// on the lock screen, which shows no titles. Also not for the camera: a title is not for everybody.
    /// Says if the mouse is in the window, and if it is on the buttons.
    fn look_at_mouse(&self, stage: &mut Stage, window: &NSWindow) -> Option<bool> {
        let at = window.mouseLocationOutsideOfEventStream();
        let on_top = || {
            NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(NSEvent::mouseLocation(), 0, self.mtm())
                == window.windowNumber()
        };
        let inside =
            stage.locked.is_none() && NSPointInRect(self.convertPoint_fromView(at, None), self.bounds()) && on_top();
        let over = inside.then(|| self.on_buttons(at));
        stage.office.mouse = (over == Some(false) && stage.camera.is_none()).then(|| self.pixel(window, at));
        over
    }

    fn on_buttons(&self, at: NSPoint) -> bool {
        let at = self.convertPoint_fromView(at, None);
        let all = NSSize::new(EDGE + SIDE, EDGE + SIDE * BUTTONS.len() as f64);
        NSPointInRect(at, NSRect::new(NSPoint::ZERO, all))
    }

    /// The buttons are there when the mouse is in the window, and clear when it is on them. They say what the
    /// camera does.
    fn dress_buttons(&self, stage: &mut Stage, over: Option<bool>) {
        let Stage { buttons, camera, did, locked, .. } = stage;
        did.take_if(|d| d.2.elapsed().as_secs_f32() > SAYS);
        for (n, button) in buttons.iter_mut().enumerate() {
            let busy = camera.as_ref().is_some_and(|c| c.button == n);
            let red = 0xE59A8C;
            let (sign, tint) = match did.as_ref().filter(|d| d.0 == n) {
                Some((_, true, _)) => ("checkmark", 0xC9E3D0),
                Some(_) => ("xmark", red),
                None if busy && n == FILM => ("record.circle", red),
                None => (BUTTONS[n].0, WHITE),
            };
            let seen = match over {
                _ if locked.is_some() => 0.0,
                _ if busy || sign == "checkmark" || sign == "xmark" => 0.9,
                Some(true) => 0.8,
                Some(false) => 0.4,
                None => 0.0,
            };
            let view = &button.view;
            if button.looks.0 != (sign, tint) {
                let size = NSImageSymbolConfiguration::configurationWithScale(NSImageSymbolScale::Medium);
                let what = NSString::from_str(BUTTONS[n].1);
                let image =
                    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(sign), Some(&what));
                view.setImage(image.and_then(|i| i.imageWithSymbolConfiguration(&size)).as_deref());
                view.setContentTintColor(Some(&colour(tint)));
            }
            if button.looks.1 != seen {
                view.animator().setAlphaValue(seen);
            }
            button.looks = ((sign, tint), seen);
        }
    }

    /// The size of the office in pixels of the screen.
    fn pixels(&self, window: &NSWindow) -> (i32, i32) {
        let (size, scale) = (self.bounds().size, window.backingScaleFactor());
        ((size.width * scale) as i32, (size.height * scale) as i32)
    }

    /// The pixel of the screen at a point of the window.
    fn pixel(&self, window: &NSWindow, at: NSPoint) -> (i32, i32) {
        let (at, scale) = (self.convertPoint_fromView(at, None), window.backingScaleFactor());
        ((at.x * scale) as i32, ((self.bounds().size.height - at.y) * scale) as i32)
    }

    /// Give the picture to the window server.
    fn show(&self, stage: &mut Stage, (size, scale): (NSSize, f64)) {
        let Stage { office, canvas, pages, layer, .. } = stage;
        let Some(page) = pages.write(canvas) else { return };
        let zoom = (office.plan().zoom / canvas.fine) as f64 / scale;
        let (w, h) = canvas.size();
        let (w, h) = (w as f64 * zoom, h as f64 * zoom);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        layer.setFrame(NSRect::new(NSPoint::new(0.0, size.height - h), NSSize::new(w, h)));
        unsafe { layer.setContents(Some(page)) };
        CATransaction::commit();
        (stage.again, stage.placed) = (false, (size, scale));
    }
}

fn colour(rgb: Rgb) -> Retained<NSColor> {
    let [r, g, b] = [16, 8, 0].map(|s| (rgb >> s & 255) as f64 / 255.0);
    NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0)
}

/// macOS keeps this with the place of the window: the name of the style.
const STYLE: &str = "style";
/// The same from a version with two styles: it was the pixel style.
const PIXELS: &str = "pixels";

/// What somebody chose the last time.
fn saved_style() -> Style {
    let all = NSUserDefaults::standardUserDefaults();
    let name = all.stringForKey(&NSString::from_str(STYLE)).map(|s| s.to_string());
    let old = || if all.boolForKey(&NSString::from_str(PIXELS)) { Style::Pixel } else { Style::Studio };
    name.as_deref().and_then(Style::named).unwrap_or_else(old)
}

/// Open the window and stay in it until it closes.
pub fn run(news: News, seen: Seen, style: Option<Style>) {
    let mtm = MainThreadMarker::new().expect("the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let bar = NSMenu::new(mtm);
    let command = NSEventModifierFlags::Command;
    let mut styles: Vec<_> = Style::ALL.iter().map(|s| (s.2, sel!(chooseStyle:), "", command)).collect();
    styles.push(("Next Style", sel!(nextStyle:), "s", command));
    let menus = [
        ("Inhuman Resources", &[("Hide", sel!(hide:), "h", command), ("Quit", sel!(terminate:), "q", command)][..]),
        ("Style", &styles),
        (
            "Window",
            &[
                ("Minimize", sel!(performMiniaturize:), "m", command),
                ("Full Screen", sel!(toggleFullScreen:), "f", command | NSEventModifierFlags::Control),
                ("Close", sel!(performClose:), "w", command),
            ],
        ),
    ];
    for (title, items) in menus {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        // In the menu `Style`, the number of an item is its place in `Style::ALL`.
        for (n, &(name, action, key, with)) in items.iter().enumerate() {
            let (name, key) = (NSString::from_str(name), NSString::from_str(key));
            let item = unsafe { menu.addItemWithTitle_action_keyEquivalent(&name, Some(action), &key) };
            item.setKeyEquivalentModifierMask(with);
            item.setTag(n as isize);
        }
        let entry = NSMenuItem::new(mtm);
        entry.setSubmenu(Some(&menu));
        bar.addItem(&entry);
    }
    app.setMainMenu(Some(&bar));

    let frame = NSRect::new(NSPoint::new(120.0, 120.0), NSSize::new(1280.0, 760.0));
    let mask = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable
        | NSWindowStyleMask::FullSizeContentView;
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            mask,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str("Inhuman Resources"));
    // The wall goes up to the top. The buttons of the window are above the door.
    window.setTitlebarAppearsTransparent(true);
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    window.setContentMinSize(NSSize::new(320.0, 240.0));
    window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary);

    // Before the first picture: that one takes the longest.
    let style = style.unwrap_or_else(saved_style);
    let mut office = Office::new();
    office.set_style(style);
    let layer = CALayer::new();
    layer.setOpaque(true);
    layer.setZPosition(-1.0); // Behind the buttons.
    let view = OfficeView::new(
        mtm,
        frame,
        Stage {
            office,
            canvas: Canvas::new(1, 1),
            news,
            seen,
            timer: None,
            again: true,
            placed: (NSSize::ZERO, 0.0),
            pages: Pages::default(),
            layer: layer.clone(),
            locked: None,
            hand: false,
            buttons: vec![],
            camera: None,
            did: None,
            awake: true,
            keeps_on: None,
        },
    );
    view.setWantsLayer(true);
    if let Some(root) = view.layer() {
        root.setMasksToBounds(true);
        root.addSublayer(&layer);
    }
    app.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    window.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    window.setContentView(Some(&view));
    window.makeFirstResponder(Some(&view));
    restore(&window, mtm);
    window.makeKeyAndOrderFront(None);

    for (name, what) in [("com.apple.screenIsLocked", sel!(lock:)), ("com.apple.screenIsUnlocked", sel!(unlock:))] {
        let all = NSDistributedNotificationCenter::defaultCenter();
        unsafe { all.addObserver_selector_name_object(&view, what, Some(&NSString::from_str(name)), None) };
    }
    let displays = NSWorkspace::sharedWorkspace().notificationCenter();
    unsafe {
        let (sleep, wake) = (NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification);
        displays.addObserver_selector_name_object(&view, sel!(displaySleeps:), Some(sleep), None);
        displays.addObserver_selector_name_object(&view, sel!(displayWakes:), Some(wake), None);
    }

    view.set_style(style);
    app.run();
}

/// Put the window where it was. macOS alone puts it on the display that has the focus, so put it back
/// on its own display when that one is still there.
fn restore(window: &NSWindow, mtm: MainThreadMarker) {
    let was = NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str("NSWindow Frame office"));
    window.setFrameAutosaveName(&NSString::from_str("office"));
    let numbers: Vec<f64> = was.map_or(vec![], |s| s.to_string().split(' ').flat_map(str::parse).collect());
    let [x, y, w, h, left, bottom, width, height] = numbers[..] else { return };
    let display = NSRect::new(NSPoint::new(left, bottom), NSSize::new(width, height));
    if NSScreen::screens(mtm).to_vec().iter().any(|s| NSContainsRect(s.frame(), display)) {
        window.setFrame_display(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)), false);
    }
}
