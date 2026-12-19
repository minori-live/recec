//! The decoder selects the cycle immediately following the opcode fetch.
//! Indices and normal store data are stable until that instruction ends.
use crate::cpu::{Access::*, Cycle, Cycle::*, Interrupt, PullOp};
use crate::ops::{ImpliedOp::*, ModifyOp::*, ReadOp::*};
use crate::{BREAK, CARRY, DECIMAL, INTERRUPT_DISABLE, NEGATIVE, OVERFLOW, Registers, ZERO};

/// Whether this byte encodes one of the 151 documented NMOS opcodes.
pub fn is_official(opcode: u8) -> bool {
    documented(opcode, Registers::default(), |_| ()).is_some()
}

pub(super) fn decode(opcode: u8, r: &Registers) -> Cycle {
    documented(opcode, *r, |first| first).unwrap_or_else(|| undocumented(opcode, r))
}

// Apply the handler inside each arm so instruction stepping can specialize
// the addressing mode and register operation at compile time.
#[inline(always)]
pub(super) fn documented<T>(opcode: u8, r: Registers, apply: impl FnOnce(Cycle) -> T) -> Option<T> {
    macro_rules! dispatch {
        ($($op:literal => $first:expr,)*) => {
            match opcode {
                $($op => Some(apply($first)),)*
                _ => None,
            }
        };
    }
    let (x, y) = (Some(r.x), Some(r.y));
    dispatch! {
        0x00 => Enter(Interrupt::Brk),
        0x01 => IndirectX(Read(Ora)),
        0x05 => ZeroPage(Read(Ora), None),
        0x06 => ZeroPage(Modify(Asl), None),
        0x08 => PushDummy(r.p | BREAK),
        0x09 => Immediate(Ora),
        0x0a => Accumulator(Asl),
        0x0d => Absolute(Read(Ora), None),
        0x0e => Absolute(Modify(Asl), None),

        0x10 => Branch(NEGATIVE, false),
        0x11 => IndirectY(Read(Ora)),
        0x15 => ZeroPage(Read(Ora), x),
        0x16 => ZeroPage(Modify(Asl), x),
        0x18 => Implied(SetFlag(CARRY, false)),
        0x19 => Absolute(Read(Ora), y),
        0x1d => Absolute(Read(Ora), x),
        0x1e => Absolute(Modify(Asl), x),

        0x20 => Jsr,
        0x21 => IndirectX(Read(And)),
        0x24 => ZeroPage(Read(Bit), None),
        0x25 => ZeroPage(Read(And), None),
        0x26 => ZeroPage(Modify(Rol), None),
        0x28 => PullDummy(PullOp::Status),
        0x29 => Immediate(And),
        0x2a => Accumulator(Rol),
        0x2c => Absolute(Read(Bit), None),
        0x2d => Absolute(Read(And), None),
        0x2e => Absolute(Modify(Rol), None),

        0x30 => Branch(NEGATIVE, true),
        0x31 => IndirectY(Read(And)),
        0x35 => ZeroPage(Read(And), x),
        0x36 => ZeroPage(Modify(Rol), x),
        0x38 => Implied(SetFlag(CARRY, true)),
        0x39 => Absolute(Read(And), y),
        0x3d => Absolute(Read(And), x),
        0x3e => Absolute(Modify(Rol), x),

        0x40 => PullDummy(PullOp::Rti),
        0x41 => IndirectX(Read(Eor)),
        0x45 => ZeroPage(Read(Eor), None),
        0x46 => ZeroPage(Modify(Lsr), None),
        0x48 => PushDummy(r.a),
        0x49 => Immediate(Eor),
        0x4a => Accumulator(Lsr),
        0x4c => Jump,
        0x4d => Absolute(Read(Eor), None),
        0x4e => Absolute(Modify(Lsr), None),

        0x50 => Branch(OVERFLOW, false),
        0x51 => IndirectY(Read(Eor)),
        0x55 => ZeroPage(Read(Eor), x),
        0x56 => ZeroPage(Modify(Lsr), x),
        0x58 => Implied(SetFlag(INTERRUPT_DISABLE, false)),
        0x59 => Absolute(Read(Eor), y),
        0x5d => Absolute(Read(Eor), x),
        0x5e => Absolute(Modify(Lsr), x),

        0x60 => PullDummy(PullOp::Rts),
        0x61 => IndirectX(Read(Adc)),
        0x65 => ZeroPage(Read(Adc), None),
        0x66 => ZeroPage(Modify(Ror), None),
        0x68 => PullDummy(PullOp::A),
        0x69 => Immediate(Adc),
        0x6a => Accumulator(Ror),
        0x6c => JumpIndirect,
        0x6d => Absolute(Read(Adc), None),
        0x6e => Absolute(Modify(Ror), None),

        0x70 => Branch(OVERFLOW, true),
        0x71 => IndirectY(Read(Adc)),
        0x75 => ZeroPage(Read(Adc), x),
        0x76 => ZeroPage(Modify(Ror), x),
        0x78 => Implied(SetFlag(INTERRUPT_DISABLE, true)),
        0x79 => Absolute(Read(Adc), y),
        0x7d => Absolute(Read(Adc), x),
        0x7e => Absolute(Modify(Ror), x),

        0x81 => IndirectX(Store(r.a)),
        0x84 => ZeroPage(Store(r.y), None),
        0x85 => ZeroPage(Store(r.a), None),
        0x86 => ZeroPage(Store(r.x), None),
        0x88 => Implied(Dey),
        0x8a => Implied(Txa),
        0x8c => Absolute(Store(r.y), None),
        0x8d => Absolute(Store(r.a), None),
        0x8e => Absolute(Store(r.x), None),

        0x90 => Branch(CARRY, false),
        0x91 => IndirectY(Store(r.a)),
        0x94 => ZeroPage(Store(r.y), x),
        0x95 => ZeroPage(Store(r.a), x),
        0x96 => ZeroPage(Store(r.x), y),
        0x98 => Implied(Tya),
        0x99 => Absolute(Store(r.a), y),
        0x9a => Implied(Txs),
        0x9d => Absolute(Store(r.a), x),

        0xa0 => Immediate(Ldy),
        0xa1 => IndirectX(Read(Lda)),
        0xa2 => Immediate(Ldx),
        0xa4 => ZeroPage(Read(Ldy), None),
        0xa5 => ZeroPage(Read(Lda), None),
        0xa6 => ZeroPage(Read(Ldx), None),
        0xa8 => Implied(Tay),
        0xa9 => Immediate(Lda),
        0xaa => Implied(Tax),
        0xac => Absolute(Read(Ldy), None),
        0xad => Absolute(Read(Lda), None),
        0xae => Absolute(Read(Ldx), None),

        0xb0 => Branch(CARRY, true),
        0xb1 => IndirectY(Read(Lda)),
        0xb4 => ZeroPage(Read(Ldy), x),
        0xb5 => ZeroPage(Read(Lda), x),
        0xb6 => ZeroPage(Read(Ldx), y),
        0xb8 => Implied(SetFlag(OVERFLOW, false)),
        0xb9 => Absolute(Read(Lda), y),
        0xba => Implied(Tsx),
        0xbc => Absolute(Read(Ldy), x),
        0xbd => Absolute(Read(Lda), x),
        0xbe => Absolute(Read(Ldx), y),

        0xc0 => Immediate(Cpy),
        0xc1 => IndirectX(Read(Cmp)),
        0xc4 => ZeroPage(Read(Cpy), None),
        0xc5 => ZeroPage(Read(Cmp), None),
        0xc6 => ZeroPage(Modify(Dec), None),
        0xc8 => Implied(Iny),
        0xc9 => Immediate(Cmp),
        0xca => Implied(Dex),
        0xcc => Absolute(Read(Cpy), None),
        0xcd => Absolute(Read(Cmp), None),
        0xce => Absolute(Modify(Dec), None),

        0xd0 => Branch(ZERO, false),
        0xd1 => IndirectY(Read(Cmp)),
        0xd5 => ZeroPage(Read(Cmp), x),
        0xd6 => ZeroPage(Modify(Dec), x),
        0xd8 => Implied(SetFlag(DECIMAL, false)),
        0xd9 => Absolute(Read(Cmp), y),
        0xdd => Absolute(Read(Cmp), x),
        0xde => Absolute(Modify(Dec), x),

        0xe0 => Immediate(Cpx),
        0xe1 => IndirectX(Read(Sbc)),
        0xe4 => ZeroPage(Read(Cpx), None),
        0xe5 => ZeroPage(Read(Sbc), None),
        0xe6 => ZeroPage(Modify(Inc), None),
        0xe8 => Implied(Inx),
        0xe9 => Immediate(Sbc),
        0xea => Implied(Nop),
        0xec => Absolute(Read(Cpx), None),
        0xed => Absolute(Read(Sbc), None),
        0xee => Absolute(Modify(Inc), None),

        0xf0 => Branch(ZERO, true),
        0xf1 => IndirectY(Read(Sbc)),
        0xf5 => ZeroPage(Read(Sbc), x),
        0xf6 => ZeroPage(Modify(Inc), x),
        0xf8 => Implied(SetFlag(DECIMAL, true)),
        0xf9 => Absolute(Read(Sbc), y),
        0xfd => Absolute(Read(Sbc), x),
        0xfe => Absolute(Modify(Inc), x),
    }
}

pub(super) fn undocumented(opcode: u8, r: &Registers) -> Cycle {
    let (x, y) = (Some(r.x), Some(r.y));
    match opcode {
        // NOPs still perform address calculations and side-effecting reads.
        0x1a | 0x3a | 0x5a | 0x7a | 0xda | 0xfa => Implied(Nop),
        0x80 | 0x82 | 0x89 | 0xc2 | 0xe2 => Immediate(Discard),
        0x04 | 0x44 | 0x64 => ZeroPage(Read(Discard), None),
        0x14 | 0x34 | 0x54 | 0x74 | 0xd4 | 0xf4 => ZeroPage(Read(Discard), x),
        0x0c => Absolute(Read(Discard), None),
        0x1c | 0x3c | 0x5c | 0x7c | 0xdc | 0xfc => Absolute(Read(Discard), x),

        0x0b | 0x2b => Immediate(Anc),
        0x4b => Immediate(Alr),
        0x6b => Immediate(Arr),
        0x8b => Immediate(Xaa),
        0xab => Immediate(Lxa),
        0xcb => Immediate(Axs),
        0xeb => Immediate(Sbc),

        0x83 => IndirectX(Store(r.a & r.x)),
        0x87 => ZeroPage(Store(r.a & r.x), None),
        0x8f => Absolute(Store(r.a & r.x), None),
        0x97 => ZeroPage(Store(r.a & r.x), y),

        0x93 => IndirectY(MaskedStore(r.a & r.x, false)), // AHX
        0x9b => Absolute(MaskedStore(r.a & r.x, true), y), // TAS
        0x9c => Absolute(MaskedStore(r.y, false), x),     // SHY
        0x9e => Absolute(MaskedStore(r.x, false), y),     // SHX
        0x9f => Absolute(MaskedStore(r.a & r.x, false), y), // AHX

        0xa3 => IndirectX(Read(Lax)),
        0xa7 => ZeroPage(Read(Lax), None),
        0xaf => Absolute(Read(Lax), None),
        0xb3 => IndirectY(Read(Lax)),
        0xb7 => ZeroPage(Read(Lax), y),
        0xbb => Absolute(Read(Las), y),
        0xbf => Absolute(Read(Lax), y),

        0x02 | 0x12 | 0x22 | 0x32 | 0x42 | 0x52 | 0x62 | 0x72 | 0x92 | 0xb2 | 0xd2 | 0xf2 => {
            Jam(opcode, 0)
        }

        // The six composite RMW instructions share the same seven modes.
        _ => {
            let op = Modify(match opcode >> 5 {
                0 => Slo,
                1 => Rla,
                2 => Sre,
                3 => Rra,
                6 => Dcp,
                7 => Isc,
                _ => unreachable!(),
            });
            match opcode & 0x1f {
                0x03 => IndirectX(op),
                0x07 => ZeroPage(op, None),
                0x0f => Absolute(op, None),
                0x13 => IndirectY(op),
                0x17 => ZeroPage(op, x),
                0x1b => Absolute(op, y),
                0x1f => Absolute(op, x),
                _ => unreachable!(),
            }
        }
    }
}
