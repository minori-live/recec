//! Disk II slot-6 controller with one or two drives. Advance the sequencer lazily
//! between bus accesses, using the same CPU clock for reads and writes.
//! References: Beneath Apple DOS ch. 3 and https://applesaucefdc.com/woz/reference2/
mod gcr;
mod media;

#[cfg(test)]
mod tests;

use alloc::{boxed::Box, vec::Vec};
use media::{Image, QUARTERS};

#[derive(Debug)]
pub struct Error(&'static str);

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.0)
    }
}
impl core::error::Error for Error {}

#[derive(Default)]
struct Drive {
    image: Option<Box<Image>>,
    head: usize,     // quarter tracks
    position: usize, // bit cells from the track index
    fraction: u64,   // sub-cell ticks, eight per CPU clock
}

impl Drive {
    fn step(&mut self, phases: u8) {
        // Sum the four magnets as unit vectors. Two adjacent energized
        // magnets place the head halfway between their half-track stops.
        let phase = |i: u8| ((phases >> i) & 1) as i16;
        let target = match (phase(0) - phase(2), phase(1) - phase(3)) {
            (1, 0) => 0,
            (1, 1) => 1,
            (0, 1) => 2,
            (-1, 1) => 3,
            (-1, 0) => 4,
            (-1, -1) => 5,
            (0, -1) => 6,
            (1, -1) => 7,
            _ => return,
        };
        let delta = (target - self.head as i16 + 4).rem_euclid(8) - 4;
        if delta == -4 {
            return;
        }
        let next = (self.head as i16 + delta).clamp(0, QUARTERS as i16 - 1) as usize;
        if let Some(media) = &self.image {
            // Preserve angular position on seeks, including half-tracks
            // between two independent images of different lengths.
            let len = |q: usize| {
                let n = media.tracks[q].bits;
                if n == 0 { gcr::BITS } else { n }
            };
            self.position =
                (self.position as u64 * len(next) as u64 / len(self.head) as u64) as usize;
        }
        self.head = next;
    }
}

#[derive(Default)]
struct Sequencer {
    window: u8,
    noise: u32,
    shift: u8,
    latch: u8,
    hold: u8,
    write: Option<u8>,
}

impl Sequencer {
    fn read_bit(&mut self, bit: u8, nib: bool, pos: usize) {
        self.window = (self.window << 1) | bit;
        let incoming = if nib {
            // NIB files stripped the two timing bits from sync nibbles, but
            // every stored byte retains the controller's original framing.
            if pos.is_multiple_of(8) {
                self.shift = 0;
            }
            bit
        } else if self.window & 15 == 0 {
            // MC3470 weak bits in the absence of nearby flux transitions.
            self.noise = self.noise.wrapping_mul(1664525).wrapping_add(1013904223);
            u8::from(self.noise < 0x4ccc_cccd)
        } else {
            (self.window >> 1) & 1
        };
        self.shift = (self.shift << 1) | incoming;
        if self.shift & 0x80 != 0 {
            self.latch = self.shift;
            self.shift = 0;
            self.hold = 2; // keep a completed byte visible to the 7-cycle polling loop
        } else {
            self.hold = self.hold.saturating_sub(1);
            if self.hold == 0 {
                self.latch = self.shift;
            }
        }
    }
}

#[derive(Default)]
pub struct Disk {
    drives: [Drive; 2],
    single: bool,
    selected: usize,
    phases: u8,
    motor_until: u64,
    last_cycle: u64,
    q6: bool,
    q7: bool,
    seq: Sequencer,
}

impl Disk {
    /// The CEC-I has one connector. The D2 select line still exists, but
    /// selecting it disconnects D1 from the controller until D1 is reselected.
    pub fn single_drive() -> Self {
        Self {
            single: true,
            ..Self::default()
        }
    }

    pub fn drive_count(&self) -> usize {
        if self.single { 1 } else { 2 }
    }

    /// Drive indices are zero based. Parse before replacing existing media.
    pub fn mount(
        &mut self,
        drive: usize,
        format: &str,
        bytes: &[u8],
        protected: bool,
    ) -> Result<(), Error> {
        if drive >= self.drive_count() {
            return Err(Error("invalid drive index"));
        }
        let slot = &mut self.drives[drive];
        let image = Image::open(&format.to_ascii_lowercase(), bytes, protected)?;
        slot.image = Some(Box::new(image));
        slot.position = 0;
        slot.fraction = 0;
        if self.selected == drive {
            self.seq = Sequencer::default();
        }
        Ok(())
    }

    pub fn eject(&mut self, drive: usize) {
        if drive >= self.drive_count() {
            return;
        }
        self.drives[drive].image = None;
        if self.selected == drive {
            self.seq = Sequencer::default();
        }
    }

    pub fn export(&self, drive: usize) -> Result<Vec<u8>, Error> {
        if drive >= self.drive_count() {
            return Err(Error("invalid drive index"));
        }
        self.drives[drive]
            .image
            .as_ref()
            .ok_or(Error("drive is empty"))?
            .export()
    }

    pub fn reset(&mut self) {
        *self = Self {
            drives: core::mem::take(&mut self.drives),
            single: self.single,
            ..Self::default()
        };
    }

    /// Low byte: head in quarter tracks. Bits 8, 9, 10: select line, motor, write.
    /// Pairs from 11, 13 and 15: media present, write protection, modified.
    pub fn status(&self, cycle: u64) -> u32 {
        let mut status = (self.selected as u32) << 8;
        if self.selected < self.drive_count() {
            status |= self.drives[self.selected].head as u32
                | u32::from(cycle < self.motor_until) << 9
                | u32::from(self.q7) << 10;
        }
        for (i, drive) in self.drives.iter().enumerate() {
            if let Some(image) = &drive.image {
                status |= 1 << (i + 11);
                status |= u32::from(image.protected) << (i + 13);
                status |= u32::from(image.dirty) << (i + 15);
            }
        }
        status
    }

    /// Apply the old switch state until the access at `cycle`.
    pub fn advance(&mut self, cycle: u64) {
        let elapsed = cycle.min(self.motor_until).saturating_sub(self.last_cycle);
        self.last_cycle = cycle;
        if elapsed == 0 {
            return;
        }
        let drive = &mut self.drives[self.selected];
        let Some(image) = &mut drive.image else {
            return;
        };
        let timing = u64::from(image.timing);
        let ticks = elapsed.saturating_mul(8).saturating_add(drive.fraction);
        let cells = ticks / timing;
        drive.fraction = ticks % timing;
        let track = image.tracks[drive.head];
        let length = if track.bits > 0 {
            track.bits
        } else {
            gcr::BITS
        };
        let nib = image.nib();
        // Long idle intervals do not cost unbounded time. After one full
        // revolution only the alignment of the last pass matters.
        let cells = if cells > 2 * length as u64 {
            length + (cells % length as u64) as usize
        } else {
            cells as usize
        };
        for _ in 0..cells {
            let pos = drive.position;
            let byte = track.offset + pos / 8;
            let mask = 0x80 >> (pos & 7);
            if self.q7 {
                if let Some(shift) = &mut self.seq.write
                    && !nib
                    && !image.protected
                    && track.bits != 0
                {
                    image.data[byte] =
                        (image.data[byte] & !mask) | (u8::from(*shift >= 128) * mask);
                    *shift <<= 1;
                    image.dirty = true;
                }
            } else if !self.q6 {
                let bit = u8::from(track.bits != 0 && image.data[byte] & mask != 0);
                self.seq.read_bit(bit, nib && track.bits != 0, pos);
            }
            drive.position += 1;
            if drive.position == length {
                drive.position = 0;
            }
        }
    }

    /// $C0E0–$C0EF, including mirrored latch reads on all even addresses.
    pub fn io(&mut self, port: u8, value: Option<u8>, cycle: u64) -> u8 {
        self.advance(cycle);
        let port = port & 15;
        match port {
            0..=7 => {
                let bit = 1 << (port / 2);
                if port & 1 == 1 {
                    self.phases |= bit
                } else {
                    self.phases &= !bit
                }
                if cycle < self.motor_until && self.selected < self.drive_count() {
                    self.drives[self.selected].step(self.phases);
                }
            }
            8 if self.motor_until == u64::MAX => self.motor_until = cycle.saturating_add(1_023_000),
            9 => self.motor_until = u64::MAX,
            10 | 11 => {
                let next = usize::from(port & 1);
                if self.selected != next {
                    self.seq = Sequencer::default();
                }
                self.selected = next;
            }
            12 => self.q6 = false,
            13 => {
                self.q6 = true;
                if !self.q7 && value.is_none() {
                    self.seq = Sequencer::default();
                }
            }
            14 => {
                self.q7 = false;
                self.seq.write = None;
            }
            15 => self.q7 = true,
            _ => {}
        }
        let drive = &mut self.drives[self.selected];
        if self.q6
            && self.q7
            && let Some(b) = value
            && cycle < self.motor_until
        {
            self.seq.write = Some(b);
            if let Some(image) = &mut drive.image {
                let track = image.tracks[drive.head];
                if image.nib() && !image.protected && track.bits > 0 {
                    image.data[track.offset + drive.position / 8] = b;
                    image.dirty = true;
                }
            }
        }
        if port & 1 == 1 {
            return 0;
        }
        if !self.q7 && self.q6 {
            return u8::from(drive.image.as_ref().is_none_or(|image| image.protected)) << 7;
        }
        if cycle >= self.motor_until {
            return 0;
        }
        self.seq.latch
    }
}
