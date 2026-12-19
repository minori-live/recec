//! Register effects are separate from addressing and bus timing.
use crate::{CARRY, NEGATIVE, OVERFLOW, Registers, ZERO};

// XAA and immediate LAX vary with the silicon and bus conditions. Use the
// reproducible NMOS profile exercised by the SingleStepTests 6502 vectors.
const UNSTABLE_MASK: u8 = 0xee;

#[derive(Clone, Copy)]
pub(super) enum ReadOp {
    Discard,
    Alr,
    Anc,
    Arr,
    Axs,
    Las,
    Lax,
    Lxa,
    Xaa,
    Adc,
    And,
    Bit,
    Cmp,
    Cpx,
    Cpy,
    Eor,
    Lda,
    Ldx,
    Ldy,
    Ora,
    Sbc,
}

#[derive(Clone, Copy)]
pub(super) enum ModifyOp {
    Asl,
    Dec,
    Inc,
    Lsr,
    Rol,
    Ror,
    Slo,
    Rla,
    Sre,
    Rra,
    Dcp,
    Isc,
}

#[derive(Clone, Copy)]
pub(super) enum ImpliedOp {
    SetFlag(u8, bool),
    Dex,
    Dey,
    Inx,
    Iny,
    Nop,
    Tax,
    Tay,
    Tsx,
    Txa,
    Txs,
    Tya,
}

impl Registers {
    fn load_a(&mut self, value: u8) {
        self.a = value;
        self.set_nz(value);
    }

    fn load_x(&mut self, value: u8) {
        self.x = value;
        self.set_nz(value);
    }

    fn load_y(&mut self, value: u8) {
        self.y = value;
        self.set_nz(value);
    }

    #[inline]
    pub(super) fn apply_read(&mut self, op: ReadOp, value: u8) {
        use ReadOp::*;
        match op {
            Discard => {}
            Alr => self.a = self.modify(ModifyOp::Lsr, self.a & value),
            Anc => {
                self.load_a(self.a & value);
                self.set_flag(CARRY, self.flag(NEGATIVE));
            }
            Arr => self.arr(value),
            Axs => {
                let left = self.a & self.x;
                self.set_flag(CARRY, left >= value);
                self.load_x(left.wrapping_sub(value));
            }
            Lax | Las | Lxa => {
                let data = match op {
                    Las => {
                        self.sp &= value;
                        self.sp
                    }
                    Lxa => (self.a | UNSTABLE_MASK) & value,
                    _ => value,
                };
                self.x = data;
                self.load_a(data);
            }
            Xaa => self.load_a((self.a | UNSTABLE_MASK) & self.x & value),
            Adc => self.adc(value),
            Sbc => self.sbc(value),
            Cmp => self.compare(self.a, value),
            Cpx => self.compare(self.x, value),
            Cpy => self.compare(self.y, value),
            Bit => {
                self.set_flag(ZERO, self.a & value == 0);
                self.set_flag(NEGATIVE, value & NEGATIVE != 0);
                self.set_flag(OVERFLOW, value & OVERFLOW != 0);
            }
            Ldx => self.load_x(value),
            Ldy => self.load_y(value),
            Lda => self.load_a(value),
            And => self.load_a(self.a & value),
            Eor => self.load_a(self.a ^ value),
            Ora => self.load_a(self.a | value),
        }
    }

    #[inline]
    pub(super) fn modify(&mut self, op: ModifyOp, value: u8) -> u8 {
        use ModifyOp::*;
        let carry = u8::from(self.flag(CARRY));
        let result = match op {
            Asl | Rol | Slo | Rla => {
                self.set_flag(CARRY, value & 0x80 != 0);
                (value << 1) | if matches!(op, Rol | Rla) { carry } else { 0 }
            }
            Lsr | Ror | Sre | Rra => {
                self.set_flag(CARRY, value & 1 != 0);
                (value >> 1)
                    | if matches!(op, Ror | Rra) {
                        carry << 7
                    } else {
                        0
                    }
            }
            Dec | Dcp => value.wrapping_sub(1),
            Inc | Isc => value.wrapping_add(1),
        };
        // The composite instruction writes the intermediate result to
        // memory. Its second ALU operation determines the final flags.
        match op {
            Slo => self.load_a(self.a | result),
            Rla => self.load_a(self.a & result),
            Sre => self.load_a(self.a ^ result),
            Rra => self.adc(result),
            Dcp => self.compare(self.a, result),
            Isc => self.sbc(result),
            _ => self.set_nz(result),
        }
        result
    }

    #[inline]
    pub(super) fn implied(&mut self, op: ImpliedOp) {
        use ImpliedOp::*;
        match op {
            SetFlag(flag, set) => self.set_flag(flag, set),
            Nop => {}
            Txs => self.sp = self.x,
            Dex => self.load_x(self.x.wrapping_sub(1)),
            Dey => self.load_y(self.y.wrapping_sub(1)),
            Inx => self.load_x(self.x.wrapping_add(1)),
            Iny => self.load_y(self.y.wrapping_add(1)),
            Tax => self.load_x(self.a),
            Tay => self.load_y(self.a),
            Tsx => self.load_x(self.sp),
            Txa => self.load_a(self.x),
            Tya => self.load_a(self.y),
        }
    }
}
