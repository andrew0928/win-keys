use super::*;

const OPTION: u64 = 1 << 19;
const E: u16 = 14;
const L: u16 = 37;

unsafe extern "C" {
    fn CGEventGetType(event: Ref) -> u32;
    fn CGEventSetTimestamp(event: Ref, timestamp: u64);
}

// Exercise the callback with local Quartz objects. Never post or create a tap.
fn deliver(session: &TapContext, kind: u32, event: &Owned) -> Ref {
    unsafe {
        handle(
            ptr::null_mut(),
            kind,
            event.raw(),
            ptr::from_ref(session).cast_mut().cast(),
        )
    }
}

#[test]
fn only_a_complete_ordered_pair_passes() {
    let down = probe_event(true).unwrap();
    let up = probe_event(false).unwrap();
    let session = TapContext::new(State::AwaitDown);
    assert!(deliver(&session, DOWN, &down).is_null());
    assert_eq!(session.state.get(), State::AwaitUp);
    assert!(deliver(&session, UP, &up).is_null());
    assert_eq!(session.state.get(), State::Complete);
    assert_eq!(deliver(&session, DOWN, &down), down.raw());
}

#[test]
fn incomplete_or_reversed_pair_is_not_a_success() {
    assert_eq!(State::AwaitDown.received(UP), State::OutOfOrder);
    assert_eq!(State::AwaitUp.received(DOWN), State::OutOfOrder);
    assert!(State::AwaitDown.received(DOWN).pending());
}

#[test]
fn pass_through_even_for_tagged_events_outside_probe() {
    let session = TapContext::new(State::PassThrough);
    let event = probe_event(true).unwrap();
    assert_eq!(deliver(&session, DOWN, &event), event.raw());
    assert_eq!(session.state.get(), State::PassThrough);
}

#[test]
fn untagged_f20_does_not_advance_the_probe() {
    let session = TapContext::new(State::AwaitDown);
    let raw = unsafe { CGEventCreateKeyboardEvent(ptr::null_mut(), F20, true) };
    let event = Owned::new(raw, "create plain F20").unwrap();
    assert_eq!(deliver(&session, DOWN, &event), event.raw());
    assert_eq!(session.state.get(), State::AwaitDown);
}

#[test]
fn tag_pid_and_key_must_all_match() {
    let pid = i64::from(std::process::id());
    let f20 = i64::from(F20);
    for (tag, source, code) in [(0, pid, f20), (PROBE_TAG, 0, f20), (PROBE_TAG, pid, 14)] {
        assert!(!is_probe(|field| match field {
            USER_DATA => tag,
            SOURCE_PID => source,
            KEYCODE => code,
            _ => unreachable!(),
        }));
    }
}

#[test]
fn disabled_tap_is_a_failure_even_without_an_event() {
    for kind in [TIMEOUT, USER_DISABLED] {
        let session = TapContext::new(State::AwaitUp);
        unsafe {
            handle(
                ptr::null_mut(),
                kind,
                ptr::null_mut(),
                ptr::from_ref(&session).cast_mut().cast(),
            );
        }
        assert_eq!(session.state.get(), State::Disabled);
    }
}

// New Quartz objects start with a zero timestamp and the test process's PID.
// Supply the fields of a device event only on these unposted fixtures.
fn fixture(code: u16, down: bool, flags: u64, at: Sample) -> Owned {
    let event = tagged_event(code, down, flags, 0).unwrap();
    unsafe {
        CGEventSetIntegerValueField(event.raw(), SOURCE_PID, 0);
        CGEventSetTimestamp(event.raw(), at.uptime);
    }
    event
}

fn filtered(session: &TapContext, event: &Owned, now: Sample) -> bool {
    let result = unsafe { filter_shortcut(session, CGEventGetType(event.raw()), event.raw(), now) };
    assert!(result.is_null() || result == event.raw());
    result.is_null()
}

#[test]
fn quartz_press_filters_both_edges_and_yields_one_deferred_action() {
    for (code, action) in [
        (E, Action::OpenFinder),
        (1, Action::Sleep),
        (34, Action::Settings),
        (0, Action::AppleMenu),
        (L, Action::LockScreen),
    ] {
        let session = TapContext::new(State::Shortcuts);
        let now = Sample::clock(false);
        for side in [0x20, 0x40] {
            let down = fixture(code, true, OPTION | side, now);
            let up = fixture(code, false, 0, now);
            assert!(filtered(&session, &down, now));
            assert_eq!(session.shortcuts.borrow_mut().take(now), Some(action));
            unsafe { CGEventSetIntegerValueField(down.raw(), AUTOREPEAT, 1) };
            assert!(filtered(&session, &down, now));
            assert!(!filtered(&session, &fixture(58, false, 0, now), now));
            assert!(filtered(&session, &up, now));
            assert!(!filtered(&session, &down, now)); // orphan repeat
            assert_eq!(session.shortcuts.borrow_mut().take(now), None);
        }
    }
}

#[test]
fn native_chords_extra_modifiers_and_probe_mode_pass_unchanged() {
    let active = TapContext::new(State::Shortcuts);
    let probe = TapContext::new(State::PassThrough);
    let now = Sample::clock(false);
    for (code, flags) in [
        (E, 0),
        (L, OPTION | (1 << 17)),
        (E, OPTION | (1 << 20)),
        (L, OPTION | (1 << 18)),
        (19, OPTION),
        (123, OPTION),
        (124, OPTION),
        (123, 1 << 18),
        (124, 1 << 18),
        (18, 1 << 18),
        (12, (1 << 18) | (1 << 20)),
    ] {
        for down in [true, false] {
            let event = fixture(code, down, flags, now);
            assert!(!filtered(&active, &event, now));
            assert_eq!(unsafe { CGEventGetFlags(event.raw()) }, flags);
        }
    }
    for code in [E, 0, 34, 1, L] {
        let event = fixture(code, true, OPTION, now);
        assert_eq!(deliver(&probe, DOWN, &event), event.raw());
    }
    assert!(active.shortcuts.borrow().pending_action().is_none());
    assert!(probe.shortcuts.borrow().pending_action().is_none());
}

#[test]
fn software_events_do_not_trigger_or_end_a_physical_press() {
    let session = TapContext::new(State::Shortcuts);
    let now = Sample::clock(false);
    for tag in [0, FINDER_TAG, LOCK_TAG, PROBE_TAG] {
        let down = tagged_event(L, true, OPTION, tag).unwrap();
        let up = tagged_event(L, false, 0, tag).unwrap();
        for event in [&down, &up] {
            unsafe {
                CGEventSetTimestamp(event.raw(), now.uptime);
                assert_eq!(CGEventGetIntegerValueField(event.raw(), USER_DATA), tag);
                assert_ne!(CGEventGetIntegerValueField(event.raw(), SOURCE_PID), 0);
            }
        }
        assert!(!filtered(&session, &down, now));
        assert!(session.shortcuts.borrow().pending_action().is_none());
        assert!(filtered(&session, &fixture(L, true, OPTION, now), now));
        assert!(!filtered(&session, &up, now));
        assert!(filtered(&session, &fixture(L, false, 0, now), now));
        assert_eq!(
            session.shortcuts.borrow_mut().take(now),
            Some(Action::LockScreen)
        );
    }
}

#[test]
fn lock_is_a_tagged_control_command_q_pair_without_option() {
    let session = TapContext::new(State::Shortcuts);
    let now = Sample::clock(false);
    for (event, kind) in action_pair(Q, CONTROL_COMMAND, LOCK_TAG)
        .unwrap()
        .into_iter()
        .zip([DOWN, UP])
    {
        unsafe {
            assert_eq!(CGEventGetType(event.raw()), kind);
            assert_eq!(CGEventGetIntegerValueField(event.raw(), KEYCODE), 12);
            assert_eq!(CGEventGetFlags(event.raw()), 0x140000);
            assert_eq!(
                CGEventGetIntegerValueField(event.raw(), USER_DATA),
                LOCK_TAG
            );
            assert_eq!(
                CGEventGetIntegerValueField(event.raw(), SOURCE_PID),
                i64::from(std::process::id())
            );
        }
        assert!(!filtered(&session, &event, now));
    }
    assert!(session.shortcuts.borrow().pending_action().is_none());
}

#[test]
fn secure_input_passes_keys_and_cancels_in_flight_actions() {
    let session = TapContext::new(State::Shortcuts);
    let start = Sample::clock(false);
    let secure = Sample {
        secure: true,
        uptime: start.uptime + 1,
        ..start
    };
    let resumed = Sample {
        secure: false,
        uptime: secure.uptime + 1,
        ..secure
    };
    assert!(filtered(&session, &fixture(E, true, OPTION, start), start));
    assert!(!filtered(
        &session,
        &fixture(L, true, OPTION, secure),
        secure
    ));
    assert_eq!(session.shortcuts.borrow_mut().take(resumed), None);
    assert!(!filtered(&session, &fixture(E, false, 0, resumed), resumed));
    assert!(filtered(
        &session,
        &fixture(L, true, OPTION, resumed),
        resumed
    ));
    assert_eq!(
        session.shortcuts.borrow_mut().take(Sample {
            secure: true,
            ..resumed
        }),
        None
    );
    assert_eq!(session.shortcuts.borrow_mut().take(resumed), None);
}

#[test]
fn a_silent_secure_interval_or_sleep_clears_pairs_and_prevents_replay() {
    for sleeping in [false, true] {
        let session = TapContext::new(State::Shortcuts);
        let start = Sample::clock(false);
        let before = fixture(L, true, OPTION, start);
        assert!(filtered(&session, &before, start));
        let gap = Sample {
            uptime: start.uptime + 1_000,
            slept: start.slept + if sleeping { 2_000_000_000 } else { 0 },
            secure: !sleeping,
        };
        session.shortcuts.borrow_mut().observe(gap);
        let resumed = Sample {
            uptime: gap.uptime + 1_000,
            secure: false,
            ..gap
        };
        assert_eq!(session.shortcuts.borrow_mut().take(resumed), None);
        assert!(!filtered(&session, &before, resumed));
        // The release went missing. The first new press must still work.
        assert!(filtered(
            &session,
            &fixture(L, true, OPTION, resumed),
            resumed
        ));
        assert_eq!(
            session.shortcuts.borrow_mut().take(resumed),
            Some(Action::LockScreen)
        );
    }
}

#[test]
fn delayed_event_or_delayed_dispatch_never_locks_later() {
    let session = TapContext::new(State::Shortcuts);
    let now = Sample::clock(false);
    let late = Sample {
        uptime: now.uptime + 300_000_000,
        ..now
    };
    let event = fixture(L, true, OPTION, now);
    assert!(filtered(&session, &event, now));
    assert_eq!(session.shortcuts.borrow_mut().take(late), None);
    assert!(!filtered(&session, &event, late));
    assert!(session.shortcuts.borrow().pending_action().is_none());
    assert!(filtered(&session, &fixture(L, true, OPTION, late), late));
}

#[test]
fn tap_loss_drops_the_pending_action_and_passes_subsequent_events() {
    for kind in [TIMEOUT, USER_DISABLED] {
        let session = TapContext::new(State::Shortcuts);
        let now = Sample::clock(false);
        let event = fixture(L, true, OPTION, now);
        assert!(filtered(&session, &event, now));
        assert_eq!(deliver(&session, kind, &event), event.raw());
        assert_eq!(session.state.get(), State::Disabled);
        assert!(session.shortcuts.borrow().pending_action().is_none());
        assert_eq!(deliver(&session, DOWN, &event), event.raw());
    }
}

#[test]
fn holding_option_across_two_e_presses_sends_two_finder_only_new_window_commands() {
    for side in [0x20, 0x40] {
        let session = TapContext::new(State::Shortcuts);
        let mut now = Sample::clock(false);
        let mut posted = vec![];
        for press in 1..=2 {
            // Option stays down, including on E up. No double-click deadline.
            let flags = OPTION | side;
            let down = fixture(E, true, flags, now);
            let repeat = fixture(E, true, flags, now);
            unsafe { CGEventSetIntegerValueField(repeat.raw(), AUTOREPEAT, 1) };
            let up = fixture(E, false, flags, now);
            for event in [down, repeat, up] {
                assert!(filtered(&session, &event, now));
                dispatch(
                    &session,
                    |_| panic!("unexpected native action"),
                    || now,
                    || 123,
                    |target, event| unsafe {
                        assert_eq!(target, Target::Finder(123));
                        assert_eq!(CGEventGetIntegerValueField(event.raw(), KEYCODE), 45);
                        assert_eq!(CGEventGetFlags(event.raw()), 1 << 20);
                        assert_eq!(
                            CGEventGetIntegerValueField(event.raw(), USER_DATA),
                            FINDER_TAG
                        );
                        posted.push(CGEventGetType(event.raw()));
                    },
                )
                .unwrap();
            }
            assert_eq!(posted.len(), press * 2);
            now.uptime += 2_000_000_000;
        }
        assert_eq!(posted, [DOWN, UP, DOWN, UP]);
    }
}

#[test]
fn missing_finder_never_falls_back_to_global_command_n() {
    for missing in [0, -1] {
        let session = TapContext::new(State::Shortcuts);
        let now = Sample::clock(false);
        assert!(filtered(&session, &fixture(E, true, OPTION, now), now));
        dispatch(
            &session,
            |_| panic!("unexpected native action"),
            || now,
            || missing,
            |_, _| panic!("unexpected post"),
        )
        .unwrap();
        assert!(session.shortcuts.borrow().pending_action().is_none());
    }
}

#[test]
fn protection_during_finder_lookup_cancels_the_pair() {
    let session = TapContext::new(State::Shortcuts);
    let now = Sample::clock(false);
    let protected = Cell::new(false);
    assert!(filtered(&session, &fixture(E, true, OPTION, now), now));
    dispatch(
        &session,
        |_| panic!("unexpected native action"),
        || Sample {
            secure: protected.get(),
            ..now
        },
        || {
            protected.set(true);
            123
        },
        |_, _| panic!("unexpected post"),
    )
    .unwrap();
    assert!(protected.get());
    assert!(session.shortcuts.borrow().pending_action().is_none());
}

#[test]
fn lock_routes_to_the_system_without_activating_finder() {
    let session = TapContext::new(State::Shortcuts);
    let now = Sample::clock(false);
    assert!(filtered(&session, &fixture(L, true, OPTION, now), now));
    let mut edges = vec![];
    dispatch(
        &session,
        |_| panic!("unexpected native action"),
        || now,
        || panic!("unexpected Finder request"),
        |target, event| {
            assert_eq!(target, Target::System);
            edges.push(unsafe { CGEventGetType(event.raw()) });
        },
    )
    .unwrap();
    assert_eq!(edges, [DOWN, UP]);
    assert!(session.shortcuts.borrow().pending_action().is_none());
}

#[test]
fn interrupted_request_does_not_resolve_finder_or_post_later() {
    let session = TapContext::new(State::Shortcuts);
    let now = Sample::clock(false);
    assert!(filtered(&session, &fixture(E, true, OPTION, now), now));
    for at in [
        Sample {
            slept: now.slept + 1_000_000_000,
            ..now
        },
        now,
    ] {
        dispatch(
            &session,
            |_| panic!("unexpected native action"),
            || at,
            || panic!("unexpected lookup"),
            |_, _| panic!("unexpected post"),
        )
        .unwrap();
    }
}

#[test]
fn monitor_gesture_through_quartz_filter_ignores_our_events_and_secure_input_cancels() {
    let session = TapContext::new(State::Shortcuts);
    session.shortcuts.borrow_mut().resolve = super::monitors::fixture;
    let now = Sample::clock(false);
    let filter = |code, kind, flags| {
        let event = fixture(code, true, flags, now);
        unsafe { filter_shortcut(&session, kind, event.raw(), now).is_null() }
    };
    assert!(!filter(58, FLAGS_CHANGED, OPTION | 0x20));
    assert!(filter(19, DOWN, OPTION | 0x20));
    assert!(!filter(124, DOWN, OPTION | COMMAND));
    assert!(filter(123, DOWN, OPTION | (1 << 21) | (1 << 23)));
    let synthetic = tagged_event(124, true, OPTION, spaces::TAG).unwrap();
    assert!(!unsafe { filter_shortcut(&session, DOWN, synthetic.raw(), now) }.is_null());
    let mut shortcuts = session.shortcuts.borrow_mut();
    assert_eq!(shortcuts.selection.active.as_ref().unwrap().steps.len(), 1);
    shortcuts.observe(Sample {
        secure: true,
        ..now
    });
    assert!(shortcuts.selection.active.is_none());
}

#[test]
fn native_actions_are_consumed_once_and_never_replayed_after_sleep() {
    for (code, expected) in [
        (0, Action::AppleMenu),
        (34, Action::Settings),
        (1, Action::Sleep),
    ] {
        for interrupted in [false, true] {
            let session = TapContext::new(State::Shortcuts);
            let now = Sample::clock(false);
            assert!(filtered(&session, &fixture(code, true, OPTION, now), now));
            let mut calls = Vec::new();
            for _ in 0..2 {
                let sample = Sample {
                    slept: now.slept + if interrupted { 1_000_000_000 } else { 0 },
                    ..now
                };
                dispatch(
                    &session,
                    |action| {
                        assert!(session.shortcuts.borrow().pending_action().is_none());
                        calls.push(action);
                    },
                    || sample,
                    || panic!("unexpected Finder"),
                    |_, _| panic!("unexpected posted key"),
                )
                .unwrap();
            }
            assert_eq!(calls, if interrupted { vec![] } else { vec![expected] });
        }
    }
}

#[test]
fn normal_turns_stay_cheap_and_only_a_healthy_tap_can_resume() {
    for result in [RUN_HANDLED_SOURCE, RUN_TIMED_OUT] {
        assert!(
            check_shortcut_turn(State::Shortcuts, result, || panic!("unnecessary check")).is_ok()
        );
    }
    assert!(check_shortcut_turn(State::Shortcuts, RUN_STOPPED, || true).is_ok());
    assert!(check_shortcut_turn(State::Shortcuts, RUN_STOPPED, || false).is_err());
    for result in [RUN_FINISHED, RUN_STOPPED, RUN_TIMED_OUT, RUN_HANDLED_SOURCE] {
        assert!(check_shortcut_turn(State::Disabled, result, || true).is_err());
    }
    for result in [RUN_FINISHED, -1] {
        assert!(check_shortcut_turn(State::Shortcuts, result, || true).is_err());
    }
}

#[test]
fn stopped_cf_run_loop_can_process_the_next_turn() {
    // Use the test thread's own run loop. No event tap, input or permissions.
    unsafe extern "C" {
        fn CFAbsoluteTimeGetCurrent() -> f64;
        fn CFRunLoopTimerCreate(
            allocator: Ref,
            fire: f64,
            interval: f64,
            flags: usize,
            order: isize,
            callback: unsafe extern "C" fn(Ref, Ref),
            context: Ref,
        ) -> Ref;
        fn CFRunLoopAddTimer(run_loop: Ref, timer: Ref, mode: Ref);
        fn CFRunLoopTimerInvalidate(timer: Ref);
    }
    unsafe extern "C" fn stop(_: Ref, _: Ref) {
        unsafe { CFRunLoopStop(CFRunLoopGetCurrent()) };
    }
    unsafe {
        let timer = Owned::new(
            CFRunLoopTimerCreate(
                ptr::null_mut(),
                CFAbsoluteTimeGetCurrent(),
                60.,
                0,
                0,
                stop,
                ptr::null_mut(),
            ),
            "timer",
        )
        .unwrap();
        CFRunLoopAddTimer(CFRunLoopGetCurrent(), timer.raw(), kCFRunLoopDefaultMode);
        let first = CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.25, 1);
        let second = CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.01, 1);
        CFRunLoopTimerInvalidate(timer.raw());
        assert_eq!(first, RUN_STOPPED);
        assert!(check_shortcut_turn(State::Shortcuts, first, || true).is_ok());
        assert_eq!(second, RUN_TIMED_OUT);
    }
}

// Use the actual callback and unposted Quartz events, not system actions.
#[test]
fn display_mode_blocks_fallback_until_left_option_up() {
    for digit in [18, 20, 29] {
        // Top row: 1 valid, 3 unresolved, 0 never maps to a display.
        let session = TapContext::new(State::Shortcuts);
        session.shortcuts.borrow_mut().resolve = super::monitors::fixture;
        let now = Sample::clock(false);
        let left = OPTION | 0x20;
        let filter = |code, kind, flags, repeat| {
            let event = fixture(code, kind != UP, flags, now);
            if repeat {
                unsafe { CGEventSetIntegerValueField(event.raw(), AUTOREPEAT, 1) };
            }
            unsafe { filter_shortcut(&session, kind, event.raw(), now).is_null() }
        };
        assert!(!filter(58, FLAGS_CHANGED, left, false));
        assert_eq!(filter(digit, DOWN, left, false), digit == 18);
        assert_eq!(filter(digit, UP, left, false), digit == 18);
        for code in [L, 34] {
            assert!(filter(code, DOWN, left, false));
            assert!(filter(code, DOWN, left, true));
            assert!(filter(code, UP, left, false));
            assert!(session.shortcuts.borrow().pending_action().is_none());
        }
        // Only L/I are protected. These native hotkeys still route as before.
        for (code, action) in [
            (E, Action::OpenFinder),
            (0, Action::AppleMenu),
            (1, Action::Sleep),
        ] {
            assert!(filter(code, DOWN, left, false));
            assert_eq!(session.shortcuts.borrow_mut().take(now), Some(action));
            assert!(filter(code, UP, left, false));
        }
        assert!(!filter(38, DOWN, left, false));
        assert!(!filter(38, UP, left, false));
        assert!(!filter(123, DOWN, left, false));
        assert!(!filter(123, UP, left, false));
        assert!(!filter(58, FLAGS_CHANGED, 0, false));
        for side in [0x20, 0x40] {
            let flags = OPTION | side;
            if side == 0x20 {
                assert!(!filter(58, FLAGS_CHANGED, flags, false));
            }
            for (code, action) in [(L, Action::LockScreen), (34, Action::Settings)] {
                assert!(filter(code, DOWN, flags, false));
                assert_eq!(session.shortcuts.borrow_mut().take(now), Some(action));
                assert!(filter(code, UP, flags, false));
            }
            if side == 0x20 {
                assert!(!filter(58, FLAGS_CHANGED, 0, false));
            }
        }
    }
}

#[test]
fn first_held_digit_owns_selection_then_fresh_digit_can_reselect() {
    let session = TapContext::new(State::Shortcuts);
    session.shortcuts.borrow_mut().resolve = super::monitors::fixture;
    let now = Sample::clock(false);
    let left = OPTION | 0x20;
    let filter = |code, kind| {
        let event = fixture(code, kind != UP, left, now);
        unsafe { filter_shortcut(&session, kind, event.raw(), now).is_null() }
    };
    assert!(!filter(58, FLAGS_CHANGED));
    assert!(filter(18, DOWN));
    assert!(!filter(19, DOWN));
    for (code, direction) in [(38, 123), (L, 124)] {
        assert!(filter(code, DOWN));
        assert!(filter(code, UP));
        let mut input = session.shortcuts.borrow_mut();
        let active = input.selection.active.as_mut().unwrap();
        assert_eq!(active.target.index, 0);
        assert_eq!(
            active.steps.pop_front(),
            Some(selection::Step::Arrow(direction))
        );
    }
    assert!(filter(18, UP));
    // The other digit was passed and cannot take over without a fresh press.
    assert!(!filter(19, UP));
    assert!(filter(L, DOWN));
    assert!(filter(L, UP));
    assert!(session.shortcuts.borrow().pending_action().is_none());
    assert!(filter(19, DOWN));
    for (code, direction) in [(38, 123), (L, 124)] {
        assert!(filter(code, DOWN));
        assert!(filter(code, UP));
        let mut input = session.shortcuts.borrow_mut();
        let active = input.selection.active.as_mut().unwrap();
        assert_eq!(active.target.index, 1);
        assert_eq!(
            active.steps.pop_front(),
            Some(selection::Step::Arrow(direction))
        );
    }
    assert!(filter(19, UP));
}

#[test]
fn invalid_digit_while_held_locks_only_fallback_and_both_options_cannot_escape() {
    let session = TapContext::new(State::Shortcuts);
    session.shortcuts.borrow_mut().resolve = super::monitors::fixture;
    let now = Sample::clock(false);
    let left = OPTION | 0x20;
    let both = left | 0x40;
    let filter = |code, kind, flags| {
        let event = fixture(code, kind != UP, flags, now);
        unsafe { filter_shortcut(&session, kind, event.raw(), now).is_null() }
    };
    assert!(!filter(58, FLAGS_CHANGED, left));
    assert!(!filter(20, DOWN, left)); // unavailable display; digit passes
    for flags in [left, both] {
        for code in [L, 34] {
            assert!(filter(code, DOWN, flags));
            assert!(filter(code, UP, flags));
            assert!(session.shortcuts.borrow().pending_action().is_none());
        }
    }
    assert!(!filter(20, UP, both));
    // Releasing left Option with right Option still held ends display mode.
    let right = OPTION | 0x40;
    assert!(!filter(58, FLAGS_CHANGED, right));
    assert!(filter(L, DOWN, right));
    assert_eq!(
        session.shortcuts.borrow_mut().take(now),
        Some(Action::LockScreen)
    );
    assert!(filter(L, UP, right));
}

#[test]
fn extra_modifiers_do_not_enter_display_mode() {
    for extra in [1 << 17, 1 << 18, 1 << 20, 0x40] {
        let session = TapContext::new(State::Shortcuts);
        session.shortcuts.borrow_mut().resolve = super::monitors::fixture;
        let now = Sample::clock(false);
        let left = OPTION | 0x20;
        let filter = |code, kind, flags| {
            let event = fixture(code, kind != UP, flags, now);
            unsafe { filter_shortcut(&session, kind, event.raw(), now).is_null() }
        };
        assert!(!filter(58, FLAGS_CHANGED, left));
        assert!(!filter(18, DOWN, left | extra));
        assert!(!filter(18, UP, left | extra));
        assert!(!filter(29, DOWN, left | extra));
        assert!(!filter(29, UP, left | extra));
        assert!(filter(34, DOWN, left));
        assert_eq!(
            session.shortcuts.borrow_mut().take(now),
            Some(Action::Settings)
        );
        assert!(filter(34, UP, left));
    }
}
