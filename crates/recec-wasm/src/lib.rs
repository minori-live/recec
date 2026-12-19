//! Browser bridge for CEC-I, CEC-IA and CEC-2000.
mod devices;

use recec_core::{
    IaMemory, Model,
    cec::Cec,
    rom::Roms,
    screen::{Monitor, Pixel},
    video,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Machine {
    system: Box<Cec>,
    pixels: Vec<Pixel>,
}

impl Machine {
    fn with_model(model: Model, roms: Roms) -> Self {
        Self {
            system: Box::new(Cec::with_model(model, roms)),
            pixels: vec![[0; 4]; model.frame_width() * video::HGR_HEIGHT],
        }
    }
}

#[wasm_bindgen]
impl Machine {
    pub fn boot(
        u7: &[u8],
        u35: &[u8],
        u13: &[u8],
        u26: &[u8],
        u33: &[u8],
        u34: &[u8],
    ) -> Result<Machine, JsError> {
        let roms = Roms::new(u7, u35, u13, u26, u33, u34)?;
        Ok(Self::with_model(Model::CecI, roms))
    }

    /// Explicitly borrow the six CEC-I images until IA dumps are available.
    pub fn boot_ia(
        u7: &[u8],
        u35: &[u8],
        u13: &[u8],
        u26: &[u8],
        u33: &[u8],
        u34: &[u8],
    ) -> Result<Machine, JsError> {
        let roms = Roms::new(u7, u35, u13, u26, u33, u34)?;
        Ok(Self::with_model(Model::CecIa, roms))
    }

    /// Physical chips in the same functional order as boot_ia.
    pub fn boot_2000(
        u34: &[u8],
        u41: &[u8],
        u13: &[u8],
        u26: &[u8],
        u4: &[u8],
        u7: &[u8],
    ) -> Result<Machine, JsError> {
        let roms = Roms::new(u34, u41, u13, u26, u4, u7)?;
        Ok(Self::with_model(Model::Cec2000, roms))
    }

    #[wasm_bindgen(getter)]
    pub fn drive_count(&self) -> usize {
        self.system.board.disk.drive_count()
    }

    pub fn set_iie_memory(&mut self, enabled: bool) -> bool {
        self.system.board.set_ia_memory(if enabled {
            IaMemory::AppleIIe
        } else {
            IaMemory::CecFirmware
        })
    }

    pub fn run(&mut self, cycles: u32) -> Result<u32, JsError> {
        Ok(self.system.run(cycles)?)
    }

    pub fn step(&mut self) -> Result<u8, JsError> {
        Ok(self.system.step()?)
    }

    pub fn key(&mut self, address: u16) {
        self.system.key(address);
    }

    pub fn type_bytes(&mut self, bytes: &[u8]) {
        self.system.type_bytes(bytes);
    }

    #[wasm_bindgen(getter)]
    pub fn mode(&self) -> String {
        let board = &self.system.board;
        let text = if board.columns80() { "TEXT80" } else { "TEXT" };
        if board.video.text {
            return text.into();
        }
        let graphics = match (board.video.hires, board.double_graphics()) {
            (true, true) => "DHGR",
            (false, true) => "DLORES",
            (true, false) => "HGR",
            (false, false) => "LORES",
        };
        if board.video.mixed {
            return format!("{graphics}+{text}");
        }
        graphics.into()
    }

    #[wasm_bindgen(getter)]
    pub fn width(&self) -> usize {
        self.pixels.len() / video::HGR_HEIGHT
    }

    #[wasm_bindgen(getter)]
    pub fn height(&self) -> usize {
        video::HGR_HEIGHT
    }

    #[wasm_bindgen(getter)]
    pub fn color_enabled(&self) -> bool {
        self.system.board.color_enabled()
    }

    /// Byte offset of a width × height RGBA8 image in WASM memory.
    /// Read before the next call, as memory growth can invalidate JS views.
    pub fn frame(&mut self, color: bool, ink: u32, background: u32) -> *const u8 {
        let monitor = if color {
            Monitor::Color
        } else {
            Monitor::Mono { ink, background }
        };
        self.system.render_monitor(monitor, &mut self.pixels);
        self.pixels.as_ptr().cast()
    }

    /// Snapshot in PC, A, X, Y, SP, P order.
    pub fn registers(&self) -> Vec<u16> {
        let r = self.system.cpu.registers();
        vec![
            r.pc,
            r.a.into(),
            r.x.into(),
            r.y.into(),
            r.sp.into(),
            r.p.into(),
        ]
    }

    #[wasm_bindgen(getter)]
    pub fn cycles(&self) -> f64 {
        self.system.board.cycles() as f64
    }
}
