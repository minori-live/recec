use recec_core::{
    cassette::Tape,
    cec::Cec,
    rom::Roms,
    video::{Page, lores_address},
};
use std::{fs, path::Path};

fn boot() -> Cec {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/public/roms");
    let chip = |name: &str| fs::read(dir.join(format!("{name}.bin"))).unwrap();
    let mut m = Cec::new(
        Roms::new(
            &chip("u7"),
            &chip("u35"),
            &chip("u13"),
            &chip("u26"),
            &chip("u33"),
            &chip("u34"),
        )
        .unwrap(),
    );
    m.board.speaker.enable(true);
    m.run(4_000_000).unwrap();
    m
}

fn text(m: &Cec) -> String {
    let mut screen = String::new();
    for y in 0..24 {
        let i = usize::from(lores_address(Page::One, 0, y * 2));
        screen.extend(m.board.ram[i..i + 40].iter().map(|b| char::from(b & 127)));
        screen.push('\n');
    }
    screen
}

#[test]
#[ignore = "requires CEC-I ROMs"]
fn basic_save_load_two_records() {
    let mut m = boot();
    m.type_bytes(b"10 PRINT 123*456\r");
    m.run(1_000_000).unwrap();
    m.board.tape.record();
    m.type_bytes(b"SAVE\r");
    m.run(55_000_000).unwrap();
    m.board.tape.stop();
    let wav = m.board.tape.wav().unwrap();
    m.board.tape.load(&wav).unwrap();
    let records = m.board.tape.records();
    assert_eq!(records.len(), 2, "{records:?} {}", text(&m));
    m.type_bytes(b"NEW\rLOAD\r");
    m.run(1_000_000).unwrap();
    m.board.tape.play();
    m.run(55_000_000).unwrap();
    m.type_bytes(b"RUN\r");
    m.run(1_000_000).unwrap();
    assert!(text(&m).contains("56088"), "{}", text(&m));
}

#[test]
#[ignore = "requires CEC-I ROMs"]
fn monitor_tape_wav_round_trip() {
    let mut m = boot();
    assert!(m.board.speaker.edges() > 0);
    m.type_bytes(b"CALL -151\r");
    m.run(1_000_000).unwrap();
    let original: Vec<u8> = (0..=255).collect();
    m.board.ram[0x2000..0x2100].copy_from_slice(&original);
    m.board.tape.record();
    m.type_bytes(b"2000.20FFW\r");
    m.run(26_000_000).unwrap();
    m.board.tape.stop();
    let recorded = &m.board.tape;
    assert!(recorded.pulses().len() > 10_000, "{}", text(&m));
    assert_eq!(
        recorded.records().as_slice(),
        std::slice::from_ref(&original)
    );
    let wav = recorded.wav().unwrap();
    m.board.tape.load(&wav).unwrap();
    assert_eq!(
        m.board.tape.records().as_slice(),
        std::slice::from_ref(&original)
    );
    for synthetic in [false, true] {
        if synthetic {
            m.board.tape = Tape::default();
            m.board.tape.append(&original);
        }
        m.board.ram[0x2000..0x2100].fill(0);
        m.type_bytes(b"2000.20FFR\r");
        m.run(500_000).unwrap();
        m.board.tape.play();
        m.run(26_000_000).unwrap();
        assert_eq!(m.board.ram[0x2000..0x2100], original, "{}", text(&m));
        assert!(!text(&m).contains("ERR"), "{}", text(&m));
    }
}
