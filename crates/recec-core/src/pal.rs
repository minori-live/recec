//! CEC-I colour path, hardware manual §§3.5.3–4 and schematic sheet 4.
//! One sample per 14 MHz shift clock. Levels are relative to black (0) and
//! peak white (1). Component gains and receiver bandwidth are nominal.

use crate::{
    board::CYCLES_PER_LINE,
    screen::{Cell, Pixel},
    video::{HGR_WIDTH, LORES_WIDTH, WIDE_WIDTH},
};

const DOTS: usize = WIDE_WIDTH;
const PERIOD: usize = CYCLES_PER_LINE as usize * 14;
const START: usize = 24 * 14;
const BURST: core::ops::Range<usize> = 16 * 14..20 * 14;

// Unlike the four-phase 3.58 MHz dot patterns, the PAL crystal runs
// independently. Use fractional turns so long-running sessions keep phase.
const STEP: u32 = (4_433_618.75 / 14_318_180.0 * 4_294_967_296.0 + 0.5) as u32;
const OSCILLATOR: [(f32, f32); 1024] = {
    // Advance a unit vector by 2π/1024 at compile time (no libm on no_std).
    let (ds, dc) = (0.006135884649154475_f64, 0.9999811752826011_f64);
    let (mut s, mut c) = (0.0, 1.0);
    let mut lut = [(0.0, 0.0); 1024];
    let mut n = 0;
    while n < lut.len() {
        lut[n] = (s as f32, c as f32);
        (s, c) = (s * dc + c * ds, c * dc - s * ds);
        n += 1;
    }
    lut
};

fn carrier(origin: u32, sample: usize) -> (f32, f32) {
    let phase = origin.wrapping_add(STEP.wrapping_mul(sample as u32));
    OSCILLATOR[(phase >> 22) as usize]
}

fn serialize(cells: &[Cell; LORES_WIDTH]) -> [u8; DOTS] {
    let mut dots = [0; DOTS];
    let mut previous = 0;
    for (cell, group) in cells.iter().zip(dots.as_chunks_mut::<14>().0) {
        if let Some(aux) = cell.aux {
            let bits = u16::from(aux & 0x7f) | (u16::from(cell.dots) << 7);
            for (bit, out) in group.iter_mut().enumerate() {
                *out = ((bits >> bit) & 1) as u8;
            }
            previous = group[13];
        } else if cell.lores {
            for (bit, out) in group.iter_mut().enumerate() {
                *out = (cell.dots >> (bit & 3)) & 1;
            }
            previous = group[13];
        } else {
            // D7 selects the delayed tap, carrying the preceding bit across
            // the byte boundary. The phase counter never restarts at a byte.
            for (bit, pair) in group.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let dot = (cell.dots >> bit) & 1;
                *pair = [if cell.dots & 0x80 != 0 { previous } else { dot }, dot];
                previous = dot;
            }
        }
    }
    dots
}

#[derive(Clone, Copy, Default)]
struct Uv {
    u: f32,
    v: f32,
}

fn matrix(dots: &[u8; 4]) -> Uv {
    // 74LS164 -> 74LS175. Opposite taps cancel. The second arm into the
    // B-Y summing node has a 2.2 kΩ resistor vs 1 kΩ on its primary arm.
    let red = f32::from(dots[0]) - f32::from(dots[2]);
    let blue = f32::from(dots[1]) - f32::from(dots[3]);
    Uv {
        u: 0.30 * (blue - red / 2.2),
        v: 0.34 * red,
    }
}

struct Composite {
    origin: u32,
    samples: [f32; PERIOD],
}

impl Composite {
    fn encode(line: u64, cells: &[Cell; LORES_WIDTH]) -> Self {
        let origin = (line as u32).wrapping_mul(PERIOD as u32).wrapping_mul(STEP);
        let mut samples = [0.0; PERIOD];
        samples[8 * 14..16 * 14].fill(-0.3 / 0.7);
        let sign = if line & 1 == 0 { 1.0 } else { -1.0 };
        for i in BURST {
            let (sin, cos) = carrier(origin, i);
            // Swinging reference at 135° / 225° on the back porch.
            samples[i] = 0.15 * (sign * cos - sin);
        }

        let dots = serialize(cells);
        let mut padded = [0u8; DOTS + 4];
        padded[2..DOTS + 2].copy_from_slice(&dots);
        for (group, taps) in dots.as_chunks::<4>().0.iter().enumerate() {
            let Uv { u, v } = matrix(taps);
            for tick in 0..4 {
                let x = group * 4 + tick;
                let i = START + x;
                if !cells[x / 14].chroma {
                    samples[i] = f32::from(dots[x]);
                    continue;
                }
                // Q7 luma. A centred four-clock box with half-weight ends
                // models the L5/C36 trap's null at the dot clock divided by 4.
                let y =
                    padded[x] + 2 * (padded[x + 1] + padded[x + 2] + padded[x + 3]) + padded[x + 4];
                let (sin, cos) = carrier(origin, i);
                samples[i] = f32::from(y) * 0.125 + u * sin + sign * v * cos;
            }
        }
        Self { origin, samples }
    }

    fn burst_sign(&self) -> f32 {
        // Synchronous detector with a crystal-locked local oscillator. The
        // receiver recovers the PAL switch from the burst, not the line index.
        let mut swing = 0.0;
        for i in BURST {
            swing += self.samples[i] * carrier(self.origin, i).1;
        }
        if swing < 0.0 { -1.0 } else { 1.0 }
    }
}

pub(crate) struct Decoder {
    last_line: Option<u64>,
    delay: [Uv; HGR_WIDTH],
}

impl Default for Decoder {
    fn default() -> Self {
        Self {
            last_line: None,
            delay: [Uv::default(); HGR_WIDTH],
        }
    }
}

impl Decoder {
    pub fn reset(&mut self) {
        self.last_line = None;
    }

    pub fn draw<const WIDTH: usize>(
        &mut self,
        number: u64,
        cells: &[Cell; LORES_WIDTH],
        row: &mut [Pixel; WIDTH],
    ) {
        let line = Composite::encode(number, cells);
        let sign = line.burst_sign();
        let mut baseband = [Uv::default(); DOTS + 14];
        let mut luma = [0.0; DOTS];
        for (x, y) in luma.iter_mut().enumerate() {
            let i = START + x;
            let cvbs = &line.samples;
            // Unity DC gain, zero at 4.433619 MHz. The centre weight is
            // -2*cos(2π*fsc/fs). Luma edges also reach the chroma detector.
            const CENTER: f32 = 0.7321533;
            *y = (cvbs[i - 1] + CENTER * cvbs[i] + cvbs[i + 1]) / (2.0 + CENTER);
            let ac = 2.0 * (cvbs[i] - *y);
            let (sin, cos) = carrier(line.origin, i);
            baseband[x + 7] = Uv {
                u: ac * sin,
                v: ac * cos * sign,
            };
        }
        let blend = self.last_line.is_some_and(|prev| prev + 1 == number);
        self.last_line = Some(number);
        for (x, pixels) in row.chunks_exact_mut(WIDTH / HGR_WIDTH).enumerate() {
            let i = x * 2;
            let mut uv = low_pass(&baseband[i..i + 16]);
            // PAL 1H delay line. Never mix across retrace or a burst gap.
            let prev = core::mem::replace(&mut self.delay[x], uv);
            if blend {
                uv.u = (uv.u + prev.u) * 0.5;
                uv.v = (uv.v + prev.v) * 0.5;
            }
            let channel = |c: f32| (c * 255.0 + 0.5) as u8;
            let rgb = |y: f32| {
                [
                    channel(y + 1.140 * uv.v),
                    channel(y - 0.395 * uv.u - 0.581 * uv.v),
                    channel(y + 2.032 * uv.u),
                    255,
                ]
            };
            // The 14 MHz modes keep both luma samples. The PAL chroma
            // bandwidth and the 1H delay still use the same 7 MHz pairs.
            if WIDTH == WIDE_WIDTH && cells[x / 7].aux.is_some() {
                pixels[0] = rgb(luma[i]);
                pixels[1] = rgb(luma[i + 1]);
            } else {
                pixels.fill(rgb((luma[i] + luma[i + 1]) * 0.5));
            }
        }
    }
}

fn low_pass(signal: &[Uv]) -> Uv {
    // Symmetric Hamming-windowed sinc, 1.15 MHz at 14.31818 Msamples/s,
    // averaged over the two samples of one output pixel.
    const FIR: [f32; 8] = [
        -0.000775757,
        -0.000352879,
        0.005651732,
        0.022796094,
        0.055646017,
        0.10041022,
        0.14453232,
        0.17209224,
    ];
    let mut result = Uv::default();
    for (i, coeff) in FIR.iter().enumerate() {
        let (a, b) = (signal[i], signal[15 - i]);
        result.u += (a.u + b.u) * coeff;
        result.v += (a.v + b.v) * coeff;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hgr(even: u8, odd: u8) -> [Cell; LORES_WIDTH] {
        core::array::from_fn(|i| Cell {
            dots: if i & 1 == 0 { even } else { odd },
            aux: None,
            lores: false,
            chroma: true,
        })
    }

    #[test]
    fn hgr_delay_carries_the_last_dot_across_a_byte_boundary() {
        let dots = serialize(&hgr(0x40, 0x82));
        assert_eq!(&dots[12..20], &[1, 1, 1, 0, 0, 1, 1, 0]);
        let dots = serialize(&hgr(0xd5, 0xaa));
        assert!(dots.as_chunks::<4>().0.iter().all(|&p| p == [0, 1, 1, 0]));
    }

    #[test]
    fn wide_receiver_only_expands_ordinary_pixels() {
        let mut cells = hgr(0xd5, 0xaa);
        let mut narrow = [[0; 4]; HGR_WIDTH];
        let mut wide = [[0; 4]; WIDE_WIDTH];
        Decoder::default().draw(0, &cells, &mut narrow);
        Decoder::default().draw(0, &cells, &mut wide);
        for (pair, pixel) in wide.as_chunks::<2>().0.iter().zip(narrow) {
            assert_eq!(*pair, [pixel; 2]);
        }
        cells[20].aux = Some(0x41);
        cells[20].dots = 0x21;
        let dots = serialize(&cells);
        assert_eq!(&dots[280..294], &[1, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 1, 0]);
        Decoder::default().draw(0, &cells, &mut wide);
        assert!(
            wide[280..294]
                .as_chunks::<2>()
                .0
                .iter()
                .any(|p| p[0] != p[1])
        );
    }

    #[test]
    fn burst_swings_but_the_same_dot_pattern_keeps_its_hue() {
        // Each input repeats every 14 pixels, so a phase reset at the
        // seventh pixel or a missing PAL switch both spoil the stripe.
        for (a, b, channels) in [
            (0x55, 0x2a, [true, false, true]),  // purple
            (0x2a, 0x55, [false, true, false]), // green
            (0xd5, 0xaa, [false, true, true]),  // blue
            (0xaa, 0xd5, [true, false, false]), // orange
            (0xff, 0xff, [true; 3]),
            (0x00, 0x00, [false; 3]),
        ] {
            let cells = hgr(a, b);
            let mut decoder = Decoder::default();
            let mut row = [[0; 4]; HGR_WIDTH];
            for line in 312..316 {
                let cvbs = Composite::encode(line, &cells);
                assert_eq!(cvbs.burst_sign(), if line & 1 == 0 { 1.0 } else { -1.0 });
                decoder.draw(line, &cells, &mut row);
                for &[r, g, b, alpha] in &row[8..HGR_WIDTH - 8] {
                    assert_eq!(alpha, 255);
                    assert_eq!([r > 128, g > 128, b > 128], channels, "{r} {g} {b}");
                }
            }
        }
    }

    #[test]
    fn horizontal_chroma_spreads_and_vertical_delay_stops_after_one_line() {
        let mut cells = hgr(0x2a, 0x55);
        cells[20..].fill(Cell {
            dots: 0,
            aux: None,
            lores: false,
            chroma: true,
        });
        let mut decoder = Decoder::default();
        let mut row = [[0; 4]; HGR_WIDTH];
        decoder.draw(0, &cells, &mut row);
        assert!(row[140][1] > row[140][0]);
        assert_eq!(row[150], [0, 0, 0, 255]);
        let black = hgr(0, 0);
        decoder.draw(1, &black, &mut row);
        assert!(row[60][1] > 0);
        decoder.draw(2, &black, &mut row);
        assert_eq!(row[60], [0, 0, 0, 255]);
        decoder.draw(3, &cells, &mut row);
        decoder.draw(312, &black, &mut row);
        assert_eq!(row[60], [0, 0, 0, 255]);
    }
}
