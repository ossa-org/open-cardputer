//! The device has no free block for a second picture of the screen: a build that asked for one
//! restarted when the picture of the password screen was taken.

use std::alloc::System;

use open_cardputer_board::probe;
use open_cardputer_face::{HEIGHT, WIDTH};
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

#[test]
fn a_picture_is_sent_without_a_second_one_in_memory() {
    let pixels: Vec<u16> = (0..WIDTH * HEIGHT).map(|i| i as u16).collect();
    let mut sent = 0;
    let region = Region::new(GLOBAL);
    probe::locked(|piece| sent += piece.len());
    assert!(probe::encode(&pixels, |piece| sent += piece.len()));
    let taken = region.change().bytes_allocated;
    assert!(sent > WIDTH * HEIGHT * 3);
    assert!(taken < 1024, "{taken} bytes");
}
