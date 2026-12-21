# recec

[Open the emulator](https://minori-live.github.io/recec/)

A browser emulator for the CEC-I, CEC-IA and CEC-2000 educational computers.
The Rust core compiles to WebAssembly and emulates the NMOS 6502, PAL video,
speaker, cassette deck and floppy drives. The interface is in Chinese.

## Quick start

Install [mise](https://mise.jdx.dev/), review [mise.toml](mise.toml) and run
these commands from the repository root.

```sh
mise trust
mise install
mise run dev
```

Open the URL printed by Vite. The default CEC-I boots into BASIC. At the `]`
prompt, enter `PRINT 6*7` and press Enter. You should see `42`.

- Enter `LG` for LOGO on the CEC-I or `CALL -151` for the Monitor.
- Press Page Up for Chinese input and Page Down to switch back.
- For dot-matrix printing, connect the printer in slot 1, press Page Up and
  enter `POKE 1659,1:PRINT "CEC-I":POKE 1659,0`. Use `PR#1` for plain text
  in Western mode and `PR#0` to restore the display.
- Mount a boot disk in D1 and enter `PR#6` to start it.
- For [Apple II Game Server](https://asciiexpress.net/gameserver/) tapes, use
  CEC-I 1.1 or CEC-IA. At the `]` prompt, mount a `]` WAV and click **Apple II LOAD**
  to rewind, enter `CALL 55497` and play. Use ordinary `LOAD` for CEC recordings.
  For a `*` WAV, enter `CALL -151`, then `800.A00R 800G` and press Play.
- On CEC-I 1.21 and CEC-2000 3.0, use the [bootstrap tape](firmware/apple-tape/)
  to read Apple II tapes or start a 12 KiB Apple II Plus ROM in RAM.
- Choose a speed from 0.25× to 4× or select the last option for unlimited speed.

Each model and firmware version keeps its own session while you switch.
**Export recordings and modified disks before reloading the page.**

## Firmware

[Bundled ROMs](web/public/roms/) cover CEC-I 1.1 and 1.21, CEC-IA and
CEC-2000 3.0. The CEC-IA profile uses the [CEC-I 1.1 images](https://github.com/wixette/cec-i-simulator/tree/8d63c13924b30e307b59e1e35c58ce07713b361e/roms).
Each manifest lists the source and SHA-256 hashes.

See the [CEC-I chip reference](docs/cec-i-chips.md) (Chinese) and
[ROM capture guide](firmware/dumper/README.md).

## Development

After editing Rust, run `mise run bindings` and reload. Vue and CSS changes
appear automatically.

| Command | Purpose |
| --- | --- |
| `mise run check` | Check Rust formatting and run Clippy. |
| `mise run test` | Run workspace tests. |
| `mise run test-rom` | Boot installed firmware and test peripherals. |
| `mise run test-web` | Run the browser suite in Chromium. |
| `mise run verify` | Run the native probe and [Klaus test](https://github.com/Klaus2m5/6502_65C02_functional_tests/blob/7954e2dbb49c469ea286070bf46cdd71aeb29e4b/bin_files/6502_functional_test.bin) from `target/6502_functional_test.bin`. |
| `mise run vectors` | Check all 256 opcodes using [6502/v1](https://github.com/SingleStepTests/65x02/tree/2f6980a2d95757486c7bee24355c360e40e2a224/6502/v1) JSON files in `target/vectors/`. |
| `mise run build` | Build the static site in `web/dist/`. |

Before the first browser test, run `mise run web-deps` followed by
`pnpm --dir web exec playwright install --only-shell chromium`.

## Deployment

[GitHub Actions](.github/workflows/pages.yml) tests pull requests and deploys
successful builds of `main` to GitHub Pages. To host elsewhere, run
`mise run build` and serve the contents of `web/dist/` over HTTP or HTTPS.
All assets use relative paths (`./`), so any subdirectory works.

### Bilibili Toy

Run `mise run build-toy` and zip the contents of `web/dist-toy/` with
`index.html` at the archive root. Only this build loads the Toy SDK.
To test a package, extract it and run `node web/tests/toy.mjs <directory>`
from the repository root with Playwright Chromium installed.

## License

The [MIT License](LICENSE) covers the emulator code. The bundled third-party
ROMs are excluded.
