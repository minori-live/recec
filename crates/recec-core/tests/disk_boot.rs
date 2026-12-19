//! The disk ROM itself must find, decode and verify the nibbles.
use recec_core::{cec::Cec, rom::Roms};
use std::{fs, path::Path};

#[test]
#[ignore = "requires CEC-I images in web/public/roms"]
fn c600_boot0_reads_two_sectors_via_slot_six() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/public/roms");
    if fs::read_to_string(path.join("manifest.json"))
        .unwrap()
        .contains("\"local\"")
    {
        return;
    }
    let chip = |name: &str| fs::read(path.join(format!("{name}.bin"))).unwrap();
    let roms = Roms::new(
        &chip("u7"),
        &chip("u35"),
        &chip("u13"),
        &chip("u26"),
        &chip("u33"),
        &chip("u34"),
    )
    .unwrap();
    let mut machine = Cec::new(roms);
    machine.run(4_000_000).unwrap();
    let mut image = vec![0; 35 * 4096];
    for i in 0..256 {
        image[i] = i as u8;
        image[7 * 256 + i] = !(i as u8); // DOS index 7 is physical sector 1.
    }
    image[0] = 2;
    machine.board.disk.mount(0, "dsk", &image, true).unwrap();
    machine.type_bytes(b"PR#6\r");
    while machine.cpu.registers().pc != 0x0801 && machine.board.cycles() < 8_000_000 {
        machine.step().unwrap();
    }
    let board = &machine.board;
    assert_eq!(
        machine.cpu.registers().pc,
        0x0801,
        "boot stalled: {:?}, sector {}, status {:x}",
        machine.cpu.registers(),
        board.ram[0x3d],
        board.disk.status(board.cycles())
    );
    assert_eq!(board.ram[0x0800..0x0900], image[..256]);
    assert_eq!(board.ram[0x0900..0x0a00], image[7 * 256..8 * 256]);
}
