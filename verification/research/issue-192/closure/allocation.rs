use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local! {
    static BYTES: Cell<Option<i64>> = const { Cell::new(None) };
}

struct ResearchAllocator;

#[global_allocator]
static ALLOCATOR: ResearchAllocator = ResearchAllocator;

fn delta(bytes: i64) {
    let _ = BYTES.try_with(|counter| {
        if let Some(current) = counter.get() {
            counter.set(Some(current + bytes));
        }
    });
}

// Only the copied research test crate installs this allocator. Allocation
// behavior stays with System. The counter observes the selected test thread.
unsafe impl GlobalAlloc for ResearchAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let result = unsafe { System.alloc(layout) };
        if !result.is_null() { delta(layout.size() as i64); }
        result
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        delta(-(layout.size() as i64));
        unsafe { System.dealloc(pointer, layout) };
    }
}

pub(super) fn retained<T>(operation: impl FnOnce() -> T) -> (T, i64) {
    assert!(BYTES.replace(Some(0)).is_none(), "nested measurement");
    struct Disable;
    impl Drop for Disable {
        fn drop(&mut self) { BYTES.set(None); }
    }
    let guard = Disable;
    let value = operation();
    let bytes = BYTES.get().unwrap();
    drop(guard);
    (value, bytes)
}
