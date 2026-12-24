//! The PL cache: 16 Ki words, lines of 8 words, 2 ways, least recently
//! used, write-through with no allocation on a write
//! (docs/mem-path-experiment.md, "Decisions"). `tb/cachesim` has the same
//! rules for more sizes.

const LINE: u32 = 8;
const SETS: u32 = 1024;

pub struct Cache {
    /// The line in each way, the most recently used way first.
    sets: Vec<[u32; 2]>,
}

impl Default for Cache {
    fn default() -> Self {
        Cache {
            sets: vec![[u32::MAX; 2]; SETS as usize],
        }
    }
}

impl Cache {
    /// A read. Returns true for a miss, which loads the line.
    pub fn read(&mut self, a: u32) -> bool {
        let line = a / LINE;
        let s = &mut self.sets[(line % SETS) as usize];
        let miss = !s.contains(&line);
        if s[0] != line {
            *s = [line, s[0]];
        }
        miss
    }

    /// A write of the PS: the line is not valid after it.
    pub fn invalidate(&mut self, a: u32) {
        let line = a / LINE;
        for w in &mut self.sets[(line % SETS) as usize] {
            if *w == line {
                *w = u32::MAX;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // By hand: the words 0, 8192 and 16384 are in the same set of 2 ways.
    #[test]
    fn the_least_recently_used_way_goes() {
        let mut c = Cache::default();
        assert!(c.read(0));
        assert!(!c.read(7));
        assert!(c.read(8));
        assert!(c.read(8192));
        assert!(!c.read(0));
        assert!(c.read(16384)); // replaces 8192
        assert!(!c.read(0));
        assert!(c.read(8192)); // replaces 16384
        assert!(!c.read(0));
        c.invalidate(3);
        assert!(c.read(0));
    }
}
