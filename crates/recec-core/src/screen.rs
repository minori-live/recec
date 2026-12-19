//! The video scanner captures 40 memory accesses per visible line. Changing
//! monitors replays the captured signal without touching the bus or the CPU.
use crate::{
    board::{CYCLES_PER_FRAME, CYCLES_PER_LINE, LINES_PER_FRAME},
    pal,
    video::{
        HGR_HEIGHT, HGR_WIDTH, LORES_WIDTH, Page, VideoMode, WIDE_WIDTH, hgr_address,
        lores_address, text_dots, write_cell,
    },
};
use alloc::{boxed::Box, vec};

pub type Pixel = [u8; 4];

pub(crate) struct AuxVideo<'a> {
    pub ram: &'a [u8; 65536],
    pub col80: bool,
    pub double_graphics: bool,
}

impl<'a> AuxVideo<'a> {
    pub(crate) fn bank(&self, text: bool) -> Option<&'a [u8; 65536]> {
        let enabled = if text {
            self.col80
        } else {
            self.double_graphics
        };
        enabled.then_some(self.ram)
    }
}

#[derive(Clone, Copy)]
pub enum Monitor {
    /// Colours are packed as 0xRRGGBB. The beam has five LORES duty cycles.
    Mono {
        ink: u32,
        background: u32,
    },
    Color,
}

impl Monitor {
    fn levels(self) -> [Pixel; 5] {
        let (bright, dark) = match self {
            Self::Mono { ink, background } => (ink, background),
            Self::Color => (0xffffff, 0),
        };
        core::array::from_fn(|i| {
            let channel = |shift: u32| {
                let a = (dark >> shift) & 255;
                let b = (bright >> shift) & 255;
                ((a * (4 - i as u32) + b * i as u32 + 2) / 4) as u8
            };
            [channel(16), channel(8), channel(0), 255]
        })
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Cell {
    /// 7 bits plus a half-dot delay for HGR, a cyclic 4-bit code for LORES.
    pub dots: u8,
    /// In double-width modes, seven auxiliary dots precede seven main dots.
    pub aux: Option<u8>,
    pub lores: bool,
    pub chroma: bool,
}

#[derive(Clone)]
struct Line {
    cells: [Cell; LORES_WIDTH],
    number: u64,
    burst: bool,
}

impl Line {
    fn new(number: u64, burst: bool) -> Self {
        Self {
            cells: [Cell::default(); LORES_WIDTH],
            number,
            burst,
        }
    }

    fn draw<const WIDTH: usize>(
        &self,
        decoder: &mut pal::Decoder,
        levels: &[Pixel; 5],
        color: bool,
        row: &mut [Pixel; WIDTH],
    ) {
        let composite = color && self.burst;
        if composite {
            decoder.draw(self.number, &self.cells, row);
        } else {
            decoder.reset();
        }
        // The physical monochrome switch bypasses the colour path. D4 and
        // TEXT can independently turn it off, including partway down a frame.
        for (cell, pixels) in self
            .cells
            .iter()
            .zip(row.chunks_exact_mut(WIDTH / LORES_WIDTH))
        {
            if composite && cell.chroma {
                continue;
            }
            let mono = |dots: u8| -> [Pixel; 7] {
                if cell.lores {
                    [levels[(dots & 15).count_ones() as usize]; 7]
                } else {
                    core::array::from_fn(|bit| levels[usize::from((dots >> bit) & 1) * 4])
                }
            };
            write_cell(pixels, mono(cell.dots), cell.aux.map(mono));
        }
    }
}

pub struct Raster {
    lines: Box<[Line]>,
    wide: bool,
}

impl Default for Raster {
    fn default() -> Self {
        Self {
            lines: vec![Line::new(0, false); HGR_HEIGHT].into_boxed_slice(),
            wide: false,
        }
    }
}

impl Raster {
    pub(crate) fn wide() -> Self {
        Self {
            wide: true,
            ..Self::default()
        }
    }

    pub(crate) fn fetch(
        &mut self,
        cycle: u64,
        mode: VideoMode,
        d4: bool,
        ram: &[u8; 65536],
        u13: &[u8; 4096],
        extra: Option<AuxVideo<'_>>,
    ) {
        let number = cycle / CYCLES_PER_LINE;
        let y = (number % LINES_PER_FRAME) as usize;
        let h = (cycle % CYCLES_PER_LINE) as usize;
        if y >= HGR_HEIGHT || h < 16 {
            return;
        }
        let text = mode.text_line(y);
        let line = &mut self.lines[y];
        if h == 16 {
            line.number = number;
            line.burst = !text && d4;
        }
        if !(24..64).contains(&h) {
            return;
        }
        let col = h - 24;
        let address = mode.line_start(y) + col;
        let data = ram[address];
        let aux = extra.and_then(|v| v.bank(text)).map(|bank| bank[address]);
        let lores = !text && !mode.hires;
        let (dots, aux) = if text {
            let flash = (cycle / (16 * CYCLES_PER_FRAME)) & 1 != 0;
            let glyph = |byte| text_dots(u13, byte, y, mode.alt_charset, flash);
            (glyph(data), aux.map(glyph))
        } else if let Some(aux) = aux {
            // Provisional IIe wiring for the CEC-IA and CEC-2000 shifters.
            // DHGR shifts seven bits from each bank with no D7 delay.
            // For DLORES the auxiliary colour code is stored rotated right
            // one; main starts seven clocks later. Both need the same +1
            // rotation relative to the ordinary 14-clock LORES cell.
            let pattern = |byte: u8| {
                if lores {
                    let code = (byte >> (y & 4)) & 15;
                    (code * 0x11).rotate_left(1 + (col as u32 & 1) * 2)
                } else {
                    byte & 0x7f
                }
            };
            (pattern(data), Some(pattern(aux)))
        } else {
            // U13 A11 = graphics, A10..3 = data, A2 = VC, A1 = /HIRES,
            // A0 = H0. The odd LORES column is already phase-corrected.
            let index =
                0x800 | (usize::from(data) << 3) | (y & 4) | (usize::from(lores) << 1) | (col & 1);
            let pattern = !u13[index];
            let dots = if lores {
                pattern
            } else {
                (pattern & 0x7f) | (data & 0x80)
            };
            (dots, None)
        };
        line.cells[col] = Cell {
            dots,
            aux,
            lores,
            chroma: !text && d4,
        };
    }

    pub fn render(&self, monitor: Monitor, pixels: &mut [Pixel]) {
        if self.wide {
            self.render_rows::<WIDE_WIDTH>(monitor, pixels);
        } else {
            self.render_rows::<HGR_WIDTH>(monitor, pixels);
        }
    }

    fn render_rows<const WIDTH: usize>(&self, monitor: Monitor, pixels: &mut [Pixel]) {
        let levels = monitor.levels();
        let mut decoder = pal::Decoder::default();
        let color = matches!(monitor, Monitor::Color);
        let frame = &mut pixels[..HGR_HEIGHT * WIDTH];
        for (line, row) in self.lines.iter().zip(frame.as_chunks_mut::<WIDTH>().0) {
            line.draw(&mut decoder, &levels, color, row);
        }
    }
}

/// The standalone flat-bus demos have no IOU or character ROM. Reproduce
/// U13's graphics patterns directly from page 1 and use the same receiver.
pub fn render_demo(
    ram: &[u8; 65536],
    lores: bool,
    cycles: u64,
    monitor: Monitor,
    pixels: &mut [Pixel],
) {
    let levels = monitor.levels();
    let mut decoder = pal::Decoder::default();
    let frame = &mut pixels[..HGR_HEIGHT * HGR_WIDTH];
    let first = cycles / CYCLES_PER_FRAME * LINES_PER_FRAME;
    for (y, row) in frame.as_chunks_mut::<HGR_WIDTH>().0.iter_mut().enumerate() {
        let mut line = Line::new(first + y as u64, true);
        for (col, cell) in line.cells.iter_mut().enumerate() {
            let dots = if lores {
                let byte = ram[usize::from(lores_address(Page::One, col, y / 4))];
                let code = (byte >> (y & 4)) & 15;
                (code * 0x11).rotate_left((col as u32 & 1) * 2)
            } else {
                ram[usize::from(hgr_address(Page::One, col * 7, y))]
            };
            *cell = Cell {
                dots,
                aux: None,
                lores,
                chroma: true,
            };
        }
        line.draw(
            &mut decoder,
            &levels,
            matches!(monitor, Monitor::Color),
            row,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{board::Board, mos6502::Bus, rom::Roms};

    fn advance_to(board: &mut Board, cycle: u64) {
        while board.cycles() < cycle {
            board.read(0);
        }
    }

    #[test]
    fn fetch_precedes_cpu_write_and_page_switch_on_the_same_cycle() {
        let mut board = Board::new(Roms::blank());
        board.roms.u13[0] = !1;
        board.roms.u13[8] = !2;
        board.ram[0x800..0x828].fill(1);
        advance_to(&mut board, 24);
        board.write(0x400, 1);
        board.read(0xc055);
        advance_to(&mut board, 64);
        let cells = &board.raster.lines[0].cells;
        assert_eq!([cells[0].dots, cells[1].dots, cells[2].dots], [1, 1, 2]);
        assert_eq!(board.ram[0x400], 1);
    }

    #[test]
    fn lores_uses_both_u13_phases_and_d4_changes_only_future_lines() {
        let mut board = Board::new(Roms::blank());
        board.read(0xc050);
        board.write(0xc0b0, 0x10);
        // Synthetic U13 outputs distinguish the ROM path from a nibble lookup.
        board.roms.u13[0x802..0x804].copy_from_slice(&[!0x33, !0xcc]);
        board.roms.u13[0x806..0x808].copy_from_slice(&[!0xff, !0xff]);
        advance_to(&mut board, 65);
        board.write(0xc0b0, 0);
        advance_to(&mut board, 65 * 5);
        let mut pixels = vec![[0; 4]; HGR_WIDTH * HGR_HEIGHT];
        board.raster.render(Monitor::Color, &mut pixels);
        // Purple across both even and odd columns of the first scanline.
        for &[r, g, b, _] in &pixels[10..270] {
            assert!(r > 160 && g < 100 && b > 160);
        }
        assert_eq!(pixels[HGR_WIDTH + 10], [128, 128, 128, 255]);
        assert_eq!(pixels[4 * HGR_WIDTH + 10], [255; 4]);
        board.raster.render(
            Monitor::Mono {
                ink: 0xffa000,
                background: 0x110000,
            },
            &mut pixels,
        );
        assert_eq!(pixels[10], [136, 80, 0, 255]);
        assert_eq!(board.cycles(), 65 * 5);
        assert!(!board.color_enabled());
    }

    #[test]
    fn mixed_text_has_no_burst_or_chroma_from_the_last_graphics_line() {
        let mut board = Board::new(Roms::blank());
        board.read(0xc050);
        board.read(0xc053);
        board.write(0xc0b0, 0x10);
        board.roms.u13[0x806..0x808].copy_from_slice(&[!0x66, !0x99]);
        board.roms.u13[0] = !0x55;
        advance_to(&mut board, 65 * 161);
        let mut pixels = vec![[0; 4]; HGR_WIDTH * HGR_HEIGHT];
        board.raster.render(Monitor::Color, &mut pixels);
        let split = 160 * HGR_WIDTH;
        let [r, _, b, _] = pixels[split - 100];
        assert!(b > r);
        assert_eq!(&pixels[split..split + 2], &[[255; 4], [0, 0, 0, 255]]);
    }

    #[test]
    fn wide_mixed_page_shifts_aux_then_main_and_keeps_80_columns_without_double_graphics() {
        let mut raster = Raster::wide();
        let mode = VideoMode {
            page: Page::Two,
            text: false,
            mixed: true,
            hires: true,
            ..VideoMode::default()
        };
        let mut main = [0; 65536];
        let mut aux = [0; 65536];
        let mut font = [0xff; 4096];
        // D7 never delays a DHGR dot. In ordinary HGR the U13 pattern wins.
        aux[0x4000] = 0x81;
        main[0x4000] = 0xc0;
        font[0x801] = !2;
        let start = usize::from(lores_address(Page::Two, 0, 40));
        aux[start] = 1;
        main[start + 39] = 2;
        font[8] = !2;
        font[16] = !4;
        for (y, h) in [(0, 24), (0, 25), (160, 24), (160, 63)] {
            raster.fetch(
                y * CYCLES_PER_LINE + h,
                mode,
                false,
                &main,
                &font,
                Some(AuxVideo {
                    ram: &aux,
                    col80: true,
                    double_graphics: h == 24 && y == 0,
                }),
            );
        }
        let mut pixels = vec![[0; 4]; WIDE_WIDTH * HGR_HEIGHT];
        raster.render(Monitor::Color, &mut pixels);
        let lit = |y: usize| {
            pixels[y * WIDE_WIDTH..(y + 1) * WIDE_WIDTH]
                .iter()
                .enumerate()
                .filter_map(|(x, p)| (*p == [255; 4]).then_some(x))
                .collect::<alloc::vec::Vec<_>>()
        };
        assert_eq!(lit(0), [0, 13, 16, 17]);
        assert_eq!(lit(160), [1, 79 * 7 + 2]);
    }

    #[test]
    fn double_lores_preserves_colour_phase_and_both_nibbles_with_d4_off() {
        let mut raster = Raster::wide();
        let mode = VideoMode {
            text: false,
            ..VideoMode::default()
        };
        // Purple in both banks on the first row, then white/black stripes.
        let aux = [0xf9; 65536];
        let main = [0x03; 65536];
        let font = [0; 4096];
        for y in [0, 1, 4] {
            for h in 16..64 {
                raster.fetch(
                    y * CYCLES_PER_LINE + h,
                    mode,
                    y == 0,
                    &main,
                    &font,
                    Some(AuxVideo {
                        ram: &aux,
                        col80: true,
                        double_graphics: true,
                    }),
                );
            }
        }
        let mut pixels = vec![[0; 4]; WIDE_WIDTH * HGR_HEIGHT];
        raster.render(Monitor::Color, &mut pixels);
        for &[r, g, b, _] in &pixels[20..WIDE_WIDTH - 20] {
            assert!(r > 160 && g < 100 && b > 160);
        }
        assert_eq!(pixels[WIDE_WIDTH + 10], [128, 128, 128, 255]);
        let stripe = &pixels[4 * WIDE_WIDTH..4 * WIDE_WIDTH + 14];
        assert_eq!(stripe[..7], [[255; 4]; 7]);
        assert_eq!(stripe[7..], [[0, 0, 0, 255]; 7]);
    }
}
