//! The play queue: the tracks in their order, what plays now, shuffle and repeat.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn next(self) -> Self {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Queue {
    /// Paths, in the order they were added (this is the list shown).
    pub items: Vec<String>,
    /// The play order: indexes into `items` (in order, or shuffled).
    order: Vec<usize>,
    /// Where in `order` we are.
    pos: Option<usize>,
    pub shuffle: bool,
    pub repeat: Repeat,
    seed: u64,
}

impl Queue {
    fn rand(&mut self, n: usize) -> usize {
        // xorshift: enough for shuffling a playlist.
        if self.seed == 0 {
            self.seed = 0x2545_F491_4F6C_DD1D;
        }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed % n.max(1) as u64) as usize
    }

    pub fn seed(&mut self, s: u64) {
        self.seed = s | 1;
    }

    /// The index in `items` of what plays now.
    pub fn current(&self) -> Option<usize> {
        self.pos.and_then(|p| self.order.get(p).copied())
    }

    pub fn current_path(&self) -> Option<&str> {
        self.current().map(|i| self.items[i].as_str())
    }

    /// Rebuilds the order around the current item.
    fn reorder(&mut self) {
        let cur = self.current();
        let mut order: Vec<usize> = (0..self.items.len()).collect();
        if self.shuffle {
            for i in (1..order.len()).rev() {
                let j = self.rand(i + 1);
                order.swap(i, j);
            }
            if let Some(c) = cur {
                let at = order.iter().position(|&x| x == c).unwrap();
                order.remove(at);
                order.insert(0, c);
            }
        }
        self.pos = cur.and_then(|c| order.iter().position(|&x| x == c));
        self.order = order;
    }

    /// A new queue; `start` plays first.
    pub fn set(&mut self, items: Vec<String>, start: usize) {
        self.items = items;
        self.order = (0..self.items.len()).collect();
        self.pos = (start < self.items.len()).then_some(start);
        self.reorder();
    }

    /// Adds at the end; returns its index.
    pub fn add(&mut self, path: &str) -> usize {
        self.items.push(path.to_string());
        let i = self.items.len() - 1;
        if self.shuffle {
            let from = self.pos.map(|p| p + 1).unwrap_or(0);
            let at = from + self.rand(self.order.len() - from + 1);
            self.order.insert(at, i);
        } else {
            self.order.push(i);
        }
        i
    }

    /// Makes item `i` the current one.
    pub fn jump(&mut self, i: usize) {
        self.pos = self.order.iter().position(|&x| x == i);
    }

    pub fn remove(&mut self, i: usize) {
        if i >= self.items.len() {
            return;
        }
        let cur = self.current();
        self.items.remove(i);
        let at = self.order.iter().position(|&x| x == i).unwrap();
        self.order.remove(at);
        for x in &mut self.order {
            if *x > i {
                *x -= 1;
            }
        }
        self.pos = match (cur, self.pos) {
            (Some(c), _) if c == i => (at < self.order.len()).then_some(at),
            (_, Some(p)) if at < p => Some(p - 1),
            (_, p) => p,
        };
    }

    pub fn clear(&mut self) {
        *self = Queue { shuffle: self.shuffle, repeat: self.repeat, seed: self.seed, ..Queue::default() };
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if self.shuffle != on {
            self.shuffle = on;
            self.reorder();
        }
    }

    /// The next item: `auto` when the track ended by itself (repeat-one plays it again).
    pub fn next(&mut self, auto: bool) -> Option<usize> {
        let p = self.pos?;
        if auto && self.repeat == Repeat::One {
            return self.current();
        }
        if p + 1 < self.order.len() {
            self.pos = Some(p + 1);
        } else if self.repeat != Repeat::Off && !self.order.is_empty() {
            if self.shuffle {
                self.pos = None;
                self.reorder();
            }
            self.pos = Some(0);
        } else {
            return None;
        }
        self.current()
    }

    pub fn previous(&mut self) -> Option<usize> {
        let p = self.pos?;
        self.pos = Some(if p > 0 {
            p - 1
        } else if self.repeat == Repeat::All {
            self.order.len() - 1
        } else {
            0
        });
        self.current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(n: usize) -> Queue {
        let mut q = Queue::default();
        q.set((0..n).map(|i| format!("{i}.mp3")).collect(), 0);
        q
    }

    #[test]
    fn in_order_with_repeat() {
        let mut a = q(3);
        assert_eq!((a.next(true), a.next(true), a.next(true)), (Some(1), Some(2), None));
        let mut a = q(3);
        a.repeat = Repeat::All;
        a.jump(2);
        assert_eq!(a.next(true), Some(0));
        a.repeat = Repeat::One;
        assert_eq!(a.next(true), Some(0), "the same again when it ended by itself");
        assert_eq!(a.next(false), Some(1), "but Next goes on");
        a.repeat = Repeat::Off;
        assert_eq!((a.previous(), a.previous()), (Some(0), Some(0)));
    }

    #[test]
    fn shuffle_plays_everything_once_starting_with_the_current() {
        let mut a = q(20);
        a.seed(12345);
        a.jump(7);
        a.set_shuffle(true);
        assert_eq!(a.current(), Some(7));
        let mut seen = vec![7];
        while let Some(i) = a.next(true) {
            seen.push(i);
        }
        let mut sorted = seen.clone();
        sorted.sort();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
        assert_ne!(seen, (0..20).collect::<Vec<_>>(), "not in order");
        a.jump(3);
        a.set_shuffle(false);
        assert_eq!(a.next(true), Some(4), "back in order from where it is");
    }

    #[test]
    fn adding_and_removing_keep_the_current() {
        let mut a = q(4);
        a.jump(2);
        a.remove(0);
        assert_eq!(a.current_path(), Some("2.mp3"));
        a.remove(1); // the current one: the next takes its place
        assert_eq!(a.current_path(), Some("3.mp3"));
        let i = a.add("új.mp3");
        assert_eq!(a.items[i], "új.mp3");
        assert_eq!(a.next(true).map(|i| a.items[i].as_str()), Some("új.mp3"));
        a.clear();
        assert!(a.items.is_empty() && a.current().is_none() && a.next(true).is_none());
    }
}
