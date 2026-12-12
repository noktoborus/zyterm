#![cfg(feature = "tokio")]

use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;
use zyt_bytes::ByteSwap;

#[derive(Default)]
struct Wakes(AtomicUsize);

impl Wake for Wakes {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn data_survives_cancellation_and_wakes_once() {
    let swap = ByteSwap::with_capacity(8);
    let wakes = Arc::new(Wakes::default());
    let waker = Waker::from(wakes.clone());
    let mut cx = Context::from_waker(&waker);
    {
        let mut data = pin!(swap.wait_for_data());
        assert!(data.as_mut().poll(&mut cx).is_pending());
        swap.clear();
        swap.set_size(8);
        assert_eq!(wakes.0.load(Ordering::Relaxed), 0);
        swap.fill(&mut [0; 8], Duration::ZERO, |buf| {
            buf[0] = 1;
            Ok::<_, ()>(1)
        })
        .unwrap();
        swap.push(&[2]);
        assert_eq!(wakes.0.load(Ordering::Relaxed), 1);
    }
    assert_eq!(pin!(swap.wait_for_data()).poll(&mut cx), Poll::Ready(true));
    let mut bytes = Vec::new();
    swap.take_into(&mut bytes);
    assert_eq!(bytes, [1, 2]);
    assert!(pin!(swap.wait_for_data()).poll(&mut cx).is_pending());
}

#[test]
fn space_tracks_both_takes_clear_and_resize() {
    let swap = ByteSwap::with_size(2);
    let wakes = Arc::new(Wakes::default());
    let waker = Waker::from(wakes.clone());
    let mut cx = Context::from_waker(&waker);
    let mut check = |change: fn(&ByteSwap), expected| {
        swap.set_size(2);
        swap.clear();
        swap.push(b"ab");
        let mut space = pin!(swap.wait_for_space());
        assert!(space.as_mut().poll(&mut cx).is_pending());
        change(&swap);
        assert_eq!(wakes.0.swap(0, Ordering::Relaxed), 1);
        assert_eq!(space.poll(&mut cx), Poll::Ready(expected));
    };
    check(|s| s.take_into(&mut Vec::new()), 2);
    check(|s| s.take_into_wait(&mut Vec::new(), Duration::ZERO), 2);
    check(ByteSwap::clear, 2);
    check(|s| s.set_size(4), 2);
    check(|s| s.set_size(0), usize::MAX);
}

#[test]
fn a_full_input_does_not_block_output_or_shutdown() {
    let rx = ByteSwap::with_size(4);
    let tx = ByteSwap::default();
    let mut cx = Context::from_waker(Waker::noop());
    assert_eq!(pin!(rx.wait_for_space()).poll(&mut cx), Poll::Ready(4));
    rx.set_size(2);
    rx.push(b"abcd");
    let mut space = pin!(rx.wait_for_space());
    assert!(space.as_mut().poll(&mut cx).is_pending());
    tx.push(b"key");
    assert_eq!(pin!(tx.wait_for_data()).poll(&mut cx), Poll::Ready(true));
    let mut bytes = Vec::new();
    tx.take_into_wait(&mut bytes, Duration::ZERO);
    assert_eq!(bytes, b"key");
    let mut data = pin!(tx.wait_for_data());
    assert!(data.as_mut().poll(&mut cx).is_pending());
    for _ in 0..2 {
        rx.wake();
        tx.wake();
    }
    assert_eq!(space.poll(&mut cx), Poll::Ready(0));
    assert_eq!(data.poll(&mut cx), Poll::Ready(false));
    rx.take_into(&mut bytes);
    assert_eq!(bytes, b"abcd");
}

#[test]
fn a_chunk_crosses_the_limit_without_losing_its_tail() {
    let swap = ByteSwap::with_size(3);
    let mut cx = Context::from_waker(Waker::noop());
    let mut chunk = &b"abcdef"[..];
    let mut received = Vec::new();
    swap.push(b"0");
    while !chunk.is_empty() {
        let Poll::Ready(room) = pin!(swap.wait_for_space()).poll(&mut cx) else {
            panic!("the previous turn left room");
        };
        assert!(room > 0);
        let (part, rest) = chunk.split_at(room.min(chunk.len()));
        swap.push(part);
        chunk = rest;
        assert!(swap.len() <= swap.size());
        let other = swap.clone();
        let bytes = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            other.take_into_wait(&mut bytes, Duration::ZERO);
            bytes
        })
        .join()
        .unwrap();
        received.extend(bytes);
    }
    assert_eq!(received, b"0abcdef");
}
