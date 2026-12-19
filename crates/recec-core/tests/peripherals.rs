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
fn fast_tape_tones_keep_their_half_wave_timing() {
    // c2t HIFI uses 12 kHz for zero. The CD pilot is deliberately
    // slightly off an integral number of samples per period.
    for (rate, hz, clocks) in [(48000u32, 12000, 42..=43), (44100, 5512, 91..=94)] {
        let samples = rate / 4;
        let mut wav = Vec::from(*b"RIFF");
        wav.extend((36 + 2 * samples).to_le_bytes());
        wav.extend(*b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(rate.to_le_bytes());
        wav.extend((2 * rate).to_le_bytes());
        wav.extend(*b"\x02\0\x10\0data");
        wav.extend((2 * samples).to_le_bytes());
        for i in 0..samples {
            let phase =
                (f64::from(i) + 0.5) * std::f64::consts::TAU * f64::from(hz) / f64::from(rate);
            wav.extend(((phase.sin() * 24000.0) as i16).to_le_bytes());
        }
        let mut tape = Tape::default();
        tape.load(&wav).unwrap();
        assert_eq!(tape.pulses().len(), hz as usize / 2 - 1);
        // The first sample is between edges.
        assert!(tape.pulses()[1..].iter().all(|n| clocks.contains(n)));
    }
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
    assert!(!m.board.tape.applesoft_autorun());
    m.type_bytes(b"NEW\rLOAD\r");
    m.run(1_000_000).unwrap();
    m.board.tape.play();
    m.run(55_000_000).unwrap();
    m.type_bytes(b"RUN\r");
    m.run(1_000_000).unwrap();
    assert!(text(&m).contains("56088"), "{}", text(&m));
}

#[test]
#[ignore = "requires CEC-I 1.1 ROMs"]
fn applesoft_load_runs_a_d5_tape_from_basic() {
    let mut m = boot();
    // Tokenized 10 PRINT 123 at $0801, ending with a null link.
    let program = [0x0a, 0x08, 10, 0, 0xba, b'1', b'2', b'3', 0, 0, 0];
    let mut tape = Tape::default();
    tape.append(&[program.len() as u8 - 1, 0, 0xd5]);
    tape.append(&program);
    m.board.tape.load(&tape.wav().unwrap()).unwrap();
    assert!(m.board.tape.applesoft_autorun());
    m.type_bytes(b"CALL 55497\r");
    m.board.tape.play();
    m.run(48_000_000).unwrap();
    assert!(text(&m).lines().any(|s| s.trim() == "123"), "{}", text(&m));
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
