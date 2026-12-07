//! The memory history: what share of chip and fast memory was free at each
//! update, and where those shares fall in a graph of a given height.

use std::collections::VecDeque;

/// Horizontal distance between two samples in the graph, in pixels.
pub const STEP: i16 = 2;

/// Free memory in thousandths of the total, 0 to 1000.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sample {
    pub chip: u16,
    pub fast: u16,
}

pub fn permille(free: u32, total: u32) -> u16 {
    if total == 0 { 0 } else { (free as u64 * 1000 / total as u64).min(1000) as u16 }
}

/// The row, counted from the top of a graph `height` pixels high, of a
/// share: none free is the bottom row, all free the top one.
pub fn level(permille: u16, height: i16) -> i16 {
    let span = (height - 1).max(0) as i32;
    (span - span * permille.min(1000) as i32 / 1000) as i16
}

/// How many samples a graph `width` pixels wide shows.
pub fn visible(width: i16) -> usize {
    if width < 1 { 0 } else { ((width - 1) / STEP + 1) as usize }
}

pub struct History {
    samples: VecDeque<Sample>,
    capacity: usize,
}

impl History {
    pub fn new(capacity: usize) -> History {
        History { samples: VecDeque::with_capacity(capacity), capacity }
    }

    pub fn push(&mut self, sample: Sample) {
        if self.samples.len() == self.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    /// The newest `count` samples, oldest first.
    pub fn latest(&self, count: usize) -> impl Iterator<Item = Sample> + '_ {
        self.samples.iter().skip(self.samples.len().saturating_sub(count)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_and_levels() {
        assert_eq!(permille(0, 0), 0);
        assert_eq!(permille(1, 2), 500);
        assert_eq!(permille(u32::MAX, u32::MAX), 1000);
        assert_eq!(permille(5, 4), 1000);
        assert_eq!(level(0, 50), 49);
        assert_eq!(level(1000, 50), 0);
        assert_eq!(level(500, 51), 25);
        assert_eq!(level(2000, 50), 0);
        assert_eq!(level(500, 0), 0);
        assert_eq!(visible(0), 0);
        assert_eq!(visible(1), 1);
        assert_eq!(visible(100), 50);
        assert_eq!(visible(101), 51);
    }

    #[test]
    fn history_keeps_the_newest() {
        let mut history = History::new(3);
        for chip in 0..5 {
            history.push(Sample { chip, fast: 0 });
        }
        assert_eq!(history.len(), 3);
        let chips: Vec<u16> = history.latest(2).map(|sample| sample.chip).collect();
        assert_eq!(chips, [3, 4]);
        assert_eq!(history.latest(10).count(), 3);
    }
}
