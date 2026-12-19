//! RIFF PCM / IEEE float. Quantize absolute edge times, never each
//! interval separately, to keep the recording aligned over long captures.
use super::{Error, HZ};
use alloc::vec::Vec;

const RATE: u32 = 44_100;
const INVALID: Error = Error("invalid WAV file");

/// Snapshot of the edge list, expanded a MiB at a time. A full capture
/// must not hold another entire hour of PCM inside the WASM heap.
pub struct WavChunks {
    pulses: alloc::vec::IntoIter<u32>,
    header: Vec<u8>,
    cycles: u64,
    offset: u64,
    end: u64,
    value: i16,
}

fn sample_index(cycles: u64) -> u64 {
    (cycles * u64::from(RATE) + HZ / 2) / HZ
}

impl WavChunks {
    pub(super) fn new(pulses: &[u32], duration: u64) -> Result<Self, Error> {
        let max_samples = u64::from(u32::MAX - 44) / 2;
        if duration + 1023 > max_samples * HZ / u64::from(RATE) {
            return Err(Error("WAV exceeds RIFF capacity, save raw pulses instead"));
        }
        let size = 2 * sample_index(duration + 1023) as u32;
        let mut out = Vec::from(*b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0");
        out.extend(RATE.to_le_bytes());
        out.extend((2 * RATE).to_le_bytes());
        out.extend(*b"\x02\0\x10\0data\0\0\0\0");
        out[4..8].copy_from_slice(&(size + 36).to_le_bytes());
        out[40..44].copy_from_slice(&size.to_le_bytes());
        let mut intervals = Vec::with_capacity(pulses.len() + 1);
        intervals.extend_from_slice(pulses);
        intervals.push(1023);
        Ok(Self {
            pulses: intervals.into_iter(),
            header: out,
            cycles: 0,
            offset: 0,
            end: 0,
            value: -16384,
        })
    }

    pub(super) fn into_bytes(self) -> Result<Vec<u8>, Error> {
        let mut wav = Vec::new();
        wav.try_reserve_exact(44 + dword(&self.header, 40) as usize)
            .map_err(|_| Error("WAV too large for memory, use wav_chunks instead"))?;
        for chunk in self {
            wav.extend_from_slice(&chunk);
        }
        Ok(wav)
    }
}

impl Iterator for WavChunks {
    type Item = Vec<u8>;
    fn next(&mut self) -> Option<Self::Item> {
        let mut out = core::mem::take(&mut self.header);
        while out.len() < 1024 * 1024 {
            if self.offset == self.end {
                let Some(width) = self.pulses.next() else {
                    break;
                };
                self.cycles += u64::from(width);
                self.end = sample_index(self.cycles);
                self.value = -self.value;
                continue;
            }
            out.extend(self.value.to_le_bytes());
            self.offset += 1;
        }
        (!out.is_empty()).then_some(out)
    }
}

fn word(bytes: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([bytes[i], bytes[i + 1]])
}
fn dword(bytes: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap())
}

pub(super) fn read(bytes: &[u8]) -> Result<Vec<u32>, Error> {
    if !bytes.starts_with(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err(INVALID);
    }
    let mut chunks = &bytes[12..];
    let (mut format, mut audio) = (&[][..], &[][..]);
    while chunks.len() >= 8 {
        let n = dword(chunks, 4) as usize;
        let chunk = chunks[8..].get(..n).ok_or(INVALID)?;
        match &chunks[..4] {
            b"fmt " => format = chunk,
            b"data" => audio = chunk,
            _ => {}
        }
        chunks = chunks.get(8 + n + (n & 1)..).unwrap_or_default();
    }
    if format.len() < 16 || audio.is_empty() {
        return Err(INVALID);
    }
    let mut encoding = word(format, 0);
    if encoding == 0xfffe && format.len() >= 40 {
        encoding = word(format, 24)
    }
    let channels = usize::from(word(format, 2));
    let rate = u64::from(dword(format, 4));
    let bits = word(format, 14);
    let size = usize::from(bits / 8);
    let stride = usize::from(word(format, 12));
    if !matches!((encoding, bits), (1, 8 | 16 | 24 | 32) | (3, 32))
        || !(1..=2).contains(&channels)
        || !(8000..=384000).contains(&rate)
        || stride != channels * size
        || !audio.len().is_multiple_of(stride)
    {
        return Err(Error("expected mono/stereo PCM or float WAV at 8–384 kHz"));
    }

    let sample = |b: &[u8]| -> f32 {
        match (encoding, bits) {
            (_, 8) => (f32::from(b[0]) - 128.0) / 128.0,
            (_, 16) => f32::from(word(b, 0) as i16) / 32768.0,
            (_, 24) => i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2147483648.0,
            (3, 32) => f32::from_bits(dword(b, 0)).clamp(-1.0, 1.0),
            _ => dword(b, 0) as i32 as f32 / 2147483648.0,
        }
    };
    // Keep a single channel. Summing an inverted stereo recording can cancel it.
    let mut power = [0.0f64; 2];
    for frame in audio.chunks_exact(stride).step_by(13) {
        for (c, src) in frame.chunks_exact(size).enumerate() {
            let a = f64::from(sample(src));
            power[c] += a * a;
        }
    }
    let offset = if power[1] > power[0] { size } else { 0 };
    let (mut dc, mut peak) = (0.0f32, 0.0f32);
    let mut last = None;
    let mut previous = 0.0f32;
    let mut crossing = 0;
    let mut positive = false;
    let mut result = Vec::new();
    for (i, frame) in audio.chunks_exact(stride).enumerate() {
        let x = sample(&frame[offset..]) - dc;
        dc += x * (40.0 / rate as f32);
        peak = (peak * (1.0 - 8.0 / rate as f32)).max(x.abs());
        let threshold = (peak * 0.17).max(0.002);
        // Hysteresis confirms an edge, but its delay depends on the tone.
        // Timestamp the preceding zero crossing instead. At 44.1 kHz even
        // one sample of jitter can turn a c2t CD pilot into an end marker.
        if previous.is_sign_negative() != x.is_sign_negative() {
            let late = x / (x - previous);
            crossing =
                ((i as u64 * HZ).saturating_sub((late * HZ as f32) as u64) + rate / 2) / rate;
        }
        previous = x;
        if (positive && x < -threshold)
            || (!positive && x > threshold)
            || (last.is_none() && x.abs() > threshold)
        {
            if let Some(prev) = last {
                let delta: u64 = crossing - prev;
                // c2t HIFI uses a 12 kHz tone. Its half-waves last only
                // 42–43 CPU clocks (two samples at 48 kHz).
                if delta < 32 {
                    continue;
                }
                result.push(delta.min(u64::from(u32::MAX)) as u32);
            } else {
                crossing = (i as u64 * HZ + rate / 2) / rate;
            }
            positive = x > 0.0;
            last = Some(crossing);
        }
    }
    Ok(result)
}
