//! Run a selected motherboard and firmware from the hardware reset vector.
use crate::{
    Model,
    board::{Board, CYCLES_PER_FRAME},
    mos6502::{Cpu, InvalidOpcode},
    rom::Roms,
    screen::{Monitor, Pixel},
    video,
};
use alloc::{collections::VecDeque, vec::Vec};

pub struct Cec {
    pub cpu: Cpu,
    pub board: Board,
    keys: VecDeque<u8>,
    next_key: u64,
    held: Vec<u16>,
    repeat_at: u64,
}

impl Cec {
    pub fn new(roms: Roms) -> Self {
        Self::with_model(Model::CecI, roms)
    }

    pub fn with_model(model: Model, roms: Roms) -> Self {
        Self {
            cpu: Cpu::new(),
            board: Board::with_model(model, roms),
            keys: VecDeque::new(),
            next_key: 0,
            held: Vec::new(),
            repeat_at: 0,
        }
    }

    /// A browser key represents an encoded key press, not a held switch.
    /// U26 is addressed by the matrix position and the keyboard modifiers.
    pub fn key(&mut self, address: u16) {
        if let Some(&code) = self.board.roms.u26.get(usize::from(address & 0x3ff)) {
            self.keys.push_back(code & 0x7f);
        }
    }

    /// KB3600 key position, U26 A9 (caps bank), CTRL and SHIFT.
    pub fn key_down(&mut self, address: u16) {
        if self.held.iter().any(|a| a & 0x1fc == address & 0x1fc) {
            return;
        }
        self.held.push(address);
        self.board.key_held = true;
        self.key(address);
        self.repeat_at = self.board.cycles() + 24 * CYCLES_PER_FRAME;
    }

    pub fn key_up(&mut self, address: u16) {
        self.held.retain(|a| a & 0x1fc != address & 0x1fc);
        self.board.key_held = !self.held.is_empty();
    }

    pub fn release_keys(&mut self) {
        self.held.clear();
        self.board.key_held = false;
    }

    /// Reset does not eject external media. TEST is sampled by the ROM
    /// while booting and enters the built-in memory test.
    pub fn reset(&mut self, power: bool, test: bool) {
        self.keys.clear();
        self.release_keys();
        self.next_key = 0;
        if power {
            self.cpu = Cpu::new();
            self.board.power_cycle();
        } else {
            self.cpu.reset();
            self.board.reset();
        }
        if test {
            self.key(0xd0);
        }
    }

    /// Paste already encoded bytes through the same single-key latch.
    pub fn type_bytes(&mut self, bytes: &[u8]) {
        self.keys.extend(bytes.iter().copied().filter(u8::is_ascii));
    }

    pub fn step(&mut self) -> Result<u8, InvalidOpcode> {
        if let Some(&address) = self.held.last()
            && self.board.cycles() >= self.repeat_at
            && self.keys.is_empty()
            && self.board.key_ready()
        {
            self.key(address);
            self.repeat_at = self.board.cycles() + 4 * CYCLES_PER_FRAME;
        }
        if !self.keys.is_empty() && self.board.cycles() >= self.next_key && self.board.key_ready() {
            self.board.press_key(self.keys.pop_front().unwrap());
            // Leave time for repeated strobe clears within the ROM key handler.
            self.next_key = self.board.cycles() + CYCLES_PER_FRAME;
        }
        self.cpu.step(&mut self.board)
    }

    pub fn run(&mut self, cycles: u32) -> Result<u32, InvalidOpcode> {
        let mut elapsed = 0u32;
        while elapsed < cycles {
            elapsed = elapsed.saturating_add(u32::from(self.step()?));
        }
        Ok(elapsed)
    }

    /// Display the scanned frame as RGBA, including mid-frame switch changes.
    /// Both renderers require model().frame_width() × HGR_HEIGHT pixels.
    pub fn render_monitor(&self, monitor: Monitor, pixels: &mut [Pixel]) {
        self.board.raster.render(monitor, pixels);
    }

    /// Instantaneous digital RAM snapshot for diagnostics. This bypasses
    /// scanner timing, the composite circuit and monitor colour controls.
    pub fn render(&self, pixels: &mut [u8]) {
        let board = &self.board;
        let flash = (board.cycles() / (16 * CYCLES_PER_FRAME)) & 1 != 0;
        if let Some(extra) = board.aux_video() {
            video::decode_wide_screen(
                &board.ram,
                &board.roms.u13,
                board.video,
                flash,
                pixels,
                extra,
            );
        } else {
            video::decode_screen(&board.ram, &board.roms.u13, board.video, flash, pixels);
        }
    }
}
