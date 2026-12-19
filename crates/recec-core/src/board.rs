//! CEC-I motherboard (hardware reference §§3.6, 3.11 and 3.12) and
//! provisional CEC-IA and CEC-2000 wiring.
//! Each CPU bus access consumes one clock. The display reads physical RAM
//! independently of the CPU's ROM windows and does not tick the bus.

use crate::{
    cassette::Tape,
    disk::Disk,
    expansion::Expansion,
    mos6502::Bus,
    rom::Roms,
    screen::{AuxVideo, Raster},
    sound::Speaker,
    video::{HGR_WIDTH, LORES_WIDTH, Page, VideoMode, WIDE_WIDTH, lores_address},
};
use alloc::{boxed::Box, vec};

pub const CPU_HZ: u32 = 1_023_000;
pub(crate) const CYCLES_PER_LINE: u64 = 65;
pub(crate) const LINES_PER_FRAME: u64 = 312;
pub const CYCLES_PER_FRAME: u64 = CYCLES_PER_LINE * LINES_PER_FRAME;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    CecI,
    CecIa,
    /// A CEC-2000 with one 64 KiB auxiliary RAM expansion.
    Cec2000,
}

impl Model {
    /// Physical samples per scanline, constant even for mixed-width frames.
    pub fn frame_width(self) -> usize {
        match self {
            Self::CecI => HGR_WIDTH,
            Self::CecIa | Self::Cec2000 => WIDE_WIDTH,
        }
    }

    fn raster(self) -> Raster {
        match self {
            Self::CecI => Raster::default(),
            Self::CecIa | Self::Cec2000 => Raster::wide(),
        }
    }

    fn reset_outputs(self) -> u8 {
        match self {
            Self::CecI => 0,
            Self::CecIa | Self::Cec2000 => 8, // AN3 high until double graphics is requested.
        }
    }
}

/// On the experimental IA the host chooses the memory decoder. The 2000
/// firmware selects between these same mappings using $C071.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IaMemory {
    /// Keep the CEC-I firmware windows. Only 80STORE maps auxiliary video RAM.
    CecFirmware,
    /// Test all 64 KiB of auxiliary RAM using the IIe switches. This conflicts
    /// with the borrowed firmware's character generator and LOGO windows.
    AppleIIe,
}

// $C080..$C08F select the upper memory independently for reads and writes.
struct LanguageCard {
    bank2: bool,
    read_ram: bool,
    write_enabled: bool,
    prewrite: bool,
}

impl LanguageCard {
    fn select(&mut self, address: u8, writing: bool) {
        self.bank2 = address & 8 == 0;
        self.read_ram = matches!(address & 3, 0 | 3);

        // Any even access protects RAM. Two odd reads unlock it. Writes
        // to odd switches interrupt the sequence without re-locking RAM.
        if address & 1 == 0 {
            self.write_enabled = false;
            self.prewrite = false;
        } else if writing {
            self.prewrite = false;
        } else {
            self.write_enabled |= self.prewrite;
            self.prewrite = true;
        }
    }

    fn ram_index(&self, address: usize) -> usize {
        // The two 4 KiB banks share the top 8 KiB.
        if !self.bank2 && address < 0xe000 {
            address - 0x1000
        } else {
            address
        }
    }
}

#[derive(Default)]
struct Switches {
    store80: bool,
    ramrd: bool,
    ramwrt: bool,
    intcxrom: bool,
    altzp: bool,
    slotc3rom: bool,
    col80: bool,
    page2: bool,
}

impl Switches {
    fn video<'a>(&self, aux: Option<&'a [u8; 65536]>, outputs: u8) -> Option<AuxVideo<'a>> {
        aux.map(|ram| AuxVideo {
            ram,
            col80: self.col80,
            double_graphics: self.col80 && outputs & 8 == 0,
        })
    }

    // 80STORE takes priority over RAMRD/RAMWRT only for the first screen
    // pages. Other switches retain their CEC meaning with borrowed firmware.
    fn uses_aux(&self, mapping: IaMemory, hires: bool, address: u16, writing: bool) -> bool {
        if self.store80
            && (matches!(address, 0x0400..=0x07ff) || (hires && matches!(address, 0x2000..=0x3fff)))
        {
            return self.page2;
        }
        if mapping != IaMemory::AppleIIe {
            return false;
        }
        match address {
            0x0000..=0x01ff | 0xd000..=0xffff => self.altzp,
            _ if writing => self.ramwrt,
            _ => self.ramrd,
        }
    }
}

pub struct Board {
    model: Model,
    pub roms: Roms,
    pub ram: [u8; 65536],
    aux: Option<Box<[u8; 65536]>>,
    mapping: IaMemory,
    pub video: VideoMode,
    pub raster: Raster,
    pub tape: Tape,
    pub speaker: Speaker,
    pub disk: Disk,
    pub expansion: Expansion,
    pub annunciators: u8,
    pub buttons: u8,
    /// Physical positions from 0 to 150 kΩ, scaled to bytes.
    pub paddles: [u8; 4],
    pub key_held: bool,
    cycles: u64,
    keyboard: u8,
    switches: Switches,
    lc: LanguageCard,
    // U32 is shared by the font, conversion tables and colour circuitry.
    u32_latch: u8,
    paddle_timeout: [u64; 4],
}

impl Board {
    pub fn new(roms: Roms) -> Self {
        Self::with_model(Model::CecI, roms)
    }

    pub fn with_model(model: Model, roms: Roms) -> Self {
        let mut board = Self {
            model,
            roms,
            ram: [0; 65536],
            aux: (model != Model::CecI)
                .then(|| vec![0; 65536].into_boxed_slice().try_into().unwrap()),
            mapping: IaMemory::CecFirmware,
            video: VideoMode::default(),
            raster: model.raster(),
            tape: Tape::default(),
            speaker: Speaker::default(),
            disk: match model {
                Model::CecI => Disk::single_drive(),
                Model::CecIa | Model::Cec2000 => Disk::default(),
            },
            expansion: Expansion::default(),
            buttons: 0,
            annunciators: model.reset_outputs(),
            paddles: [255; 4],
            key_held: false,
            cycles: 0,
            keyboard: 0,
            switches: Switches::default(),
            lc: LanguageCard {
                bank2: true,
                read_ram: false,
                write_enabled: true,
                prewrite: false,
            },
            u32_latch: 0,
            paddle_timeout: [0; 4],
        };
        board.init_aux_text();
        board
    }

    // ROM 3.0 clears only MAIN on boot. Model the unused AUX text cells as
    // spaces until we have a power-on dump. Leave screen holes and RAM
    // written by software (including inverse @, $00) alone on mode changes.
    fn init_aux_text(&mut self) {
        if let (Model::Cec2000, Some(aux)) = (self.model, &mut self.aux) {
            for row in 0..24 {
                let start = usize::from(lores_address(Page::One, 0, row * 2));
                aux[start..start + LORES_WIDTH].fill(0xa0);
            }
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    pub fn ia_memory(&self) -> Option<IaMemory> {
        (self.model == Model::CecIa).then_some(self.mapping)
    }

    /// Change the experimental decoder without modifying either bank.
    pub fn set_ia_memory(&mut self, mapping: IaMemory) -> bool {
        if self.model != Model::CecIa {
            return false;
        }
        self.mapping = mapping;
        true
    }

    /// CEC-I latches $C00D/$C01F but has no 80-column video path.
    pub fn columns80(&self) -> bool {
        self.aux_video().is_some_and(|v| v.col80)
    }

    pub fn double_graphics(&self) -> bool {
        self.aux_video().is_some_and(|v| v.double_graphics)
    }

    pub(crate) fn aux_video(&self) -> Option<AuxVideo<'_>> {
        self.switches.video(self.aux.as_deref(), self.annunciators)
    }

    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    pub fn reset(&mut self) {
        self.disk.advance(self.cycles);
        self.switches = Switches::default();
        if self.model == Model::Cec2000 {
            self.mapping = IaMemory::CecFirmware;
        }
        self.lc = LanguageCard {
            bank2: true,
            read_ram: false,
            write_enabled: true,
            prewrite: false,
        };
        self.video = VideoMode::default();
        self.u32_latch = 0;
        self.annunciators = self.model().reset_outputs();
        self.keyboard = 0;
        self.key_held = false;
        self.disk.reset();
        self.expansion.reset();
    }

    pub fn power_cycle(&mut self) {
        self.reset();
        self.ram.fill(0);
        if let Some(aux) = &mut self.aux {
            aux.fill(0);
        }
        self.init_aux_text();
        self.cycles = 0;
        self.paddle_timeout.fill(0);
        self.speaker = Speaker::default();
        self.raster = self.model().raster();
        self.tape.stop();
    }

    pub fn color_enabled(&self) -> bool {
        self.u32_latch & 0x10 != 0
    }

    fn tick(&mut self) {
        // Video fetches on the other half of this bus cycle. A CPU soft
        // switch or write affects subsequent fetches, never past pixels.
        self.raster.fetch(
            self.cycles,
            self.video,
            self.color_enabled(),
            &self.ram,
            &self.roms.u13,
            self.switches.video(self.aux.as_deref(), self.annunciators),
        );
        self.tape.tick();
        self.speaker.tick();
        self.cycles += 1;
    }

    /// True when the previous key's strobe has been cleared by the CPU.
    pub fn key_ready(&self) -> bool {
        self.keyboard & 0x80 == 0
    }

    /// Latch a momentary keypress. The keyboard encoder supplies seven bits.
    pub fn press_key(&mut self, code: u8) {
        self.keyboard = code | 0x80;
    }

    fn status(&self, port: u8) -> bool {
        match port {
            0x11 => self.lc.bank2,
            0x12 => self.lc.read_ram,
            0x13 => self.switches.ramrd,
            0x14 => self.switches.ramwrt,
            0x15 => self.switches.intcxrom,
            0x16 => self.switches.altzp,
            0x17 => self.switches.slotc3rom,
            0x18 => self.switches.store80,
            0x19 => self.cycles % CYCLES_PER_FRAME < CYCLES_PER_LINE * 192,
            0x1a => self.video.text,
            0x1b => self.video.mixed,
            0x1c => self.switches.page2,
            0x1d => self.video.hires,
            0x1e => self.video.alt_charset,
            0x1f => self.switches.col80,
            _ => unreachable!(),
        }
    }

    fn update_page(&mut self) {
        // With 80STORE, PAGE2 controls memory selection instead of display.
        // The CEC-I has only the main bank.
        self.video.page = if self.switches.page2 && !self.switches.store80 {
            Page::Two
        } else {
            Page::One
        };
    }

    // The video half-cycle drives the data bus before an unselected CPU read.
    // Fold the horizontal adder through blanking, including the extra state.
    fn floating(&self) -> u8 {
        let phase = (self.cycles - 1) % CYCLES_PER_FRAME;
        let h = (phase % CYCLES_PER_LINE) as usize;
        let row = (phase / CYCLES_PER_LINE) as usize;
        let y = if row < 192 {
            row
        } else {
            row.wrapping_sub(LINES_PER_FRAME as usize) & 255
        };
        let x = (h % 64 + 104 + 40 * (y / 64)) & 127;
        let hires = self.video.hires && !self.video.text && !(self.video.mixed && y >= 160);
        let base = if hires {
            self.video.page as usize * 0x2000 + (y & 7) * 1024
        } else {
            self.video.page as usize * 0x400
        };
        self.ram[base + ((y / 8) & 7) * 128 + x]
    }

    fn io(&mut self, port: u8, write: Option<u8>) -> u8 {
        let floating = self.floating();
        let on = port & 1 != 0;
        match port {
            0x00..=0x0f if write.is_none() => return self.keyboard,
            0x00 | 0x01 => {
                self.switches.store80 = on;
                self.update_page();
            }
            0x02 | 0x03 => self.switches.ramrd = on,
            0x04 | 0x05 => self.switches.ramwrt = on,
            0x06 | 0x07 => self.switches.intcxrom = on,
            0x08 | 0x09 => self.switches.altzp = on,
            0x0a | 0x0b => self.switches.slotc3rom = on,
            0x0c | 0x0d => self.switches.col80 = on,
            0x0e | 0x0f => self.video.alt_charset = on,
            0x11..=0x1f if write.is_none() => {
                return (self.keyboard & 0x7f) | (u8::from(self.status(port)) << 7);
            }
            0x10..=0x1f => {
                self.keyboard &= 0x7f;
                return self.keyboard | (u8::from(self.key_held) << 7);
            }
            0x20..=0x2f => self.tape.output(self.cycles),
            0x30..=0x3f => self.speaker.toggle(),
            0x50 | 0x51 => self.video.text = on,
            0x52 | 0x53 => self.video.mixed = on,
            0x54 | 0x55 => {
                self.switches.page2 = on;
                self.update_page();
            }
            0x56 | 0x57 => self.video.hires = on,
            0x58..=0x5f => {
                let mask = 1 << ((port - 0x58) / 2);
                if on {
                    self.annunciators |= mask;
                } else {
                    self.annunciators &= !mask;
                }
            }
            0x60..=0x6f => {
                let high = match port & 7 {
                    0 => self.tape.input(),
                    n @ 1..=3 => ((self.buttons >> (n - 1)) & 1) << 7,
                    n => u8::from(self.cycles < self.paddle_timeout[usize::from(n - 4)]) << 7,
                };
                return high | (floating & 0x7f);
            }
            0x70..=0x7f => {
                // The 3.0 self-test probes $00..$0F via $BFFF, then writes $80
                // before checking ROMs. Only bank zero is fitted here.
                if let (Model::Cec2000, 0x71, Some(bank)) = (self.model, port, write) {
                    self.mapping = if bank == 0 {
                        IaMemory::AppleIIe
                    } else {
                        IaMemory::CecFirmware
                    };
                }
                for (end, position) in self.paddle_timeout.iter_mut().zip(self.paddles) {
                    // Non-retriggerable NE558 channels, C=22 nF, R=100 Ω + pot.
                    if self.cycles >= *end {
                        let ohms = 100 + 150_000 * u64::from(position) / 255;
                        *end =
                            self.cycles + (ohms * 22 * u64::from(CPU_HZ)).div_ceil(1_000_000_000);
                    }
                }
            }
            0x80..=0x8f => self.lc.select(port, write.is_some()),
            0xb0..=0xbf => {
                if let Some(value) = write {
                    self.u32_latch = value & 0x3f;
                }
            }
            0xe0..=0xef => return self.disk.io(port & 15, write, self.cycles),
            0x90..=0xaf | 0xc0..=0xdf | 0xf0..=0xff => {
                if let Some(v) = self
                    .expansion
                    .access(0xc000 | u16::from(port), write, self.cycles)
                {
                    return v;
                }
            }
            _ => {}
        }
        floating
    }

    fn ram_byte(&mut self, address: u16, writing: bool) -> &mut u8 {
        let mut index = usize::from(address);
        if address >= 0xd000 {
            index = self.lc.ram_index(index);
        }
        if let Some(aux) = &mut self.aux
            && self
                .switches
                .uses_aux(self.mapping, self.video.hires, address, writing)
        {
            &mut aux[index]
        } else {
            &mut self.ram[index]
        }
    }

    fn font_byte(&self, address: usize) -> u8 {
        // U33 and U34 hold the left and right halves of each row. A0
        // selects the chip and the data lines are wired D0..D7 reversed.
        let bank = usize::from(self.u32_latch & 0x0f);
        let index = bank * 0x2000 + (address - 0x4000) / 2;
        if address & 1 == 0 {
            self.roms.u33[index].reverse_bits()
        } else {
            self.roms.u34[index].reverse_bits()
        }
    }
}

impl Bus for Board {
    fn read(&mut self, address: u16) -> u8 {
        self.tick();
        let index = usize::from(address);
        let cec_rom = self.mapping == IaMemory::CecFirmware;
        match address {
            0x4000..=0x7fff if cec_rom && self.switches.ramrd => self.font_byte(index),
            0x8000..=0xbfff if cec_rom && self.switches.ramrd => {
                if self.u32_latch & 0x20 == 0 {
                    self.roms.u35[index - 0x8000]
                } else {
                    self.roms.u7[index - 0x8000]
                }
            }
            0x0000..=0xbfff => *self.ram_byte(address, false),
            0xc000..=0xc0ff => self.io(address as u8, None),
            0xc100..=0xcfff => {
                let internal_c3 = address >> 8 == 0xc3 && !self.switches.slotc3rom;
                if (!self.switches.intcxrom || address == 0xcfff)
                    && let Some(v) = self.expansion.access(address, None, self.cycles)
                    && !self.switches.intcxrom
                {
                    return v;
                }
                if self.switches.intcxrom || internal_c3 {
                    self.roms.u7[index - 0x8000]
                } else {
                    self.roms.u35[index - 0x8000]
                }
            }
            // ALTZP redirects the language-card RAM window to the Chinese
            // system ROM. It has no effect while reading the monitor ROM.
            0xd000..=0xffff if !self.lc.read_ram => self.roms.u7[index - 0x8000],
            0xd000..=0xffff if cec_rom && self.switches.altzp => self.roms.u35[index - 0x8000],
            0xd000..=0xffff => *self.ram_byte(address, false),
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        self.tick();
        match address {
            0x0000..=0xbfff => *self.ram_byte(address, true) = value,
            0xc000..=0xc0ff => {
                self.io(address as u8, Some(value));
            }
            0xc100..=0xcfff if !self.switches.intcxrom || address == 0xcfff => {
                self.expansion.access(address, Some(value), self.cycles);
            }
            0xd000..=0xffff if self.lc.write_enabled => {
                *self.ram_byte(address, true) = value;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod models;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auxiliary_windows_select_raw_chips_without_hiding_ram_writes() {
        let mut b = Board::new(Roms::blank());
        b.roms.u33[0x1ffff] = 0x41;
        b.roms.u34[0x1ffff] = 0x04;
        b.roms.u35[0] = 1;
        b.roms.u7[0] = 2;

        b.write(0xc003, 0);
        b.write(0xc0b0, 0x1f);
        b.write(0x7fff, 42);
        assert_eq!(b.read(0x7ffe), 0x82);
        assert_eq!(b.read(0x7fff), 0x20);
        assert_eq!(b.read(0x8000), 1);
        assert!(b.color_enabled());

        b.write(0xc0b0, 0x20);
        assert_eq!(b.read(0x7fff), 0);
        assert_eq!(b.read(0x8000), 2);
        assert!(!b.color_enabled());
        b.write(0xc002, 0);
        assert_eq!(b.read(0x7fff), 42);
    }

    #[test]
    fn internal_rom_overrides_the_chinese_entry_and_disk_boot_pages() {
        let mut b = Board::new(Roms::blank());
        b.roms.u7[0x4300] = 1;
        b.roms.u7[0x4600] = 2;
        b.roms.u35[0x4300] = 3;
        b.roms.u35[0x4600] = 4;
        assert_eq!(b.read(0xc300), 1);
        assert_eq!(b.read(0xc600), 4);
        b.write(0xc00b, 0);
        assert_eq!(b.read(0xc300), 3);
        b.write(0xc007, 0);
        assert_eq!(b.read(0xc300), 1);
        assert_eq!(b.read(0xc600), 2);
    }

    #[test]
    fn language_card_writes_under_rom_require_two_odd_reads_after_protection() {
        let mut b = Board::new(Roms::blank());
        b.roms.u7[0x5000] = 7;
        b.roms.u35[0x5000] = 35;
        b.write(0xd000, 1);
        b.write(0xe000, 2);
        assert_eq!(b.read(0xd000), 7);

        b.read(0xc088); // bank 1, read-only
        b.read(0xc089);
        b.write(0xc089, 0); // disarm prewrite
        b.read(0xc089);
        b.write(0xd000, 3);
        b.read(0xc089);
        b.write(0xd001, 4);
        assert_eq!(b.read(0xd000), 7);

        b.write(0xc009, 0); // ALTZP alone leaves the monitor visible
        assert_eq!(b.read(0xd000), 7);
        b.read(0xc088);
        assert_eq!(b.read(0xd000), 35);
        b.write(0xc008, 0);
        assert_eq!(b.read(0xd000), 0);
        assert_eq!(b.read(0xd001), 4);
        assert_eq!(b.read(0xe000), 2);
        b.read(0xc080); // bank 2
        assert_eq!(b.read(0xd000), 1);
        assert_eq!(b.read(0xe000), 2);
    }

    #[test]
    fn status_reads_leave_the_keyboard_strobe_intact() {
        let mut b = Board::new(Roms::blank());
        b.press_key(31);
        assert_eq!(b.read(0xc003), 0x9f);
        assert_eq!(b.read(0xc013), 31);
        b.write(0xc003, 0);
        assert_eq!(b.read(0xc013), 0x9f);
        assert!(!b.key_ready());
        b.read(0xc010);
        assert!(b.key_ready());
        assert_eq!(b.read(0xc000), 31);
        assert_eq!(b.cycles(), 6);
    }

    #[test]
    fn video_switches_and_pal_blanking_are_visible_to_firmware() {
        let mut b = Board::new(Roms::blank());
        b.read(0xc050);
        b.write(0xc055, 0);
        b.read(0xc057);
        assert!(!b.video.text && b.video.hires);
        assert_eq!(b.video.page, Page::Two);
        b.write(0xc001, 0);
        assert_eq!(b.video.page, Page::One);
        assert_eq!(b.read(0xc01c), 0x80);

        b.cycles = 65 * 192 - 2;
        assert_eq!(b.read(0xc019), 0x80);
        assert_eq!(b.read(0xc019), 0);
        b.cycles = 65 * 312 - 1;
        assert_eq!(b.read(0xc019), 0x80);
    }
}
