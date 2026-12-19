//! CEC-I cassette jack. Inter-edge intervals are in CPU clocks, independent
//! of host frame rate and audio output. See hardware manual §3.7.
use alloc::vec::Vec;
use core::fmt;
mod wav;
pub use wav::WavChunks;

pub const HZ: u64 = crate::board::CPU_HZ as u64;
const MAGIC: &[u8; 8] = b"RECEC\x01\r\n";
const RECORD_GAP: u32 = (HZ / 10) as u32;

#[derive(Debug)]
pub struct Error(&'static str);
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl core::error::Error for Error {}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Transport {
    #[default]
    Stopped,
    Playing,
    Recording,
}

#[derive(Default)]
pub struct Tape {
    pulses: Vec<u32>,
    mode: Transport,
    index: usize,
    remaining: u32,
    elapsed: u64,
    duration: u64,
    last_edge: Option<u64>,
}

impl Tape {
    pub fn transport(&self) -> Transport {
        self.mode
    }
    pub fn position(&self) -> u64 {
        self.elapsed
    }
    pub fn duration(&self) -> u64 {
        self.duration
    }
    pub fn pulses(&self) -> &[u32] {
        &self.pulses
    }

    pub fn load(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let pulses = if let Some(raw) = bytes.strip_prefix(MAGIC) {
            let (words, rest) = raw.as_chunks::<4>();
            if !rest.is_empty() {
                return Err(Error("truncated pulse file"));
            }
            words.iter().map(|w| u32::from_le_bytes(*w)).collect()
        } else {
            wav::read(bytes)?
        };
        if pulses.is_empty() || pulses.contains(&0) {
            return Err(Error("no valid cassette pulses"));
        }
        self.replace(pulses);
        Ok(())
    }

    fn replace(&mut self, pulses: Vec<u32>) {
        self.duration = pulses.iter().map(|&n| u64::from(n)).sum();
        self.pulses = pulses;
        self.rewind();
    }

    pub fn raw(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(MAGIC.len() + 4 * self.pulses.len());
        bytes.extend_from_slice(MAGIC);
        for n in &self.pulses {
            bytes.extend_from_slice(&n.to_le_bytes());
        }
        bytes
    }

    pub fn wav(&self) -> Result<Vec<u8>, Error> {
        self.wav_chunks()?.into_bytes()
    }
    pub fn wav_chunks(&self) -> Result<WavChunks, Error> {
        WavChunks::new(&self.pulses, self.duration)
    }
    pub fn records(&self) -> Vec<Vec<u8>> {
        let mut pulses = self.pulses();
        let mut records = Vec::new();
        while let Some(mut bytes) = next_block(&mut pulses) {
            if bytes.len() > 2 && bytes.last() == Some(&0) {
                bytes.pop();
            }
            if bytes.len() >= 2 && bytes.iter().fold(0xff, |sum, b| sum ^ b) == 0 {
                bytes.pop();
                records.push(bytes);
            }
        }
        records
    }

    /// Apple II Game Server BASIC tapes start with a length and an autorun
    /// flag. Inspect the first block only, leaving playback to the firmware.
    pub fn applesoft_autorun(&self) -> bool {
        let mut pulses = self.pulses();
        matches!(next_block(&mut pulses).as_deref(),
            Some([lo, hi, 0xd5, check] | [lo, hi, 0xd5, check, 0])
                if lo ^ hi ^ 0xd5 ^ check == 0xff)
    }

    /// Append a binary monitor record. The start and end addresses are
    /// supplied by the operator to the monitor, not stored on the tape.
    pub fn append(&mut self, bytes: &[u8]) {
        let first = self.pulses.len();
        if first > 0 {
            self.pulses.push(RECORD_GAP);
        }
        // $D11D / $FCC9 on the 1.1 ROM: 32768 half waves, followed by
        // the short sync pair. $D13B writes another zero after the XOR.
        self.pulses.extend(core::iter::repeat_n(652, 32_768));
        self.pulses.extend([195, 250]);
        let checksum = bytes.iter().fold(0xff, |a, b| a ^ b);
        for b in bytes.iter().copied().chain([checksum, 0]) {
            for i in (0..8).rev() {
                let half = if b & (1 << i) == 0 { 250 } else { 500 };
                self.pulses.extend([half + 3, half]);
            }
        }
        self.duration += self.pulses[first..]
            .iter()
            .map(|&n| u64::from(n))
            .sum::<u64>();
        self.rewind();
    }

    pub fn stop(&mut self) {
        self.mode = Transport::Stopped;
        self.last_edge = None;
    }
    pub fn rewind(&mut self) {
        self.stop();
        self.index = 0;
        self.elapsed = 0;
        self.remaining = self.pulses.first().copied().unwrap_or(0);
    }
    pub fn play(&mut self) {
        if self.index == self.pulses.len() {
            self.rewind();
        }
        if self.remaining > 0 {
            self.mode = Transport::Playing;
        }
    }
    /// New blank tape. Use resume_recording to continue at the end instead.
    pub fn record(&mut self) {
        *self = Self::default();
        self.resume_recording();
    }
    pub fn resume_recording(&mut self) {
        self.mode = Transport::Recording;
        self.elapsed = self.duration;
        self.index = self.pulses.len();
        self.remaining = 0;
        self.last_edge = None;
    }
    pub(crate) fn output(&mut self, cycle: u64) {
        if self.mode != Transport::Recording {
            return;
        }
        let dt = match self.last_edge.replace(cycle) {
            Some(previous) => (cycle - previous).min(u64::from(u32::MAX)) as u32,
            // Start a separate leader on resuming, even after a seek or reset.
            None if !self.pulses.is_empty() => RECORD_GAP,
            None => return,
        };
        self.pulses.push(dt);
        self.index += 1;
        self.duration += u64::from(dt);
        self.elapsed = self.duration;
    }
    pub(crate) fn tick(&mut self) {
        if self.mode != Transport::Playing {
            return;
        }
        self.elapsed += 1;
        self.remaining -= 1;
        if self.remaining == 0 {
            self.index += 1;
            if let Some(&width) = self.pulses.get(self.index) {
                self.remaining = width;
            } else {
                self.stop();
            }
        }
    }
    pub fn input(&self) -> u8 {
        // Retain the final comparator level: the last edge closes the checksum.
        ((self.index & 1) as u8) << 7
    }
}

// Estimate tape speed from each leader. Both polarities are accepted, and
// pairing half waves makes data insensitive to asymmetric comparator duty.
fn next_block(pulses: &mut &[u32]) -> Option<Vec<u8>> {
    let mut i = 0;
    while i + 64 < pulses.len() {
        if !(535..=830).contains(&pulses[i]) {
            i += 1;
            continue;
        }
        let begin = i;
        while i < pulses.len() && (535..=830).contains(&pulses[i]) {
            i += 1
        }
        if i - begin < 64 || i + 2 >= pulses.len() {
            continue;
        }
        let period = pulses[i - 64..i].iter().sum::<u32>() / 64;
        if !(period / 6..period * 7 / 10).contains(&pulses[i]) {
            continue;
        }
        i += 2;
        let mut bytes = Vec::new();
        let mut byte = 0u8;
        let mut bits = 0;
        while i + 1 < pulses.len() {
            let width = pulses[i].saturating_add(pulses[i + 1]);
            if !(period / 2..period * 18 / 10).contains(&width) {
                break;
            }
            byte = (byte << 1) | u8::from(width > period * 15 / 13);
            i += 2;
            bits += 1;
            if bits == 8 {
                bytes.push(byte);
                bits = 0;
            }
        }
        *pulses = &pulses[i..];
        return Some(bytes);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continue_recording_preserves_previous_take_and_rewinds_for_playback() {
        let mut tape = Tape::default();
        tape.append(b"first");
        let end = tape.duration();
        let mut next = Tape::default();
        next.append(b"second");
        tape.resume_recording();
        let mut cycle = 7;
        tape.output(cycle);
        for &width in next.pulses() {
            cycle += u64::from(width);
            tape.output(cycle);
        }
        tape.stop();
        assert_eq!(
            tape.duration(),
            end + u64::from(RECORD_GAP) + next.duration()
        );
        let mut restored = Tape::default();
        restored.load(&tape.raw()).unwrap();
        assert_eq!(restored.records(), [b"first".as_slice(), b"second"]);
        tape.play();
        tape.tick();
        assert_eq!(tape.position(), 1);
    }

    #[test]
    fn bad_checksum_does_not_hide_a_later_record_on_a_slow_tape() {
        let mut tape = Tape::default();
        tape.append(&[0]);
        tape.append(&[0xff, 1, 1]); // XOR byte is zero, followed by the ROM trailer.
        tape.pulses[32770..32772].fill(500);
        for (i, p) in tape.pulses.iter_mut().enumerate() {
            *p = *p * 11 / 10 + (i % 11) as u32 - 5;
        }
        assert_eq!(tape.records(), [[0xff, 1, 1]]);
    }

    #[test]
    fn recordings_beyond_riff_capacity_can_still_be_archived_as_pulses() {
        let mut tape = Tape::default();
        tape.replace(alloc::vec![u32::MAX; 12]);
        assert!(tape.wav().is_err());
        let mut restored = Tape::default();
        restored.load(&tape.raw()).unwrap();
        assert_eq!(restored.duration(), tape.duration());
    }
}
