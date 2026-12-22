pub(crate) struct FillSpec {
    pub words_per_row: usize,
    pub colors: [u16; 8],
}

impl FillSpec {
    pub fn new(indexed: bool) -> Self {
        if indexed {
            Self {
                words_per_row: 360,
                colors: [0x0101, 0x0202, 0x0303, 0x0404, 0x0505, 0x0606, 0x0707, 0x0808],
            }
        } else {
            Self {
                words_per_row: 720,
                colors: [0xf800, 0x07e0, 0x001f, 0xffff, 0x0000, 0xffe0, 0x07ff, 0xf81f],
            }
        }
    }

    pub fn bar_words(&self) -> usize { self.words_per_row * 60 }
    pub fn last_first_row(&self) -> usize { self.words_per_row - 1 }
    pub fn last_bar(&self) -> usize { self.bar_words() - 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_layout_matches_assembly_and_vram_bounds() {
        for (indexed, words) in [(false, 720), (true, 360)] {
            let spec = FillSpec::new(indexed);
            assert_eq!(spec.words_per_row, words);
            assert_eq!(spec.last_first_row(), words - 1);
            assert_eq!(spec.last_bar(), words * 60 - 1);
            assert_eq!(spec.bar_words() * 8 * 2, if indexed { 345_600 } else { 691_200 });
            assert!(spec.bar_words() * 8 * 2 <= 2 * 1024 * 1024);
            assert!(spec.colors.iter().all(|&color| color != 0xdead));
        }
    }
}
