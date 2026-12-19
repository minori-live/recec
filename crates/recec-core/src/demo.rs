//! Standalone display programs. The host supplies data at $4000 and tables at
//! $6000. The NMOS CPU writes every visible byte, including the initial image.
use crate::{
    FlatBus,
    mos6502::{Cpu, InvalidOpcode},
    video::{Page::One, hgr_address, lores_address},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    Landscape,
    Cursor,
    Palette,
}

pub struct Demo {
    pub cpu: Cpu,
    pub bus: FlatBus,
    program: Program,
}

impl Demo {
    /// Run the reset and copy routines before exposing the first complete frame.
    pub fn new(program: Program, hgr: &[u8; 8192]) -> Self {
        let mut demo = Self {
            cpu: Cpu::new(),
            bus: FlatBus::default(),
            program,
        };
        let ram = &mut demo.bus.ram;
        ram[0xfffc..=0xfffd].copy_from_slice(&0x0800u16.to_le_bytes());
        let (pages, destination) = if program == Program::Palette {
            (4, 0x04)
        } else {
            ram[0x4000..0x6000].copy_from_slice(hgr);
            (32, 0x20)
        };
        // Self-modifying page copy. Increment the high bytes of the absolute
        // operands after each 256-byte pass. Both X and Y finish at zero.
        #[rustfmt::skip]
        let copy = [
            0xa2, pages,             // LDX #pages
            0xa0, 0x00,             // LDY #0
            0xb9, 0x00, 0x40,       // loop: LDA $4000,Y
            0x99, 0x00, destination, // STA dest,Y
            0xc8, 0xd0, 0xf7,       // INY / BNE loop
            0xee, 0x06, 0x08,       // INC $0806
            0xee, 0x09, 0x08,       // INC $0809
            0xca, 0xd0, 0xee,       // DEX / BNE loop
            0x4c, 0x00, 0x10,       // JMP $1000
        ];
        ram[0x0800..][..copy.len()].copy_from_slice(&copy);
        let code = match program {
            Program::Landscape => landscape(ram),
            Program::Cursor => cursor(ram),
            Program::Palette => palette(ram),
        };
        ram[0x1000..][..code.len()].copy_from_slice(code);
        ram[0x1100..][..DELAY.len()].copy_from_slice(DELAY);
        // Cursor's first instruction is a JSR to draw it over the copied grid.
        let ready = if program == Program::Cursor {
            0x1003
        } else {
            0x1000
        };
        while demo.cpu.registers().pc != ready {
            demo.step().expect("built-in display program");
        }
        demo
    }

    /// Update the input mailbox. Movement is in 7×8 cells, clipped to the page.
    /// The running 6502 consumes the request and redraws the cursor.
    pub fn move_cursor(&mut self, dx: i8, dy: i8) {
        if self.program == Program::Cursor {
            let ram = &mut self.bus.ram;
            ram[0] = ram[0].saturating_add_signed(dx).min(39);
            ram[1] = ram[1].saturating_add_signed(dy).min(23);
        }
    }

    pub fn step(&mut self) -> Result<u8, InvalidOpcode> {
        self.cpu.step(&mut self.bus)
    }

    /// Stop at an instruction boundary and return the actual clocks consumed.
    pub fn run(&mut self, cycles: u32) -> Result<u32, InvalidOpcode> {
        let mut elapsed = 0u32;
        while elapsed < cycles {
            elapsed = elapsed.saturating_add(u32::from(self.step()?));
        }
        Ok(elapsed)
    }
}

// About 97 ms at 1 MHz. Preserve X (shimmer phase) and return Y = 0.
#[rustfmt::skip]
const DELAY: &[u8] = &[
    0x86, 0x02,                 // STX $02
    0xa0, 0x4c,                 // LDY #76
    0xa2, 0x00,                 // outer: LDX #0
    0xca, 0xd0, 0xfd,           // inner: DEX / BNE inner
    0x88, 0xd0, 0xf8,           // DEY / BNE outer
    0xa6, 0x02, 0x60,           // LDX $02 / RTS
];

fn landscape(ram: &mut [u8; 65536]) -> &'static [u8] {
    // Eight phases of 32 small glints moving across the moon's reflection.
    // Stagger their phases to avoid flashing the whole surface at once.
    let masks = [0, 1, 6, 0x1c, 0x38, 0x60, 0x40, 0];
    for i in 0..256 {
        let j = i % 32;
        let x = 126 + 7 * ((j * 5 + j / 5) % 12);
        let y = 127 + j * 7 / 4;
        let [lo, hi] = hgr_address(One, x, y).to_le_bytes();
        ram[0x6000 + i] = lo;
        ram[0x6100 + i] = hi;
        ram[0x6200 + i] = masks[(i / 32 + j * 3) % 8];
    }
    #[rustfmt::skip]
    let code: &'static [u8] = &[
        0x20, 0x11, 0x10,       // loop: JSR toggle
        0x20, 0x00, 0x11,       // JSR delay
        0x8a, 0x38, 0xe9, 0x20, // TXA / SEC / SBC #32
        0xaa, 0x20, 0x11, 0x10, // TAX / JSR toggle (erase)
        0x4c, 0x00, 0x10,       // JMP loop
        0xbd, 0x00, 0x60,       // toggle: LDA $6000,X
        0x85, 0x00,             // STA $00
        0xbd, 0x00, 0x61,       // LDA $6100,X
        0x85, 0x01,             // STA $01
        0xb1, 0x00,             // LDA ($00),Y
        0x5d, 0x00, 0x62,       // EOR $6200,X
        0x91, 0x00,             // STA ($00),Y
        0xe8, 0x8a, 0x29, 0x1f, // INX / TXA / AND #31
        0xd0, 0xe9, 0x60,       // BNE toggle / RTS
    ];
    code
}

fn cursor(ram: &mut [u8; 65536]) -> &'static [u8] {
    // $00/$01 are requested coordinates and $02/$03 are displayed coordinates.
    ram[..4].copy_from_slice(&[20, 12, 20, 12]);
    for row in 0..24 {
        let [lo, hi] = hgr_address(One, 0, row * 8).to_le_bytes();
        ram[0x6000 + row] = lo;
        ram[0x6020 + row] = hi;
    }
    #[rustfmt::skip]
    let code: &'static [u8] = &[
        0x20, 0x20, 0x10,       // JSR draw
        0xa5, 0x00, 0xc5, 0x02, // poll: LDA $00 / CMP $02
        0xd0, 0x06,             // BNE move
        0xa5, 0x01, 0xc5, 0x03, // LDA $01 / CMP $03
        0xf0, 0xf4,             // BEQ poll
        0x20, 0x20, 0x10,       // move: JSR draw (erase)
        0xa5, 0x00, 0x85, 0x02, // LDA $00 / STA $02
        0xa5, 0x01, 0x85, 0x03, // LDA $01 / STA $03
        0x20, 0x20, 0x10,       // JSR draw
        0x4c, 0x03, 0x10,       // JMP poll
        0xa4, 0x02, 0xa6, 0x03, // draw: LDY $02 / LDX $03
        0xbd, 0x00, 0x60,       // LDA $6000,X
        0x85, 0x04,             // STA $04
        0xbd, 0x20, 0x60,       // LDA $6020,X
        0x85, 0x05, 0xa2, 0x08, // STA $05 / LDX #8
        0xb1, 0x04, 0x49, 0x7f, // row: LDA ($04),Y / EOR #$7F
        0x91, 0x04,             // STA ($04),Y
        0xa5, 0x05, 0x18,       // LDA $05 / CLC
        0x69, 0x04, 0x85, 0x05, // ADC #4 / STA $05 (next scanline)
        0xca, 0xd0, 0xf0, 0x60, // DEX / BNE row / RTS
    ];
    code
}

fn palette(ram: &mut [u8; 65536]) -> &'static [u8] {
    for y in (0..48).step_by(2) {
        for x in 0..40 {
            let offset = lores_address(One, x, y) - 0x0400;
            let color = (4 * (y / 12) + x / 10) as u8;
            ram[0x4000 + usize::from(offset)] = color * 0x11;
        }
    }
    #[rustfmt::skip]
    let code: &'static [u8] = &[
        0xa2, 0x05,             // loop: LDX #5 (hold each swatch for about 0.5 s)
        0x20, 0x00, 0x11,       // wait: JSR delay
        0xca, 0xd0, 0xfa,       // DEX / BNE wait
        0xa9, 0x04, 0x85, 0x01, // LDA #4 / STA $01
        0xb1, 0x00, 0x18,       // next: LDA ($00),Y / CLC
        0x69, 0x11, 0x90, 0x02, // ADC #$11 / BCC store
        0xa9, 0x00,             // LDA #0 (wrap white to black)
        0x91, 0x00,             // store: STA ($00),Y
        0xc8, 0xd0, 0xf2,       // INY / BNE next
        0xe6, 0x01, 0xa5, 0x01, // INC $01 / LDA $01
        0xc9, 0x08, 0xd0, 0xea, // CMP #8 / BNE next
        0x4c, 0x00, 0x10,       // JMP loop
    ];
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_animates_after_the_cpu_copies_the_image() {
        let image = core::array::from_fn(|n| (n ^ (n >> 8)) as u8);
        let mut demo = Demo::new(Program::Landscape, &image);
        assert_eq!(&demo.bus.ram[0x2000..0x4000], &image);
        demo.run(4_000).unwrap();
        let first = demo.bus.ram;
        assert_ne!(&first[0x2000..0x4000], &image);
        demo.run(100_000).unwrap();
        assert_ne!(&demo.bus.ram[0x2000..0x4000], &first[0x2000..0x4000]);
        assert_eq!(&demo.bus.ram[0x4000..0x6000], &image);
    }

    #[test]
    fn only_cpu_execution_moves_the_cursor_and_restores_the_grid() {
        let mut demo = Demo::new(Program::Cursor, &[0x42; 8192]);
        let start = usize::from(hgr_address(One, 140, 96));
        let end = usize::from(hgr_address(One, 147, 88));
        demo.move_cursor(1, -1);
        assert_eq!(demo.bus.ram[start], 0x42 ^ 0x7f);
        assert_eq!(demo.bus.ram[end], 0x42);
        demo.run(1_000).unwrap();
        for line in 0..8 {
            assert_eq!(demo.bus.ram[start + line * 1024], 0x42);
            assert_eq!(demo.bus.ram[end + line * 1024], 0x42 ^ 0x7f);
        }
    }

    #[test]
    fn palette_rotates_and_wraps_both_nibbles() {
        let mut demo = Demo::new(Program::Palette, &[0; 8192]);
        let last = usize::from(lores_address(One, 39, 47));
        assert_eq!(demo.bus.ram[last], 0xff);
        demo.run(540_000).unwrap();
        assert_eq!(demo.bus.ram[last], 0);
        assert_eq!(demo.bus.ram[0x0400], 0x11);
    }
}
