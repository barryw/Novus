//! Checked source planes for graphics.library planar blits.

/// One source plane. Amiga graphics treats zero and all-one plane pointers as
/// constant planes; pixel data must stay borrowed until the blit completes.
#[derive(Clone, Copy)]
pub enum PlanarPlane<'a> {
    /// Word-aligned rows of packed most-significant-bit-first pixels.
    Pixels(&'a [u8]),
    /// Every source bit is zero.
    Zero,
    /// Every source bit is one.
    One,
}

/// Eight validated source bitplanes for a synchronous screen blit.
pub struct PlanarSource<'a> {
    pub(crate) planes: [PlanarPlane<'a>; 8],
    pub(crate) width: u16,
    pub(crate) height: u16,
    pub(crate) row_bytes: u16,
}

impl<'a> PlanarSource<'a> {
    /// Validate 16-pixel-aligned rows and all borrowed plane spans.
    pub fn new(width: u16, height: u16, planes: [PlanarPlane<'a>; 8]) -> Option<Self> {
        if width == 0 || height == 0 || width > i16::MAX as u16 || height > i16::MAX as u16 {
            return None;
        }
        let row_bytes = usize::from(width).div_ceil(16).checked_mul(2)?;
        let required = row_bytes.checked_mul(usize::from(height))?;
        for plane in &planes {
            if let PlanarPlane::Pixels(bytes) = plane {
                if bytes.len() < required || bytes.as_ptr() as usize & 1 != 0 {
                    return None;
                }
            }
        }
        Some(Self { planes, width, height, row_bytes: u16::try_from(row_bytes).ok()? })
    }
}

#[cfg(test)]
mod tests {
    use super::{PlanarPlane, PlanarSource};

    #[test]
    fn validates_padded_planes_and_rejects_short_or_unaligned_data() {
        #[repr(align(2))]
        struct Aligned([u8; 33]);
        let bytes = Aligned([0; 33]);
        let plane = &bytes.0[..32];
        let mut planes = [PlanarPlane::Zero; 8];
        planes[0] = PlanarPlane::Pixels(plane);
        let source = PlanarSource::new(17, 8, planes).unwrap();
        assert_eq!((source.width, source.height, source.row_bytes), (17, 8, 4));
        assert!(matches!(source.planes[0], PlanarPlane::Pixels(p) if p == plane));
        planes[0] = PlanarPlane::Pixels(&plane[..31]);
        assert!(PlanarSource::new(17, 8, planes).is_none());
        planes[0] = PlanarPlane::Pixels(&bytes.0[1..]);
        assert!(PlanarSource::new(17, 8, planes).is_none());
        planes[0] = PlanarPlane::One;
        planes[7] = PlanarPlane::Pixels(&plane[..31]);
        assert!(PlanarSource::new(17, 8, planes).is_none());
        for (width, height) in [(0, 8), (1, 0), (32768, 1), (1, 32768)] {
            assert!(PlanarSource::new(width, height, [PlanarPlane::One; 8]).is_none());
        }
    }
}
