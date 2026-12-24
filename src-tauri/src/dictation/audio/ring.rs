//! A single-producer single-consumer ring of samples between the WASAPI callback and the capture
//! worker: the callback only stores numbers — no lock, no allocation, no waiting. When the worker
//! falls behind by the whole ring the newest samples are dropped and counted.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

pub struct Ring {
    slots: Box<[AtomicU32]>,
    /// Total written / read; the index is `n & mask`. `usize` never wraps on 64-bit in practice,
    /// and wrapping arithmetic is right anyway (the capacity is a power of two).
    written: AtomicUsize,
    read: AtomicUsize,
    dropped: AtomicUsize,
}

impl Ring {
    pub fn new(at_least: usize) -> Ring {
        let cap = at_least.max(2).next_power_of_two();
        Ring {
            slots: (0..cap).map(|_| AtomicU32::new(0)).collect(),
            written: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
            dropped: AtomicUsize::new(0),
        }
    }

    /// Producer side only.
    pub fn push(&self, samples: impl Iterator<Item = f32>) {
        let mask = self.slots.len() - 1;
        let mut at = self.written.load(Ordering::Relaxed);
        let read = self.read.load(Ordering::Acquire);
        let mut dropped = 0;
        for s in samples {
            if at.wrapping_sub(read) == self.slots.len() {
                dropped += 1;
                continue;
            }
            self.slots[at & mask].store(s.to_bits(), Ordering::Relaxed);
            at = at.wrapping_add(1);
        }
        self.written.store(at, Ordering::Release);
        if dropped > 0 {
            self.dropped.fetch_add(dropped, Ordering::Relaxed);
        }
    }

    /// Consumer side only: append everything available to `out`.
    pub fn pop_into(&self, out: &mut Vec<f32>) {
        let mask = self.slots.len() - 1;
        let written = self.written.load(Ordering::Acquire);
        let mut at = self.read.load(Ordering::Relaxed);
        out.reserve(written.wrapping_sub(at));
        while at != written {
            out.push(f32::from_bits(self.slots[at & mask].load(Ordering::Relaxed)));
            at = at.wrapping_add(1);
        }
        self.read.store(at, Ordering::Release);
    }

    pub fn dropped(&self) -> usize {
        self.dropped.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn overflow_keeps_the_oldest_and_counts_the_rest() {
        let r = Ring::new(4);
        r.push((0..6).map(|i| i as f32));
        let mut out = Vec::new();
        r.pop_into(&mut out);
        assert_eq!(out, [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(r.dropped(), 2);
        r.push([7.0, 8.0].into_iter());
        out.clear();
        r.pop_into(&mut out);
        assert_eq!(out, [7.0, 8.0], "goes on after an overflow, across the wrap");
    }

    #[test]
    fn two_threads_lose_and_reorder_nothing() {
        let r = Arc::new(Ring::new(1 << 12));
        const N: usize = 200_000;
        let w = r.clone();
        let producer = std::thread::spawn(move || {
            let mut i = 0;
            while i < N {
                let used = w.written.load(Ordering::Relaxed).wrapping_sub(w.read.load(Ordering::Acquire));
                if used + 160 > 1 << 12 {
                    std::thread::yield_now();
                    continue;
                }
                let end = (i + 160).min(N);
                w.push((i..end).map(|v| v as f32));
                i = end;
            }
        });
        let mut out = Vec::new();
        while out.len() < N {
            r.pop_into(&mut out);
        }
        producer.join().unwrap();
        assert!(out.iter().enumerate().all(|(i, v)| *v == i as f32));
        assert_eq!(r.dropped(), 0);
    }
}
