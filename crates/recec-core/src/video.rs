//! Text and graphics from the CEC-I display pages (hardware manual §3.5)
//! and the CEC-IA and expanded CEC-2000 auxiliary bank.
//! Sample RAM directly, without advancing the CPU clock or triggering I/O.

use crate::screen::AuxVideo;

pub const HGR_WIDTH: usize = 280;
/// Wide boards keep one output pixel per shift clock, even in 40-column modes.
pub const WIDE_WIDTH: usize = HGR_WIDTH * 2;
pub const HGR_HEIGHT: usize = 192;
pub const LORES_WIDTH: usize = 40;
pub const LORES_HEIGHT: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    One = 1,
    Two = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoMode {
    pub page: Page,
    pub text: bool,
    pub mixed: bool,
    pub hires: bool,
    pub alt_charset: bool,
}

impl Default for VideoMode {
    fn default() -> Self {
        Self {
            page: Page::One,
            text: true,
            mixed: false,
            hires: false,
            alt_charset: false,
        }
    }
}

impl VideoMode {
    pub(crate) fn text_line(self, y: usize) -> bool {
        self.text || (self.mixed && y >= 160)
    }

    pub(crate) fn line_start(self, y: usize) -> usize {
        if self.hires && !self.text_line(y) {
            usize::from(hgr_address(self.page, 0, y))
        } else {
            usize::from(lores_address(self.page, 0, y / 4))
        }
    }
}

/// One scanner fetch fills seven pixels on CEC-I, fourteen on wide boards.
/// With a single bank the wide screen repeats each dot, keeping the beam
/// aligned when a program changes modes in the middle of a line.
pub(crate) fn write_cell<T: Copy>(pixels: &mut [T], main: [T; 7], aux: Option<[T; 7]>) {
    if pixels.len() == 7 {
        pixels.copy_from_slice(&main);
    } else if let Some(aux) = aux {
        pixels[..7].copy_from_slice(&aux);
        pixels[7..].copy_from_slice(&main);
    } else {
        for (pair, pixel) in pixels.as_chunks_mut::<2>().0.iter_mut().zip(main) {
            *pair = [pixel; 2];
        }
    }
}

// Rows n, n+8 and n+16 occupy the first 120 bytes of each 128-byte block.
const fn row_offset(row: usize) -> usize {
    (row % 8) * 128 + (row / 8) * 40
}

/// Byte containing pixel (x, y) on a 280×192 page. Bit 0 is leftmost.
pub const fn hgr_address(page: Page, x: usize, y: usize) -> u16 {
    assert!(x < HGR_WIDTH && y < HGR_HEIGHT);
    // Each scanline inside a character row selects a different 1 KiB bank.
    (page as usize * 0x2000 + (y % 8) * 0x400 + row_offset(y / 8) + x / 7) as u16
}

/// Byte containing pixel (x, y) on a 40×48 page. Even rows use bits 0–3.
pub const fn lores_address(page: Page, x: usize, y: usize) -> u16 {
    assert!(x < LORES_WIDTH && y < LORES_HEIGHT);
    (page as usize * 0x400 + row_offset(y / 2) + x) as u16
}

fn unpack(byte: u8) -> [u8; 7] {
    core::array::from_fn(|bit| (byte >> bit) & 1)
}

pub(crate) fn text_dots(font: &[u8; 4096], code: u8, y: usize, alt: bool, flash: bool) -> u8 {
    // U13 holds both polarities. Only the flashing range needs remapping.
    let glyph = if !alt && (0x40..0x80).contains(&code) {
        (code & 0x3f) | if flash { 0x80 } else { 0 }
    } else {
        code
    };
    !font[usize::from(glyph) * 8 + y % 8] & 0x7f
}

fn hires_line(ram: &[u8; 65536], page: Page, y: usize, row: &mut [u8; HGR_WIDTH]) {
    let start = usize::from(hgr_address(page, 0, y));
    for (group, &byte) in row.as_chunks_mut::<7>().0.iter_mut().zip(&ram[start..]) {
        *group = unpack(byte);
    }
}

/// Write 280×192 row-major 0/1 pixels. Ignore bit 7 (colour phase).
pub fn decode_hgr(ram: &[u8; 65536], page: Page, pixels: &mut [u8]) {
    let frame = &mut pixels[..HGR_WIDTH * HGR_HEIGHT];
    for (y, row) in frame.as_chunks_mut::<HGR_WIDTH>().0.iter_mut().enumerate() {
        hires_line(ram, page, y, row);
    }
}

/// Write 40×48 row-major four-bit colour indices, one byte per pixel.
pub fn decode_lores(ram: &[u8; 65536], page: Page, pixels: &mut [u8]) {
    let frame = &mut pixels[..LORES_WIDTH * LORES_HEIGHT];
    for (y, row) in frame
        .as_chunks_mut::<LORES_WIDTH>()
        .0
        .iter_mut()
        .enumerate()
    {
        let start = usize::from(lores_address(page, 0, y));
        let shift = (y % 2) * 4;
        for (pixel, &byte) in row.iter_mut().zip(&ram[start..]) {
            *pixel = (byte >> shift) & 0x0f;
        }
    }
}

/// Decode the visible page into 280×192 pixels. Values 0/1 denote phosphor
/// off/on, and 16..=31 encode LORES colours, including on mixed screens.
/// `flash` selects the normal half of the flashing character cycle.
pub fn decode_screen(
    ram: &[u8; 65536],
    font: &[u8; 4096],
    mode: VideoMode,
    flash: bool,
    pixels: &mut [u8],
) {
    decode_rows::<HGR_WIDTH>(ram, font, mode, flash, pixels, None);
}

/// The same digital snapshot at 560×192, with optional auxiliary fetches.
pub(crate) fn decode_wide_screen(
    ram: &[u8; 65536],
    font: &[u8; 4096],
    mode: VideoMode,
    flash: bool,
    pixels: &mut [u8],
    extra: AuxVideo<'_>,
) {
    decode_rows::<WIDE_WIDTH>(ram, font, mode, flash, pixels, Some(extra));
}

fn decode_rows<const WIDTH: usize>(
    ram: &[u8; 65536],
    font: &[u8; 4096],
    mode: VideoMode,
    flash: bool,
    pixels: &mut [u8],
    extra: Option<AuxVideo<'_>>,
) {
    let frame = &mut pixels[..WIDTH * HGR_HEIGHT];
    for (y, row) in frame.as_chunks_mut::<WIDTH>().0.iter_mut().enumerate() {
        let text = mode.text_line(y);
        let start = mode.line_start(y);
        let aux = extra.as_ref().and_then(|v| v.bank(text));
        let decode = |byte: u8, auxiliary: bool| {
            if text {
                unpack(text_dots(font, byte, y, mode.alt_charset, flash))
            } else if mode.hires {
                unpack(byte)
            } else {
                let mut code = (byte >> (y & 4)) & 15;
                if auxiliary {
                    // Undo the IIe DLORES auxiliary nibble's right rotation.
                    code = ((code << 1) | (code >> 3)) & 15;
                }
                [16 + code; 7]
            }
        };
        for (col, cell) in row.chunks_exact_mut(WIDTH / LORES_WIDTH).enumerate() {
            let main = decode(ram[start + col], false);
            write_cell(cell, main, aux.map(|bank| decode(bank[start + col], true)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Page::*, *};

    #[test]
    fn scanlines_follow_the_interleaved_page_layout() {
        assert_eq!(hgr_address(One, 0, 1), 0x2400);
        assert_eq!(hgr_address(One, 0, 8), 0x2080);
        assert_eq!(hgr_address(One, 0, 64), 0x2028);
        assert_eq!(hgr_address(One, 7, 128), 0x2051);
        assert_eq!(hgr_address(Two, 279, 191), 0x5ff7);
        assert_eq!(lores_address(One, 0, 2), 0x0480);
        assert_eq!(lores_address(One, 0, 16), 0x0428);
        assert_eq!(lores_address(Two, 39, 47), 0x0bf7);
    }

    #[test]
    fn hgr_reads_seven_bits_per_byte_from_the_selected_page() {
        let mut ram = [0; 65536];
        ram[0x2000] = 0xff;
        ram[0x4000] = 0x85;
        ram[0x4001] = 0x40;
        ram[0x5ff7] = 0x40;
        let mut pixels = [0; HGR_WIDTH * HGR_HEIGHT];
        decode_hgr(&ram, Two, &mut pixels);
        assert_eq!(&pixels[..14], &[1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        assert_eq!(pixels[pixels.len() - 1], 1);
    }

    #[test]
    fn lores_places_the_low_nibble_above_the_high_nibble_and_skips_holes() {
        let mut ram = [0; 65536];
        ram[0x0400] = 0xe2;
        ram[0x0478..0x0480].fill(0xff);
        ram[0x0800] = 0x35;
        let mut pixels = [0; LORES_WIDTH * LORES_HEIGHT];
        decode_lores(&ram, One, &mut pixels);
        assert_eq!((pixels[0], pixels[LORES_WIDTH]), (2, 14));
        assert_eq!(pixels.iter().filter(|&&p| p != 0).count(), 2);
        decode_lores(&ram, Two, &mut pixels);
        assert_eq!((pixels[0], pixels[LORES_WIDTH]), (5, 3));
    }

    #[test]
    fn u13_uses_active_low_rows_and_alternate_characters_replace_flashing() {
        let mut ram = [0; 65536];
        let mut font = [0xff; 4096];
        let mut pixels = [0; HGR_WIDTH * HGR_HEIGHT];
        let mut mode = VideoMode::default();
        ram[0x0400..0x0404].copy_from_slice(&[0x21, 0x61, 0xa1, 0xe1]);
        // Distinct synthetic glyphs at the same scanline in all four banks.
        for (i, glyph) in [0x21, 0x61, 0xa1, 0xe1].into_iter().enumerate() {
            font[glyph * 8 + 3] = !(1 << i);
        }
        for (alt, flash, column) in [
            (false, false, 0),
            (false, true, 2),
            (true, false, 1),
            (true, true, 1),
        ] {
            mode.alt_charset = alt;
            decode_screen(&ram, &font, mode, flash, &mut pixels);
            let row = &pixels[3 * HGR_WIDTH..];
            assert_eq!([row[0], row[7 + column], row[16], row[24]], [1; 4]);
            assert_eq!(pixels.iter().filter(|&&p| p != 0).count(), 4);
        }
    }

    #[test]
    fn mixed_modes_switch_from_graphics_to_text_at_scanline_160_on_page_two() {
        let mut ram = [0; 65536];
        let mut font = [0xff; 4096];
        let mut pixels = [0; HGR_WIDTH * HGR_HEIGHT];
        let mut mode = VideoMode {
            page: Two,
            text: false,
            mixed: true,
            ..VideoMode::default()
        };
        ram[usize::from(lores_address(Two, 0, 38))] = 0xba;
        ram[usize::from(lores_address(Two, 0, 40))] = 0xc1;
        ram[usize::from(hgr_address(Two, 0, 159))] = 0x02;
        font[0xc1 * 8] = !0x01;
        for hires in [false, true] {
            mode.hires = hires;
            decode_screen(&ram, &font, mode, false, &mut pixels);
            let split = 160 * HGR_WIDTH;
            assert_eq!(&pixels[split..split + 7], &[1, 0, 0, 0, 0, 0, 0]);
            let top = &pixels[split - HGR_WIDTH..split];
            if hires {
                assert_eq!(&top[..7], &[0, 1, 0, 0, 0, 0, 0]);
            } else {
                assert_eq!(&top[..7], &[16 + 11; 7]);
                assert_eq!(pixels[155 * HGR_WIDTH], 16 + 10);
            }
        }
    }

    #[test]
    fn wide_snapshot_interleaves_banks_per_mode() {
        let mut ram = [0; 65536];
        let mut aux = [0; 65536];
        let mut font = [0xff; 4096];
        let mut pixels = [0; WIDE_WIDTH * HGR_HEIGHT];
        let mut mode = VideoMode {
            text: false,
            mixed: true,
            ..VideoMode::default()
        };
        let split = 160 * WIDE_WIDTH;
        aux[0x400] = 0x19;
        ram[0x400] = 0xc3;
        aux[0x2000] = 0x81;
        ram[0x2000] = 0xc0;
        aux[usize::from(lores_address(One, 0, 40))] = 0x41;
        font[0x81 * 8] = !2;
        let extra = |double_graphics| AuxVideo {
            ram: &aux,
            col80: true,
            double_graphics,
        };
        decode_wide_screen(&ram, &font, mode, true, &mut pixels, extra(true));
        assert_eq!(pixels[..14], [19; 14]);
        assert_eq!(pixels[4 * WIDE_WIDTH..4 * WIDE_WIDTH + 7], [18; 7]);
        assert_eq!(pixels[4 * WIDE_WIDTH + 7..4 * WIDE_WIDTH + 14], [28; 7]);
        mode.hires = true;
        decode_wide_screen(&ram, &font, mode, true, &mut pixels, extra(true));
        assert_eq!(pixels[..14], [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        decode_wide_screen(&ram, &font, mode, true, &mut pixels, extra(false));
        assert_eq!(pixels[..14], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1]);
        assert_eq!(pixels[split..split + 7], [0, 1, 0, 0, 0, 0, 0]);
    }
}
