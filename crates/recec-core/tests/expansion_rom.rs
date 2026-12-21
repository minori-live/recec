//! Exercise BASIC output redirection through the ROM's own COUT vector.
use recec_core::{Model, cec::Cec, rom::Roms};
use std::{fs, path::Path};

fn boot(model: Model, dir: &Path) -> Cec {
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
    let mut machine = Cec::with_model(model, roms);
    machine.board.expansion.printer(1).unwrap();
    machine.run(5_000_000).unwrap();
    machine
}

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
    let mut machine = boot(Model::CecI, &dir);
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

#[test]
#[ignore = "requires bundled CEC firmware"]
fn chinese_printer_sends_both_passes_of_zhong_to_slot_one() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/public/roms");
    for (model, folder) in [
        (Model::CecI, ""),
        (Model::CecIa, "cec-ia"),
        (Model::CecI, "cec-i-121"),
        (Model::Cec2000, "cec-2000"),
    ] {
        let mut m = boot(model, &root.join(folder));
        m.key(0x68); // 中文
        m.run(1_000_000).unwrap();
        m.type_bytes(b"POKE 1659,1:PRINT \"");
        m.key(0x130); // F3, 区位
        m.type_bytes(b"5448"); // 中
        m.key(0xe0); // F1
        m.type_bytes(b"\":POKE 1659,0\r");
        m.run(2_500_000).unwrap();

        let out = m.board.expansion.printout();
        assert_eq!(out.len(), 53, "{folder}: PC={:04X}", m.cpu.registers().pc);
        assert_eq!(&out[..5], b"\n\x1bL\x12\x00");
        assert_eq!(&out[23..31], b"\x1b3\x01\n\x1bL\x12\x00");
        assert_eq!(&out[49..], b"\x1bA\x09\n");
        // The vertical stroke spans all eight pins in both passes.
        assert_eq!((out[5 + 8], out[31 + 8]), (0xff, 0xff));
        assert_eq!(m.board.ram[0x67b], 0, "{folder} did not finish PRINT");
    }
}
