//! Main-loop state only. Retain no raw input. Only Space steps can queue.
use win_keys::hotkeys::{Action, Decision, Hotkeys, KeyEvent};

unsafe extern "C" {
    fn clock_gettime_nsec_np(clock: u32) -> u64;
}

#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub uptime: u64,
    pub slept: u64,
    pub secure: bool,
}

impl Sample {
    pub fn now() -> Self {
        Self::clock(unsafe { super::IsSecureEventInputEnabled() } != 0)
    }

    pub fn clock(secure: bool) -> Self {
        // Quartz timestamps use uptime. MONOTONIC_RAW also advances in sleep.
        const CLOCK_UPTIME_RAW: u32 = 8;
        const CLOCK_MONOTONIC_RAW: u32 = 4;
        unsafe {
            let uptime = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
            let slept = clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW).saturating_sub(uptime);
            Self {
                uptime,
                slept,
                secure,
            }
        }
    }
}

const MAX_AGE_NS: u64 = 250_000_000;
const SLEEP_TOLERANCE_NS: u64 = 10_000_000;

pub(super) struct Shortcuts {
    pub resolve: fn(usize) -> Option<super::monitors::Target>,
    pub selection: super::selection::Selection,
    keys: Hotkeys,
    pending: Option<(Action, u64)>,
    since: u64,
    slept: u64,
}

impl Shortcuts {
    pub fn new(now: Sample) -> Self {
        Self {
            resolve: super::monitors::resolve,
            selection: Default::default(),
            keys: Hotkeys::default(),
            pending: None,
            since: now.uptime,
            slept: now.slept,
        }
    }

    pub fn reset(&mut self, now: Sample) {
        self.keys.reset();
        self.selection.reset();
        self.pending = None;
        self.since = now.uptime;
        self.slept = now.slept;
    }

    // Secure Input may hide the entire release, including from the callback.
    // Check during quiet periods too, and invalidate any pre-sleep request.
    pub fn observe(&mut self, now: Sample) {
        if now.secure
            || self.slept.abs_diff(now.slept) > SLEEP_TOLERANCE_NS
            || self
                .pending
                .is_some_and(|(_, timestamp)| !fresh(timestamp, now))
        {
            self.reset(now);
        }
    }

    pub fn filter(&mut self, key: KeyEvent, timestamp: u64, now: Sample) -> Decision {
        self.observe(now);
        if now.secure || timestamp < self.since || key.synthetic {
            return Decision::Pass;
        }
        if !fresh(timestamp, now) {
            self.reset(now);
            return Decision::Pass;
        }
        if self.selection.filter_with(key, self.resolve) {
            return Decision::Suppress;
        }
        if key.kind == win_keys::hotkeys::Kind::Down {
            self.selection.input_epoch = self.selection.input_epoch.wrapping_add(1);
        }
        let decision = self.keys.handle(key);
        if let Decision::Trigger(action) = decision {
            self.pending = Some((action, timestamp));
        }
        decision
    }

    pub fn pending_action(&self) -> Option<Action> {
        self.pending.map(|(action, _)| action)
    }

    pub fn take(&mut self, now: Sample) -> Option<Action> {
        self.observe(now);
        self.pending.take().map(|(action, _)| action)
    }
}

fn fresh(timestamp: u64, now: Sample) -> bool {
    now.uptime
        .checked_sub(timestamp)
        .is_some_and(|age| age <= MAX_AGE_NS)
}
