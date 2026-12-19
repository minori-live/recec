//! Exercise BASIC output redirection through the ROM's own COUT vector.
use recec_core::{cec::Cec, rom::Roms};
use std::{fs, path::Path};

#[test]
#[ignore = "requires CEC-I reference ROMs"]
fn basic_prints_through_slot_one_and_restores_the_display() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/public/roms");
    if fs::read_to_string(dir.join("manifest.json"))
        .unwrap()
        .contains("\"local\"")
    {
        return;
    }
    let chip = |name: &str| fs::read(dir.join(format!("{name}.bin"))).unwrap();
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
    machine.board.expansion.printer(1).unwrap();
    machine.run(4_000_000).unwrap();
    machine.type_bytes(b"PR#1:PRINT \"CEC-I\":PR#0\r");
    machine.run(1_000_000).unwrap();
    let out = machine.board.expansion.printout();
    assert_eq!(
        out,
        b"CEC-I\r",
        "output: {:?}",
        String::from_utf8_lossy(out)
    );
    assert_eq!(machine.board.ram[0x36..=0x37], [0xf0, 0xfd]);
}
