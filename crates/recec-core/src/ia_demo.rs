//! CEC-IA and expanded CEC-2000 diagnostics use the CPU's view of page one.
//! No firmware or slot card is required to enable the display modes.

use crate::{
    Model,
    board::CYCLES_PER_FRAME,
    cec::Cec,
    mos6502::{Bus, Cpu, Registers},
    rom::Roms,
    video::{HGR_HEIGHT, Page::One, hgr_address, lores_address, text_dots},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Text,
    Lores,
    Hires,
}

pub fn demo(roms: Roms, pattern: Pattern) -> Cec {
    demo_for(Model::CecIa, roms, pattern)
}

pub fn demo_for(model: Model, roms: Roms, pattern: Pattern) -> Cec {
    let name: &[u8] = match model {
        Model::CecIa => b"CEC-IA",
        Model::Cec2000 => b"CEC-2000",
        Model::CecI => panic!("wide diagnostics require auxiliary video RAM"),
    };
    let mut machine = Cec::with_model(model, roms);
    let board = &mut machine.board;
    if model == Model::Cec2000 {
        board.write(0xc071, 0); // Enable the first 64 KiB expansion.
    }
    board.write(0xc001, 0); // 80STORE makes PAGE2 select a bank.
    board.write(0xc00d, 0); // 80COL
    if pattern != Pattern::Text {
        board.write(0xc050, 0); // graphics, full screen after power-on
        board.write(0xc05e, 0); // AN3 low for double graphics
        board.write(0xc0b0, 0x10); // enable colour
    }
    if pattern == Pattern::Hires {
        board.write(0xc057, 0); // also banks $2000..$3FFF
    }
    // The scanner reads AUX first, then MAIN. Finish with MAIN selected.
    for bank in 0..2 {
        board.write(if bank == 0 { 0xc055 } else { 0xc054 }, 0);
        for col in 0..40 {
            let x = col * 2 + bank;
            match pattern {
                Pattern::Text => {
                    for (y, row) in CARD.iter().enumerate() {
                        let code = if y == 3 && (5..5 + name.len()).contains(&x) {
                            name[x - 5] & 0x3f
                        } else if y == 3 || y == 21 {
                            row[x] & 0x3f // inverse title bars
                        } else {
                            row[x] | 0x80
                        };
                        board.write(lores_address(One, col, 2 * y), code);
                    }
                }
                Pattern::Lores => {
                    for y in (0..48).step_by(2) {
                        let color = |y| {
                            let code = sunset(x, y);
                            // Pre-rotate AUX one bit to match the DLORES shifter.
                            if bank == 0 {
                                (code * 0x11).rotate_right(1) & 15
                            } else {
                                code
                            }
                        };
                        board.write(lores_address(One, col, y), color(y) | color(y + 1) << 4);
                    }
                }
                Pattern::Hires => {
                    for y in 0..HGR_HEIGHT {
                        let mut dots = 0;
                        for bit in 0..7 {
                            let lit = test_card(x * 7 + bit, y, &board.roms.u13, name);
                            dots |= u8::from(lit) << bit;
                        }
                        board.write(hgr_address(One, col * 7, y), dots);
                    }
                }
            }
        }
    }
    // JMP $0800. Keep the scanner running and leave the ROM vectors intact.
    board.write(0x0800, 0x4c);
    board.write(0x0801, 0);
    board.write(0x0802, 8);
    machine.cpu = Cpu::from_registers(Registers {
        pc: 0x0800,
        ..Registers::default()
    });
    machine.run(CYCLES_PER_FRAME as u32).expect("JMP $0800");
    machine
}

const BLANK: &[u8; 80] = &[b' '; 80];
const MARKS: &[u8; 80] =
    b"01      10        20        30        40        50        60        70        80";
const RULER: &[u8; 80] =
    b"12345678901234567890123456789012345678901234567890123456789012345678901234567890";
const CARD: [&[u8; 80]; 24] = [
    MARKS,
    RULER,
    BLANK,
    b"                                  TEXT DISPLAY                      80 X 24     ",
    BLANK,
    b"             AUXILIARY RAM                              MAIN RAM                ",
    b"         ODD COLUMNS   01 - 79                   EVEN COLUMNS   02 - 80         ",
    BLANK,
    b"      A B C D E F G H I J K L M N O P Q R S T U V W X Y Z 0 1 2 3 4 5 6 7 8 9   ",
    b"       a b c d e f g h i j k l m n o p q r s t u v w x y z 0 1 2 3 4 5 6 7 8 9  ",
    b"      AaBbCcDdEeFfGgHhIiJjKkLlMmNnOoPpQqRrSsTtUuVvWwXxYyZz00112233445566778899  ",
    BLANK,
    MARKS,
    RULER,
    BLANK,
    b"       ABCDEFGHIJKLMNOPQRSTUVWXYZ              abcdefghijklmnopqrstuvwxyz       ",
    b"        0123456789   + - * / = %               ( ) [ ] < > $ # & ! ? : ;        ",
    BLANK,
    b"                  THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG                   ",
    b"                  The quick brown fox jumps over the lazy dog                   ",
    BLANK,
    b"     80STORE ON                 7 X 8 MATRIX                       80COL ON     ",
    BLANK,
    RULER,
];

// A pagoda at dusk. The bottom strip gives each colour five columns,
// so every swatch crosses both a bank boundary and a colour phase.
fn sunset(x: usize, y: usize) -> u8 {
    let sun = x.abs_diff(51);
    let tower = x.abs_diff(16);
    match y {
        46.. => return 15 * ((x + y) % 2) as u8,
        45 | 40 => return 0,
        41..=44 => return (x / 5) as u8,
        27.. => {
            if 2 * y > 71 + x.min(79 - x) {
                return 0;
            }
            if sun < 7 + (3 * y) % 7 && (x + y * y) % 13 < 11 {
                return if y.is_multiple_of(2) { 15 } else { 13 };
            }
            return if (x / 4 + y * 3).is_multiple_of(11) {
                7
            } else {
                6
            };
        }
        _ => {}
    }
    if y >= 23 + tower / 4 && x < 32 || y >= 19 + x.abs_diff(76) / 2 {
        return 0;
    }
    if y >= 3 && tower == 0 {
        return 0;
    }
    if (6..24).contains(&y) {
        let tier = (y - 6) / 6;
        let eave = 6 + tier;
        let silhouette = match (y - 6) % 6 {
            0 => tower <= 1 + tier,
            1 => tower <= 3 + tier || tower == eave,
            2 => tower <= eave,
            4 if tower == 2 => return 13,
            _ => tower <= 3 + tier,
        };
        if silhouette {
            return 0;
        }
    }
    if y >= 18 + x.abs_diff(33) / 2 || y >= 14 + x.abs_diff(71) * 2 / 3 {
        return 2;
    }
    if sun * sun + y.abs_diff(15).pow(2) <= 81 {
        return 15;
    }
    if matches!(
        (x, y),
        (28 | 30 | 34 | 36, 9) | (29 | 35, 10) | (31 | 33, 6) | (32, 7)
    ) {
        return 0;
    }
    match y {
        0..=5 => {
            if (x * 19 + y * 23).is_multiple_of(83) {
                15
            } else {
                2
            }
        }
        6..=10 => 6,
        11..=14 => 3,
        15..=19 => 9,
        _ => 13,
    }
}

// Twice as many horizontal samples as vertical, at the bench's 280:192
// display aspect. Keep the registration circles round on the monitor.
fn test_card(x: usize, y: usize, font: &[u8; 4096], name: &[u8]) -> bool {
    let dx = x.abs_diff(280);
    let dy = y.abs_diff(96);
    let radius = dx * dx + 4 * dy * dy;
    if dx >= 272 || dy >= 92 {
        return (x / 28 + y / 14).is_multiple_of(2);
    }
    if radius > 168 * 168 {
        let corner = dx.abs_diff(212).pow(2) + 4 * dy.abs_diff(60).pow(2);
        if corner <= 46 * 46 {
            return (40 * 40..=43 * 43).contains(&corner) || dx == 212 || dy == 60;
        }
        return (x + 8) % 32 < 4 || dy.is_multiple_of(16);
    }
    if radius >= 164 * 164 {
        return true;
    }
    let label = |text: &[u8], top: usize| {
        // Align lit strokes to the four-clock colour period.
        let start = (280 - text.len() * 14) & !3;
        if x < start || x >= start + text.len() * 28 {
            return false;
        }
        let dot = (x - start) / 4;
        let line = text_dots(font, text[dot / 7] | 0x80, (y - top) / 2, false, false);
        line & (1 << (dot % 7)) != 0
    };
    match y {
        29..=44 => label(name, 29),
        48..=76 => {
            // PAL colour bars. Serialize continuously across 7-bit bytes.
            let bars = [15, 13, 14, 12, 3, 1, 2, 0];
            bars[(x - 120) / 40] & (1 << (x % 4)) != 0
        }
        79..=88 => {
            let level = (x - 112) / 68;
            x % 4 < level
        }
        91..=101 => dx < 2 || dy == 0 || dx % 14 < 2 && dy <= 2,
        104..=130 => {
            // Seven-bit bank seams and one-dot resolution in the same band.
            let width = [14, 7, 4, 3, 2, 1][(x - 112) / 56];
            (x / width).is_multiple_of(2)
        }
        137..=152 => label(b"560X192", 137),
        _ => dx < 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{screen::Monitor, video::WIDE_WIDTH};
    use alloc::vec;

    #[test]
    fn ruler_pairs_go_to_different_banks_and_survive_the_idle_loop() {
        let mut machine = demo(Roms::blank(), Pattern::Text);
        assert_eq!(machine.board.read(0x0480), b'2' | 0x80);
        assert_eq!(machine.board.read(0x07f7), b'0' | 0x80);
        machine.board.write(0xc055, 0);
        assert_eq!(machine.board.read(0x0480), b'1' | 0x80);
        assert_eq!(machine.board.read(0x07f7), b'9' | 0x80);
        machine.run(CYCLES_PER_FRAME as u32).unwrap();
        assert_eq!(machine.cpu.registers().pc, 0x0800);
    }

    #[test]
    fn both_halves_of_each_lores_byte_show_the_same_sixteen_swatches() {
        let machine = demo(Roms::blank(), Pattern::Lores);
        let mut pixels = vec![0; WIDE_WIDTH * HGR_HEIGHT];
        machine.render(&mut pixels);
        for y in [42, 43] {
            let start = y * 4 * WIDE_WIDTH;
            for (x, &pixel) in pixels[start..start + WIDE_WIDTH].iter().enumerate() {
                assert_eq!(pixel, 16 + (x / 35) as u8);
            }
        }
    }

    #[test]
    fn first_scanned_hires_frame_resolves_single_dots_across_bank_seams() {
        let machine = demo(Roms::blank(), Pattern::Hires);
        let mut pixels = vec![[0; 4]; WIDE_WIDTH * HGR_HEIGHT];
        machine.render_monitor(
            Monitor::Mono {
                ink: 0xffffff,
                background: 0,
            },
            &mut pixels,
        );
        for x in 392..434 {
            assert_eq!(
                pixels[108 * WIDE_WIDTH + x][0],
                if x % 2 == 0 { 255 } else { 0 }
            );
        }
    }
}
