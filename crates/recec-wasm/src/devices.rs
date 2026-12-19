//! Host controls. All media live on the board and survive a reset.
use super::Machine;
use recec_core::{
    board::CPU_HZ,
    cassette::{Tape, Transport},
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct WavOutput(recec_core::cassette::WavChunks);

#[wasm_bindgen]
impl WavOutput {
    pub fn next_chunk(&mut self) -> Vec<u8> {
        self.0.next().unwrap_or_default()
    }
}

#[wasm_bindgen]
impl Machine {
    pub fn reboot(&mut self, cold: bool, test: bool) {
        self.system.reset(cold, test);
    }

    pub fn pins(&mut self, irq: bool, nmi: bool, ready: bool, so: bool) {
        let cpu = &mut self.system.cpu;
        cpu.set_irq(irq);
        cpu.set_nmi(nmi);
        cpu.set_rdy(ready);
        cpu.set_so(so);
    }

    pub fn key_event(&mut self, address: u16, down: bool) {
        if down {
            self.system.key_down(address);
        } else {
            self.system.key_up(address);
        }
    }

    pub fn release_keys(&mut self) {
        self.system.release_keys();
    }

    /// Four paddle positions, packed little endian; SW0..SW2 in bits 0..2.
    pub fn game_port(&mut self, axes: u32, buttons: u8) {
        let b = &mut self.system.board;
        b.paddles = axes.to_le_bytes();
        b.buttons = buttons & 7;
    }

    pub fn audio_enable(&mut self, on: bool) {
        self.system.board.speaker.enable(on);
    }

    pub fn samples(&mut self) -> Vec<f32> {
        self.system.board.speaker.drain()
    }

    /// Transport, position and length in ms, drive flags, annunciators,
    /// print spool byte count, speaker edge count, and asserted IRQ/RDY-low bits.
    pub fn devices(&mut self) -> Vec<u32> {
        let b = &mut self.system.board;
        b.disk.advance(b.cycles());
        let millis = |cycles: u64| (cycles / (u64::from(CPU_HZ) / 1000)) as u32;
        let mode = match b.tape.transport() {
            Transport::Stopped => 0,
            Transport::Playing => 1,
            Transport::Recording => 2,
        };
        vec![
            mode,
            millis(b.tape.position()),
            millis(b.tape.duration()),
            b.disk.status(b.cycles()),
            b.annunciators.into(),
            b.expansion.printout().len() as u32,
            b.speaker.edges() as u32,
            u32::from(self.system.cpu.irq_asserted()) | (u32::from(!self.system.cpu.ready()) << 1),
        ]
    }

    /// Return whether the mounted tape can use the Apple II LOAD shortcut.
    pub fn load_tape(&mut self, bytes: &[u8], binary: bool) -> Result<bool, JsError> {
        let b = &mut self.system.board;
        if binary {
            if bytes.is_empty() || bytes.len() > 65536 {
                return Err(JsError::new("二进制文件长度应为 1 到 65536 字节"));
            }
            let mut tape = Tape::default();
            tape.append(bytes);
            b.tape = tape;
            return Ok(false);
        }
        b.tape.load(bytes)?;
        // $D8C9 calls the Monitor's READ vector at $FEFD twice. On 1.1 it
        // jumps to $D156. Later firmware redirects it to a different format.
        Ok(b.roms.u7[0x7efd..0x7f00] == [0x4c, 0x56, 0xd1] && b.tape.applesoft_autorun())
    }

    pub fn tape_action(&mut self, op: &str) -> Result<(), JsError> {
        let t = &mut self.system.board.tape;
        match op {
            "rewind" => t.rewind(),
            "stop" => t.stop(),
            "play" => t.play(),
            "applesoft" => {
                // Use the original Applesoft routine via the keyboard. CEC
                // BASIC's LOAD scans for $55 and skips $D5 autorun headers.
                t.rewind();
                t.play();
                self.system.type_bytes(b"CALL 55497\r");
            }
            "record" => t.resume_recording(),
            "eject" => *t = Tape::default(),
            _ => return Err(JsError::new("unknown tape operation")),
        }
        Ok(())
    }

    pub fn tape_raw(&self) -> Vec<u8> {
        self.system.board.tape.raw()
    }

    pub fn tape_wav(&self) -> Result<WavOutput, JsError> {
        Ok(WavOutput(self.system.board.tape.wav_chunks()?))
    }

    pub fn disk_mount(
        &mut self,
        drive: usize,
        format: &str,
        bytes: &[u8],
        protected: bool,
    ) -> Result<(), JsError> {
        let b = &mut self.system.board;
        b.disk.advance(b.cycles());
        b.disk.mount(drive, format, bytes, protected)?;
        Ok(())
    }

    pub fn disk_eject(&mut self, drive: usize) {
        self.system.board.disk.eject(drive);
    }

    pub fn disk_export(&mut self, drive: usize) -> Result<Vec<u8>, JsError> {
        let b = &mut self.system.board;
        b.disk.advance(b.cycles());
        Ok(b.disk.export(drive)?)
    }

    pub fn card(&mut self, slot: u8, kind: &str, data: &[u8]) -> Result<(), JsError> {
        let ext = &mut self.system.board.expansion;
        match kind {
            "printer" => ext.printer(slot)?,
            "rom" => ext.mount(slot, data)?,
            "eject" => ext.eject(slot),
            _ => return Err(JsError::new("unknown card type")),
        }
        Ok(())
    }

    pub fn printout(&self) -> Vec<u8> {
        self.system.board.expansion.printout().to_vec()
    }

    pub fn clear_printout(&mut self) {
        self.system.board.expansion.clear_printout();
    }
}
