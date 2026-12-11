use std::cell::Cell;

thread_local! {
    static COUNTS: Cell<Option<[usize; 2]>> = const { Cell::new(None) };
}

pub(crate) fn reset() {
    COUNTS.set(Some([0, 0]));
}

pub(crate) fn reference() {
    count(0);
}

pub(crate) fn module() {
    count(1);
}

fn count(index: usize) {
    if let Some(mut counts) = COUNTS.get() {
        counts[index] += 1;
        COUNTS.set(Some(counts));
    }
}

pub(crate) fn snapshot() -> [usize; 2] {
    COUNTS.replace(None).expect("native counters were enabled")
}
