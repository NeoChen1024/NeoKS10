//! The guest memory (docs/memory-word.md, "The PS side").
//!
//! All code reaches the guest memory through [`Memory`]. It gives the
//! data of a word by index, and it changes a word only through its
//! methods, so that the check bits of a word follow its data.

use std::ops::Index;

use pdp10::W36;

/// The main memory of the KS10: its words, from address 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Memory {
    words: Vec<W36>,
}

impl Memory {
    /// A memory of `n` words of 0.
    pub fn new(n: usize) -> Self {
        Memory {
            words: vec![W36::ZERO; n],
        }
    }

    /// The number of words.
    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// The data of each word, as stored.
    pub fn data(&self) -> &[W36] {
        &self.words
    }

    /// The data of word `a`, or `None` past the end of the memory.
    pub fn get(&self, a: usize) -> Option<W36> {
        self.words.get(a).copied()
    }

    /// Store `w` in word `a`. Returns false past the end of the memory.
    #[inline]
    pub fn set(&mut self, a: usize, w: W36) -> bool {
        match self.words.get_mut(a) {
            Some(m) => {
                *m = w;
                true
            }
            None => false,
        }
    }

    /// Store `ws` from word `a` on. The words past the end are lost.
    pub fn set_from(&mut self, a: usize, ws: &[W36]) {
        for (k, &w) in ws.iter().enumerate() {
            self.set(a + k, w);
        }
    }
}

impl From<Vec<W36>> for Memory {
    fn from(words: Vec<W36>) -> Self {
        Memory { words }
    }
}

impl Index<usize> for Memory {
    type Output = W36;

    /// The data of word `a`, as stored.
    #[inline]
    fn index(&self, a: usize) -> &W36 {
        &self.words[a]
    }
}

impl Index<std::ops::Range<usize>> for Memory {
    type Output = [W36];

    fn index(&self, r: std::ops::Range<usize>) -> &[W36] {
        &self.words[r]
    }
}
