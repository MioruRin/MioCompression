//! Opt-in CPU phase counters. No widget identities, strings or input events.
//! Per-thread totals are exclusive of nested spans. Measure wall time separately
//! in an uninstrumented build, especially for sub-microsecond operations.
use std::{cell::RefCell, fmt, time::Instant};
macro_rules! phases {
    ($($name:ident),*)=>{
        #[derive(Debug,Clone,Copy,PartialEq,Eq)]
        #[repr(usize)]
        pub enum Phase {$($name),*}
        const NAMES:&[&str]=&[$(stringify!($name)),*];
    }
}
phases!(
    Update, Layout, Hit, Animation, Measure, Text, Cache, Frame, Icon, Commands, Flatten, Present,
    Damage, Draw, Glyphs, Geometry, Commit, Retain
);
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Count {
    pub calls: u64,
    pub nanos: u64,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Report([Count; NAMES.len()]);
impl Report {
    pub fn get(&self, p: Phase) -> Count {
        self.0[p as usize]
    }
    pub fn since(mut self, earlier: &Self) -> Self {
        for (now, old) in self.0.iter_mut().zip(&earlier.0) {
            now.calls = now.calls.saturating_sub(old.calls);
            now.nanos = now.nanos.saturating_sub(old.nanos);
        }
        self
    }
}
impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, n) in NAMES.iter().zip(self.0) {
            if n.calls > 0 {
                write!(f, " {name}={}/{}", n.nanos, n.calls)?
            }
        }
        Ok(())
    }
}
#[derive(Default)]
struct Timer {
    report: Report,
    active: Option<(Phase, Instant)>,
}
thread_local! {static TIMER:RefCell<Timer>=RefCell::default();}
pub fn snapshot() -> Report {
    TIMER.with_borrow(|s| s.report)
}
fn switch(next: Option<Phase>) -> Option<Phase> {
    TIMER.with_borrow_mut(|s| {
        let now = Instant::now();
        let prev = s.active;
        if let Some((p, start)) = prev {
            s.report.0[p as usize].nanos += now.duration_since(start).as_nanos() as u64;
        }
        s.active = next.map(|n| (n, now));
        prev.map(|(p, _)| p)
    })
}
#[must_use]
pub struct Span(Option<Phase>, std::marker::PhantomData<std::rc::Rc<()>>);
pub fn span(p: Phase) -> Span {
    let old = switch(Some(p));
    TIMER.with_borrow_mut(|s| s.report.0[p as usize].calls += 1);
    Span(old, std::marker::PhantomData)
}
impl Drop for Span {
    fn drop(&mut self) {
        switch(self.0);
    }
}
#[cfg(test)]
#[test]
fn counters_are_nested_and_thread_local() {
    let start = snapshot();
    {
        let _a = span(Phase::Layout);
        let _b = span(Phase::Text);
        assert_eq!(
            std::thread::spawn(|| snapshot().get(Phase::Text))
                .join()
                .unwrap()
                .calls,
            0
        );
    }
    let delta = snapshot().since(&start);
    assert_eq!(delta.get(Phase::Layout).calls, 1);
    assert_eq!(delta.get(Phase::Text).calls, 1);
}
