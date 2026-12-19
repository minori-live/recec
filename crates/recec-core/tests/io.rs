//! Board-level I/O checks without external firmware.
use recec_core::{
    board::{Board, CPU_HZ, CYCLES_PER_FRAME},
    cassette::Transport,
    cec::Cec,
    mos6502::Bus,
    rom::Roms,
    sound::SAMPLE_RATE,
};

fn machine() -> Cec {
    static ZERO: [u8; 131072] = [0; 131072];
    Cec::new(
        Roms::new(
            &ZERO[..32768],
            &ZERO[..32768],
            &ZERO[..4096],
            &ZERO[..2048],
            &ZERO,
            &ZERO,
        )
        .unwrap(),
    )
}

fn idle_until(board: &mut Board, cycle: u64) {
    while board.cycles() < cycle {
        board.read(0);
    }
}

#[test]
fn keyboard_strobe_and_any_key_down_are_independent() {
    let mut m = machine();
    m.board.roms.u26[0x2f8] = b'a';
    m.key_down(0x2f8);
    m.key_down(0x2f8); // Ignore the host's repeat event.
    m.step().unwrap();
    assert_eq!(m.board.read(0xc000), 0xe1);
    assert_eq!(m.board.read(0xc010), 0xe1);
    assert_eq!(m.board.read(0xc000), b'a');

    let frame = CYCLES_PER_FRAME as u32;
    m.run(2 * frame).unwrap();
    assert!(m.board.key_ready());
    m.run(23 * frame).unwrap();
    assert_eq!(m.board.read(0xc000), 0xe1);
    m.key_up(0xf9); // Same position, different CAPS and SHIFT state.
    assert_eq!(m.board.read(0xc010), b'a');
    m.run(6 * frame).unwrap();
    assert!(m.board.key_ready());
}

#[test]
fn resets_keep_external_media_but_only_power_cycling_clears_ram() {
    let mut m = machine();
    let disk = vec![0x55; 35 * 4096];
    m.board.disk.mount(0, "dsk", &disk, true).unwrap();
    m.board.tape.append(b"CEC");
    m.board.tape.play();
    m.board.write(0x2000, 0xa5);
    m.key_down(0x10);
    m.reset(false, false);
    assert_eq!(m.board.ram[0x2000], 0xa5);
    assert!(!m.board.key_held);
    assert_eq!(m.board.tape.transport(), Transport::Playing);
    assert_eq!(m.step().unwrap(), 7);
    assert!(m.board.key_ready());
    m.reset(true, false);
    assert_eq!(m.board.cycles(), 0);
    assert_eq!(m.board.ram[0x2000], 0);
    assert_eq!(m.board.tape.transport(), Transport::Stopped);
    assert_eq!(m.board.tape.records(), [b"CEC"]);
    assert_eq!(m.board.disk.export(0).unwrap(), disk);
}

#[test]
fn ne558_retriggers_only_expired_channels() {
    let b = &mut machine().board;
    b.paddles = [0, 255, 128, 0];
    b.read(0xc070);
    // At 1.023 MHz the 100 Ω end lasts just over two clocks.
    assert_ne!(b.read(0xc064) & 0x80, 0);
    assert_ne!(b.read(0xc06c) & 0x80, 0);
    assert_eq!(b.read(0xc064) & 0x80, 0);
    idle_until(b, 2000);
    assert_eq!(b.read(0xc066) & 0x80, 0);
    b.write(0xc07f, 0);
    assert_ne!(b.read(0xc06e) & 0x80, 0);
    idle_until(b, 3300);
    assert_ne!(b.read(0xc065) & 0x80, 0);
    // The 150 kΩ input was still high at the second trigger.
    idle_until(b, 3400);
    assert_eq!(b.read(0xc06d) & 0x80, 0);
    assert_ne!(b.read(0xc066) & 0x80, 0);
}

#[test]
fn buttons_drive_only_d7_over_scanned_video_bytes() {
    let b = &mut machine().board;
    b.buttons = 0b101;
    b.ram[0x400..0x404].copy_from_slice(&[0x81, 0x12, 0xa3, 0x34]);
    idle_until(b, 24);
    assert_eq!(b.read(0xc0b0), 0x81);
    assert_eq!(b.read(0xc061), 0x92);
    assert_eq!(b.read(0xc06a), 0x23);
    assert_eq!(b.read(0xc063), 0xb4);
}

#[test]
fn page_switch_does_not_change_the_byte_already_fetched() {
    let b = &mut machine().board;
    b.ram[0x400] = 0x25;
    b.ram[0x800..0x802].copy_from_slice(&[0x71, 0x72]);
    idle_until(b, 24);
    assert_eq!(b.read(0xc055), 0x25);
    assert_eq!(b.read(0xc0b0), 0x72);
}

#[test]
fn speaker_integrates_read_and_write_edges_at_the_sample_rate() {
    let b = &mut machine().board;
    b.speaker.enable(true);
    b.read(0xc030);
    idle_until(b, u64::from(CPU_HZ / 200));
    b.write(0xc03f, 0);
    idle_until(b, u64::from(CPU_HZ / 100));
    let pcm = b.speaker.drain();
    assert_eq!(b.speaker.edges(), 2);
    assert_eq!(pcm.len(), SAMPLE_RATE as usize / 100);
    assert!(pcm[5] > 0.5 && pcm[pcm.len() / 2 + 5] < -0.5);
    assert!(b.speaker.drain().is_empty());
}
