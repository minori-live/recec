//! Record the assembled loader using CEC-I 1.21's native BASIC SAVE.
use recec_core::{Model, cec::Cec, rom::Roms};
use std::{error::Error, fs, path::Path};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
const ENTRY: usize = 0x080d;

fn boot(model: Model, folder: &str) -> Result<Cec, Box<dyn Error>> {
    let images = Path::new(ROOT).join("web/public/roms").join(folder);
    let chip = |name| fs::read(images.join(format!("{name}.bin")));
    let roms = Roms::new(
        &chip("u7")?,
        &chip("u35")?,
        &chip("u13")?,
        &chip("u26")?,
        &chip("u33")?,
        &chip("u34")?,
    )?;
    let mut m = Cec::with_model(model, roms);
    m.run(5_000_000)?;
    Ok(m)
}

fn main() -> Result<(), Box<dyn Error>> {
    let target = Path::new(ROOT).join("target");
    let code = fs::read(target.join("apple-tape.bin"))?;
    let mut m = boot(Model::CecI, "cec-i-121")?;
    m.type_bytes(format!("10 CALL {ENTRY}\r").as_bytes());
    m.run(1_000_000)?;

    // Place the machine code just past BASIC's null link on the recording
    // machine. Leave the last byte free for the start of the variable area.
    let ram = &mut m.board.ram;
    let end = ENTRY + code.len();
    ram[ENTRY..end].copy_from_slice(&code);
    ram[end] = 0;
    for offset in [0x69, 0xaf] {
        ram[offset..offset + 2].copy_from_slice(&(end as u16).to_le_bytes());
    }
    m.board.tape.record();
    m.type_bytes(b"SAVE \"APPLE\"\r");
    // Wait for SAVE to return to the keyboard loop before exporting.
    for _ in 0..400 {
        m.run(100_000)?;
        if !m.board.tape.pulses().is_empty() && (0xfd1b..=0xfd25).contains(&m.cpu.registers().pc) {
            m.board.tape.stop();
            fs::write(target.join("apple-tape.wav"), m.board.tape.wav()?)?;
            return Ok(());
        }
    }
    Err("CEC SAVE did not finish".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use recec_core::{
        cassette::Tape,
        mos6502::Bus,
        video::{Page, lores_address},
    };

    const MACHINES: [(Model, &str); 2] = [(Model::CecI, "cec-i-121"), (Model::Cec2000, "cec-2000")];

    fn play(m: &mut Cec, wav: &[u8]) {
        m.board.tape.load(wav).unwrap();
        m.board.tape.play();
        m.run(m.board.tape.duration() as u32 + 1_000_000).unwrap();
    }

    fn start(model: Model, folder: &str, option: u8) -> Cec {
        let mut m = boot(model, folder).unwrap();
        m.type_bytes(b"LOAD\r");
        m.run(1_000_000).unwrap();
        play(
            &mut m,
            &fs::read(Path::new(ROOT).join("target/apple-tape.wav")).unwrap(),
        );
        m.type_bytes(b"RUN\r");
        m.run(1_000_000).unwrap();
        m.type_bytes(&[option]);
        m.run(1_000_000).unwrap();
        m
    }

    #[test]
    #[ignore = "requires mise run apple-tape"]
    fn boot_upper_ram_only_after_a_valid_checksum() {
        // A synthetic image with JMP $E000 and a no-op COUT.
        let mut image = vec![0xea; 0x3000];
        image[0x1000..0x1003].copy_from_slice(&[0x4c, 0x00, 0xe0]);
        image[0xfded - 0xd000] = 0x60;
        let mut valid = Tape::default();
        valid.append(&image);
        let mut bad = Tape::default();
        let mut wrong = image.clone();
        wrong.push(image.iter().fold(0xff, |a, b| a ^ b) ^ 1);
        bad.append(&wrong);

        for (model, folder) in MACHINES {
            let mut m = start(model, folder, b'1');
            play(&mut m, &bad.wav().unwrap());
            assert_eq!(m.board.read(0xd000), m.board.roms.u7[0x5000]);
            m.type_bytes(b"RUN\r1");
            m.run(1_000_000).unwrap();
            play(&mut m, &valid.wav().unwrap());
            assert_eq!(m.cpu.registers().pc, 0xe000);
            assert_eq!(&m.board.ram[0xd000..], image);
            m.reset(false, false);
            assert_eq!(m.board.read(0xd000), m.board.roms.u7[0x5000]);
        }
    }

    #[test]
    #[ignore = "requires mise run apple-tape"]
    fn basic_load_accepts_apple_autorun() {
        // Tokenized 10 PRINT 123 with the Apple II Game Server flag.
        let mut tape = Tape::default();
        tape.append(&[10, 0, 0xd5]);
        tape.append(&[0x0a, 0x08, 10, 0, 0xba, b'1', b'2', b'3', 0, 0, 0]);
        for (model, folder) in MACHINES {
            let mut m = start(model, folder, b'2');
            m.type_bytes(b"LOAD\r");
            m.run(1_000_000).unwrap();
            play(&mut m, &tape.wav().unwrap());
            let line = usize::from(lores_address(Page::One, 0, 21 * 2));
            assert_eq!(&m.board.ram[line..line + 3], &[0xb1, 0xb2, 0xb3]);
        }
    }
}
