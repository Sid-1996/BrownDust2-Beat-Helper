//! The memory ring buffer of the events.

/// One remembered event.
#[derive(Clone, Debug)]
pub struct Record {
    /// Milliseconds since the epoch.
    pub at_ms: u64,
    /// The kind of the event.
    pub kind: crate::engine::events::EventKind,
    /// The details of the event.
    pub detail: String,
}

/// The last events, oldest first.
///
/// The buffer never grows: when it is full the oldest entry is dropped, so
/// a long session cannot eat memory.
#[derive(Debug)]
pub struct Ring {
    records: std::collections::VecDeque<Record>,
    capacity: usize,
}

impl Ring {
    /// A ring buffer that keeps `capacity` events.
    pub fn new(capacity: usize) -> Ring {
        Ring {
            records: std::collections::VecDeque::with_capacity(capacity.min(1024)),
            capacity,
        }
    }

    /// Remember an event, dropping the oldest one when the buffer is full.
    pub fn push(&mut self, record: Record) {
        while self.records.len() >= self.capacity {
            self.records.pop_front();
        }
        self.records.push_back(record);
    }

    /// The last `max` events, oldest first.
    pub fn snapshot(&self, max: usize) -> Vec<Record> {
        let skip = self.records.len().saturating_sub(max);
        self.records.iter().skip(skip).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::events::EventKind;

    fn record(n: u64) -> Record {
        Record {
            at_ms: n,
            kind: EventKind::Log,
            detail: format!("event {n}"),
        }
    }

    #[test]
    fn the_oldest_event_is_dropped_when_the_buffer_is_full() {
        let mut ring = Ring::new(3);
        for n in 0..5 {
            ring.push(record(n));
        }
        assert_eq!(ring.snapshot(10).len(), 3);
        let kept: Vec<u64> = ring.snapshot(10).iter().map(|r| r.at_ms).collect();
        assert_eq!(kept, vec![2, 3, 4], "the two oldest events are gone");
    }

    #[test]
    fn the_order_is_kept() {
        let mut ring = Ring::new(8);
        for n in 0..4 {
            ring.push(record(n));
        }
        let kept: Vec<u64> = ring.snapshot(10).iter().map(|r| r.at_ms).collect();
        assert_eq!(kept, vec![0, 1, 2, 3]);
    }

    #[test]
    fn the_snapshot_is_limited_to_the_last_events() {
        let mut ring = Ring::new(8);
        for n in 0..8 {
            ring.push(record(n));
        }
        let kept: Vec<u64> = ring.snapshot(3).iter().map(|r| r.at_ms).collect();
        assert_eq!(kept, vec![5, 6, 7]);
    }
}
