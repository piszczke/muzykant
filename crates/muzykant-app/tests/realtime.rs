//! The audio callback must not touch the heap.
#![allow(unsafe_code)]

use muzykant_app::{input::Feed, speaker::Drain};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::{Arc, atomic::AtomicU64, atomic::Ordering},
};

struct Counting;

thread_local! {
    static CALLS: Cell<u64> = const { Cell::new(0) };
}

fn count() {
    CALLS.with(|c| c.set(c.get() + 1));
}

// SAFETY: every call goes straight to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count();
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn feeding_the_ring_never_allocates_even_when_it_is_full() {
    let (producer, mut consumer) = rtrb::RingBuffer::new(1000);
    let dropouts = Arc::new(AtomicU64::new(0));
    let mut feed = Feed::new(producer, Arc::clone(&dropouts));
    let stereo: Vec<i16> = (0..960).map(|i| if i % 2 == 0 { 16_384 } else { -1 }).collect();
    let before = CALLS.with(Cell::get);
    assert!(before > 0, "the counter works");
    for _ in 0..3 {
        feed.write(&stereo, 2);
    }
    assert_eq!(CALLS.with(Cell::get), before);
    // Two blocks of 480 frames fit, the third is cut and counted once.
    assert_eq!(dropouts.load(Ordering::Relaxed), 1);
    assert_eq!(consumer.slots(), 1000);
    assert_eq!(consumer.pop(), Ok(0.5), "left channel only");
}

#[test]
fn playing_never_allocates_and_ends_in_silence() {
    let (mut producer, consumer) = rtrb::RingBuffer::new(10);
    for _ in 0..10 {
        producer.push(0.5).unwrap();
    }
    let mut drain = Drain::new(consumer);
    let mut stereo = [1i16; 24];
    let before = CALLS.with(Cell::get);
    drain.fill(&mut stereo, 2);
    assert_eq!(CALLS.with(Cell::get), before);
    assert_eq!((stereo[0], stereo[19], stereo[20], stereo[23]), (16_384, 16_384, 0, 0));
}
