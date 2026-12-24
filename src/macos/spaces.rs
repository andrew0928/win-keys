//! Nonblocking, main-loop-only Control-arrow sequences. No waits inside the tap.
use super::{
    CGEventPost, HID, Owned, Session,
    monitors::{Bounds, Screens, Target, generation},
    selection::{Selection, Step},
    tagged_event,
};
use std::time::{Duration, Instant};

pub(super) const TAG: i64 = 0x574b_504f;
const CONTROL: u64 = 1 << 18;
const ARROW_FLAGS: u64 = CONTROL | (1 << 21) | (1 << 23);

unsafe extern "C" {
    fn win_keys_select_display(display: u32, bounds: Bounds) -> i32;
    fn win_keys_step_safe() -> bool;
    fn win_keys_destination_space() -> u64;
    fn win_keys_focus_destination(space: u64) -> i32;
    fn win_keys_focus_current_destination() -> i32;
    fn win_keys_poll_focus() -> i32;
    fn win_keys_cancel_focus();
    fn win_keys_end_step(cursor: bool, focus: bool, follow: bool);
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

#[derive(Debug, PartialEq)]
enum Action {
    Begin(u64, Target),
    Send(Step),
    End,
    Idle,
}

fn next(current: Option<u64>, selection: &Selection, ready: bool) -> Action {
    let step = selection.steps.front();
    if let Some(id) = current {
        if let Some(first) = step.filter(|s| s.press == id) {
            return if ready {
                Action::Send(*first)
            } else {
                Action::Idle
            };
        }
        if selection.selected.is_none() || id != selection.press {
            return if ready { Action::End } else { Action::Idle };
        }
    } else if let Some(first) = step {
        return Action::Begin(first.press, first.target);
    } else if let Some(target) = selection.selected {
        return Action::Begin(selection.press, target);
    }
    Action::Idle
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

#[derive(Default)]
pub(super) struct Switcher {
    current: Option<(u64, u64)>,
    ready: Option<Instant>,
    sent: bool,
    last_sent: Option<Instant>,
    settling: Settling,
    focus: FocusPhase,
    // After a native handoff request, don't fight it by reactivating the old
    // application, even if confirmation times out.
    handoff_requested: bool,
}

impl Switcher {
    pub fn active(&self) -> bool {
        self.current.is_some()
    }

    fn finish(&mut self, restore: bool, keep_destination: bool) {
        if self.current.take().is_some() {
            unsafe {
                win_keys_end_step(
                    restore,
                    restore && self.sent && !keep_destination,
                    keep_destination,
                )
            };
        }
        self.ready = None;
        self.sent = false;
        self.last_sent = None;
        self.settling = Settling::default();
        self.focus = FocusPhase::Idle;
        self.handoff_requested = false;
    }

    fn abort(&mut self, session: &Session, screens: &mut Screens) {
        screens.hide();
        self.finish(false, false);
        let mut state = session.shortcuts.borrow_mut();
        state.selection.selected = None;
        state.selection.steps.clear();
    }

    fn focus_result(&mut self, session: &Session, screens: &mut Screens, success: bool) {
        unsafe { win_keys_cancel_focus() };
        if let Some((press, _)) = self.current {
            session
                .shortcuts
                .borrow_mut()
                .selection
                .finish_focus(press, success);
        }
        self.focus = FocusPhase::Idle;
        if success {
            eprintln!("space focus complete; selection closed");
            self.finish(true, true);
            screens.update(session);
        } else {
            eprintln!("space focus not completed; selection retained");
        }
    }

    fn handle_request(
        &mut self,
        session: &Session,
        screens: &mut Screens,
        status: i32,
        epoch: u64,
    ) {
        match status {
            1 => {
                self.handoff_requested = true;
                self.focus_result(session, screens, true);
            }
            2 => {
                self.handoff_requested = true;
                let now = Instant::now();
                self.focus = FocusPhase::Verifying {
                    deadline: now + VERIFY_TIMEOUT,
                    next_poll: now + VERIFY_INTERVAL,
                    epoch,
                };
            }
            _ => self.focus_result(session, screens, false),
        }
    }

    fn advance_focus(&mut self, session: &Session, screens: &mut Screens) -> bool {
        let (press, epoch) = {
            let state = session.shortcuts.borrow();
            (state.selection.press, state.selection.input_epoch)
        };
        let same_gesture = self.current.is_some_and(|(current, _)| current == press);
        let now = Instant::now();
        match self.focus {
            FocusPhase::Idle => return false,
            FocusPhase::Settling {
                requested,
                epoch: expected,
            } => {
                if !same_gesture || epoch != expected {
                    eprintln!("space deferred focus cancelled: newer input");
                    if same_gesture {
                        self.abort(session, screens);
                    } else {
                        self.finish(false, false);
                    }
                    return true;
                }
                let space = unsafe { win_keys_destination_space() };
                if let Some(space) =
                    self.settling
                        .poll(self.last_sent.unwrap(), requested, now, space)
                {
                    if space == 0 {
                        eprintln!("space deferred focus skipped: target Space not stable");
                        self.focus_result(session, screens, false);
                    } else {
                        let status = unsafe { win_keys_focus_destination(space) };
                        self.handle_request(session, screens, status, expected);
                    }
                }
            }
            FocusPhase::Verifying {
                deadline,
                next_poll,
                epoch: expected,
            } => {
                match verification_action(deadline, next_poll, now, same_gesture, epoch == expected)
                {
                    Verification::Cancel => {
                        eprintln!("space focus verification cancelled: newer input");
                        if same_gesture {
                            self.abort(session, screens);
                        } else {
                            self.finish(false, false);
                        }
                    }
                    Verification::Timeout => {
                        eprintln!("space focus verification timed out");
                        self.focus_result(session, screens, false);
                    }
                    Verification::Wait => {}
                    Verification::Poll => match unsafe { win_keys_poll_focus() } {
                        1 => self.focus_result(session, screens, true),
                        2 => {
                            self.focus = FocusPhase::Verifying {
                                deadline,
                                next_poll: Instant::now() + VERIFY_INTERVAL,
                                epoch: expected,
                            };
                        }
                        _ => self.focus_result(session, screens, false),
                    },
                }
            }
        }
        true
    }

    pub fn tick(&mut self, session: &Session, screens: &mut Screens) -> Result<(), &'static str> {
        if std::mem::take(&mut session.shortcuts.borrow_mut().selection.cancelled) {
            self.finish(false, false);
        }
        loop {
            if self.current.is_some_and(|(_, g)| g != generation()) {
                self.finish(false, false);
                screens.update(session);
                break;
            }
            let ready = self.ready.is_none_or(|at| Instant::now() >= at);
            // A cursor warp is asynchronous: check after the positioning interval.
            if self.active() && ready && !unsafe { win_keys_step_safe() } {
                eprintln!("space selection cancelled: pointer or display changed");
                self.abort(session, screens);
                break;
            }
            if self.advance_focus(session, screens) {
                break;
            }
            let action = next(
                self.current.map(|(press, _)| press),
                &session.shortcuts.borrow().selection,
                ready,
            );
            match action {
                Action::Idle => break,
                Action::End => {
                    self.finish(true, self.handoff_requested);
                    break;
                }
                Action::Begin(press, display) => {
                    if display.generation != generation() {
                        self.abort(session, screens);
                        break;
                    }
                    let mode = unsafe { win_keys_select_display(display.id, display.bounds) };
                    if mode == 0 {
                        self.abort(session, screens);
                        break;
                    }
                    self.current = Some((press, display.generation));
                    if mode == 2 {
                        self.ready = Some(Instant::now() + POSITION_DELAY);
                    }
                }
                Action::Send(step) => {
                    if step.target.generation != generation()
                        || unsafe { super::IsSecureEventInputEnabled() } != 0
                    {
                        self.abort(session, screens);
                        break;
                    }
                    if step.key == 34 {
                        session.shortcuts.borrow_mut().selection.steps.pop_front();
                        let (epoch, press) = {
                            let state = session.shortcuts.borrow();
                            (state.selection.input_epoch, state.selection.press)
                        };
                        if epoch != step.input_epoch || press != step.press {
                            eprintln!("space focus skipped: newer input or gesture");
                            if press == step.press {
                                self.abort(session, screens);
                            } else {
                                self.finish(false, false);
                            }
                            break;
                        }
                        if self.sent {
                            self.settling = Settling::default();
                            self.focus = FocusPhase::Settling {
                                requested: Instant::now(),
                                epoch: step.input_epoch,
                            };
                        } else {
                            let status = unsafe { win_keys_focus_current_destination() };
                            self.handle_request(session, screens, status, step.input_epoch);
                        }
                        break;
                    }
                    // Allocate the entire chord before posting, without waits.
                    let events = chord(step.key)?;
                    if step.target.generation != generation()
                        || unsafe { super::IsSecureEventInputEnabled() } != 0
                    {
                        self.abort(session, screens);
                        break;
                    }
                    session.shortcuts.borrow_mut().selection.steps.pop_front();
                    screens.will_switch(step);
                    for event in &events {
                        unsafe { CGEventPost(HID, event.raw()) };
                    }
                    self.sent = true;
                    self.last_sent = Some(Instant::now());
                    self.settling = Settling::default();
                }
            }
        }
        Ok(())
    }
}

impl Drop for Switcher {
    fn drop(&mut self) {
        self.finish(false, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macos::{self, Ref};
    use win_keys::hotkeys::{
        KeyEvent,
        Kind::{self, *},
    };

    fn key(s: &mut Selection, code: u16, kind: Kind) {
        s.filter_with(
            KeyEvent {
                keycode: code,
                kind,
                flags: if code == 58 && s.selected.is_some() {
                    0
                } else {
                    1 << 19
                },
                synthetic: false,
            },
            macos::monitors::fixture,
        );
    }

    fn selected() -> Selection {
        let mut s = Selection::default();
        key(&mut s, 58, FlagsChanged);
        key(&mut s, 18, Down);
        s
    }

    #[test]
    fn preview_starts_before_arrows_and_ends_without_waiting() {
        let mut s = selected();
        assert_eq!(
            next(None, &s, false),
            Action::Begin(1, macos::monitors::fixture(0).unwrap())
        );
        assert_eq!(next(Some(1), &s, false), Action::Idle);
        key(&mut s, 18, Up);
        assert_eq!(next(Some(1), &s, false), Action::Idle);
        assert_eq!(next(Some(1), &s, true), Action::End);
        assert_eq!(next(None, &s, true), Action::Idle);
    }

    #[test]
    fn no_direction_or_release_delay_after_positioning() {
        for release in [58, 18] {
            let mut s = selected();
            for code in [124, 124, 123, 123] {
                key(&mut s, code, Down);
                key(&mut s, code, Repeat);
                key(&mut s, code, Up);
            }
            key(
                &mut s,
                release,
                if release == 58 { FlagsChanged } else { Up },
            );
            assert_eq!(next(Some(1), &s, false), Action::Idle);
            for code in [124, 124, 123, 123] {
                let Action::Send(step) = next(Some(1), &s, true) else {
                    panic!()
                };
                assert_eq!(step.key, code);
                s.steps.pop_front();
            }
            assert_eq!(next(Some(1), &s, true), Action::End);
        }
    }

    #[test]
    fn reselect_ends_previous_excursion_before_warp() {
        let mut s = selected();
        key(&mut s, 18, Up);
        key(&mut s, 19, Down);
        assert_eq!(next(Some(1), &s, true), Action::End);
        assert_eq!(
            next(None, &s, true),
            Action::Begin(2, macos::monitors::fixture(1).unwrap())
        );
    }
    #[test]
    fn i_is_queued_after_direction_even_before_native_positioning() {
        let mut s = selected();
        key(&mut s, 38, Down);
        key(&mut s, 34, Down);
        assert_eq!(
            next(None, &s, false),
            Action::Begin(1, macos::monitors::fixture(0).unwrap())
        );
        assert_eq!(next(Some(1), &s, false), Action::Idle);
        let Action::Send(direction) = next(Some(1), &s, true) else {
            panic!()
        };
        assert_eq!(direction.key, 123);
        s.steps.pop_front();
        let Action::Send(focus) = next(Some(1), &s, true) else {
            panic!()
        };
        assert_eq!(focus.key, 34);
        s.steps.pop_front();
        assert_eq!(next(Some(1), &s, true), Action::Idle);
        s.finish_focus(1, true);
        assert_eq!(next(Some(1), &s, true), Action::End);
        key(&mut s, 124, Down);
        assert!(s.steps.is_empty());
        key(&mut s, 18, Up);
        assert_eq!(next(None, &s, true), Action::Idle);
    }
    #[test]
    fn direct_i_waits_for_position_without_sending_direction() {
        let mut s = selected();
        key(&mut s, 34, Down);
        assert_eq!(
            next(None, &s, false),
            Action::Begin(1, macos::monitors::fixture(0).unwrap())
        );
        assert_eq!(next(Some(1), &s, false), Action::Idle);
        let Action::Send(focus) = next(Some(1), &s, true) else {
            panic!()
        };
        assert_eq!(focus.key, 34);
        assert_eq!(s.steps.len(), 1);
    }
    #[test]
    fn topology_and_input_loss_discard_work() {
        for cancel in [Selection::invalidate, Selection::reset] {
            let mut s = selected();
            key(&mut s, 124, Down);
            cancel(&mut s);
            assert!(s.cancelled);
            assert_eq!(s.selected, None);
            assert!(s.steps.is_empty());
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
