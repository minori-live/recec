use super::*;
use alloc::vec;

#[test]
fn single_drive_does_not_alias_disconnected_d2_to_d1() {
    let mut disk = Disk::single_drive();
    let d1 = vec![0xd5; media::NIB_BYTES * 35];
    assert_eq!(disk.drive_count(), 1);
    disk.mount(0, "nib", &d1, false).unwrap();
    assert!(disk.mount(1, "nib", &d1, false).is_err());
    disk.io(9, None, 0);
    assert_eq!(disk.io(12, None, 32), 0xd5);
    disk.io(11, None, 36); // $C0EB selects an unconnected line.
    assert_eq!(disk.io(12, None, 68), 0);
    disk.io(13, None, 72);
    assert_eq!(disk.io(14, None, 76), 0x80);
    disk.io(15, Some(0xaa), 80);
    disk.io(3, None, 84);
    assert_eq!(disk.status(84), (1 << 8) | (1 << 11));
    disk.io(14, None, 88);
    disk.io(10, None, 92); // D1 remains on track zero, with its motor on.
    assert_eq!(disk.status(92), (1 << 9) | (1 << 11));
    disk.reset();
    assert_eq!(disk.drive_count(), 1);
    assert!(disk.export(1).is_err());
    assert_eq!(disk.export(0).unwrap(), d1);
}

#[test]
fn two_drives_keep_independent_media_across_reset() {
    let mut disk = Disk::default();
    let d1 = vec![0xd5; media::NIB_BYTES * 35];
    let mut d2 = vec![0xaa; media::NIB_BYTES * 35];
    disk.mount(0, "nib", &d1, false).unwrap();
    disk.mount(1, "nib", &d2, false).unwrap();
    disk.io(11, None, 0);
    disk.io(9, None, 4);
    assert_eq!(disk.io(12, None, 36), 0xaa);
    disk.io(15, None, 40);
    disk.io(13, Some(0x96), 44);
    d2[1] = 0x96;
    disk.reset();
    assert_eq!(disk.drive_count(), 2);
    assert_eq!(disk.export(0).unwrap(), d1);
    assert_eq!(disk.export(1).unwrap(), d2);
    assert_eq!(disk.status(44) >> 15, 2);
}

#[test]
fn stepper_drive_select_and_delayed_spin_down() {
    let mut disk = Disk::default();
    disk.io(9, None, 0);
    disk.io(1, None, 4);
    disk.io(3, None, 8); // two coils energized
    assert_eq!(disk.status(8) & 255, 1);
    disk.io(0, None, 12);
    assert_eq!(disk.status(12) & 255, 2);
    disk.io(11, None, 16);
    assert_eq!(disk.status(16) & 511, 256); // drive two has a separate head
    disk.io(10, None, 20);
    disk.io(8, None, 24);
    assert_eq!(disk.status(24 + 1_022_999) & 1023, 514);
    assert_eq!(disk.status(24 + 1_023_000) & 1023, 2);
}

#[test]
fn nib_rotates_without_reads_and_protects_writes() {
    let mut disk = Disk::default();
    let mut nib = vec![0xff; media::NIB_BYTES * 35];
    nib[..4].copy_from_slice(&[0xd5, 0xaa, 0x96, 0xee]);
    disk.mount(0, "nib", &nib, true).unwrap();
    disk.io(9, None, 0);
    assert_eq!(disk.io(12, None, 28) & 0x80, 0);
    assert_eq!(disk.io(12, None, 32), 0xd5);
    assert_eq!(disk.io(14, None, 96), 0x96); // even-address mirror
    disk.io(13, None, 102);
    assert_eq!(disk.io(14, None, 106), 0x80);
    disk.io(15, Some(0), 112);
    disk.io(12, None, 116);
    disk.io(14, None, 144);
    assert_eq!(disk.export(0).unwrap(), nib);
    assert_eq!(disk.status(144) & (1 << 15), 0);
    assert!(disk.mount(0, "po", &[1, 2, 3], false).is_err());
    disk.reset();
    assert_eq!(disk.export(0).unwrap(), nib);
    disk.eject(0);
    assert!(disk.export(0).is_err());
}

#[test]
fn timed_q6_q7_writes_modify_a_single_sector_and_survive_export() {
    let mut disk = Disk::default();
    let mut dsk = vec![0; 35 * 4096];
    disk.mount(0, "dsk", &dsk, false).unwrap();
    for (n, b) in dsk[..256].iter_mut().enumerate() {
        *b = n as u8;
    }
    let packed = gcr::encode(&dsk[..4096], 0, gcr::DOS);
    // After the 20 sync nibbles, address field and 9 sync nibbles,
    // write the entire new data field starting at bit 402.
    let start = 20 * 10 + 14 * 8 + 9 * 10;
    let mut clock = 4 * start as u64;
    disk.io(9, None, 0);
    disk.io(15, None, clock - 4);
    for i in 0..349 {
        let j = start / 8 + i;
        let byte = (packed[j] << 2) | (packed[j + 1] >> 6);
        disk.io(13, Some(byte), clock);
        disk.io(12, None, clock + 4);
        clock += 32;
    }
    disk.io(14, None, clock);
    assert_eq!(disk.status(clock) & (1 << 15), 1 << 15);
    assert_eq!(disk.export(0).unwrap(), dsk);
}

fn woz(v1: bool) -> Vec<u8> {
    let mut bytes = if v1 {
        b"WOZ1".to_vec()
    } else {
        b"WOZ2".to_vec()
    };
    bytes.extend([0xff, 10, 13, 10, 0, 0, 0, 0]);
    let mut chunk = |name: &[u8], data: &[u8]| {
        bytes.extend_from_slice(name);
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(data);
    };
    let mut info = [0; 60];
    info[0] = if v1 { 1 } else { 2 };
    info[1] = 1;
    info[39] = 32;
    chunk(b"INFO", &info);
    let mut map = [255; 160];
    map[..2].fill(0);
    chunk(b"TMAP", &map);
    if v1 {
        let mut record = vec![0; 6656];
        record[..2].copy_from_slice(&[0xd5, 0xa8]);
        record[6646..6650].copy_from_slice(&[2, 0, 13, 0]);
        chunk(b"TRKS", &record);
    } else {
        let mut record = vec![0; 1280 + 512];
        record[..8].copy_from_slice(&[3, 0, 1, 0, 13, 0, 0, 0]);
        record[1280..1282].copy_from_slice(&[0xd5, 0xa8]);
        chunk(b"TRKS", &record);
    }
    chunk(b"META", b"title\tfixture\n");
    bytes
}

#[test]
fn both_woz_layouts_preserve_fractional_bits_metadata_and_crc() {
    for v1 in [true, false] {
        let mut bytes = woz(v1);
        let mut disk = Disk::default();
        disk.mount(0, "woz", &bytes, false).unwrap();
        disk.io(9, None, 0);
        assert_eq!(disk.io(12, None, 36), 0xd5);
        disk.advance(52);
        assert_eq!(disk.drives[0].position, 0); // end after 13 bits, not 16
        disk.io(15, None, 53);
        disk.io(13, Some(0x96), 54);
        disk.io(12, None, 58);
        disk.io(14, None, 86);
        let mut written = disk.export(0).unwrap();
        assert_ne!(written[8..12], [0; 4]);
        disk.mount(0, "woz", &written, false).unwrap();
        bytes[if v1 { 256 } else { 1536 }] = 0x96;
        assert_eq!(written[12..], bytes[12..]);
        written[100] ^= 1;
        assert!(disk.mount(0, "woz", &written, false).is_err());
    }
}

#[test]
fn woz2_flux_is_normalized_for_read_only_playback() {
    let mut bytes = woz(false);
    bytes[20] = 3;
    bytes[88..248].fill(255);
    bytes[260..264].copy_from_slice(&[5, 0, 0, 0]);
    bytes[1536..1541].copy_from_slice(&[32, 32, 64, 64, 64]); // 11010101
    bytes.extend(b"FLUX");
    bytes.extend(160u32.to_le_bytes());
    bytes.push(0);
    bytes.extend([255; 159]);
    let mut disk = Disk::default();
    disk.mount(0, "woz", &bytes, false).unwrap();
    disk.io(9, None, 0);
    assert_eq!(disk.io(12, None, 36), 0xd5);
    assert_eq!(disk.status(36) & (1 << 13), 1 << 13);
    assert_eq!(disk.export(0).unwrap(), bytes);
}
