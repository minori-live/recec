//! Whole-instruction dispatch adapted from mario-tas/nes-core. Even stack,
//! zero-page and throwaway accesses must go through the CEC bus in order.
use super::{
    Access, Bus, Cpu, Cycle, Cycle::*, InvalidOpcode, PullOp, indexed_address, with_low_byte,
};

impl Cpu {
    fn word(&mut self, bus: &mut impl Bus) -> u16 {
        u16::from_le_bytes([self.operand(bus), self.operand(bus)])
    }

    // Both zero-page pointers and NMOS JMP ($xxFF) wrap within a page.
    fn pointer(bus: &mut impl Bus, address: u16) -> u16 {
        let high = with_low_byte(address, address.wrapping_add(1));
        u16::from_le_bytes([bus.read(address), bus.read(high)])
    }

    #[inline(always)]
    pub(super) fn instruction(
        &mut self,
        bus: &mut impl Bus,
        first: Cycle,
    ) -> Result<u8, InvalidOpcode> {
        let (access, base, index, mut clocks) = match first {
            Implied(op) => {
                bus.read(self.r.pc);
                self.r.implied(op);
                return Ok(2);
            }
            Accumulator(op) => {
                bus.read(self.r.pc);
                self.r.a = self.r.modify(op, self.r.a);
                return Ok(2);
            }
            Immediate(op) => {
                let value = self.operand(bus);
                self.r.apply_read(op, value);
                return Ok(2);
            }
            Branch(flag, expected) => {
                let offset = self.operand(bus) as i8;
                if self.r.flag(flag) != expected {
                    return Ok(2);
                }
                let pc = self.r.pc;
                let target = pc.wrapping_add_signed(offset.into());
                bus.read(pc);
                self.r.pc = target;
                let provisional = with_low_byte(pc, target);
                if provisional != target {
                    bus.read(provisional);
                    return Ok(4);
                }
                return Ok(3);
            }
            Jump => {
                self.r.pc = self.word(bus);
                return Ok(3);
            }
            JumpIndirect => {
                let ptr = self.word(bus);
                self.r.pc = Self::pointer(bus, ptr);
                return Ok(5);
            }
            Jsr => {
                // The high operand is fetched after the stack writes.
                let low = self.operand(bus);
                bus.read(self.stack());
                self.push(bus, (self.r.pc >> 8) as u8);
                self.push(bus, self.r.pc as u8);
                self.r.pc = u16::from_le_bytes([low, bus.read(self.r.pc)]);
                return Ok(6);
            }
            PushDummy(value) => {
                bus.read(self.r.pc);
                self.push(bus, value);
                return Ok(3);
            }
            PullDummy(op) => {
                bus.read(self.r.pc);
                bus.read(self.stack());
                let byte = self.pull(bus);
                match op {
                    PullOp::A => {
                        self.r.a = byte;
                        self.r.set_nz(byte);
                    }
                    PullOp::Status => self.r.restore_status(byte),
                    PullOp::Rts => {
                        self.r.pc = u16::from_le_bytes([byte, self.pull(bus)]);
                        self.operand(bus);
                        return Ok(6);
                    }
                    PullOp::Rti => {
                        self.r.restore_status(byte);
                        self.r.pc = u16::from_le_bytes([self.pull(bus), self.pull(bus)]);
                        return Ok(6);
                    }
                }
                return Ok(4);
            }
            ZeroPage(access, index) => {
                let mut zp = self.operand(bus);
                if let Some(offset) = index {
                    bus.read(zp.into());
                    zp = zp.wrapping_add(offset);
                }
                (access, u16::from(zp), None, 3 + u8::from(index.is_some()))
            }
            Absolute(access, index) => (access, self.word(bus), index, 4),
            IndirectX(access) => {
                let zp = self.operand(bus);
                bus.read(zp.into());
                let ptr = zp.wrapping_add(self.r.x);
                (access, Self::pointer(bus, ptr.into()), None, 6)
            }
            IndirectY(access) => {
                let zp = self.operand(bus);
                (access, Self::pointer(bus, zp.into()), Some(self.r.y), 5)
            }
            Enter(_) => {
                self.next = first;
                return self.step_cycles(bus, 1);
            }
            _ => unreachable!("expected the first cycle of a documented instruction"),
        };

        let (address, provisional) = indexed_address(access, base, index);
        if let Some(provisional) = provisional {
            bus.read(provisional);
            clocks += 1;
        }
        match access {
            Access::Read(op) => self.r.apply_read(op, bus.read(address)),
            Access::Store(value) => bus.write(address, value),
            Access::Modify(op) => {
                let old = bus.read(address);
                bus.write(address, old);
                bus.write(address, self.r.modify(op, old));
                clocks += 2;
            }
            Access::MaskedStore(..) => unreachable!(),
        }
        Ok(clocks)
    }
}
