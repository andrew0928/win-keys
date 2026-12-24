//! The main run loop owns the tap. Only a decision crosses the callback boundary.
pub mod monitors;
mod selection;
mod shortcuts;
mod spaces;
mod system;

use self::shortcuts::{Sample, Shortcuts};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::{self, NonNull},
    time::{Duration, Instant},
};
use win_keys::hotkeys::{Action, Decision, KeyEvent, Kind};

type Ref = *mut c_void;
type Callback = unsafe extern "C" fn(Ref, u32, Ref, Ref) -> Ref;

// CGEventTypes.h and HIToolbox/Events.h
const HID: u32 = 0;
const SESSION: u32 = 1;
const HEAD_INSERT: u32 = 0;
const ACTIVE: u32 = 0;
const DOWN: u32 = 10;
const UP: u32 = 11;
const FLAGS_CHANGED: u32 = 12;
const TIMEOUT: u32 = 0xffff_fffe;
const USER_DISABLED: u32 = 0xffff_ffff;
const AUTOREPEAT: u32 = 8;
const KEYCODE: u32 = 9;
const SOURCE_PID: u32 = 41;
const USER_DATA: u32 = 42;
const F20: u16 = 0x5a;
const PROBE_TAG: i64 = 0x574b_5052;
const LOCK_TAG: i64 = 0x574b_4c4b;
const FINDER_TAG: i64 = 0x574b_464e;
const N: u16 = 0x2d;
const Q: u16 = 0x0c;
const COMMAND: u64 = 1 << 20;
const CONTROL_COMMAND: u64 = (1 << 18) | COMMAND;

#[link(name = "AppKit", kind = "framework")]
#[link(name = "objc")]
unsafe extern "C" {
    fn win_keys_resolve_finder() -> i32;
    fn win_keys_shortcut_turn(timeout: f64) -> i32;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightPostEventAccess() -> bool;
    fn CGEventTapCreate(
        location: u32,
        place: u32,
        options: u32,
        mask: u64,
        callback: Callback,
        context: Ref,
    ) -> Ref;
    fn CGEventTapIsEnabled(tap: Ref) -> bool;
    fn CGEventCreateKeyboardEvent(source: Ref, code: u16, down: bool) -> Ref;
    fn CGEventGetFlags(event: Ref) -> u64;
    fn CGEventGetTimestamp(event: Ref) -> u64;
    fn CGEventSetFlags(event: Ref, flags: u64);
    fn CGEventSetIntegerValueField(event: Ref, field: u32, value: i64);
    fn CGEventGetIntegerValueField(event: Ref, field: u32) -> i64;
    fn CGEventPost(location: u32, event: Ref);
    fn CGEventPostToPid(pid: i32, event: Ref);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFMachPortCreateRunLoopSource(allocator: Ref, port: Ref, order: isize) -> Ref;
    fn CFMachPortInvalidate(port: Ref);
    fn CFRunLoopGetCurrent() -> Ref;
    static kCFRunLoopDefaultMode: Ref;
    fn CFRunLoopAddSource(run_loop: Ref, source: Ref, mode: Ref);
    fn CFRunLoopRemoveSource(run_loop: Ref, source: Ref, mode: Ref);
    fn CFRunLoopRunInMode(mode: Ref, seconds: f64, return_after_source: u8) -> i32;
    fn CFRunLoopRun();
    fn CFRunLoopStop(run_loop: Ref);
    fn CFRelease(object: Ref);
}

struct Owned(NonNull<c_void>);

impl Owned {
    // Only called with the +1 references returned by Create functions.
    fn new(raw: Ref, error: &'static str) -> Result<Self, &'static str> {
        NonNull::new(raw).map(Self).ok_or(error)
    }
    fn raw(&self) -> Ref {
        self.0.as_ptr()
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.raw()) }
    }
}

pub fn access() -> (bool, bool) {
    // Both checks are non-prompting and apply only to the caller.
    unsafe { (AXIsProcessTrusted() != 0, CGPreflightPostEventAccess()) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Shortcuts,
    PassThrough,
    AwaitDown,
    AwaitUp,
    Complete,
    Disabled,
    OutOfOrder,
}

struct TapContext {
    state: Cell<State>,
    shortcuts: RefCell<Shortcuts>,
}

impl TapContext {
    fn new(state: State) -> Self {
        Self {
            state: Cell::new(state),
            shortcuts: RefCell::new(Shortcuts::new(Sample::clock(false))),
        }
    }
}

impl State {
    fn pending(self) -> bool {
        matches!(self, Self::AwaitDown | Self::AwaitUp)
    }

    fn received(self, kind: u32) -> Self {
        match (self, kind) {
            (Self::AwaitDown, DOWN) => Self::AwaitUp,
            (Self::AwaitUp, UP) => Self::Complete,
            _ => Self::OutOfOrder,
        }
    }
}

fn is_probe(field: impl Fn(u32) -> i64) -> bool {
    field(USER_DATA) == PROBE_TAG
        && field(SOURCE_PID) == i64::from(std::process::id())
        && field(KEYCODE) == i64::from(F20)
}

// Called serially on the run loop that owns the TapContext. Its source is removed
// and the port invalidated before the TapContext leaves scope. Borrowed events
// belong to CoreGraphics. No action, wait or logging in this callback.
unsafe extern "C" fn handle(_: Ref, kind: u32, event: Ref, context: Ref) -> Ref {
    let session = unsafe { &*context.cast::<TapContext>() };
    let state = &session.state;
    if matches!(kind, TIMEOUT | USER_DISABLED) {
        state.set(State::Disabled);
        session.shortcuts.borrow_mut().reset(Sample::clock(false));
        unsafe { CFRunLoopStop(CFRunLoopGetCurrent()) };
        return event;
    }
    if state.get() == State::Shortcuts && !event.is_null() {
        return unsafe { filter_shortcut(session, kind, event, Sample::now()) };
    }
    if !state.get().pending() || event.is_null() || !matches!(kind, DOWN | UP) {
        return event;
    }
    if !is_probe(|key| unsafe { CGEventGetIntegerValueField(event, key) }) {
        return event;
    }
    let next = state.get().received(kind);
    state.set(next);
    if !next.pending() {
        unsafe { CFRunLoopStop(CFRunLoopGetCurrent()) };
    }
    ptr::null_mut()
}

// The event is a non-null borrowed CGEvent for the duration of this call.
unsafe fn filter_shortcut(session: &TapContext, kind: u32, event: Ref, now: Sample) -> Ref {
    if now.secure {
        session.shortcuts.borrow_mut().reset(now);
        return event;
    }
    let field = |key| unsafe { CGEventGetIntegerValueField(event, key) };
    let kind = match kind {
        DOWN if field(AUTOREPEAT) != 0 => Kind::Repeat,
        DOWN => Kind::Down,
        UP => Kind::Up,
        FLAGS_CHANGED => Kind::FlagsChanged,
        _ => return event,
    };
    let Ok(keycode) = u16::try_from(field(KEYCODE)) else {
        return event;
    };
    let key = KeyEvent {
        keycode,
        kind,
        flags: unsafe { CGEventGetFlags(event) },
        synthetic: field(SOURCE_PID) != 0
            || matches!(
                field(USER_DATA),
                FINDER_TAG | LOCK_TAG | PROBE_TAG | spaces::TAG
            ),
    };
    let timestamp = unsafe { CGEventGetTimestamp(event) };
    let decision = session.shortcuts.borrow_mut().filter(key, timestamp, now);
    match decision {
        Decision::Pass => event,
        Decision::Suppress | Decision::Trigger(_) => ptr::null_mut(),
    }
}

fn tagged_event(code: u16, down: bool, flags: u64, tag: i64) -> Result<Owned, &'static str> {
    unsafe {
        let event = Owned::new(
            CGEventCreateKeyboardEvent(ptr::null_mut(), code, down),
            "cannot create keyboard event",
        )?;
        CGEventSetFlags(event.raw(), flags);
        CGEventSetIntegerValueField(event.raw(), USER_DATA, tag);
        Ok(event)
    }
}

fn probe_event(down: bool) -> Result<Owned, &'static str> {
    tagged_event(F20, down, 0, PROBE_TAG)
}

fn action_pair(code: u16, flags: u64, tag: i64) -> Result<[Owned; 2], &'static str> {
    Ok([
        tagged_event(code, true, flags, tag)?,
        tagged_event(code, false, flags, tag)?,
    ])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Finder(i32),
    System,
}

fn dispatch(
    session: &TapContext,
    native: impl FnOnce(Action),
    now: impl Fn() -> Sample,
    resolve_finder: impl FnOnce() -> i32,
    mut post: impl FnMut(Target, &Owned),
) -> Result<(), &'static str> {
    let Some(action) = session.shortcuts.borrow().pending_action() else {
        return Ok(());
    };
    let pair = match action {
        Action::OpenFinder => action_pair(N, COMMAND, FINDER_TAG)?,
        Action::LockScreen => action_pair(Q, CONTROL_COMMAND, LOCK_TAG)?,
        Action::Settings | Action::AppleMenu | Action::Sleep => {
            // Consume before crossing into system APIs. No borrow or replay on wake.
            let confirmed = session.shortcuts.borrow_mut().take(now());
            if confirmed == Some(action) {
                native(action);
            }
            return Ok(());
        }
    };
    session.shortcuts.borrow_mut().observe(now());
    if session.shortcuts.borrow().pending_action().is_none() {
        return Ok(());
    }
    // No borrow across AppKit. Never send Command-N to an arbitrary front app.
    let target = if action == Action::OpenFinder {
        let pid = resolve_finder();
        (pid > 0).then_some(Target::Finder(pid))
    } else {
        Some(Target::System)
    };
    // Finder lookup can take time. Consume even a failed request, never replay it.
    let confirmed = session.shortcuts.borrow_mut().take(now());
    if let Some(target) = target.filter(|_| confirmed == Some(action)) {
        for event in &pair {
            post(target, event);
        }
    }
    Ok(())
}

// CFRunLoop.h: a stop ends one run invocation. It need not disable the
// keyboard tap. A finished mode, on the other hand, has no sources to wait on.
const RUN_FINISHED: i32 = 1;
const RUN_STOPPED: i32 = 2;
const RUN_TIMED_OUT: i32 = 3;
const RUN_HANDLED_SOURCE: i32 = 4;

fn check_shortcut_turn(
    state: State,
    result: i32,
    healthy: impl FnOnce() -> bool,
) -> Result<(), &'static str> {
    if state == State::Disabled {
        return Err("session tap disabled, stopping. Check access and restart the service.");
    }
    match result {
        RUN_HANDLED_SOURCE | RUN_TIMED_OUT => Ok(()),
        RUN_STOPPED if healthy() => Ok(()),
        RUN_STOPPED => Err(
            "session run loop stopped with tap or access lost. Check Accessibility and restart the service.",
        ),
        RUN_FINISHED => {
            Err("session run loop finished without active sources. Restart the service.")
        }
        _ => Err("unexpected session run loop result"),
    }
}

fn serve_shortcuts(tap: &Owned, session: &TapContext) -> Result<(), &'static str> {
    const POLL: Duration = Duration::from_millis(250);
    let displays = spaces::DisplayService::start(session);
    let mut last_check = Instant::now();
    let mut last_sample = Instant::now();
    let healthy = || unsafe { CGEventTapIsEnabled(tap.raw()) && access() == (true, true) };
    let mut reported_stop = false;
    eprintln!("pid={} tap=active mode=shortcuts", std::process::id());
    loop {
        // Return after handling one source. A trigger is consumed on this
        // turn, after Quartz receives the callback's filtering decision.
        let requested = || session.shortcuts.borrow().selection.active.is_some();
        let timeout = displays.timeout(POLL);
        let result = unsafe { win_keys_shortcut_turn(timeout) };
        if let Err(error) = check_shortcut_turn(session.state.get(), result, healthy) {
            eprintln!("pid={} run_loop_result={result}", std::process::id());
            return Err(error);
        }
        if result == RUN_STOPPED && !reported_stop {
            eprintln!(
                "pid={} run_loop_result={result} tap=active resuming",
                std::process::id()
            );
            reported_stop = true;
        }
        // Other run-loop sources can keep firing even when no key events
        // arrive. Do not rely on a timeout alone to notice Secure Input.
        if result == RUN_STOPPED || requested() || last_sample.elapsed() >= POLL {
            session.shortcuts.borrow_mut().observe(Sample::now());
            last_sample = Instant::now();
        }
        let pending = session.shortcuts.borrow().pending_action();
        let starting = displays.starting();
        if starting || pending.is_some() || last_check.elapsed() >= Duration::from_secs(2) {
            if !healthy() {
                return Err(
                    "session tap or access lost. Check Accessibility and restart the service.",
                );
            }
            last_check = Instant::now();
        }
        displays.tick()?;
        dispatch(
            session,
            system::perform,
            Sample::now,
            || unsafe { win_keys_resolve_finder() },
            |target, event| unsafe {
                match target {
                    Target::Finder(pid) => CGEventPostToPid(pid, event.raw()),
                    Target::System => CGEventPost(HID, event.raw()),
                }
            },
        )?;
    }
}

fn serve(tap: &Owned, session: &TapContext) -> Result<(), &'static str> {
    let state = &session.state;
    if !unsafe { CGEventTapIsEnabled(tap.raw()) } {
        return Err("session tap disabled at startup");
    }
    if state.get() == State::Shortcuts {
        return serve_shortcuts(tap, session);
    }
    {
        let pair = [probe_event(true)?, probe_event(false)?];
        if unsafe { IsSecureEventInputEnabled() } != 0 {
            return Err("Secure Input active, probe skipped. Retry after leaving secure input.");
        }
        state.set(State::AwaitDown);
        unsafe {
            for event in pair {
                CGEventPost(SESSION, event.raw());
            }
            CFRunLoopRunInMode(kCFRunLoopDefaultMode, 2.0, 0);
        }
        match state.get() {
            State::Complete => (),
            State::Disabled => return Err("session tap disabled during probe"),
            State::OutOfOrder => return Err("unexpected probe event order"),
            _ => return Err("probe incomplete or timed out"),
        }
        state.set(State::PassThrough);
        eprintln!(
            "pid={} probe=passed down+up intercepted",
            std::process::id()
        );
    }
    eprintln!("pid={} tap=active mode=pass-through", std::process::id());
    unsafe { CFRunLoopRun() };
    match state.get() {
        State::Disabled => Err("session tap disabled, stopping"),
        _ => Err("session run loop exited unexpectedly"),
    }
}

pub fn run(probe: bool) -> Result<(), &'static str> {
    let session = TapContext::new(if probe {
        State::PassThrough
    } else {
        State::Shortcuts
    });
    // The input mask only contains keyboard events. If the session cannot
    // supply them, creating the active tap must fail.
    unsafe {
        let tap = Owned::new(
            CGEventTapCreate(
                SESSION,
                HEAD_INSERT,
                ACTIVE,
                (1 << DOWN) | (1 << UP) | (1 << FLAGS_CHANGED),
                handle,
                ptr::from_ref(&session).cast_mut().cast(),
            ),
            "cannot create active session tap. Check Accessibility and the GUI session.",
        )?;
        let source = Owned::new(
            CFMachPortCreateRunLoopSource(ptr::null_mut(), tap.raw(), 0),
            "cannot create run loop source",
        )?;
        let loop_ref = CFRunLoopGetCurrent();
        CFRunLoopAddSource(loop_ref, source.raw(), kCFRunLoopDefaultMode);
        let result = serve(&tap, &session);
        CFRunLoopRemoveSource(loop_ref, source.raw(), kCFRunLoopDefaultMode);
        CFMachPortInvalidate(tap.raw());
        result
    }
}

#[cfg(test)]
mod tests;
