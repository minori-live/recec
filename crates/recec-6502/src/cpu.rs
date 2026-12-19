use crate::decode::{decode, documented, undocumented};
use crate::ops::{ImpliedOp, ModifyOp, ReadOp};
use crate::{BREAK, Bus, INTERRUPT_DISABLE, InvalidOpcode, OVERFLOW, Registers};

mod instruction;

#[derive(Clone, Copy)]
pub(super) enum Access {
    Read(ReadOp),
    Store(u8),
    MaskedStore(u8, bool),
    Modify(ModifyOp),
}

#[derive(Clone, Copy)]
pub(super) enum PullOp {
    A,
    Status,
    Rts,
    Rti,
}

#[derive(Clone, Copy)]
pub(super) enum Interrupt {
    Reset,
    Hardware,
    Brk,
}

// Each variant carries only the latches needed by the next bus cycle.
// Indexed modes keep the optional index even when its value is zero:
// the extra read for stores and read-modify-write still takes place.
#[derive(Clone, Copy)]
pub(super) enum Cycle {
    Fetch,
    Jam(u8, u8),
    Implied(ImpliedOp),
    Accumulator(ModifyOp),
    Immediate(ReadOp),
    ZeroPage(Access, Option<u8>),
    ZeroPageIndex(Access, u8, u8),
    Absolute(Access, Option<u8>),
    AbsoluteHigh(Access, u8, Option<u8>),
    IndirectX(Access),
    IndirectY(Access),
    IndexPointer(Access, u8),
    PointerLow(Access, u8, Option<u8>),
    PointerHigh(Access, u8, u8, Option<u8>),
    FixPage(Access, u16, u16),
    Memory(Access, u16),
    WriteOld(ModifyOp, u16, u8),
    WriteNew(u16, u8),

    Branch(u8, bool),
    BranchTaken(u16),
    BranchCross(u16),
    Jump,
    JumpHigh(u8),
    JumpIndirect,
    JumpPointerHigh(u8),
    JumpTargetLow(u16),
    JumpTargetHigh(u16, u8),

    Jsr,
    JsrStack(u8),
    JsrPushHigh(u8),
    JsrPushLow(u8),
    PushDummy(u8),
    Push(u8),
    PullDummy(PullOp),
    PullStack(PullOp),
    Pull(PullOp),
    ReturnLow,
    ReturnHigh(u8, PullOp),
    RtsIncrement,

    Reset,
    Enter(Interrupt),
    StackPcHigh(Interrupt),
    StackPcLow(Interrupt),
    StackStatus(Interrupt),
    VectorLow(u16),
    VectorHigh(u16, u8),
}

use Cycle::*;

impl Cycle {
    fn writes(self) -> bool {
        use Interrupt::{Brk, Hardware};
        matches!(
            self,
            Memory(Access::Store(_), _)
                | WriteOld(..)
                | WriteNew(..)
                | JsrPushHigh(_)
                | JsrPushLow(_)
                | Push(_)
                | StackPcHigh(Brk | Hardware)
                | StackPcLow(Brk | Hardware)
                | StackStatus(Brk | Hardware)
        )
    }
}

fn with_low_byte(page: u16, low: u16) -> u16 {
    (page & 0xff00) | (low & 0xff)
}

// The effective address and any provisional read preceding it.
#[inline]
fn indexed_address(access: Access, base: u16, index: Option<u8>) -> (u16, Option<u16>) {
    let Some(index) = index else {
        return (base, None);
    };
    let address = base.wrapping_add(u16::from(index));
    // High-byte carry arrives after the first read. Only a successful
    // non-crossing load can consume the data on that cycle.
    let provisional = with_low_byte(base, address);
    let fixup = address != provisional || !matches!(access, Access::Read(_));
    (address, fixup.then_some(provisional))
}

fn effective_address(access: Access, base: u16, index: Option<u8>) -> Cycle {
    match indexed_address(access, base, index) {
        (address, Some(provisional)) => FixPage(access, provisional, address),
        (address, None) => Memory(access, address),
    }
}

/// NMOS 6502 with a single clock shared by instruction and cycle stepping.
#[derive(Clone)]
pub struct Cpu {
    r: Registers,
    next: Cycle,
    irq_line: bool,
    interrupt_sampled: bool,
    nmi_line: bool,
    nmi_pending: bool,
    ready: bool,
    so_line: bool,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    /// Power up with deterministic zeroed registers. The first step runs the
    /// seven reset cycles, ending at the address from $FFFC/$FFFD with SP=$FD.
    pub fn new() -> Self {
        let mut cpu = Self::from_registers(Registers::default());
        cpu.reset();
        cpu
    }

    /// Start at an opcode fetch without a reset sequence.
    pub fn from_registers(mut r: Registers) -> Self {
        r.restore_status(r.p);
        Self {
            r,
            next: Fetch,
            irq_line: false,
            interrupt_sampled: false,
            nmi_line: false,
            nmi_pending: false,
            ready: true,
            so_line: false,
        }
    }

    pub fn registers(&self) -> Registers {
        self.r
    }

    /// Schedule a warm reset, preserving the registers and external pin levels.
    pub fn reset(&mut self) {
        self.next = Reset;
        self.interrupt_sampled = false;
        self.nmi_pending = false;
    }

    /// Assert or release the active-low IRQ pin. Set pin levels between
    /// ticks. The next tick sees the previous clock's detector output.
    pub fn set_irq(&mut self, asserted: bool) {
        self.irq_line = asserted;
    }

    pub fn irq_asserted(&self) -> bool {
        self.irq_line
    }

    /// An assertion edge stays latched until the NMI vector is selected.
    pub fn set_nmi(&mut self, asserted: bool) {
        self.nmi_pending |= asserted && !self.nmi_line;
        self.nmi_line = asserted;
    }

    /// Drive RDY. Low repeats reads on the external bus, but NMOS writes
    /// finish even with RDY low. Set true to release the processor.
    pub fn set_rdy(&mut self, ready: bool) {
        self.ready = ready;
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    /// Drive the active-low SO pin. Only an assertion edge sets overflow.
    pub fn set_so(&mut self, asserted: bool) {
        if asserted && !self.so_line {
            self.r.p |= OVERFLOW;
        }
        self.so_line = asserted;
    }

    /// A KIL/JAM opcode locks the instruction sequencer until reset.
    pub fn jammed(&self) -> bool {
        matches!(self.next, Jam(..))
    }

    /// Advance to an instruction boundary or a stalled read and return clocks
    /// consumed. Reset and hardware interrupt entry each count as one step.
    /// A JAM reports its opcode and address; tick can still clock the bus.
    pub fn step(&mut self, bus: &mut impl Bus) -> Result<u8, InvalidOpcode> {
        // No pin can change during step. Leave interrupted, stalled and
        // partially executed instructions to the cycle sequencer.
        if matches!(self.next, Fetch)
            && self.ready
            && !self.interrupt_sampled
            && !self.nmi_pending
            && !self.irq_line
        {
            let r = self.r;
            let opcode = self.operand(bus);
            if let Some(result) = documented(
                opcode,
                r,
                #[inline(always)]
                |first| self.instruction(bus, first),
            ) {
                return result;
            }
            self.next = undocumented(opcode, &self.r);
            if self.jammed() {
                return Err(InvalidOpcode { pc: r.pc, opcode });
            }
            return self.step_cycles(bus, 1);
        }
        self.step_cycles(bus, 0)
    }

    fn step_cycles(&mut self, bus: &mut impl Bus, mut clocks: u8) -> Result<u8, InvalidOpcode> {
        loop {
            let held = !self.ready && !self.next.writes();
            clocks += 1;
            if self.tick(bus)? || held {
                return Ok(clocks);
            }
            if let Jam(opcode, _) = self.next {
                return Err(InvalidOpcode {
                    pc: self.r.pc.wrapping_sub(1),
                    opcode,
                });
            }
        }
    }

    /// Perform exactly one bus cycle. Returns true at an instruction boundary.
    /// A jammed CPU continues reading the bus and never reaches a boundary.
    pub fn tick(&mut self, bus: &mut impl Bus) -> Result<bool, InvalidOpcode> {
        let irq = self.irq_line && !self.r.flag(INTERRUPT_DISABLE);
        let cycle = self.next;
        if !self.ready && !cycle.writes() {
            // Let the peripheral see the bus access without committing any
            // CPU-side effects, including pointer increments and IRQ polling.
            self.clone().execute(bus, cycle);
            return Ok(false);
        }
        self.next = self.execute(bus, cycle);
        let done = matches!(self.next, Fetch);
        // Poll before CLI/SEI/PLP take effect. Branches poll on displacement
        // and again on page fixup. Either poll can latch the request.
        // Interrupt entry itself never polls.
        if matches!(cycle, Branch(..))
            || (done && !matches!(cycle, BranchTaken(_) | VectorHigh(..)))
        {
            self.interrupt_sampled |= self.nmi_pending || irq;
        }
        Ok(done)
    }

    fn operand(&mut self, bus: &mut impl Bus) -> u8 {
        let byte = bus.read(self.r.pc);
        self.r.pc = self.r.pc.wrapping_add(1);
        byte
    }

    fn stack(&self) -> u16 {
        0x0100 | u16::from(self.r.sp)
    }

    fn push(&mut self, bus: &mut impl Bus, byte: u8) {
        bus.write(self.stack(), byte);
        self.r.sp = self.r.sp.wrapping_sub(1);
    }

    fn pull(&mut self, bus: &mut impl Bus) -> u8 {
        self.r.sp = self.r.sp.wrapping_add(1);
        bus.read(self.stack())
    }

    fn interrupt_push(&mut self, bus: &mut impl Bus, kind: Interrupt, value: u8) {
        if matches!(kind, Interrupt::Reset) {
            // Reset uses the interrupt sequence with stack writes suppressed.
            bus.read(self.stack());
            self.r.sp = self.r.sp.wrapping_sub(1);
        } else {
            self.push(bus, value);
        }
    }

    fn execute(&mut self, bus: &mut impl Bus, cycle: Cycle) -> Cycle {
        match cycle {
            Fetch => {
                let pc = self.r.pc;
                let opcode = bus.read(pc);
                if core::mem::take(&mut self.interrupt_sampled) {
                    Enter(Interrupt::Hardware)
                } else {
                    self.r.pc = pc.wrapping_add(1);
                    decode(opcode, &self.r)
                }
            }
            Jam(opcode, phase) => {
                // NMOS KIL transient reads before the address bus settles.
                bus.read(match phase {
                    0 => self.r.pc,
                    2 | 3 => 0xfffe,
                    _ => 0xffff,
                });
                Jam(opcode, (phase + 1).min(4))
            }
            Implied(op) => {
                bus.read(self.r.pc);
                self.r.implied(op);
                Fetch
            }
            Accumulator(op) => {
                bus.read(self.r.pc);
                self.r.a = self.r.modify(op, self.r.a);
                Fetch
            }
            Immediate(op) => {
                let byte = self.operand(bus);
                self.r.apply_read(op, byte);
                Fetch
            }
            ZeroPage(access, index) => {
                let base = self.operand(bus);
                match index {
                    Some(offset) => ZeroPageIndex(access, base, offset),
                    None => Memory(access, base.into()),
                }
            }
            ZeroPageIndex(access, base, index) => {
                bus.read(base.into());
                Memory(access, base.wrapping_add(index).into())
            }
            Absolute(access, index) => AbsoluteHigh(access, self.operand(bus), index),
            AbsoluteHigh(access, low, index) => {
                let base = u16::from_le_bytes([low, self.operand(bus)]);
                effective_address(access, base, index)
            }
            IndirectX(access) => IndexPointer(access, self.operand(bus)),
            IndexPointer(access, zp) => {
                bus.read(zp.into());
                PointerLow(access, zp.wrapping_add(self.r.x), None)
            }
            IndirectY(access) => PointerLow(access, self.operand(bus), Some(self.r.y)),
            PointerLow(access, zp, index) => {
                PointerHigh(access, zp.wrapping_add(1), bus.read(zp.into()), index)
            }
            PointerHigh(access, zp, low, index) => {
                let base = u16::from_le_bytes([low, bus.read(zp.into())]);
                effective_address(access, base, index)
            }
            FixPage(access, provisional, address) => {
                bus.read(provisional);
                if let Access::MaskedStore(data, to_sp) = access {
                    // AHX/SHX/SHY/TAS gate data with base high + 1.
                    // When the index carries, the data also drives A15..8.
                    if to_sp {
                        self.r.sp = data;
                    }
                    let value = data & ((provisional >> 8) as u8).wrapping_add(1);
                    let target = if address == provisional {
                        address
                    } else {
                        u16::from_le_bytes([address as u8, value])
                    };
                    WriteNew(target, value)
                } else {
                    Memory(access, address)
                }
            }
            Memory(access, address) => match access {
                Access::Read(op) => {
                    self.r.apply_read(op, bus.read(address));
                    Fetch
                }
                Access::Store(value) => {
                    bus.write(address, value);
                    Fetch
                }
                Access::Modify(op) => WriteOld(op, address, bus.read(address)),
                Access::MaskedStore(..) => unreachable!("indexed stores always have a fixup cycle"),
            },
            WriteOld(op, address, old) => {
                bus.write(address, old);
                WriteNew(address, self.r.modify(op, old))
            }
            WriteNew(address, value) => {
                bus.write(address, value);
                Fetch
            }

            Branch(flag, expected) => {
                let offset = self.operand(bus) as i8;
                if self.r.flag(flag) == expected {
                    BranchTaken(self.r.pc.wrapping_add_signed(i16::from(offset)))
                } else {
                    Fetch
                }
            }
            BranchTaken(target) => {
                bus.read(self.r.pc);
                self.r.pc = with_low_byte(self.r.pc, target);
                if self.r.pc == target {
                    Fetch
                } else {
                    BranchCross(target)
                }
            }
            BranchCross(target) => {
                bus.read(self.r.pc);
                self.r.pc = target;
                Fetch
            }
            Jump => JumpHigh(self.operand(bus)),
            JumpHigh(low) => {
                self.r.pc = u16::from_le_bytes([low, bus.read(self.r.pc)]);
                Fetch
            }
            JumpIndirect => JumpPointerHigh(self.operand(bus)),
            JumpPointerHigh(low) => JumpTargetLow(u16::from_le_bytes([low, self.operand(bus)])),
            JumpTargetLow(ptr) => {
                // On NMOS silicon JMP ($xxFF) takes the high byte from $xx00.
                JumpTargetHigh(with_low_byte(ptr, ptr.wrapping_add(1)), bus.read(ptr))
            }
            JumpTargetHigh(ptr, low) => {
                self.r.pc = u16::from_le_bytes([low, bus.read(ptr)]);
                Fetch
            }
            Jsr => JsrStack(self.operand(bus)),
            JsrStack(low) => {
                bus.read(self.stack());
                JsrPushHigh(low)
            }
            JsrPushHigh(low) => {
                self.push(bus, (self.r.pc >> 8) as u8);
                JsrPushLow(low)
            }
            JsrPushLow(low) => {
                self.push(bus, self.r.pc as u8);
                JumpHigh(low)
            }
            PushDummy(value) => {
                bus.read(self.r.pc);
                Push(value)
            }
            Push(value) => {
                self.push(bus, value);
                Fetch
            }
            PullDummy(op) => {
                bus.read(self.r.pc);
                PullStack(op)
            }
            PullStack(op) => {
                bus.read(self.stack());
                Pull(op)
            }
            Pull(op) => {
                let byte = self.pull(bus);
                match op {
                    PullOp::A => {
                        self.r.a = byte;
                        self.r.set_nz(byte);
                        Fetch
                    }
                    PullOp::Status => {
                        self.r.restore_status(byte);
                        Fetch
                    }
                    PullOp::Rti => {
                        self.r.restore_status(byte);
                        ReturnLow
                    }
                    PullOp::Rts => ReturnHigh(byte, op),
                }
            }
            ReturnLow => ReturnHigh(self.pull(bus), PullOp::Rti),
            ReturnHigh(low, op) => {
                self.r.pc = u16::from_le_bytes([low, self.pull(bus)]);
                if matches!(op, PullOp::Rts) {
                    RtsIncrement
                } else {
                    Fetch
                }
            }
            RtsIncrement => {
                self.operand(bus);
                Fetch
            }
            Reset => {
                bus.read(self.r.pc);
                Enter(Interrupt::Reset)
            }
            Enter(kind) => {
                bus.read(self.r.pc);
                if matches!(kind, Interrupt::Brk) {
                    self.r.pc = self.r.pc.wrapping_add(1);
                }
                StackPcHigh(kind)
            }
            StackPcHigh(kind) => {
                self.interrupt_push(bus, kind, (self.r.pc >> 8) as u8);
                StackPcLow(kind)
            }
            StackPcLow(kind) => {
                self.interrupt_push(bus, kind, self.r.pc as u8);
                StackStatus(kind)
            }
            StackStatus(kind) => {
                let b = if matches!(kind, Interrupt::Brk) {
                    BREAK
                } else {
                    0
                };
                self.interrupt_push(bus, kind, self.r.p | b);
                // An early NMI can redirect a BRK/IRQ without changing its stack frame.
                match kind {
                    Interrupt::Reset => VectorLow(0xfffc),
                    _ if core::mem::take(&mut self.nmi_pending) => VectorLow(0xfffa),
                    _ => VectorLow(0xfffe),
                }
            }
            VectorLow(vector) => {
                self.r.p |= INTERRUPT_DISABLE;
                VectorHigh(vector + 1, bus.read(vector))
            }
            VectorHigh(address, low) => {
                self.r.pc = u16::from_le_bytes([low, bus.read(address)]);
                Fetch
            }
        }
    }
}
