use recec_core::{
    Model,
    cec::Cec,
    rom::Roms,
    screen::Monitor,
    video::{HGR_HEIGHT, HGR_WIDTH, Page, lores_address},
};
use std::{fs, path::Path};

fn text_line(machine: &Cec, row: usize) -> String {
    let start = usize::from(lores_address(machine.board.video.page, 0, row * 2));
    machine.board.ram[start..start + 40]
        .iter()
        .map(|code| char::from(code & 0x7f))
        .collect()
}

#[test]
#[ignore = "requires CEC-I images in web/public/roms"]
fn boot_basic_chinese_and_logo() {
    exercise_firmware(Model::CecI);
}

#[test]
#[ignore = "requires the CEC-I reference images borrowed by the CEC-IA profile"]
fn ia_with_borrowed_firmware() {
    exercise_firmware(Model::CecIa);
}

fn boot(model: Model, images: &Path) -> Cec {
    let chip = |name: &str| fs::read(images.join(format!("{name}.bin"))).unwrap();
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
    machine.run(5_000_000).unwrap();
    machine
}

fn exercise_basic(machine: &mut Cec, banner: &str) {
    assert_eq!(text_line(machine, 5).trim(), "ZHONG HUA XUE XI JI");
    assert_eq!(text_line(machine, 11).trim(), banner);
    assert!(text_line(machine, 23).starts_with(']'));

    machine.type_bytes(b"PRINT 6*7\r");
    machine.run(1_000_000).unwrap();
    assert_eq!(text_line(machine, 21).trim(), "42");
}

#[test]
#[ignore = "requires CEC-I 1.21 or CEC-2000 images in web/public/roms"]
fn optional_firmware_basic_slot_three_and_2000_self_test() {
    for (folder, model, banner) in [
        ("cec-i-121", Model::CecI, "VERSION1.21"),
        ("cec-2000", Model::Cec2000, "VERSION 3.0"),
    ] {
        let images = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../web/public/roms")
            .join(folder);
        if !images.join("manifest.json").try_exists().unwrap() {
            eprintln!("Skipping optional {folder} firmware");
            continue;
        }
        let mut machine = boot(model, &images);
        exercise_basic(&mut machine, banner);
        // The IA manual's mode selector does not change the Chinese entry on these ROMs.
        machine.type_bytes(b"POKE 766,2\rPR#3\r");
        machine.run(2_000_000).unwrap();
        assert_eq!(machine.board.video.page, Page::Two);
        assert!(machine.board.video.hires && !machine.board.video.text);
        assert!(!machine.board.columns80());

        if model == Model::Cec2000 {
            // The 3.0 ROM itself switches mappings during the first self-test pass.
            machine.reset(false, true);
            for _ in 0..250 {
                machine.run(100_000).unwrap();
                if text_line(&machine, 16).contains("256K OK") {
                    break;
                }
            }
            for (row, expected) in [
                (8, "MAINRAM   64K OK"),
                (10, "AUXRAM    64K OK"),
                (12, "ROM1      32K OK"),
                (14, "ROM2      32K OK"),
                (16, "CECWL    256K OK"),
            ] {
                assert_eq!(text_line(&machine, row).trim(), expected);
            }
        }
    }
}

fn exercise_firmware(model: Model) {
    let mut images = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/public/roms");
    if model == Model::CecIa {
        images.push("cec-ia");
    }
    let manifest = fs::read_to_string(images.join("manifest.json")).unwrap();
    let mut machine = boot(model, &images);
    if manifest.contains("\"local\"") {
        eprintln!("Local chips detected. Skipping the version 1.1 screen checks.");
        return;
    }
    exercise_basic(&mut machine, "VERSION 1.1");

    machine.key(0x68); // 中文 key, encoded by U26
    machine.run(1_000_000).unwrap();
    assert_eq!(machine.board.video.page, Page::Two);
    assert!(machine.board.video.hires && !machine.board.video.text);
    assert!(!machine.board.color_enabled());
    machine.type_bytes(b"10 REM ");
    machine.key(0x130); // F3
    machine.type_bytes(b"5448"); // 区位 54-48 (中)
    machine.run(1_000_000).unwrap();

    // Check the actual 16×16 glyph after "]10 REM " against hardware manual table 3.32.
    let width = model.frame_width();
    let scale = width / HGR_WIDTH;
    let mut pixels = vec![[0; 4]; width * HGR_HEIGHT];
    machine.render_monitor(Monitor::Color, &mut pixels);
    assert!(pixels.iter().all(|&[r, g, b, _]| r == g && g == b));
    let glyph: [u16; 16] = core::array::from_fn(|row| {
        let start = (153 + row) * width + 64 * scale;
        pixels[start..start + 16 * scale]
            .iter()
            .step_by(scale)
            .fold(0, |bits, p| (bits << 1) | u16::from(p[0] == 255))
    });
    assert_eq!(
        glyph,
        [
            0x0100, 0x0100, 0x0104, 0x7ffe, 0x4104, 0x4104, 0x4104, 0x4104, 0x7ffc, 0x4104, 0x0100,
            0x0100, 0x0100, 0x0100, 0x0100, 0x0100,
        ]
    );

    machine.key(0xe0); // F1
    machine.key(0x134); // Return
    machine.key(0xb8); // 西文
    machine.run(1_000_000).unwrap();
    assert!(machine.board.color_enabled());
    machine.type_bytes(b"LG\r");
    machine.run(2_000_000).unwrap();
    assert!(machine.board.video.text);
    assert_eq!(text_line(&machine, 8).trim(), "L O G O");
    assert!(text_line(&machine, 22).starts_with('?'));
}
