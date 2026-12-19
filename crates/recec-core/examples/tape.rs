//! Encode monitor payloads, or extract checksummed records from a capture.
use recec_core::cassette::Tape;
use std::{collections::BTreeMap, env, fs, io::Write, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [action, source, destination] = args.as_slice() else {
        return Err(
            "usage: tape encode payload.bin output.wav | tape decode input.wav|input.pulse directory".into(),
        );
    };
    let data = fs::read(source)?;
    let mut tape = Tape::default();
    match action.as_str() {
        "encode" => {
            if data.is_empty() || data.len() > 65536 {
                return Err("payload must be 1–65536 bytes".into());
            }
            tape.append(&data);
            fs::write(destination, tape.wav()?)?;
        }
        "decode" => {
            tape.load(&data)?;
            let dir = PathBuf::from(destination);
            let records = tape.records();
            if records.is_empty() {
                return Err("no valid records with correct XOR checksum".into());
            }
            fs::create_dir_all(&dir)?;
            let files: BTreeMap<_, _> = records
                .into_iter()
                .enumerate()
                .map(|(i, bytes)| (dir.join(format!("{i:04}.bin")), bytes))
                .collect();
            // A shorter or damaged take must never inherit records from an earlier one.
            for entry in fs::read_dir(&dir)? {
                let path = entry?.path();
                if !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("bin"))
                {
                    continue;
                }
                let Some(expected) = files.get(&path) else {
                    return Err(format!(
                        "unexpected record at {}, use a fresh directory",
                        path.display()
                    )
                    .into());
                };
                if fs::read(&path)? != *expected {
                    return Err(
                        format!("different capture already exists at {}", path.display()).into(),
                    );
                }
            }
            for (path, bytes) in files {
                if !path.exists() {
                    fs::File::create_new(&path)?.write_all(&bytes)?;
                }
                println!("{}  {} bytes", path.display(), bytes.len());
            }
        }
        _ => return Err("expected encode or decode".into()),
    }
    Ok(())
}
