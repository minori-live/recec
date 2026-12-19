use crate::{CARRY, DECIMAL, NEGATIVE, OVERFLOW, Registers, ZERO};

impl Registers {
    pub(super) fn arr(&mut self, value: u8) {
        let and = self.a & value;
        let rotated = (and >> 1) | (u8::from(self.flag(CARRY)) << 7);
        self.set_nz(rotated);
        self.set_flag(OVERFLOW, (rotated ^ and) & 0x40 != 0);
        self.a = rotated;
        if self.flag(DECIMAL) {
            // Decimal correction tests the pre-rotation nibbles. N/Z/V
            // remain the rotate's flags and C reflects the high correction.
            if and & 0x0f >= 5 {
                self.a = (rotated & 0xf0) | (rotated.wrapping_add(6) & 0x0f);
            }
            if and >= 0x50 {
                self.a = self.a.wrapping_add(0x60);
            }
            self.set_flag(CARRY, and >= 0x50);
        } else {
            self.set_flag(CARRY, rotated & 0x40 != 0);
        }
    }

    pub(super) fn adc(&mut self, value: u8) {
        let carry = u16::from(self.flag(CARRY));
        let binary = u16::from(self.a) + u16::from(value) + carry;
        let mut sum = binary;
        let decimal = self.flag(DECIMAL);
        if decimal {
            let low = u16::from(self.a & 0x0f) + u16::from(value & 0x0f) + carry;
            if low >= 10 {
                // Even for invalid BCD digits, only one carry reaches the high digit.
                sum = binary - low + 0x10 + ((low + 6) & 0x0f);
            }
        }

        // NMOS Z sees the binary sum. N and V include the low digit's carry
        // but precede the high digit's decimal adjustment.
        self.set_flag(ZERO, binary as u8 == 0);
        self.set_flag(NEGATIVE, sum as u8 & NEGATIVE != 0);
        self.set_flag(
            OVERFLOW,
            !(self.a ^ value) & (self.a ^ sum as u8) & NEGATIVE != 0,
        );
        if decimal && sum >= 0xa0 {
            sum += 0x60;
        }
        self.set_flag(CARRY, sum > 0xff);
        self.a = sum as u8;
    }

    pub(super) fn sbc(&mut self, value: u8) {
        let borrow = i16::from(!self.flag(CARRY));
        let diff = i16::from(self.a) - i16::from(value) - borrow;
        let mut result = diff as u8;

        // NMOS SBC takes all four flags from the binary subtraction.
        self.set_nz(result);
        self.set_flag(
            OVERFLOW,
            (self.a ^ value) & (self.a ^ result) & NEGATIVE != 0,
        );
        self.set_flag(CARRY, diff >= 0);
        if self.flag(DECIMAL) {
            let low = i16::from(self.a & 0x0f) - i16::from(value & 0x0f) - borrow;
            if low < 0 {
                result = (result & 0xf0) | ((low - 6) as u8 & 0x0f);
            }
            if diff < 0 {
                result = result.wrapping_sub(0x60);
            }
        }
        self.a = result;
    }

    pub(super) fn compare(&mut self, register: u8, value: u8) {
        self.set_flag(CARRY, register >= value);
        self.set_nz(register.wrapping_sub(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_adc_samples_flags_before_the_final_correction() {
        let mut r = Registers {
            a: 0x79,
            p: DECIMAL | CARRY,
            ..Registers::default()
        };
        r.adc(0);
        assert_eq!((r.a, r.p), (0x80, DECIMAL | NEGATIVE | OVERFLOW));

        r.a = 0x50;
        r.adc(0x50);
        assert_eq!((r.a, r.p), (0x00, DECIMAL | NEGATIVE | OVERFLOW | CARRY));
    }

    #[test]
    fn decimal_sbc_uses_binary_flags_even_when_the_sign_changes() {
        let mut r = Registers {
            a: 0,
            p: DECIMAL | CARRY,
            ..Registers::default()
        };
        r.sbc(0x80);
        assert_eq!((r.a, r.p), (0x20, DECIMAL | NEGATIVE | OVERFLOW));
    }

    #[test]
    fn invalid_bcd_digits_cannot_carry_or_borrow_twice() {
        let mut r = Registers {
            a: 0x0f,
            p: DECIMAL | CARRY,
            ..Registers::default()
        };
        r.adc(0x0f);
        assert_eq!(r.a, 0x15);
        r.a = 0;
        r.sbc(0x0f);
        assert_eq!(r.a, 0x9a);
    }
}
