//! CEC-I has one 50-pin connector jumpered to slot 1, 2, 4, 5 or 7.
//! Slots 3 and 6 serve the Chinese system and disk controller respectively.
//! The board applies INTCXROM before forwarding accesses here.

use alloc::{boxed::Box, vec::Vec};
use core::fmt;

const PAGE: usize = 256;
const EXTENDED: usize = PAGE + 2048;

#[derive(Debug)]
pub struct Error(&'static str);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl core::error::Error for Error {}

enum Card {
    /// Firmware carrier with 16 read/write data latches. This does not infer
    /// the electronics of an arbitrary peripheral from its firmware bytes.
    Rom {
        data: Box<[u8]>,
        ports: [u8; 16],
    },
    Printer {
        ready: u64,
    },
}

#[derive(Default)]
pub struct Expansion {
    installed: Option<(u8, Card)>,
    selected: bool,
    output: Vec<u8>,
}

impl Expansion {
    fn install(&mut self, slot: u8, card: Card) -> Result<(), Error> {
        if !matches!(slot, 1 | 2 | 4 | 5 | 7) {
            return Err(Error("CEC-I expansion slot must be 1, 2, 4, 5 or 7"));
        }
        self.installed = Some((slot, card));
        self.selected = false;
        Ok(())
    }

    /// A Cn00 page, optionally followed by the C800–CFFF bank.
    pub fn mount(&mut self, slot: u8, bytes: &[u8]) -> Result<(), Error> {
        if !matches!(bytes.len(), PAGE | EXTENDED) {
            return Err(Error("expected a 256 or 2304 byte card image"));
        }
        self.install(
            slot,
            Card::Rom {
                data: bytes.into(),
                ports: [0; 16],
            },
        )
    }

    /// Parallel printer with an ASCII COUT routine and an 8-bit data latch.
    pub fn printer(&mut self, slot: u8) -> Result<(), Error> {
        self.install(slot, Card::Printer { ready: 0 })
    }

    pub fn eject(&mut self, slot: u8) {
        if matches!(self.installed, Some((n, _)) if n == slot) {
            self.installed = None;
            self.selected = false;
        }
    }

    pub fn reset(&mut self) {
        self.selected = false;
        if let Some((_, card)) = &mut self.installed {
            match card {
                Card::Rom { ports, .. } => ports.fill(0),
                Card::Printer { ready } => *ready = 0,
            }
        }
    }

    pub fn printout(&self) -> &[u8] {
        &self.output
    }

    pub fn clear_printout(&mut self) {
        self.output.clear();
    }

    /// DEVSEL and IOSEL respond on both reads and writes. None means that
    /// the slot does not own this access and the board supplies the value.
    pub fn access(&mut self, address: u16, value: Option<u8>, cycle: u64) -> Option<u8> {
        let (slot, card) = self.installed.as_mut()?;
        let io = 0x80 + *slot * 16;
        match address {
            0xc090..=0xc0ff if address as u8 & 0xf0 == io => {
                let port = usize::from(address & 15);
                match card {
                    Card::Rom { ports, .. } => {
                        if let Some(byte) = value {
                            ports[port] = byte;
                        }
                        Some(ports[port])
                    }
                    Card::Printer { ready } => {
                        if let Some(byte) = value {
                            self.output.push(byte);
                            *ready = cycle.saturating_add(16);
                        }
                        Some(u8::from(cycle < *ready) << 7)
                    }
                }
            }
            0xc100..=0xc7ff if (address >> 8) as u8 == 0xc0 + *slot => {
                let index = usize::from(address & 255);
                match card {
                    Card::Rom { data, .. } => {
                        self.selected = data.len() == EXTENDED;
                        Some(data[index])
                    }
                    Card::Printer { ready } => {
                        // U35 polls $C1C1 before each graphics byte. The hardware
                        // reference also documents the BUSY signal at $C1C4.
                        if matches!(index, 0xc1 | 0xc4) {
                            return Some(u8::from(cycle < *ready) << 7);
                        }
                        // Strip the display bit only in the PR#n text driver.
                        let page = 0xc0 + *slot;
                        let driver = [
                            0x08, 0x48, 0x29, 0x7f, // PHP; PHA; AND #$7F
                            0x2c, 0xc1, page, 0x30, 0xfb, // BIT $CnC1; BMI wait
                            0x8d, io, 0xc0, // STA data
                            0x68, 0x28, 0x60, // PLA; PLP; RTS
                        ];
                        Some(driver.get(index).copied().unwrap_or(0xff))
                    }
                }
            }
            0xc800..=0xcfff if self.selected => {
                if address == 0xcfff {
                    self.selected = false;
                }
                match card {
                    Card::Rom { data, .. } => Some(data[PAGE + usize::from(address - 0xc800)]),
                    Card::Printer { .. } => None,
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{board::Board, mos6502::Bus, rom::Roms};

    #[test]
    fn one_socket_with_jumper_selects_one_io_block_and_one_rom_page() {
        let mut bus = Expansion::default();
        for n in [1u8, 2, 4, 5, 7] {
            let io = 0xc080 + (u16::from(n) << 4);
            let page = 0xc000 + (u16::from(n) << 8);
            bus.mount(n, &[n; PAGE]).unwrap();
            assert_eq!(bus.access(page + 42, None, 0), Some(n));
            assert_eq!(bus.access(0xc800, None, 0), None);
            bus.access(io + 15, Some(0xab), 0);
            assert_eq!(bus.access(io + 15, None, 0), Some(0xab));
            assert_eq!(bus.access(io, None, 0), Some(0));
            bus.reset();
            assert_eq!(bus.access(io + 15, None, 0), Some(0));
        }
        assert_eq!(bus.access(0xc100, None, 0), None);
        assert_eq!(bus.access(0xc090, None, 0), None);
        for reserved in [0, 3, 6, 8, 255] {
            assert!(bus.printer(reserved).is_err());
        }
        assert!(bus.mount(7, &[0; PAGE + 1]).is_err());
        assert_eq!(bus.access(0xc700, None, 0), Some(7));
    }

    #[test]
    fn expansion_bank_is_released_on_cfff_reset_or_removal() {
        let mut bus = Board::new(Roms::blank());
        let mut bytes = [0x01; EXTENDED];
        bytes[PAGE] = 0x02;
        bytes[EXTENDED - 1] = 0x03;
        bus.expansion.mount(2, &bytes).unwrap();
        assert_eq!(bus.read(0xc800), 0);
        assert_eq!(bus.read(0xc2ff), 1);
        assert_eq!(bus.read(0xc800), 2);
        assert_eq!(bus.read(0xcfff), 3);
        assert_eq!(bus.read(0xc800), 0);
        bus.write(0xc200, 0);
        assert_eq!(bus.read(0xc800), 2);
        // The internal ROM shadows the card but CFFF still releases it.
        bus.write(0xc007, 0);
        assert_eq!(bus.read(0xc800), 0);
        bus.write(0xcfff, 0);
        bus.write(0xc006, 0);
        assert_eq!(bus.read(0xc800), 0);
        bus.read(0xc200);
        bus.reset();
        assert_eq!(bus.read(0xc800), 0);
        bus.read(0xc200);
        bus.expansion.eject(2);
        assert_eq!(bus.read(0xc800), 0);
        assert_eq!(bus.read(0xc200), 0);
    }

    #[test]
    fn printer_busy_and_paper_have_independent_lifetimes() {
        let mut bus = Expansion::default();
        bus.printer(1).unwrap();
        bus.access(0xc090, Some(0xc1), 10);
        assert_eq!(bus.access(0xc090, None, 11), Some(0x80));
        assert_eq!(bus.access(0xc1c1, None, 11), Some(0x80));
        assert_eq!(bus.access(0xc1c4, None, 11), Some(0x80));
        assert_eq!(bus.access(0xc090, None, 26), Some(0));
        assert_eq!(bus.access(0xc1c1, None, 26), Some(0));
        bus.reset();
        assert_eq!(bus.printout(), &[0xc1]);
        bus.clear_printout();
        assert!(bus.printout().is_empty());
    }
}
