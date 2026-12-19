//! External NMOS 6502 tests from https://github.com/SingleStepTests/65x02/tree/main/6502

use std::{env, fs, path::PathBuf};

use recec_6502::{BREAK, Bus, Cpu, InvalidOpcode, Registers, UNUSED, is_official};
use serde::Deserialize;

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Access {
    Read,
    Write,
}

type Cycle = (u16, u8, Access);

#[derive(Deserialize)]
struct Case {
    name: String,
    initial: State,
    #[serde(rename = "final")]
    expected: State,
    cycles: Vec<Cycle>,
}

#[derive(Deserialize)]
struct State {
    pc: u16,
    s: u8,
    a: u8,
    x: u8,
    y: u8,
    p: u8,
    ram: Vec<(u16, u8)>,
}

impl State {
    fn registers(&self) -> Registers {
        Registers {
            pc: self.pc,
            sp: self.s,
            a: self.a,
            x: self.x,
            y: self.y,
            // Some undocumented-opcode traces include the stack-only B bit.
            p: (self.p | UNUSED) & !BREAK,
        }
    }
}

struct Ram {
    bytes: [u8; 65536],
    trace: Vec<Cycle>,
}

impl Ram {
    fn start(&mut self, initial: &State) -> Cpu {
        // The vectors specify every address read. Any extra access fails the trace check.
        self.trace.clear();
        for &(address, value) in &initial.ram {
            self.bytes[usize::from(address)] = value;
        }
        Cpu::from_registers(initial.registers())
    }
}

impl Bus for Ram {
    fn read(&mut self, address: u16) -> u8 {
        let value = self.bytes[usize::from(address)];
        self.trace.push((address, value, Access::Read));
        value
    }

    fn write(&mut self, address: u16, value: u8) {
        self.trace.push((address, value, Access::Write));
        self.bytes[usize::from(address)] = value;
    }
}

#[test]
#[ignore = "set SINGLE_STEP_6502 to the external 6502/v1 directory"]
fn all_opcodes() {
    let dir = PathBuf::from(env::var_os("SINGLE_STEP_6502").expect("set SINGLE_STEP_6502"));
    assert_eq!((0..=u8::MAX).filter(|&op| is_official(op)).count(), 151);
    let mut bus = Ram {
        bytes: [0; 65536],
        trace: Vec::with_capacity(11),
    };

    for opcode in 0..=u8::MAX {
        let jam = matches!(
            opcode,
            0x02 | 0x12 | 0x22 | 0x32 | 0x42 | 0x52 | 0x62 | 0x72 | 0x92 | 0xb2 | 0xd2 | 0xf2
        );
        let path = dir.join(format!("{opcode:02x}.json"));
        let data = fs::read(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        let cases: Vec<Case> = serde_json::from_slice(&data).unwrap();
        assert_eq!(cases.len(), 10_000, "{}", path.display());
        for (index, case) in cases.into_iter().enumerate() {
            let name = case.name;
            let pc = case.initial.pc;
            let check = |cpu: &Cpu, bus: &Ram, method: &str| {
                assert_eq!(cpu.jammed(), jam, "{name} #{index} {method}");
                assert_eq!(bus.trace, case.cycles, "{name} #{index} {method}");
                assert_eq!(
                    cpu.registers(),
                    case.expected.registers(),
                    "{name} #{index} {method}"
                );
                for &(address, value) in &case.expected.ram {
                    assert_eq!(
                        bus.bytes[usize::from(address)],
                        value,
                        "{name} #{index} {method} at ${address:04X}"
                    );
                }
            };

            let mut cpu = bus.start(&case.initial);
            assert_eq!(bus.bytes[usize::from(pc)], opcode, "{name} #{index}");
            for n in 1..=case.cycles.len() {
                let done = cpu.tick(&mut bus).unwrap();
                assert_eq!(bus.trace.len(), n, "{name} #{index} cycle {n}");
                // KIL traces stop after 11 bus cycles without a boundary.
                assert_eq!(
                    done,
                    !jam && n == case.cycles.len(),
                    "{name} #{index} cycle {n}"
                );
            }
            check(&cpu, &bus, "tick");

            let mut cpu = bus.start(&case.initial);
            let result = cpu.step(&mut bus);
            if jam {
                // step reports KIL at fetch. Clock the locked bus for the rest of the trace.
                assert_eq!(result, Err(InvalidOpcode { pc, opcode }), "{name} #{index}");
                assert_eq!(bus.trace.len(), 1, "{name} #{index}");
                for _ in 1..case.cycles.len() {
                    assert_eq!(cpu.tick(&mut bus), Ok(false), "{name} #{index}");
                }
            } else {
                assert_eq!(result, Ok(case.cycles.len() as u8), "{name} #{index}");
            }
            check(&cpu, &bus, "step");
        }
    }
}
