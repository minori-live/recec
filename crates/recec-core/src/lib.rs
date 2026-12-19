//! CEC-I, experimental CEC-IA and CEC-2000 hardware, plus a flat 6502 test bench.
//!
//! ```
//! use recec_core::{FlatBus, mos6502::Cpu};
//!
//! let mut bus = FlatBus::default();
//! bus.ram[0xfffc..=0xfffd].copy_from_slice(&0x8000u16.to_le_bytes());
//! bus.ram[0x8000..=0x8003].copy_from_slice(&[0xa9, 42, 0x85, 0x10]); // LDA #42, STA $10
//! let mut cpu = Cpu::new();
//! assert_eq!(cpu.step(&mut bus), Ok(7)); // RESET
//! assert_eq!(cpu.step(&mut bus), Ok(2));
//! assert_eq!(cpu.step(&mut bus), Ok(3));
//! assert_eq!(bus.ram[0x10], 42);
//! assert_eq!(bus.cycles(), 12);
//! ```
#![no_std]

extern crate alloc;

pub use board::{IaMemory, Model};
pub use recec_6502 as mos6502;
pub mod board;
pub mod cassette;
pub mod cec;
pub mod demo;
pub mod disk;
pub mod expansion;
pub mod ia_demo;
mod pal;
pub mod rom;
pub mod screen;
pub mod sound;
pub mod video;

/// Flat, writable memory for processor tests and standalone subroutines.
/// Direct host access to RAM does not advance the clock.
pub struct FlatBus {
    pub ram: [u8; 65536],
    cycles: u64,
}

impl Default for FlatBus {
    fn default() -> Self {
        Self {
            ram: [0; 65536],
            cycles: 0,
        }
    }
}

impl FlatBus {
    pub fn cycles(&self) -> u64 {
        self.cycles
    }
}

impl mos6502::Bus for FlatBus {
    fn read(&mut self, address: u16) -> u8 {
        self.cycles += 1;
        self.ram[usize::from(address)]
    }

    fn write(&mut self, address: u16, value: u8) {
        self.cycles += 1;
        self.ram[usize::from(address)] = value;
    }
}
