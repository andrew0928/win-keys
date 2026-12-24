//! Only physical presses that we claimed may consume repeats and releases.
use super::{monitors::Target, spaces::Runtime};
use std::collections::VecDeque;
use win_keys::hotkeys::{KeyEvent, Kind};

const DIGITS: [u16; 9] = [18, 19, 20, 21, 23, 22, 26, 28, 25];
const TOP_ROW_ZERO: u16 = 29;
const LEFT_OPTION: u16 = 58;
const OPTION: u64 = 1 << 19;
const LEFT: u64 = 0x20;
const RIGHT: u64 = 0x40;
const SHIFT: u64 = 1 << 17;
const EXTRA: u64 = SHIFT | (1 << 18) | (1 << 20) | RIGHT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Arrow(u16),
    Focus(u64),
}

// One accepted physical press. Nothing in this queue can target a second
// display. The main loop temporarily takes runtime during AppKit calls.
pub(super) struct DisplaySession {
    pub id: u64,
    pub target: Target,
    pub steps: VecDeque<Step>,
    pub runtime: Option<Runtime>,
}

#[derive(Default)]
pub(super) struct Selection {
    pub active: Option<DisplaySession>,
    // At most one session has reached AppKit since the last main-loop turn.
    // The tap revokes it immediately, but never calls AppKit or AX itself.
    pub closing: Option<Runtime>,
    pub cancelled: bool,
    press: u64,
    pub input_epoch: u64,
    left: bool,
    display_attempted: bool,
    captured: u32,
    // Only the initiating digit can prolong the terminal input guard.
    chord_key: Option<u16>,
    // Input pairing only. Also guards the held digit after successful I.
    terminal_chord: bool,
}

impl Selection {
    pub fn reset(&mut self) {
        self.invalidate();
        self.left = false;
        self.display_attempted = false;
        self.captured = 0;
        self.chord_key = None;
        self.terminal_chord = false;
        self.input_epoch = self.input_epoch.wrapping_add(1);
    }

    fn release(&mut self) {
        if let Some(runtime) = self.active.take().and_then(|s| s.runtime) {
            debug_assert!(self.closing.is_none());
            self.closing = Some(runtime);
        }
    }

    pub fn invalidate(&mut self) {
        self.release();
        self.cancelled = true;
    }

    pub fn owns(&self, id: u64) -> bool {
        self.active.as_ref().is_some_and(|s| s.id == id)
    }

    pub fn cancel(&mut self, id: u64) {
        if self.owns(id) {
            self.invalidate();
        }
    }

    pub fn finish_focus(&mut self, id: u64, success: bool) {
        if self.owns(id) {
            if success {
                self.release();
            } else {
                self.terminal_chord = false;
            }
        }
    }

    pub fn cancel_stale(&mut self, generation: u64) {
        if self
            .active
            .as_ref()
            .is_some_and(|s| s.target.generation != generation)
        {
            self.invalidate();
        }
    }

    pub fn filter_with(
        &mut self,
        key: KeyEvent,
        resolve: impl FnOnce(usize) -> Option<Target>,
    ) -> bool {
        let flags = key.flags;
        if key.kind == Kind::FlagsChanged {
            if key.keycode == LEFT_OPTION {
                self.left = flags & OPTION != 0 && (flags & RIGHT == 0 || flags & LEFT != 0);
                if !self.left {
                    self.display_attempted = false;
                    self.chord_key = None;
                    self.terminal_chord = false;
                    self.release();
                }
            }
            return false;
        }
        let index = match key.keycode {
            TOP_ROW_ZERO => {
                // Guard L/I like an unavailable display, but never claim 0 or resolve it.
                if key.kind == Kind::Down && self.left && flags & (OPTION | EXTRA) == OPTION {
                    self.display_attempted = true;
                }
                return false;
            }
            123 => 9,
            124 => 10,
            38 => 11, // J
            37 => 12, // L (only when a monitor is selected)
            34 => 13, // I: focus the selected display
            14 => 14, // E (only consumed while finishing)
            0 => 15,  // A
            1 => 16,  // S
            code => match DIGITS.iter().position(|&k| k == code) {
                Some(i) => i,
                None => return false,
            },
        };
        let bit = 1 << index;
        if self.captured & bit != 0 {
            if key.kind == Kind::Repeat {
                return true;
            }
            self.captured &= !bit;
            if self
                .active
                .as_ref()
                .is_some_and(|s| s.target.index == index)
            {
                if key.kind == Kind::Down {
                    // A new physical down (not autorepeat) proves we missed the up.
                    self.invalidate();
                } else {
                    self.release();
                }
            }
            if self.chord_key == Some(key.keycode) {
                self.chord_key = None;
                self.terminal_chord = false;
            }
            if key.kind == Kind::Up {
                return true;
            }
        }
        if key.kind != Kind::Down || !self.left || flags & (OPTION | (EXTRA & !RIGHT)) != OPTION {
            return false;
        }
        // Both Option keys are still a bare Option chord to Hotkeys.
        // While left Option owns display mode, prevent only L/I fallback.
        if flags & RIGHT != 0 {
            if self.display_attempted && matches!(index, 12 | 13) {
                self.captured |= bit;
                return true;
            }
            return false;
        }
        // I is the terminal action. Ignore further shortcut presses while
        // the selected digit is held, including while animation settles.
        if self.terminal_chord {
            self.captured |= bit;
            return true;
        }
        if index >= 14 {
            return false;
        }
        if index >= 9 {
            let Some(active) = self.active.as_mut() else {
                // Keep L/I in display mode until left Option-up, even if the
                // digit was invalid, released, or focus already completed.
                if self.chord_key.is_some() || (self.display_attempted && matches!(index, 12 | 13))
                {
                    self.captured |= bit;
                    return true;
                }
                return false;
            };
            // The terminal chord blocks any additional presses until
            // focus fails or the digit is released. Reserve one slot for I.
            if key.keycode == 34 {
                self.terminal_chord = true;
                active.steps.push_back(Step::Focus(self.input_epoch));
            } else if active.steps.len() < 8 {
                let arrow = if matches!(key.keycode, 123 | 38) {
                    123
                } else {
                    124
                };
                active.steps.push_back(Step::Arrow(arrow));
            }
            self.captured |= bit;
            return true;
        }
        self.display_attempted = true;
        if self.active.is_some() {
            return false;
        }
        let Some(target) = resolve(index) else {
            return false;
        };
        self.press = self.press.wrapping_add(1);
        self.chord_key = Some(key.keycode);
        self.active = Some(DisplaySession {
            id: self.press,
            target,
            steps: VecDeque::new(),
            runtime: None,
        });
        self.terminal_chord = false;
        self.captured |= bit;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::*;
    fn event(keycode: u16, kind: Kind, flags: u64) -> KeyEvent {
        KeyEvent {
            keycode,
            kind,
            flags,
            synthetic: false,
        }
    }
    impl Selection {
        fn filter(&mut self, key: KeyEvent) -> bool {
            self.filter_with(key, crate::macos::monitors::fixture)
        }
    }
    fn held() -> Selection {
        let mut s = Selection::default();
        assert!(!s.filter(event(58, FlagsChanged, OPTION | LEFT)));
        s
    }
    #[test]
    fn another_held_digit_cannot_inherit_terminal_guard() {
        let mut s = held();
        assert!(s.filter(event(18, Down, OPTION)));
        assert!(s.filter(event(34, Down, OPTION)));
        assert!(s.filter(event(34, Up, OPTION)));
        assert!(s.filter(event(19, Down, OPTION)));
        s.finish_focus(s.press, true);
        assert!(s.filter(event(18, Up, OPTION)));
        assert!(!s.filter(event(14, Down, OPTION)));
        assert!(s.filter(event(37, Down, OPTION)));
        assert!(s.filter(event(19, Up, OPTION)));
        assert!(s.filter(event(19, Down, OPTION)));
        assert_eq!(s.active.as_ref().unwrap().target.index, 1);
    }
    #[test]
    fn option_first_leaves_only_the_matching_key_up_captured() {
        let mut s = held();
        assert!(s.filter(event(18, Down, OPTION)));
        assert!(s.filter(event(34, Down, OPTION)));
        assert!(s.filter(event(34, Up, OPTION)));
        s.filter(event(58, FlagsChanged, 0));
        s.filter(event(58, FlagsChanged, OPTION | LEFT));
        assert!(!s.filter(event(34, Down, OPTION)));
        assert!(s.filter(event(19, Down, OPTION)));
        assert!(s.filter(event(18, Up, OPTION)));
        assert_eq!(s.active.as_ref().unwrap().target.index, 1);
    }
    #[test]
    fn top_row_zero_passes_through_but_guards_l_and_i_while_held() {
        let mut s = held();
        for kind in [Down, Repeat] {
            assert!(!s.filter_with(event(29, kind, OPTION), |_| panic!("0 has no display")));
        }
        for code in [37, 34] {
            assert!(s.filter(event(code, Down, OPTION)));
            assert!(s.filter(event(code, Up, OPTION)));
        }
        assert!(s.active.is_none());
        assert!(!s.filter(event(29, Up, OPTION)));
        assert!(s.filter(event(18, Down, OPTION)));
        assert_eq!(s.active.as_ref().unwrap().target.index, 0);
    }
    #[test]
    fn both_release_orders_and_reselection() {
        for option_first in [false, true] {
            let mut s = held();
            assert!(s.filter(event(19, Down, OPTION)));
            assert!(s.filter(event(19, Repeat, OPTION)));
            assert_eq!(s.active.as_ref().map(|a| a.target.index), Some(1));
            assert!(!s.filter(event(18, Down, OPTION)));
            assert!(!s.filter(event(18, Up, OPTION)));
            if option_first {
                assert!(!s.filter(event(58, FlagsChanged, 0)));
                assert!(s.active.is_none());
            }
            assert!(s.filter(event(19, Up, 0)));
            assert!(s.active.is_none());
            assert_eq!(s.filter(event(18, Down, OPTION)), !option_first);
        }
    }
    #[test]
    fn invalid_modifiers_and_unselected_arrow_pass() {
        let mut s = held();
        for extra in [SHIFT, 1 << 18, 1 << 20, RIGHT] {
            assert!(!s.filter(event(18, Down, OPTION | extra)));
        }
        assert!(!s.filter(event(20, Down, OPTION)));
        assert!(!s.filter(event(123, Down, OPTION)));
        assert!(!s.filter(event(18, Repeat, OPTION)));
        assert!(s.active.is_none());
    }
    #[test]
    fn arrows_and_jl_are_equivalent_and_shift_passes() {
        let mut s = held();
        for code in [123, 124, 38, 37] {
            assert!(!s.filter(event(code, Down, OPTION)));
            assert!(!s.filter(event(code, Up, OPTION)));
        }
        assert!(!s.filter(event(18, Down, OPTION | SHIFT)));
        assert!(!s.filter(event(18, Up, OPTION | SHIFT)));
        assert!(s.filter(event(18, Down, OPTION)));
        for code in [123, 124, 38, 37, 34] {
            assert!(!s.filter(event(code, Down, OPTION | SHIFT)));
            assert!(!s.filter(event(code, Repeat, OPTION | SHIFT)));
            assert!(!s.filter(event(code, Up, OPTION | SHIFT)));
        }
        assert!(s.active.as_ref().unwrap().steps.is_empty());
        for (code, arrow) in [(123, 123), (124, 124), (38, 123), (37, 124)] {
            assert!(s.filter(event(code, Down, OPTION)));
            // Even if Shift is pressed mid-key, we still own its release.
            assert!(s.filter(event(code, Repeat, OPTION | SHIFT)));
            assert!(s.filter(event(code, Up, OPTION | SHIFT)));
            assert_eq!(
                s.active.as_mut().unwrap().steps.pop_front(),
                Some(Step::Arrow(arrow))
            );
        }
        assert!(!s.filter(event(34, Down, OPTION | SHIFT)));
        assert!(!s.filter(event(34, Up, OPTION | SHIFT)));
        assert!(s.filter(event(34, Down, OPTION)));
        assert_eq!(
            s.active.as_mut().unwrap().steps.pop_front(),
            Some(Step::Focus(0))
        );
        assert!(s.filter(event(34, Up, 0)));
        assert!(s.filter(event(18, Up, 0)));
        assert!(s.filter(event(37, Down, OPTION)));
    }
    #[test]
    fn i_works_without_direction_and_finishes_until_release() {
        let mut s = held();
        assert!(!s.filter(event(34, Down, OPTION)));
        assert!(s.filter(event(18, Down, OPTION)));
        assert!(s.filter(event(34, Down, OPTION)));
        assert_eq!(
            s.active.as_mut().unwrap().steps.pop_front(),
            Some(Step::Focus(0))
        );
        // No directions or unrelated global shortcuts while I is pending.
        for code in [38, 37, 123, 124, 14, 0, 1, 19] {
            assert!(s.filter(event(code, Down, OPTION)));
            assert!(s.filter(event(code, Up, OPTION)));
        }
        assert!(s.active.as_ref().unwrap().steps.is_empty());
        let press = s.press;
        s.finish_focus(press, true);
        assert!(s.active.is_none());
        assert!(s.filter(event(34, Repeat, OPTION)));
        assert!(s.filter(event(34, Up, OPTION)));
        assert!(s.filter(event(37, Down, OPTION)));
        assert!(s.filter(event(37, Up, OPTION)));
        assert!(s.active.is_none());
        assert!(s.filter(event(18, Up, OPTION)));
        assert!(s.filter(event(34, Down, OPTION)));
        assert!(s.filter(event(37, Down, OPTION)));
        assert!(s.filter(event(19, Down, OPTION)));
    }
    #[test]
    fn failed_focus_can_retry_and_old_completion_cannot_close_new_selection() {
        let mut s = held();
        assert!(s.filter(event(18, Down, OPTION)));
        assert!(s.filter(event(34, Down, OPTION)));
        let press = s.press;
        s.active.as_mut().unwrap().steps.clear();
        s.finish_focus(press, false);
        assert_eq!(s.active.as_ref().map(|a| a.target.index), Some(0));
        assert!(s.filter(event(34, Up, OPTION)));
        assert!(s.filter(event(34, Down, OPTION)));
        assert_eq!(
            s.active.as_mut().unwrap().steps.pop_front(),
            Some(Step::Focus(0))
        );
        assert!(s.filter(event(18, Up, OPTION)));
        assert!(s.filter(event(19, Down, OPTION)));
        s.finish_focus(press, true);
        assert_eq!(s.active.as_ref().map(|a| a.target.index), Some(1));
    }
    #[test]
    fn aborted_selection_cannot_trigger_standalone_i_or_l() {
        let mut s = held();
        assert!(s.filter(event(18, Down, OPTION)));
        s.invalidate();
        for code in [34, 37, 38, 123, 124] {
            assert!(s.filter(event(code, Down, OPTION)));
            assert!(s.filter(event(code, Up, OPTION)));
        }
        assert!(s.active.is_none());
        assert!(s.filter(event(18, Up, OPTION)));
        assert!(s.filter(event(34, Down, OPTION)));
        assert!(s.filter(event(37, Down, OPTION)));
    }
    #[test]
    fn layout_change_cancels_and_pairs_release() {
        let mut s = held();
        assert!(s.filter(event(19, Down, OPTION)));
        s.invalidate();

        assert!(s.active.is_none());
        assert!(s.filter(event(19, Up, OPTION)));
        assert!(!s.filter_with(event(19, Down, OPTION), |_| None));
        assert!(s.filter(event(18, Down, OPTION)));
        s.reset();
        assert!(s.active.is_none());
        assert!(!s.filter(event(18, Up, 0)));
    }

    #[test]
    fn only_a_fresh_digit_resolves_and_retries_without_notifications() {
        let mut s = held();
        let down = event(18, Down, OPTION);
        let skip = |_| panic!("unexpected display lookup");
        assert!(!s.filter_with(event(18, Down, OPTION | RIGHT), skip));
        assert!(!s.filter_with(down, |_| None));
        assert!(!s.filter_with(event(18, Up, OPTION), skip));
        let mut display = crate::macos::monitors::fixture(0).unwrap();
        for id in [10, 21, 10] {
            display.id = id;
            display.bounds.x = f64::from(id) * 100.;
            assert!(s.filter_with(down, |_| Some(display)));
            assert_eq!(s.active.as_ref().unwrap().target, display);
            assert!(s.filter_with(event(18, Repeat, OPTION), skip));
            assert!(s.filter_with(event(124, Down, OPTION), skip));
            assert!(s.filter_with(event(124, Up, OPTION), skip));
            assert!(s.filter_with(event(18, Up, OPTION), skip));
            assert!(s.active.is_none());
        }
    }

    #[test]
    fn interrupted_press_does_not_poison_the_next_one() {
        let mut s = held();
        for _ in 0..2 {
            assert!(s.filter(event(19, Down, OPTION)));
            assert!(s.filter(event(123, Down, OPTION)));
            s.cancel_stale(1);
            assert!(s.active.is_none());
            assert!(s.filter(event(123, Up, OPTION)));
            // No digit release reached the tap during reconfiguration.
        }
        assert!(s.filter(event(19, Down, OPTION)));
        assert_eq!(s.press, 3);
        s.invalidate(); // panel setup failed
        assert!(s.filter(event(19, Up, OPTION)));
        assert!(s.filter(event(19, Down, OPTION)));
        assert_eq!(s.press, 4);
    }

    #[test]
    fn stale_queued_step_cannot_cancel_new_selection() {
        let mut s = held();
        assert!(s.filter(event(18, Down, OPTION)));
        assert!(s.filter(event(124, Down, OPTION)));
        assert!(s.filter(event(18, Up, OPTION)));
        let mut new = crate::macos::monitors::fixture(0).unwrap();
        new.generation = 1;
        assert!(s.filter_with(event(18, Down, OPTION), |_| Some(new)));
        s.cancel_stale(1);
        assert_eq!(s.active.as_ref().unwrap().target, new);
        assert!(s.active.as_ref().unwrap().steps.is_empty());
    }
}
