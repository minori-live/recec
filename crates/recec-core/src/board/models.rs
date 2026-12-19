use super::*;
use crate::{cec::Cec, screen::Monitor, video::HGR_HEIGHT};

#[test]
fn same_latch_but_only_boards_with_auxiliary_ram_have_wide_scanout() {
    for model in [Model::CecI, Model::CecIa, Model::Cec2000] {
        let mut machine = Cec::with_model(model, Roms::blank());
        let b = &mut machine.board;
        // The ordinary HGR shifter uses the active-low U13 lookup table.
        b.roms.u13[0x800..].fill(0xff);
        b.roms.u13[0x800 | (2 << 3)] = !2;
        let wide = model != Model::CecI;
        assert_eq!(b.model(), model);
        assert_eq!(b.disk.drive_count(), if wide { 2 } else { 1 });
        assert_eq!(
            b.set_ia_memory(IaMemory::CecFirmware),
            model == Model::CecIa
        );
        b.write(0xc00d, 0);
        assert_eq!(b.read(0xc01f), 0x80);
        assert_eq!(b.columns80(), wide);
        assert!(!b.double_graphics());
        b.read(0xc05e);
        assert_eq!(b.double_graphics(), wide);
        b.read(0xc050);
        b.read(0xc057);
        b.write(0xc001, 0);
        b.write(0x2000, 0x01);
        b.read(0xc055);
        b.write(0x2000, 0x02);
        b.read(0xc054);
        assert_eq!(b.read(0x2000), if wide { 1 } else { 2 });
        for _ in 0..CYCLES_PER_FRAME {
            b.read(0x0000);
        }
        let mut frame = vec![0; HGR_HEIGHT * model.frame_width()];
        machine.render(&mut frame);
        let mut rgba = vec![[0; 4]; frame.len()];
        machine.render_monitor(Monitor::Color, &mut rgba);
        let lit = if wide { &[1, 7][..] } else { &[1][..] };
        for x in 0..14 {
            assert_eq!(frame[x] != 0, lit.contains(&x));
            assert_eq!(rgba[x][0] != 0, lit.contains(&x));
        }
        machine.board.read(0xc05f);
        assert!(!machine.board.double_graphics());
        assert_eq!(machine.board.columns80(), wide);
    }
}

#[test]
fn cec2000_only_blanks_visible_aux_text_on_power_up() {
    let mut b = Board::with_model(Model::Cec2000, Roms::blank());
    b.write(0xc001, 0); // 80STORE
    b.read(0xc055); // select AUX
    for address in 0x400..0x800 {
        let visible = address % 128 < 120;
        assert_eq!(b.read(address), if visible { 0xa0 } else { 0 });
    }

    b.write(0x400, 0); // intentional inverse @
    b.write(0x401, 0xc1);
    b.write(0xc00d, 0);
    b.write(0xc00c, 0);
    b.reset();
    b.write(0xc001, 0);
    b.read(0xc055);
    b.write(0xc00d, 0);
    assert_eq!([b.read(0x400), b.read(0x401)], [0, 0xc1]);

    b.power_cycle();
    assert_eq!(b.read(0x400), 0); // MAIN
    b.write(0xc001, 0);
    b.read(0xc055);
    assert_eq!([b.read(0x400), b.read(0x401)], [0xa0; 2]);
}

#[test]
fn cec2000_selects_auxiliary_ram_and_restores_rom_windows() {
    let mut b = Board::with_model(Model::Cec2000, Roms::blank());
    b.roms.u35[0x3fff] = 0x55;
    b.write(0xc003, 0); // RAMRD
    b.write(0xc005, 0); // RAMWRT
    assert_eq!(b.read(0xbfff), 0x55);

    b.write(0xc071, 0);
    b.write(0xbfff, 42);
    b.read(0xc071);
    b.write(0xc070, 0xff);
    assert_eq!(b.read(0xbfff), 42);
    assert_eq!(b.ram[0xbfff], 0);
    for bank in [1, 0x80, 0xff] {
        b.write(0xc071, bank);
        assert_eq!(b.read(0xbfff), 0x55);
        b.write(0xc071, 0);
        assert_eq!(b.read(0xbfff), 42);
    }
    b.reset();
    b.write(0xc003, 0);
    assert_eq!(b.read(0xbfff), 0x55);
    b.write(0xc071, 0);
    assert_eq!(b.read(0xbfff), 42);
    b.power_cycle();
    b.write(0xc003, 0);
    b.write(0xc071, 0);
    assert_eq!(b.read(0xbfff), 0);
}

#[test]
fn store80_limits_auxiliary_selection_to_screen_windows() {
    let mut b = Board::with_model(Model::CecIa, Roms::blank());
    b.write(0xc071, 0);
    assert_eq!(b.ia_memory(), Some(IaMemory::CecFirmware));
    b.write(0xc001, 0);
    b.read(0xc055);
    assert_eq!(b.video.page, Page::One);
    for a in [0x03ff, 0x0400, 0x07ff, 0x0800, 0x2000] {
        b.write(a, 1);
    }
    b.read(0xc057);
    assert_eq!(b.read(0x2000), 0);
    for a in [0x1fff, 0x2000, 0x3fff, 0x4000] {
        b.write(a, 2);
    }
    b.read(0xc054);
    for (a, expected) in [
        (0x03ff, 1),
        (0x0400, 0),
        (0x07ff, 0),
        (0x0800, 1),
        (0x1fff, 2),
        (0x2000, 1),
        (0x3fff, 0),
        (0x4000, 2),
    ] {
        assert_eq!(b.read(a), expected);
    }
    b.read(0xc055);
    b.write(0xc000, 0);
    assert_eq!(b.video.page, Page::Two);
    assert_eq!(b.read(0x0400), 0);
}

#[test]
fn iie_experiment_separates_reads_writes_stack_and_upper_banks() {
    let mut b = Board::with_model(Model::CecIa, Roms::blank());
    b.set_ia_memory(IaMemory::AppleIIe);
    b.write(0xc071, 0x80);
    b.write(0xc005, 0);
    for addr in [0x0200, 0x0400, 0x2000, 0x4000, 0x8000, 0xbfff] {
        b.write(addr, 42);
        assert_eq!(b.read(addr), 0);
    }
    b.write(0xc004, 0);
    b.write(0xc003, 0);
    for addr in [0x0200, 0x0400, 0x2000, 0x4000, 0x8000, 0xbfff] {
        b.write(addr, 17);
        assert_eq!(b.read(addr), 42);
    }
    b.write(0xc001, 0);
    b.read(0xc057);
    assert_eq!(b.read(0x0400), 17);
    assert_eq!(b.read(0x2000), 17);
    b.read(0xc055);
    b.write(0x0400, 43);
    b.write(0xc002, 0);
    assert_eq!(b.read(0x0400), 43);
    assert_eq!(b.read(0x4000), 17);
    b.write(0xc009, 0);
    b.write(0x0000, 9);
    b.write(0x01ff, 8);
    b.write(0xd000, 7);
    b.write(0xffff, 6);
    b.read(0xc08b);
    b.read(0xc08b);
    b.write(0xd000, 5);
    b.write(0xc008, 0);
    for a in [0x0000, 0x01ff, 0xd000, 0xffff] {
        assert_eq!(b.read(a), 0);
    }
    b.write(0xc009, 0);
    assert_eq!(b.read(0x0000), 9);
    assert_eq!(b.read(0x01ff), 8);
    assert_eq!(b.read(0xd000), 5);
    b.read(0xc080);
    assert_eq!(b.read(0xd000), 7);
    assert_eq!(b.read(0xffff), 6);

    b.reset();
    assert!(!b.columns80());
    assert_eq!(b.read(0x0400), 17);
    b.write(0xc003, 0);
    assert_eq!(b.read(0x0400), 43);
    b.power_cycle();
    assert_eq!(b.ia_memory(), Some(IaMemory::AppleIIe));
    assert_eq!(b.read(0x0400), 0);
    b.write(0xc003, 0);
    assert_eq!(b.read(0x0400), 0);
}
