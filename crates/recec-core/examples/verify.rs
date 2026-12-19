//! Run the same two machine-code programs on the host and in WebAssembly.
use recec_core::{
    FlatBus,
    mos6502::{Cpu, INTERRUPT_DISABLE, Registers},
};

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::io::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("dumper") => dumper_probe(&std::fs::read("target/dumper.bin")?),
        Some("klaus") => klaus_functional(&std::fs::read("target/6502_functional_test.bin")?),
        _ => panic!("expected dumper or klaus"),
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn main() {
    dumper_probe(include_bytes!("../../../target/dumper.bin"));
    klaus_functional(include_bytes!("../../../target/6502_functional_test.bin"));
}

fn dumper_probe(code: &[u8]) {
    let mut bus = FlatBus::default();
    bus.ram[0x2000..][..code.len()].copy_from_slice(code);
    bus.ram[0x0800..0x0803].copy_from_slice(&[0x20, 0x00, 0x20]); // JSR $2000
    bus.ram[0xfffc..0xfffe].copy_from_slice(&0x0800u16.to_le_bytes());
    let mut cpu = Cpu::new();
    // RESET, JSR, LDA, LDX, LDY, RTS
    for clocks in [7, 6, 2, 2, 2, 6] {
        assert_eq!(cpu.step(&mut bus), Ok(clocks));
    }
    let r = cpu.registers();
    assert_eq!([r.a, r.x, r.y], *b"CEC");
    assert_eq!((r.pc, r.sp, bus.cycles()), (0x0803, 0xfd, 25));
    println!("Dumper probe passed in {} cycles", bus.cycles());
}

fn klaus_functional(code: &[u8]) {
    let mut bus = FlatBus::default();
    bus.ram.copy_from_slice(code);
    let mut cpu = Cpu::from_registers(Registers {
        pc: 0x0400,
        p: INTERRUPT_DISABLE,
        sp: 0xfd,
        ..Registers::default()
    });
    // The test traps on a self-loop. Only the final success trap is valid.
    for instructions in 1..=40_000_000 {
        let pc = cpu.registers().pc;
        cpu.step(&mut bus).unwrap();
        if cpu.registers().pc == pc {
            assert_eq!(pc, 0x3469, "trap at ${pc:04X}: {:?}", cpu.registers());
            assert_eq!((instructions, bus.cycles()), (30_646_177, 96_241_367));
            println!(
                "Klaus passed at ${pc:04X} after {instructions} instructions and {} cycles",
                bus.cycles()
            );
            return;
        }
    }
    panic!("no trap reached: {:?}", cpu.registers());
}
