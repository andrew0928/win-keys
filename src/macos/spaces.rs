//! Main-thread display session driver. The tap never calls AppKit or posts keys.
use super::{
    CGEventPost, HID, Owned, Ref, TapContext,
    monitors::{Bounds, Target, generation},
    selection::Step,
    tagged_event,
};
use std::{
    ffi::c_void,
    ptr::NonNull,
    time::{Duration, Instant},
};

pub(super) const TAG: i64 = 0x574b_504f;
const CONTROL: u64 = 1 << 18;
const ARROW_FLAGS: u64 = CONTROL | (1 << 21) | (1 << 23);

unsafe extern "C" {
    fn win_keys_prepare_badge() -> bool;
    fn win_keys_stop_badge(registered: bool);
    fn win_keys_session_create(generation: u64) -> Ref;
    fn win_keys_session_destroy(raw: Ref);
    fn win_keys_open_badge(raw: Ref, number: u32) -> bool;
    fn win_keys_refresh_badge(raw: Ref) -> bool;
    fn win_keys_close_badge(raw: Ref);
    fn win_keys_badge_will_switch(raw: Ref, right: bool);
    fn win_keys_select_display(raw: Ref, display: u32, bounds: Bounds) -> i32;
    fn win_keys_step_safe(raw: Ref) -> bool;
    fn win_keys_destination_space(raw: Ref) -> u64;
    fn win_keys_focus_destination(raw: Ref, space: u64) -> i32;
    fn win_keys_focus_current_destination(raw: Ref) -> i32;
    fn win_keys_poll_focus(raw: Ref) -> i32;
    fn win_keys_cancel_focus(raw: Ref);
    fn win_keys_end_step(raw: Ref, restore_focus: bool);
}

fn chord(key: u16) -> Result<[Owned; 4], &'static str> {
    Ok([
        tagged_event(59, true, CONTROL, TAG)?,
        tagged_event(key, true, ARROW_FLAGS, TAG)?,
        tagged_event(key, false, ARROW_FLAGS, TAG)?,
        tagged_event(59, false, 0, TAG)?,
    ])
}

const POSITION_DELAY: Duration = Duration::from_millis(60);
const FOCUS_MIN_DELAY: Duration = Duration::from_millis(400);
const FOCUS_STABLE: Duration = Duration::from_millis(120);
const FOCUS_TIMEOUT: Duration = Duration::from_millis(1300);
const VERIFY_TIMEOUT: Duration = Duration::from_millis(650);
const VERIFY_INTERVAL: Duration = Duration::from_millis(75);

// Never wait inside the event tap. Require a known, stable destination Space
// after the last native chord; otherwise fall back to the original focus.
#[derive(Default)]
struct Settling {
    observed: Option<(u64, Instant)>,
}
impl Settling {
    fn poll(&mut self, sent: Instant, requested: Instant, now: Instant, space: u64) -> Option<u64> {
        // The direction chord defines the earliest safe observation; the I
        // request defines the deadline. Waiting to press I is not a timeout.
        if now.duration_since(requested) >= FOCUS_TIMEOUT {
            return Some(0);
        }
        if now.duration_since(sent) < FOCUS_MIN_DELAY || space == 0 {
            self.observed = None;
            return None;
        }
        if let Some((id, since)) = self.observed
            && id == space
        {
            return (now.duration_since(since) >= FOCUS_STABLE).then_some(space);
        }
        self.observed = Some((space, now));
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FocusPhase {
    #[default]
    Idle,
    Settling {
        requested: Instant,
        epoch: u64,
    },
    Verifying {
        deadline: Instant,
        next_poll: Instant,
        epoch: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verification {
    Wait,
    Poll,
    Timeout,
    Cancel,
}

fn verification_action(
    deadline: Instant,
    next_poll: Instant,
    now: Instant,
    same_gesture: bool,
    same_input: bool,
) -> Verification {
    if !same_gesture || !same_input {
        Verification::Cancel
    } else if now >= deadline {
        Verification::Timeout
    } else if now >= next_poll {
        Verification::Poll
    } else {
        Verification::Wait
    }
}

// The tap owns only the currently valid input. One main-loop turn first
// disposes of any retired native state, then starts or advances its successor.
pub(super) struct DisplayService<'a> {
    ctx: &'a TapContext,
    registered: bool,
}

impl<'a> DisplayService<'a> {
    pub fn start(ctx: &'a TapContext) -> Self {
        let registered = unsafe { win_keys_prepare_badge() };
        if !registered {
            eprintln!("display change notifications unavailable");
        }
        Self { ctx, registered }
    }

    pub fn starting(&self) -> bool {
        self.ctx
            .shortcuts
            .borrow()
            .selection
            .active
            .as_ref()
            .is_some_and(|s| s.runtime.is_none())
    }

    pub fn timeout(&self, idle: Duration) -> f64 {
        let input = self.ctx.shortcuts.borrow();
        let selection = &input.selection;
        match &selection.active {
            _ if selection.closing.is_some() => 0.0,
            Some(s) if s.runtime.is_none() => 0.0,
            Some(_) => 0.01,
            None => idle.as_secs_f64(),
        }
    }

    // No new native session may start while a previous one still owns
    // resources. Drop the input borrow before closing AppKit objects.
    fn retire(ctx: &TapContext) {
        let (closing, cancelled) = {
            let mut input = ctx.shortcuts.borrow_mut();
            input.selection.cancel_stale(generation());
            (
                input.selection.closing.take(),
                std::mem::take(&mut input.selection.cancelled),
            )
        };
        if let Some(runtime) = closing {
            runtime.finish(!cancelled);
        }
    }

    pub fn tick(&self) -> Result<(), &'static str> {
        let ctx = self.ctx;
        Self::retire(ctx);

        // AppKit may re-enter the run loop. Neither a RefCell borrow nor
        // a pointer into the selection crosses a platform call.
        let (id, target, stored) = {
            let mut input = ctx.shortcuts.borrow_mut();
            let Some(s) = input.selection.active.as_mut() else {
                return Ok(());
            };
            (s.id, s.target, s.runtime.take())
        };
        let mut runtime = match stored {
            Some(r) => r,
            None => {
                let Some(r) = Runtime::begin(ctx, id, target) else {
                    ctx.shortcuts.borrow_mut().selection.cancel(id);
                    return Ok(());
                };
                r
            }
        };
        runtime.advance(ctx)?;
        let restore = {
            let mut input = ctx.shortcuts.borrow_mut();
            let selection = &mut input.selection;
            if let Some(s) = selection.active.as_mut().filter(|s| s.id == id) {
                s.runtime = Some(runtime);
                return Ok(());
            }
            !selection.cancelled
        };
        runtime.finish(restore);
        Ok(())
    }
}

impl Drop for DisplayService<'_> {
    fn drop(&mut self) {
        // A disabled tap or an error must not restore focus or post input.
        let closing = {
            let mut input = self.ctx.shortcuts.borrow_mut();
            input.selection.invalidate();
            input.selection.closing.take()
        };
        drop(closing);
        unsafe { win_keys_stop_badge(self.registered) };
    }
}

// Main-thread-only unique owner of a retained WKDisplaySession. No native
// work escapes an FFI call. Destruction never requests a warp or activation.
struct Native(NonNull<c_void>);

impl Native {
    fn new(generation: u64) -> Option<Self> {
        NonNull::new(unsafe { win_keys_session_create(generation) }).map(Self)
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        unsafe {
            win_keys_close_badge(self.0.as_ptr());
            win_keys_session_destroy(self.0.as_ptr());
        }
    }
}

pub(super) struct Runtime {
    native: Native,
    id: u64,
    generation: u64,
    ready: Option<Instant>,
    last_sent: Option<Instant>,
    settling: Settling,
    focus: FocusPhase,
    handoff_requested: bool,
}

impl Runtime {
    fn raw(&self) -> Ref {
        self.native.0.as_ptr()
    }

    fn begin(ctx: &TapContext, id: u64, target: Target) -> Option<Self> {
        if target.generation != generation() || unsafe { super::IsSecureEventInputEnabled() } != 0 {
            return None;
        }
        let native = Native::new(target.generation)?;
        let raw = native.0.as_ptr();
        let mode = unsafe { win_keys_select_display(raw, target.id, target.bounds) };
        if mode == 0 {
            return None;
        }
        let runtime = Self {
            native,
            id,
            generation: target.generation,
            ready: (mode == 2).then(|| Instant::now() + POSITION_DELAY),
            last_sent: None,
            settling: Settling::default(),
            focus: FocusPhase::Idle,
            handoff_requested: false,
        };
        if !runtime.live(ctx) || !unsafe { win_keys_open_badge(raw, target.index as u32 + 1) } {
            let restore = !ctx.shortcuts.borrow().selection.cancelled;
            runtime.finish(restore);
            return None;
        }
        Some(runtime)
    }

    fn live(&self, ctx: &TapContext) -> bool {
        ctx.shortcuts.borrow().selection.owns(self.id)
            && self.generation == generation()
            && unsafe { super::IsSecureEventInputEnabled() } == 0
    }

    fn finish(self, restore: bool) {
        if restore
            && self.generation == generation()
            && !self.handoff_requested
            && unsafe { super::IsSecureEventInputEnabled() } == 0
        {
            unsafe {
                win_keys_close_badge(self.raw());
                win_keys_end_step(self.raw(), self.last_sent.is_some());
            }
        }
        // Native::drop releases AX references even on cancellation or failure.
    }

    fn focus_result(&mut self, ctx: &TapContext, success: bool) {
        unsafe { win_keys_cancel_focus(self.raw()) };
        ctx.shortcuts
            .borrow_mut()
            .selection
            .finish_focus(self.id, success);
        self.focus = FocusPhase::Idle;
        if !success {
            eprintln!("space focus not completed; retry while still holding the shortcut");
        }
    }

    fn handle_request(&mut self, ctx: &TapContext, status: i32, epoch: u64) {
        // Once a native activation was accepted, never fight it on release.
        self.handoff_requested |= matches!(status, 1 | 2);
        if status == 2 {
            let now = Instant::now();
            self.focus = FocusPhase::Verifying {
                deadline: now + VERIFY_TIMEOUT,
                next_poll: now + VERIFY_INTERVAL,
                epoch,
            };
        } else {
            self.focus_result(ctx, status == 1);
        }
    }

    fn advance_focus(&mut self, ctx: &TapContext) {
        let now = Instant::now();
        let input_epoch = ctx.shortcuts.borrow().selection.input_epoch;
        match self.focus {
            FocusPhase::Idle => {}
            FocusPhase::Settling { requested, epoch } => {
                if epoch != input_epoch {
                    ctx.shortcuts.borrow_mut().selection.cancel(self.id);
                    return;
                }
                let space = unsafe { win_keys_destination_space(self.raw()) };
                let sent = self.last_sent.expect("settling follows a posted arrow");
                if let Some(space) = self.settling.poll(sent, requested, now, space) {
                    if space == 0 {
                        self.focus_result(ctx, false);
                    } else if self.live(ctx)
                        && ctx.shortcuts.borrow().selection.input_epoch == epoch
                    {
                        let status = unsafe { win_keys_focus_destination(self.raw(), space) };
                        self.handle_request(ctx, status, epoch);
                    }
                }
            }
            FocusPhase::Verifying {
                deadline,
                next_poll,
                epoch,
            } => {
                match verification_action(
                    deadline,
                    next_poll,
                    now,
                    self.live(ctx),
                    input_epoch == epoch,
                ) {
                    Verification::Cancel => ctx.shortcuts.borrow_mut().selection.cancel(self.id),
                    Verification::Timeout => self.focus_result(ctx, false),
                    Verification::Wait => {}
                    Verification::Poll => match unsafe { win_keys_poll_focus(self.raw()) } {
                        2 => {
                            self.focus = FocusPhase::Verifying {
                                deadline,
                                next_poll: Instant::now() + VERIFY_INTERVAL,
                                epoch,
                            }
                        }
                        status => self.focus_result(ctx, status == 1),
                    },
                }
            }
        }
    }

    fn advance(&mut self, ctx: &TapContext) -> Result<(), &'static str> {
        if !self.live(ctx) {
            ctx.shortcuts.borrow_mut().selection.cancel(self.id);
            return Ok(());
        }
        let ready = self.ready.is_none_or(|at| Instant::now() >= at);
        if ready && !unsafe { win_keys_step_safe(self.raw()) } {
            ctx.shortcuts.borrow_mut().selection.cancel(self.id);
            return Ok(());
        }
        if self.focus != FocusPhase::Idle {
            self.advance_focus(ctx);
        } else if ready {
            while self.live(ctx) {
                let step = ctx
                    .shortcuts
                    .borrow_mut()
                    .selection
                    .active
                    .as_mut()
                    .filter(|s| s.id == self.id)
                    .and_then(|s| s.steps.pop_front());
                match step {
                    None => break,
                    Some(Step::Focus(epoch)) => {
                        if ctx.shortcuts.borrow().selection.input_epoch != epoch {
                            ctx.shortcuts.borrow_mut().selection.cancel(self.id);
                        } else if self.last_sent.is_some() {
                            self.settling = Settling::default();
                            self.focus = FocusPhase::Settling {
                                requested: Instant::now(),
                                epoch,
                            };
                        } else {
                            let status = unsafe { win_keys_focus_current_destination(self.raw()) };
                            self.handle_request(ctx, status, epoch);
                        }
                        break;
                    }
                    Some(Step::Arrow(key)) => {
                        let events = chord(key)?;
                        unsafe { win_keys_badge_will_switch(self.raw(), key == 124) };
                        if !self.live(ctx) {
                            break;
                        }
                        // Once begun always finish the complete modifier/key pair.
                        for event in &events {
                            unsafe { CGEventPost(HID, event.raw()) };
                        }
                        self.last_sent = Some(Instant::now());
                    }
                }
            }
        }
        // Read the layout only when due, after servicing ready commands.
        if !self.live(ctx) || !unsafe { win_keys_refresh_badge(self.raw()) } {
            ctx.shortcuts.borrow_mut().selection.cancel(self.id);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macos::{self, selection::Selection};
    use win_keys::hotkeys::{
        KeyEvent,
        Kind::{self, *},
    };

    fn input(s: &mut Selection, keycode: u16, kind: Kind, left: bool) {
        s.filter_with(
            KeyEvent {
                keycode,
                kind,
                flags: if left { 1 << 19 | 0x20 } else { 0 },
                synthetic: false,
            },
            macos::monitors::fixture,
        );
    }
    fn selected() -> Selection {
        let mut s = Selection::default();
        input(&mut s, 58, FlagsChanged, true);
        input(&mut s, 18, Down, true);
        s
    }
    fn tap(s: &mut Selection, key: u16) {
        input(s, key, Down, true);
        input(s, key, Repeat, true);
        input(s, key, Up, true);
    }

    #[test]
    fn either_release_revokes_queued_arrows_and_focus() {
        for option_first in [false, true] {
            let mut s = selected();
            let id = s.active.as_ref().unwrap().id;
            tap(&mut s, 124);
            tap(&mut s, 34);
            assert_eq!(s.active.as_ref().unwrap().steps.len(), 2);
            if option_first {
                input(&mut s, 58, FlagsChanged, false)
            } else {
                input(&mut s, 18, Up, true)
            }
            assert!(!s.owns(id));
            assert!(s.active.is_none() && s.closing.is_none());
        }
    }

    #[test]
    fn retire_native_state_before_reselecting_during_positioning_or_focus() {
        let ctx = TapContext::new(macos::State::Shortcuts);
        let now = Instant::now();
        for phase in [
            FocusPhase::Idle,
            FocusPhase::Settling {
                requested: now,
                epoch: 0,
            },
            FocusPhase::Verifying {
                deadline: now + VERIFY_TIMEOUT,
                next_poll: now,
                epoch: 0,
            },
        ] {
            for option_first in [false, true] {
                let old = {
                    let mut input_state = ctx.shortcuts.borrow_mut();
                    let s = &mut input_state.selection;
                    *s = selected();
                    tap(s, 124);
                    tap(s, 34);
                    let first = s.active.as_mut().unwrap();
                    let id = first.id;
                    // Create a real retained handle without a display, cursor
                    // move, window, or event tap. No system input can be sent.
                    if phase != FocusPhase::Idle {
                        first.steps.clear();
                    }
                    first.runtime = Some(Runtime {
                        native: Native::new(generation()).unwrap(),
                        id,
                        generation: generation(),
                        ready: (phase == FocusPhase::Idle).then_some(now + POSITION_DELAY),
                        last_sent: (phase != FocusPhase::Idle).then_some(now),
                        settling: Settling::default(),
                        focus: phase,
                        handoff_requested: matches!(phase, FocusPhase::Verifying { .. }),
                    });
                    if option_first {
                        input(s, 58, FlagsChanged, false);
                        input(s, 18, Up, false);
                        input(s, 58, FlagsChanged, true);
                    } else {
                        input(s, 18, Up, true);
                    }
                    assert!(s.active.is_none());
                    assert_eq!(s.closing.as_ref().unwrap().id, id);
                    input(s, 18, Down, true);
                    tap(s, 123);
                    id
                };
                DisplayService::retire(&ctx);
                DisplayService::retire(&ctx);
                let mut input_state = ctx.shortcuts.borrow_mut();
                let s = &mut input_state.selection;
                s.cancel(old);
                s.finish_focus(old, true);
                assert!(s.closing.is_none() && !s.cancelled);
                let next = s.active.as_ref().unwrap();
                assert!(next.runtime.is_none());
                assert_ne!(next.id, old);
                assert_eq!(next.steps, [Step::Arrow(123)]);
            }
        }
    }

    #[test]
    fn reselect_has_its_own_queue_and_rejects_old_cancellation() {
        let mut s = selected();
        for _ in 0..10 {
            tap(&mut s, 124)
        }
        tap(&mut s, 34);
        tap(&mut s, 34);
        let a = s.active.as_ref().unwrap();
        assert_eq!(a.steps.len(), 9);
        assert_eq!(a.steps.back(), Some(&Step::Focus(0)));
        let old = a.id;
        input(&mut s, 18, Up, true);
        input(&mut s, 19, Down, true);
        tap(&mut s, 123);
        s.cancel(old);
        s.finish_focus(old, true);
        let b = s.active.as_ref().unwrap();
        assert_ne!(b.id, old);
        assert_eq!(b.target.index, 1);
        assert_eq!(b.steps, [Step::Arrow(123)]);
    }
    #[test]
    fn ordered_arrows_and_final_i_are_owned_by_one_press() {
        let mut s = selected();
        for key in [38, 37, 124, 123, 34, 124] {
            tap(&mut s, key);
        }
        assert_eq!(
            s.active.as_ref().unwrap().steps,
            [
                Step::Arrow(123),
                Step::Arrow(124),
                Step::Arrow(124),
                Step::Arrow(123),
                Step::Focus(0)
            ]
        );
    }
    #[test]
    fn direct_i_can_retry_without_a_direction() {
        let mut s = selected();
        for success in [false, true] {
            tap(&mut s, 34);
            let a = s.active.as_mut().unwrap();
            assert_eq!(a.steps.pop_front(), Some(Step::Focus(0)));
            let id = a.id;
            s.finish_focus(id, success);
            assert_eq!(s.owns(id), !success);
        }
    }
    #[test]
    fn repeated_focus_never_accumulates_across_presses() {
        let mut s = selected();
        for _ in 0..200 {
            tap(&mut s, 34);
            assert_eq!(s.active.as_ref().unwrap().steps.len(), 1);
            input(&mut s, 18, Up, true);
            assert!(s.active.is_none());
            input(&mut s, 18, Down, true);
        }
    }
    #[test]
    fn topology_and_input_loss_discard_work() {
        for cancel in [Selection::invalidate, Selection::reset] {
            let mut s = selected();
            tap(&mut s, 124);
            cancel(&mut s);
            assert!(s.cancelled && s.active.is_none());
        }
    }
    #[test]
    fn deferred_focus_requires_stability_and_has_a_bounded_fallback() {
        let t = Instant::now();
        let mut wait = Settling::default();
        let mut sample = |ms, id| wait.poll(t, t, t + Duration::from_millis(ms), id);
        assert_eq!(sample(399, 20), None);
        assert_eq!(sample(400, 20), None);
        assert_eq!(sample(500, 21), None);
        assert_eq!(sample(619, 21), None);
        assert_eq!(sample(620, 21), Some(21));
        let mut wait = Settling::default();
        assert_eq!(wait.poll(t, t, t + FOCUS_TIMEOUT, 0), Some(0));
    }
    #[test]
    fn delayed_i_has_a_fresh_deadline_after_the_direction_animation() {
        let sent = Instant::now();
        for delay in [1500, 5000, 15_000] {
            let requested = sent + Duration::from_millis(delay);
            let mut wait = Settling::default();
            assert_eq!(wait.poll(sent, requested, requested, 27), None);
            assert_eq!(
                wait.poll(sent, requested, requested + Duration::from_millis(119), 27),
                None
            );
            assert_eq!(
                wait.poll(sent, requested, requested + Duration::from_millis(120), 27),
                Some(27)
            );
        }
        let requested = sent + Duration::from_secs(5);
        let mut wait = Settling::default();
        assert_eq!(wait.poll(sent, requested, requested, 0), None);
        assert_eq!(
            wait.poll(sent, requested, requested + FOCUS_TIMEOUT, 0),
            Some(0)
        );
    }
    #[test]
    fn confirmation_waits_polls_once_per_interval_and_expires() {
        let now = Instant::now();
        let deadline = now + VERIFY_TIMEOUT;
        let next_poll = now + VERIFY_INTERVAL;
        assert_eq!(
            verification_action(deadline, next_poll, now, true, true),
            Verification::Wait
        );
        assert_eq!(
            verification_action(deadline, next_poll, next_poll, true, true),
            Verification::Poll
        );
        assert_eq!(
            verification_action(deadline, next_poll, deadline, true, true),
            Verification::Timeout
        );
    }
    #[test]
    fn new_input_or_selection_cancels_pending_confirmation() {
        let now = Instant::now();
        assert_eq!(
            verification_action(now + VERIFY_TIMEOUT, now, now, false, true),
            Verification::Cancel
        );
        assert_eq!(
            verification_action(now + VERIFY_TIMEOUT, now, now, true, false),
            Verification::Cancel
        );
    }
    #[test]
    fn tagged_control_arrows_are_balanced_without_posting() {
        unsafe extern "C" {
            fn CGEventGetType(event: Ref) -> u32;
        }
        for key in [123, 124] {
            let edges = [
                (12, 59, CONTROL),
                (10, key, ARROW_FLAGS),
                (11, key, ARROW_FLAGS),
                (12, 59, 0),
            ];
            for (event, (kind, code, flags)) in chord(key).unwrap().iter().zip(edges) {
                unsafe {
                    assert_eq!(CGEventGetType(event.raw()), kind);
                    assert_eq!(macos::CGEventGetFlags(event.raw()), flags);
                    assert_eq!(
                        macos::CGEventGetIntegerValueField(event.raw(), macos::KEYCODE),
                        i64::from(code)
                    );
                    assert_eq!(
                        macos::CGEventGetIntegerValueField(event.raw(), macos::USER_DATA),
                        TAG
                    );
                }
            }
        }
    }
}
