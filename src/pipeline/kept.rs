//! Something that takes much memory, made when it is needed and let go once it has not been
//! used for a while (ADR-0210): the formula model (`content::latex`) and the chemistry model
//! (`content::smiles`, ADR-0213). The PaddleOCR engines are let go by the same rule
//! (`engines`, ADR-0212).

use anyhow::Result;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a model stays in memory after its last use: 25 times what loading it took, timed
/// at each load, so a slow computer keeps it longer, and loading again adds at most 4% to the
/// time it was not needed; 2 minutes at the most, as a load may be slow only once. On a fast
/// Mac: the formula model 15 s (in 466 documents of the corpus, 99.6% of a document's
/// formulas then find it loaded, ADR-0210), a PaddleOCR engine 1 s.
pub const HOLD_LOADS: u32 = 25;
pub const HOLD_MOST: Duration = Duration::from_secs(120);

pub struct Kept<T> {
    /// How long it is kept after its last use: this many times what making it took, so that a
    /// slow computer keeps it longer; `most` at the most.
    times: u32,
    most: Duration,
    slot: Mutex<Slot<T>>,
}

struct Slot<T> {
    thing: Option<T>,
    /// When it was last used, or could not be made.
    last: Option<Instant>,
    /// How long it is kept after that, or not tried again.
    hold: Duration,
}

impl<T: Send> Kept<T> {
    pub const fn new(times: u32, most: Duration) -> Self {
        Kept {
            times,
            most,
            slot: Mutex::new(Slot {
                thing: None,
                last: None,
                hold: Duration::ZERO,
            }),
        }
    }

    /// The result of `work` on it, made by `make` if it isn't there; None if it can't be
    /// made, which is tried again only after `most`. Calls wait for each other.
    pub fn with<R>(
        &'static self,
        make: impl FnOnce() -> Result<T>,
        work: impl FnOnce(&mut T) -> R,
    ) -> Option<R> {
        let mut slot = self.slot.lock().ok()?;
        if slot.thing.is_none() {
            // Let go, it was last used longer ago than that: only a failure is this recent.
            if slot.last.is_some_and(|t| t.elapsed() < slot.hold) {
                return None;
            }
            let start = Instant::now();
            slot.thing = make().ok();
            slot.last = Some(Instant::now());
            slot.hold = self.most;
            if slot.thing.is_some() {
                slot.hold = self.most.min(start.elapsed() * self.times);
                // Without the thread it only stays longer.
                let _ = std::thread::Builder::new()
                    .name("let-go".into())
                    .spawn(|| self.let_go());
            }
        }
        let out = work(slot.thing.as_mut()?);
        slot.last = Some(Instant::now());
        Some(out)
    }

    /// Waits until it has not been used for as long as it is kept, and drops it.
    fn let_go(&self) {
        while let Some(wait) = self.check(Instant::now()) {
            std::thread::sleep(wait);
        }
    }

    /// Drops it if at `now` it has not been used for as long as it is kept; else how long to
    /// wait still.
    fn check(&self, now: Instant) -> Option<Duration> {
        // Also after a panic in its work.
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        let idle = now.saturating_duration_since(slot.last?);
        if idle < slot.hold {
            return Some(slot.hold - idle);
        }
        slot.thing = None;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::thread::sleep;

    const MINUTE: Duration = Duration::from_secs(60);
    const TICK: Duration = Duration::from_millis(10);

    #[test]
    fn it_is_kept_while_used_and_made_again_after_it_was_let_go() {
        // Making it takes 10 ms, 6000 times that a minute.
        static KEPT: Kept<usize> = Kept::new(6000, MINUTE);
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let make = || {
            sleep(TICK);
            Ok(MADE.fetch_add(1, SeqCst))
        };
        let number = || KEPT.with(make, |n| *n);
        assert_eq!((number(), number()), (Some(0), Some(0)));
        let left = KEPT.check(Instant::now() + MINUTE / 2).unwrap();
        assert!(left > MINUTE / 3 && left <= MINUTE / 2, "{left:?}");
        assert_eq!(number(), Some(0));
        // Not used for a minute; the clock is moved, so its last use too.
        assert_eq!(KEPT.check(Instant::now() + MINUTE), None);
        KEPT.slot.lock().unwrap().last = None;
        assert_eq!(number(), Some(1));
    }

    #[test]
    fn what_takes_longer_to_make_is_kept_longer() {
        static KEPT: Kept<()> = Kept::new(20, MINUTE);
        KEPT.with(
            || {
                sleep(TICK * 2);
                Ok(())
            },
            |_| (),
        );
        let hold = KEPT.slot.lock().unwrap().hold;
        assert!(hold >= TICK * 40 && hold < MINUTE, "{hold:?}");
    }

    #[test]
    fn it_is_let_go_by_itself() {
        struct Thing;
        static DROPPED: AtomicUsize = AtomicUsize::new(0);
        impl Drop for Thing {
            fn drop(&mut self) {
                DROPPED.fetch_add(1, SeqCst);
            }
        }
        static KEPT: Kept<Thing> = Kept::new(1, TICK);
        assert!(KEPT.with(|| Ok(Thing), |_| ()).is_some());
        let start = Instant::now();
        while DROPPED.load(SeqCst) == 0 {
            assert!(start.elapsed() < MINUTE, "never let go");
            sleep(TICK);
        }
    }

    #[test]
    fn a_failure_is_not_tried_again_at_once() {
        static KEPT: Kept<u8> = Kept::new(1, MINUTE);
        assert_eq!(KEPT.with(|| anyhow::bail!("broken"), |n| *n), None);
        assert_eq!(KEPT.with(|| Ok(1), |n| *n), None);
        static LATER: Kept<u8> = Kept::new(1, Duration::ZERO);
        assert_eq!(LATER.with(|| anyhow::bail!("broken"), |n| *n), None);
        assert_eq!(LATER.with(|| Ok(1), |n| *n), Some(1));
    }
}
