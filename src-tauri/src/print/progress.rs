//! How much of making a file is done, for the window's progress bar. Every amount is work the file
//! really needs (tiles to fetch, pages to stitch and draw), counted when it is finished, so the bar
//! moves only when the file does.

use crate::export::Throttle;
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Work is counted in map tiles, fetched and read; the rest is weighed against one tile by how
/// long it takes, so the time left can be judged from the share done.
pub const TILE: usize = 1;
/// Joining a page's tiles into one picture: 0.3 to 0.6 s in a release build, about as long as
/// eight tiles take to download.
pub const STITCH: usize = 8;
/// Drawing one page.
pub const PAGE: usize = 1;
/// Writing the file and drawing its first page for the window. Counted in the total and never
/// reported as done: the pages showing is what says so, so the bar never fills before they do.
pub const LAST: usize = 1;

/// What is being done now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    /// Fetching the map's imagery.
    Map,
    /// Drawing the pages.
    Pages,
}

/// The stage and the share of all the work done, from 0 to under 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub stage: Stage,
    pub fraction: f64,
}

struct State {
    done: usize,
    total: usize,
    stage: Stage,
    throttle: Throttle,
}

/// Counts the work of one file and passes it on, at most ten times a second. The total only grows
/// before the first piece is done (`expect`), so the share never goes back.
pub struct Meter<'a> {
    state: Mutex<State>,
    send: Box<dyn Fn(Progress) + Send + Sync + 'a>,
}

impl<'a> Meter<'a> {
    pub fn new(send: impl Fn(Progress) + Send + Sync + 'a) -> Meter<'a> {
        Meter {
            state: Mutex::new(State {
                done: 0,
                total: 0,
                stage: Stage::Pages,
                throttle: Throttle::new(Duration::from_millis(100)),
            }),
            send: Box::new(send),
        }
    }

    /// For work nobody watches.
    pub fn silent() -> Meter<'static> {
        Meter::new(|_| {})
    }

    /// Adds work still to do. Call it for all of the work before any is done.
    pub fn expect(&self, work: usize) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        debug_assert_eq!(s.done, 0, "work added after some was done");
        s.total += work;
    }

    /// Says what is being done from now on, at once.
    pub fn begin(&self, stage: Stage) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.stage = stage;
        self.pass_on(&s);
    }

    /// Counts work as done.
    pub fn did(&self, work: usize) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.done = (s.done + work).min(s.total);
        let (done, total) = (s.done, s.total);
        if s.throttle.admit(done, total, Instant::now()) {
            self.pass_on(&s);
        }
    }

    /// Sent under the lock, so two workers' reports arrive in the order they were counted.
    fn pass_on(&self, s: &State) {
        (self.send)(Progress {
            stage: s.stage,
            fraction: s.done as f64 / s.total.max(1) as f64,
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Everything a meter passed on while `work` ran.
    pub(crate) fn watched(work: impl FnOnce(&Meter)) -> Vec<Progress> {
        let seen = Mutex::new(Vec::new());
        work(&Meter::new(|p| seen.lock().unwrap().push(p)));
        seen.into_inner().unwrap()
    }

    #[test]
    fn a_stage_is_passed_on_at_once_with_the_share_done() {
        let seen = watched(|m| {
            m.expect(3 * TILE);
            m.expect(LAST);
            m.begin(Stage::Map);
            m.did(3 * TILE);
            m.begin(Stage::Pages);
        });
        assert_eq!(seen.first().unwrap().stage, Stage::Map);
        assert_eq!(seen.first().unwrap().fraction, 0.0);
        let last = seen.last().unwrap();
        assert_eq!(last.stage, Stage::Pages);
        assert_eq!(last.fraction, 3.0 / (3 + LAST) as f64);
    }

    #[test]
    fn a_burst_of_work_is_passed_on_a_few_times_and_never_goes_back() {
        let seen = watched(|m| {
            m.expect(4_000 + LAST);
            m.begin(Stage::Map);
            std::thread::scope(|s| {
                for _ in 0..2 {
                    s.spawn(|| (0..2_000).for_each(|_| m.did(TILE)));
                }
            });
            m.begin(Stage::Pages);
        });
        assert!(seen.len() < 1_000, "{} reports", seen.len());
        assert!(seen.windows(2).all(|w| w[0].fraction <= w[1].fraction));
        assert!(seen.last().unwrap().fraction < 1.0);
    }
}
