//! DOS 3.3 16-sector media. Addresses use 4-and-4, data uses 6-and-2.
//! https://ciderpress2.com/formatdoc/Nibble-notes.html

use super::Error;
use alloc::{vec, vec::Vec};

// Physical address field -> sector index in the host track image.
pub(super) type Order = &'static [usize; 16];
pub(super) const DOS: Order = &[0, 7, 14, 6, 13, 5, 12, 4, 11, 3, 10, 2, 9, 1, 8, 15];
pub(super) const PRODOS: Order = &[0, 8, 1, 9, 2, 10, 3, 11, 4, 12, 5, 13, 6, 14, 7, 15];
pub(super) const TRACK_BYTES: usize = 16 * 256;
const GCR: [u8; 64] = [
    0x96, 0x97, 0x9a, 0x9b, 0x9d, 0x9e, 0x9f, 0xa6, 0xa7, 0xab, 0xac, 0xad, 0xae, 0xaf, 0xb2, 0xb3,
    0xb4, 0xb5, 0xb6, 0xb7, 0xb9, 0xba, 0xbb, 0xbc, 0xbd, 0xbe, 0xbf, 0xcb, 0xcd, 0xce, 0xcf, 0xd3,
    0xd6, 0xd7, 0xd9, 0xda, 0xdb, 0xdc, 0xdd, 0xde, 0xdf, 0xe5, 0xe6, 0xe7, 0xe9, 0xea, 0xeb, 0xec,
    0xed, 0xee, 0xef, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf9, 0xfa, 0xfb, 0xfc, 0xfd, 0xfe, 0xff,
];
const INVERSE: [u8; 256] = {
    let mut result = [0xff; 256];
    let mut i = 0;
    while i < GCR.len() {
        result[GCR[i] as usize] = i as u8;
        i += 1;
    }
    result
};

fn pair(v: u8) -> u8 {
    ((v & 1) << 1) | ((v & 2) >> 1)
}

fn data_field(data: &[u8]) -> [u8; 343] {
    let mut field = [0; 343];
    for (i, &byte) in data.iter().enumerate() {
        field[i % 86] |= pair(byte) << (2 * (i / 86));
        field[86 + i] = byte >> 2;
    }
    // The final zero produces the checksum after differential encoding.
    let mut previous = 0;
    for b in &mut field {
        let value = *b;
        *b = GCR[(previous ^ value) as usize];
        previous = value;
    }
    field
}

fn read_field(field: &[u8], sector: &mut [u8]) -> bool {
    let mut aux = [0; 86];
    let mut value = 0;
    for (i, &nibble) in field.iter().enumerate() {
        let diff = INVERSE[nibble as usize];
        if diff == 0xff {
            return false;
        }
        value ^= diff;
        match i {
            0..86 => aux[i] = value,
            86..342 => {
                let pos = i - 86;
                sector[pos] = (value << 2) | pair(aux[pos % 86] >> (2 * (pos / 86)));
            }
            _ => return value == 0,
        }
    }
    false
}

// One turn = 51,104 bit cells, close to 300 rpm at four CPU clocks per bit.
pub(super) const BITS: usize = 16 * (29 * 10 + (14 + 349) * 8);

pub(super) fn encode(input: &[u8], track: u8, order: Order) -> Vec<u8> {
    let mut bytes = vec![0; BITS / 8];
    let mut pos = 0;
    let mut emit = |byte: u8, bits: usize| {
        let index = pos / 8;
        let shift = pos & 7;
        bytes[index] |= byte >> shift;
        if shift != 0 {
            bytes[index + 1] |= byte << (8 - shift);
        }
        pos += bits;
    };
    for (physical, logical) in order.iter().copied().enumerate() {
        let number = physical as u8;
        // Self-sync fields place two zero bits after each FF.
        for _ in 0..20 {
            emit(0xff, 10);
        }
        for b in [0xd5, 0xaa, 0x96] {
            emit(b, 8);
        }
        for b in [254, track, number, 254 ^ track ^ number] {
            emit((b >> 1) | 0xaa, 8);
            emit(b | 0xaa, 8);
        }
        for b in [0xde, 0xaa, 0xeb] {
            emit(b, 8);
        }
        for _ in 0..9 {
            emit(0xff, 10);
        }
        for b in [0xd5, 0xaa, 0xad] {
            emit(b, 8);
        }
        for b in data_field(&input[logical * 256..][..256]) {
            emit(b, 8);
        }
        for b in [0xde, 0xaa, 0xeb] {
            emit(b, 8);
        }
    }
    debug_assert_eq!(pos, BITS);
    bytes
}

pub(super) fn decode(bytes: &[u8], track: u8, order: Order) -> Result<Vec<u8>, Error> {
    // Read twice, so a re-written sector spanning the index is complete.
    let mut stream = Vec::with_capacity(2 * bytes.len());
    let mut shift = 0u8;
    for &b in bytes.iter().chain(bytes) {
        for bit in (0..8).rev() {
            shift = (shift << 1) | ((b >> bit) & 1);
            if shift >= 0x80 {
                stream.push(shift);
                shift = 0;
            }
        }
    }
    let mut result = vec![0; TRACK_BYTES];
    let mut sectors = 0u16;
    let mut address = None;
    for (i, prologue) in stream.windows(3).enumerate() {
        let tail = &stream[i + 3..];
        if prologue == [0xd5, 0xaa, 0x96] && tail.len() >= 10 {
            let decode_pair = |n: usize| ((tail[n] << 1) | 1) & tail[n + 1];
            let sector = decode_pair(4);
            address = (decode_pair(2) == track
                && sector < 16
                && decode_pair(6) == decode_pair(0) ^ track ^ sector
                && tail[8..10] == [0xde, 0xaa])
            .then_some((i, sector));
        } else if prologue == [0xd5, 0xaa, 0xad]
            && tail.len() >= 345
            && let Some((start, physical)) = address.take()
            && i - start < 96
            && tail[343..345] == [0xde, 0xaa]
        {
            let mask = 1u16 << physical;
            let offset = order[physical as usize] * 256;
            if sectors & mask == 0 && read_field(&tail[..343], &mut result[offset..offset + 256]) {
                sectors |= mask;
                if sectors == u16::MAX {
                    return Ok(result);
                }
            }
        }
    }
    Err(Error("disk track has missing or invalid sectors"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_all_low_pairs_and_orders_across_the_index() {
        let data: Vec<_> = (0..TRACK_BYTES).map(|i| (i ^ (i >> 8)) as u8).collect();
        let mut packed = encode(&data, 17, DOS);
        packed.rotate_left(110);
        assert_eq!(decode(&packed, 17, DOS).unwrap(), data);
        let po = decode(&packed, 17, PRODOS).unwrap();
        assert_eq!(po[8 * 256..9 * 256], data[7 * 256..8 * 256]);
        assert_eq!(decode(&encode(&po, 17, PRODOS), 17, DOS).unwrap(), data);
        packed[..32].fill(0);
        assert!(decode(&packed, 17, DOS).is_err());
    }
}
