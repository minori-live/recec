use super::{Error, gcr};
use alloc::vec::Vec;

pub(super) const NIB_BYTES: usize = 6656;
pub(super) const QUARTERS: usize = 160;

#[derive(Clone, Copy, Default)]
pub(super) struct Track {
    pub offset: usize,
    pub bits: usize,
}

enum Format {
    Sectors(gcr::Order),
    Nib,
    Woz(usize),
}

pub(super) struct Image {
    format: Format,
    pub data: Vec<u8>,
    pub tracks: [Track; QUARTERS],
    pub timing: u8,
    pub protected: bool,
    pub dirty: bool,
}

impl Image {
    pub fn open(format: &str, bytes: &[u8], protected: bool) -> Result<Self, Error> {
        let mut image = Self {
            format: Format::Nib,
            data: Vec::new(),
            tracks: [Track::default(); QUARTERS],
            timing: 32,
            protected,
            dirty: false,
        };
        let stride = match format {
            "dsk" | "do" | "po" => {
                image.format = Format::Sectors(if format == "po" {
                    gcr::PRODOS
                } else {
                    gcr::DOS
                });
                gcr::TRACK_BYTES
            }
            "nib" => NIB_BYTES,
            "woz" | "woz1" | "woz2" => {
                image.woz(bytes)?;
                return Ok(image);
            }
            _ => return Err(Error("unsupported disk image format")),
        };
        if !bytes.len().is_multiple_of(stride) || !(35..=40).contains(&(bytes.len() / stride)) {
            return Err(Error("expected a 35 to 40 track 5.25-inch disk image"));
        }
        for (n, raw) in bytes.chunks_exact(stride).enumerate() {
            let offset = image.data.len();
            match image.format {
                Format::Sectors(order) => image.data.extend(gcr::encode(raw, n as u8, order)),
                _ => image.data.extend_from_slice(raw),
            }
            let track = Track {
                offset,
                bits: (image.data.len() - offset) * 8,
            };
            // Effective width of a full track is ±1 quarter-track.
            image.tracks[(4 * n).saturating_sub(1)..=4 * n + 1].fill(track);
        }
        Ok(image)
    }

    pub fn nib(&self) -> bool {
        matches!(self.format, Format::Nib)
    }

    pub fn export(&self) -> Result<Vec<u8>, Error> {
        match self.format {
            Format::Sectors(order) => {
                let mut output = Vec::new();
                for (n, track) in self
                    .data
                    .as_chunks::<{ gcr::BITS / 8 }>()
                    .0
                    .iter()
                    .enumerate()
                {
                    output.extend(gcr::decode(track, n as u8, order)?);
                }
                Ok(output)
            }
            Format::Nib => Ok(self.data.clone()),
            Format::Woz(original_len) => {
                let mut output = self.data[..original_len].to_vec();
                if self.dirty {
                    let sum = crc32(&output[12..]);
                    output[8..12].copy_from_slice(&sum.to_le_bytes());
                }
                Ok(output)
            }
        }
    }

    // WOZ spec https://applesaucefdc.com/woz/reference2/
    // Keep chunks in place, including unknown metadata, and resolve quarter
    // track aliases to the same backing bytes so a write updates every alias.
    fn woz(&mut self, bytes: &[u8]) -> Result<(), Error> {
        const BAD: Error = Error("invalid WOZ header, chunk size or track descriptor");
        let v1 = match bytes.get(..8) {
            Some(b"WOZ1\xff\x0a\x0d\x0a") => true,
            Some(b"WOZ2\xff\x0a\x0d\x0a") => false,
            _ => return Err(BAD),
        };
        if bytes.len() < 12 {
            return Err(BAD);
        }
        let sum = u32_at(bytes, 8);
        if sum != 0 && sum != crc32(&bytes[12..]) {
            return Err(Error("WOZ checksum mismatch"));
        }
        let mut offset = 12;
        let mut info = None;
        let mut tmap = None;
        let mut flux = None;
        let mut trks = None;
        while offset < bytes.len() {
            let header = bytes.get(offset..offset + 8).ok_or(BAD)?;
            offset += 8;
            let end = offset.checked_add(u32_at(header, 4) as usize).ok_or(BAD)?;
            let chunk = bytes.get(offset..end).ok_or(BAD)?;
            match &header[..4] {
                b"INFO" => info = Some(chunk.get(..60).ok_or(BAD)?),
                b"TMAP" => tmap = Some(chunk.get(..QUARTERS).ok_or(BAD)?),
                b"TRKS" => trks = Some((offset, chunk)),
                b"FLUX" => flux = Some(chunk.get(..QUARTERS).ok_or(BAD)?),
                _ => {}
            }
            offset = end;
        }
        let info = info.ok_or(BAD)?;
        if info[1] != 1 {
            return Err(Error("expected a 5.25-inch WOZ image"));
        }
        if !v1 && info[0] >= 2 && info[39] != 0 {
            self.timing = info[39];
        }
        self.protected |= info[2] != 0;
        self.data = bytes.to_vec();
        self.format = Format::Woz(bytes.len());
        let tmap = tmap.ok_or(BAD)?;
        let (start, table) = trks.ok_or(BAD)?;
        if !v1 && table.len() < 1280 {
            return Err(BAD);
        }
        let mut normalized = [Track::default(); QUARTERS];
        for (q, &mapped) in tmap.iter().enumerate() {
            let pulse = flux.map_or(255, |map| map[q]);
            let index = usize::from(if pulse != 255 { pulse } else { mapped });
            if index == 255 {
                continue;
            }
            if index >= QUARTERS {
                return Err(BAD);
            }
            let track = if v1 {
                let offset = index * NIB_BYTES;
                let record = table.get(offset..offset + NIB_BYTES).ok_or(BAD)?;
                let used = u16_at(record, 6646);
                let bits = u16_at(record, 6648);
                if used > 6646 || bits > used * 8 || bits == 0 {
                    return Err(BAD);
                }
                Track {
                    offset: start + offset,
                    bits,
                }
            } else {
                let desc = &table[index * 8..];
                let offset = u16_at(desc, 0) * 512;
                let len = u16_at(desc, 2) * 512;
                let bits = u32_at(desc, 4) as usize;
                if offset < start + 1280 || offset + len > start + table.len() || bits == 0 {
                    return Err(BAD);
                }
                if pulse == 255 {
                    if bits > len * 8 {
                        return Err(BAD);
                    }
                    Track { offset, bits }
                } else {
                    if bits > len || mapped != 255 {
                        return Err(BAD);
                    }
                    if normalized[index].bits == 0 {
                        // Flux stores transition intervals, with a byte count
                        // instead of bit count. Keep the original capture immutable.
                        self.protected = true;
                        normalized[index] = self.normalize_flux(&bytes[offset..offset + bits])?;
                    }
                    normalized[index]
                }
            };
            self.tracks[q] = track;
        }
        Ok(())
    }

    fn normalize_flux(&mut self, flux: &[u8]) -> Result<Track, Error> {
        let offset = self.data.len();
        let mut bits = 0;
        let mut ticks = usize::from(self.timing) / 2;
        for &delta in flux {
            ticks += usize::from(delta);
            // A real track is about 1.6 million 125 ns ticks per revolution.
            if ticks > 4_000_000 {
                return Err(Error("invalid WOZ flux track length"));
            }
            if delta == 255 {
                continue;
            }
            bits = ticks / usize::from(self.timing);
            if bits == 0 || bits > 150_000 {
                return Err(Error("invalid WOZ flux bit count"));
            }
            self.data.resize(offset + bits.div_ceil(8), 0);
            self.data[offset + (bits - 1) / 8] |= 0x80 >> ((bits - 1) & 7);
        }
        if bits == 0 {
            return Err(Error("empty WOZ flux track"));
        }
        Ok(Track { offset, bits })
    }
}

fn u16_at(data: &[u8], n: usize) -> usize {
    u16::from_le_bytes([data[n], data[n + 1]]) as usize
}

fn u32_at(data: &[u8], n: usize) -> u32 {
    u32::from_le_bytes(data[n..n + 4].try_into().unwrap())
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
        }
    }
    !crc
}
