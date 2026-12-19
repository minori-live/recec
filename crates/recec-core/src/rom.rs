//! Raw chip contents. File I/O, provenance and selection belong to the host.
use alloc::boxed::Box;
use core::fmt;

pub struct Roms {
    pub u7: Box<[u8; 32768]>,
    pub u35: Box<[u8; 32768]>,
    pub u13: Box<[u8; 4096]>,
    pub u26: Box<[u8; 2048]>,
    pub u33: Box<[u8; 131072]>,
    pub u34: Box<[u8; 131072]>,
}

#[derive(Debug)]
pub struct InvalidSize {
    chip: &'static str,
    expected: usize,
    actual: usize,
}

impl fmt::Display for InvalidSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: expected {} bytes, got {}",
            self.chip, self.expected, self.actual
        )
    }
}
impl core::error::Error for InvalidSize {}

fn chip<const N: usize>(name: &'static str, bytes: &[u8]) -> Result<Box<[u8; N]>, InvalidSize> {
    Box::<[u8]>::from(bytes)
        .try_into()
        .map_err(|_| InvalidSize {
            chip: name,
            expected: N,
            actual: bytes.len(),
        })
}

impl Roms {
    pub fn new(
        u7: &[u8],
        u35: &[u8],
        u13: &[u8],
        u26: &[u8],
        u33: &[u8],
        u34: &[u8],
    ) -> Result<Self, InvalidSize> {
        Ok(Self {
            u7: chip("U7", u7)?,
            u35: chip("U35", u35)?,
            u13: chip("U13", u13)?,
            u26: chip("U26", u26)?,
            u33: chip("U33", u33)?,
            u34: chip("U34", u34)?,
        })
    }

    #[cfg(test)]
    pub(crate) fn blank() -> Self {
        Self::new(
            &[0; 32768],
            &[0; 32768],
            &[0; 4096],
            &[0; 2048],
            &[0; 131072],
            &[0; 131072],
        )
        .unwrap()
    }
}
