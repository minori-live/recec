//! Cycle-stepped NMOS MOS 6502. Every clock performs one external bus access.
#![no_std]

mod alu;
mod cpu;
mod decode;
mod ops;

pub use cpu::Cpu;
pub use decode::is_official;

/// Reads may have side effects, including dummy reads and opcode prefetches.
pub trait Bus {
    fn read(&mut self, address: u16) -> u8;
    fn write(&mut self, address: u16, value: u8);
}

pub const CARRY: u8 = 1 << 0;
pub const ZERO: u8 = 1 << 1;
pub const INTERRUPT_DISABLE: u8 = 1 << 2;
pub const DECIMAL: u8 = 1 << 3;
/// Only set in status bytes stacked by PHP and BRK.
pub const BREAK: u8 = 1 << 4;
pub const UNUSED: u8 = 1 << 5;
pub const OVERFLOW: u8 = 1 << 6;
pub const NEGATIVE: u8 = 1 << 7;

/// Architectural state at an instruction boundary. Bit 5 of P reads as one,
/// bit 4 as zero. Neither bit has a physical latch on the NMOS processor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Registers {
    pub pc: u16,
    pub sp: u8,
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub p: u8,
}

impl Registers {
    pub fn flag(&self, flag: u8) -> bool {
        self.p & flag != 0
    }

    fn set_flag(&mut self, flag: u8, set: bool) {
        if set {
            self.p |= flag;
        } else {
            self.p &= !flag;
        }
    }

    fn set_nz(&mut self, value: u8) {
        self.set_flag(ZERO, value == 0);
        self.set_flag(NEGATIVE, value & NEGATIVE != 0);
    }

    fn restore_status(&mut self, value: u8) {
        self.p = (value | UNUSED) & !BREAK;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// The JAM byte that stopped instruction stepping. Reset unlocks the CPU.
pub struct InvalidOpcode {
    pub pc: u16,
    pub opcode: u8,
}

impl core::fmt::Display for InvalidOpcode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "NMOS 6502 jammed on ${:02X} at ${:04X} (reset required)",
            self.opcode, self.pc
        )
    }
}

impl core::error::Error for InvalidOpcode {}
