use recec_6502::{
    BREAK, Bus, Cpu, DECIMAL, INTERRUPT_DISABLE, InvalidOpcode, OVERFLOW, Registers, UNUSED,
};

#[derive(Debug, PartialEq)]
enum Access {
    R(u16),
    W(u16, u8),
}
use Access::*;

struct Trace {
    ram: [u8; 65536],
    log: Vec<Access>,
}

impl Trace {
    fn new(start: u16, code: &[u8]) -> Self {
        let mut ram = [0; 65536];
        ram[usize::from(start)..][..code.len()].copy_from_slice(code);
        ram[0xfffa..].copy_from_slice(&[0x00, 0x90, 0x00, 0x80, 0x00, 0xa0]);
        Self { ram, log: vec![] }
    }
}

impl Bus for Trace {
    fn read(&mut self, address: u16) -> u8 {
        self.log.push(R(address));
        self.ram[usize::from(address)]
    }

    fn write(&mut self, address: u16, value: u8) {
        self.log.push(W(address, value));
        self.ram[usize::from(address)] = value;
    }
}

fn start(pc: u16) -> Cpu {
    Cpu::from_registers(Registers {
        pc,
        sp: 0xfd,
        ..Registers::default()
    })
}

#[test]
fn reset_reads_the_stack_without_writing_it() {
    let mut bus = Trace::new(0x8000, &[0xf8]); // SED
    let mut cpu = Cpu::new();
    assert_eq!(cpu.step(&mut bus), Ok(7));
    assert_eq!(
        bus.log,
        [
            R(0),
            R(0),
            R(0x100),
            R(0x1ff),
            R(0x1fe),
            R(0xfffc),
            R(0xfffd)
        ]
    );
    assert_eq!(cpu.registers().pc, 0x8000);
    assert_eq!(cpu.registers().sp, 0xfd);
    cpu.step(&mut bus).unwrap();
    cpu.reset();
    bus.log.clear();
    assert_eq!(cpu.step(&mut bus), Ok(7));
    assert_eq!(
        bus.log,
        [
            R(0x8001),
            R(0x8001),
            R(0x1fd),
            R(0x1fc),
            R(0x1fb),
            R(0xfffc),
            R(0xfffd)
        ]
    );
    assert_eq!(cpu.registers().sp, 0xfa);
    assert_eq!(cpu.registers().p, UNUSED | INTERRUPT_DISABLE | DECIMAL);
}

#[test]
fn indexed_rmw_exposes_the_provisional_read_and_both_writes_in_tick_and_step() {
    // INC $C0FF,X touches $C020, a future cassette toggle, before $C120.
    let mut bus = Trace::new(0x8000, &[0xfe, 0xff, 0xc0]);
    bus.ram[0xc120] = 0xff;
    let initial = Registers {
        pc: 0x8000,
        x: 0x21,
        ..Registers::default()
    };
    let mut cpu = Cpu::from_registers(initial);
    let expected = [
        R(0x8000),
        R(0x8001),
        R(0x8002),
        R(0xc020),
        R(0xc120),
        W(0xc120, 0xff),
        W(0xc120, 0),
    ];
    for (i, access) in expected.iter().enumerate() {
        assert_eq!(cpu.tick(&mut bus), Ok(i + 1 == expected.len()));
        assert_eq!(bus.log.len(), i + 1);
        assert_eq!(bus.log.last(), Some(access));
    }

    bus.log.clear();
    bus.ram[0xc120] = 0xff;
    let mut stepped = Cpu::from_registers(initial);
    assert_eq!(stepped.step(&mut bus), Ok(7));
    assert_eq!(bus.log, expected);
    assert_eq!(stepped.registers(), cpu.registers());
}

#[test]
fn indirect_jump_wraps_inside_the_page() {
    let mut bus = Trace::new(0x8000, &[0x6c, 0xff, 0x12]);
    bus.ram[0x12ff] = 0xcd;
    bus.ram[0x1200] = 0xab;
    let mut cpu = start(0x8000);
    assert_eq!(cpu.step(&mut bus), Ok(5));
    assert_eq!(cpu.registers().pc, 0xabcd);
}

#[test]
fn cli_delays_irq_and_rti_restores_the_interrupted_pc_and_flags() {
    let mut bus = Trace::new(0x8000, &[0x58, 0xe8]); // CLI, INX
    bus.ram[0xa000] = 0x40; // RTI
    let mut cpu = Cpu::new();
    cpu.step(&mut bus).unwrap();
    cpu.set_irq(true);
    assert_eq!(cpu.step(&mut bus), Ok(2));
    assert_eq!(cpu.step(&mut bus), Ok(2));
    assert_eq!(cpu.registers().x, 1);
    bus.log.clear();
    assert_eq!(cpu.step(&mut bus), Ok(7));
    assert_eq!(
        bus.log,
        [
            R(0x8002),
            R(0x8002),
            W(0x1fd, 0x80),
            W(0x1fc, 2),
            W(0x1fb, UNUSED),
            R(0xfffe),
            R(0xffff)
        ]
    );
    cpu.set_irq(false);
    assert_eq!(cpu.step(&mut bus), Ok(6));
    let r = cpu.registers();
    assert_eq!((r.pc, r.p, r.sp), (0x8002, UNUSED, 0xfd));
}

#[test]
fn crossing_branch_keeps_an_irq_from_either_poll() {
    for pulse_at in [1, 3] {
        let mut bus = Trace::new(0x20fd, &[0xd0, 1]); // BNE $2100
        bus.ram[0x2100] = 0xea;
        let mut cpu = start(0x20fd);
        for cycle in 0..4 {
            cpu.set_irq(cycle == pulse_at);
            assert_eq!(cpu.tick(&mut bus), Ok(cycle == 3));
        }
        cpu.set_irq(false);
        assert_eq!(bus.log, [R(0x20fd), R(0x20fe), R(0x20ff), R(0x2000)]);
        assert_eq!(cpu.step(&mut bus), Ok(7));
        assert_eq!(cpu.registers().pc, 0xa000);
    }
}

#[test]
fn nmi_pulse_between_steps_is_sampled_by_the_next_instruction() {
    let mut bus = Trace::new(0x8000, &[0xe8, 0xe8]); // INX, INX
    let mut cpu = start(0x8000);
    cpu.set_nmi(true);
    cpu.set_nmi(false);
    assert_eq!(cpu.step(&mut bus), Ok(2));
    assert_eq!(cpu.step(&mut bus), Ok(7));
    assert_eq!((cpu.registers().x, cpu.registers().pc), (1, 0x9000));
}

#[test]
fn nmi_after_a_same_page_branch_poll_waits_for_the_target_instruction() {
    let mut bus = Trace::new(0x8000, &[0xd0, 0, 0xe8]); // BNE +0, INX
    bus.ram[0x9000..0x9002].fill(0xea);
    let mut cpu = start(0x8000);
    cpu.tick(&mut bus).unwrap();
    cpu.tick(&mut bus).unwrap();
    cpu.set_nmi(true);
    assert_eq!(cpu.tick(&mut bus), Ok(true));
    assert_eq!(cpu.step(&mut bus), Ok(2));
    assert_eq!(cpu.registers().x, 1);
    assert_eq!(cpu.step(&mut bus), Ok(7));
    assert_eq!(cpu.registers().pc, 0x9000);
    // Holding the line does not retrigger NMI.
    assert_eq!(cpu.step(&mut bus), Ok(2));
    assert_eq!(cpu.step(&mut bus), Ok(2));
}

#[test]
fn nmi_can_redirect_brk_only_before_vector_selection() {
    for arrival in [4, 5] {
        let mut bus = Trace::new(0x8000, &[0x00, 0xea]);
        bus.ram[0xa000] = 0xe8; // INX
        let mut cpu = start(0x8000);
        for _ in 0..arrival {
            cpu.tick(&mut bus).unwrap();
        }
        cpu.set_nmi(true);
        cpu.step(&mut bus).unwrap();
        assert_eq!(&bus.ram[0x1fb..=0x1fd], &[UNUSED | BREAK, 2, 0x80]);
        if arrival == 5 {
            assert_eq!(cpu.registers().pc, 0xa000);
            assert_eq!(cpu.step(&mut bus), Ok(2));
            assert_eq!(cpu.registers().x, 1);
            assert_eq!(cpu.step(&mut bus), Ok(7));
        }
        assert_eq!(cpu.registers().pc, 0x9000);
    }
}

#[test]
fn jam_locks_the_bus_until_reset_even_when_interrupts_arrive() {
    let mut bus = Trace::new(0x4000, &[0x02]);
    let mut cpu = start(0x4000);
    assert_eq!(
        cpu.step(&mut bus),
        Err(InvalidOpcode {
            pc: 0x4000,
            opcode: 2
        })
    );
    assert!(cpu.jammed());
    cpu.set_irq(true);
    cpu.set_nmi(true);
    for _ in 0..6 {
        assert_eq!(cpu.tick(&mut bus), Ok(false));
    }
    assert_eq!(
        bus.log,
        [
            R(0x4000),
            R(0x4001),
            R(0xffff),
            R(0xfffe),
            R(0xfffe),
            R(0xffff),
            R(0xffff)
        ]
    );
    assert_eq!(cpu.registers().pc, 0x4001);
    cpu.reset();
    assert_eq!(cpu.step(&mut bus), Ok(7));
    assert!(!cpu.jammed());
    assert_eq!(cpu.registers().pc, 0x8000);
}

#[test]
fn rdy_repeats_reads_until_release_then_latches_the_last_value() {
    let mut bus = Trace::new(0x8000, &[0xa9, 1]); // LDA #1
    let mut cpu = start(0x8000);
    cpu.tick(&mut bus).unwrap();
    cpu.set_rdy(false);
    assert_eq!(cpu.tick(&mut bus), Ok(false));
    assert_eq!(cpu.step(&mut bus), Ok(1));
    assert_eq!(cpu.registers().pc, 0x8001);
    assert_eq!(cpu.registers().a, 0);
    cpu.set_nmi(true);
    cpu.set_nmi(false);
    bus.ram[0x8001] = 42;
    cpu.set_rdy(true);
    assert_eq!(cpu.tick(&mut bus), Ok(true));
    assert_eq!(bus.log, [R(0x8000), R(0x8001), R(0x8001), R(0x8001)]);
    assert_eq!(cpu.registers().a, 42);
    assert_eq!(cpu.step(&mut bus), Ok(7));
    assert_eq!(cpu.registers().pc, 0x9000);
}

#[test]
fn nmos_rdy_cannot_stall_either_write_of_an_undocumented_rmw() {
    let mut bus = Trace::new(0x8000, &[0x07, 0x11]); // SLO $11
    bus.ram[0x11] = 0x81;
    let mut cpu = start(0x8000);
    for _ in 0..3 {
        cpu.tick(&mut bus).unwrap();
    }
    cpu.set_rdy(false);
    assert_eq!(cpu.step(&mut bus), Ok(2));
    assert_eq!(cpu.registers().a, 2);
    assert_eq!(cpu.step(&mut bus), Ok(1));
    assert_eq!(
        bus.log,
        [
            R(0x8000),
            R(0x8001),
            R(0x11),
            W(0x11, 0x81),
            W(0x11, 2),
            R(0x8002)
        ]
    );
}

#[test]
fn falling_so_edge_interrupts_a_bvc_loop_and_only_retriggers_after_release() {
    let mut bus = Trace::new(0x8000, &[0x50, 0xfe, 0xb8]); // BVC *; CLV
    let mut cpu = start(0x8000);
    assert_eq!(cpu.step(&mut bus), Ok(3));
    assert_eq!(cpu.registers().pc, 0x8000);
    cpu.set_so(true);
    assert_eq!(cpu.step(&mut bus), Ok(2));
    assert_eq!(cpu.registers().pc, 0x8002);
    assert_eq!(cpu.step(&mut bus), Ok(2));
    cpu.set_so(true);
    assert!(!cpu.registers().flag(OVERFLOW));
    cpu.set_so(false);
    cpu.set_so(true);
    assert!(cpu.registers().flag(OVERFLOW));
}
