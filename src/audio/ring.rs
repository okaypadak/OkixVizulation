use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

/// Safe, zero-allocation, lock-free stereo sample ring buffer for real-time audio.
/// Uses `AtomicU32` sample slots so producers never block on mutexes and never allocate.
pub struct AtomicStereoRing {
    left: Box<[AtomicU32]>,
    right: Box<[AtomicU32]>,
    mask: usize,
    write_pos: AtomicUsize,
}

impl AtomicStereoRing {
    pub fn new(capacity_pow2: usize) -> Self {
        let cap = capacity_pow2.next_power_of_two().max(64);
        let left = (0..cap).map(|_| AtomicU32::new(0.0_f32.to_bits())).collect();
        let right = (0..cap).map(|_| AtomicU32::new(0.0_f32.to_bits())).collect();
        Self {
            left,
            right,
            mask: cap - 1,
            write_pos: AtomicUsize::new(0),
        }
    }

    #[inline]
    pub fn push_stereo(&self, l: f32, r: f32) {
        let pos = self.write_pos.load(Ordering::Relaxed);
        let idx = pos & self.mask;
        self.left[idx].store(l.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
        self.right[idx].store(r.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
        self.write_pos.store(pos.wrapping_add(1), Ordering::Release);
    }

    #[inline]
    pub fn copy_recent_stereo(&self, out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len().min(out_r.len()).min(self.mask + 1);
        let end = self.write_pos.load(Ordering::Acquire);
        let start = end.wrapping_sub(n);
        for i in 0..n {
            let idx = start.wrapping_add(i) & self.mask;
            out_l[i] = f32::from_bits(self.left[idx].load(Ordering::Relaxed));
            out_r[i] = f32::from_bits(self.right[idx].load(Ordering::Relaxed));
        }
    }

    pub fn clear(&self) {
        let zero = 0.0_f32.to_bits();
        for s in self.left.iter() {
            s.store(zero, Ordering::Relaxed);
        }
        for s in self.right.iter() {
            s.store(zero, Ordering::Relaxed);
        }
    }
}

/// Safe lock-free Single-Producer Single-Consumer (SPSC) stereo FIFO for streaming playback.
pub struct StreamingStereoFifo {
    left: Box<[AtomicU32]>,
    right: Box<[AtomicU32]>,
    cap: usize,
    mask: usize,
    read_pos: AtomicUsize,
    write_pos: AtomicUsize,
}

impl StreamingStereoFifo {
    pub fn new(capacity_pow2: usize) -> Self {
        let cap = capacity_pow2.next_power_of_two().max(1024);
        let left = (0..cap).map(|_| AtomicU32::new(0)).collect();
        let right = (0..cap).map(|_| AtomicU32::new(0)).collect();
        Self {
            left,
            right,
            cap,
            mask: cap - 1,
            read_pos: AtomicUsize::new(0),
            write_pos: AtomicUsize::new(0),
        }
    }

    #[inline]
    pub fn available_write(&self) -> usize {
        let w = self.write_pos.load(Ordering::Relaxed);
        let r = self.read_pos.load(Ordering::Acquire);
        self.cap.saturating_sub(w.wrapping_sub(r))
    }

    #[inline]
    pub fn push(&self, l: f32, r_sample: f32) -> bool {
        let w = self.write_pos.load(Ordering::Relaxed);
        let r = self.read_pos.load(Ordering::Acquire);
        if w.wrapping_sub(r) >= self.cap {
            return false;
        }
        let idx = w & self.mask;
        self.left[idx].store(l.to_bits(), Ordering::Relaxed);
        self.right[idx].store(r_sample.to_bits(), Ordering::Relaxed);
        self.write_pos.store(w.wrapping_add(1), Ordering::Release);
        true
    }

    #[inline]
    pub fn pop(&self) -> Option<(f32, f32)> {
        let r = self.read_pos.load(Ordering::Relaxed);
        let w = self.write_pos.load(Ordering::Acquire);
        if r == w {
            return None;
        }
        let idx = r & self.mask;
        let l = f32::from_bits(self.left[idx].load(Ordering::Relaxed));
        let rv = f32::from_bits(self.right[idx].load(Ordering::Relaxed));
        self.read_pos.store(r.wrapping_add(1), Ordering::Release);
        Some((l, rv))
    }

    pub fn clear_by_producer(&self) {
        let w = self.write_pos.load(Ordering::Relaxed);
        self.read_pos.store(w, Ordering::Release);
    }
}
