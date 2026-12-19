# recec

A browser emulator for the CEC-I, CEC-IA and CEC-2000 educational computers.
The Rust core compiles to WebAssembly and emulates the NMOS 6502, PAL video,
speaker, cassette deck and floppy drives. The interface is in Chinese.

## Quick start

Install [mise](https://mise.jdx.dev/), add the [firmware](#firmware) and review
[mise.toml](mise.toml). Run these commands from the repository root.

```sh
mise trust
mise install
mise run dev
```

Open the URL printed by Vite. The default CEC-I boots into BASIC. At the `]`
prompt, enter `PRINT 6*7` and press Enter. You should see `42`.

- Enter `LG` for LOGO on the CEC-I or `CALL -151` for the Monitor.
- Press Page Up for Chinese input and Page Down to switch back.
- Mount a boot disk in D1 and enter `PR#6` to start it.
- Choose a speed from 0.25× to 4× or select the last option for unlimited speed.

Each model and firmware version keeps its own session while you switch.
**Export recordings and modified disks before reloading the page.**

## Firmware

Use an existing `web/public/roms/` directory or supply the six CEC-I 1.1
[ROM images](https://github.com/wixette/cec-i-simulator/tree/8d63c13924b30e307b59e1e35c58ce07713b361e/roms)
there as `u7.bin`, `u35.bin`, `u13.bin`, `u26.bin`, `u33.bin` and `u34.bin`.
For a fresh installation, set `available.json` to `["cec-i"]` and add this
`manifest.json` alongside the images.

```json
{
  "model": "CEC-I", "layout": "CEC-I", "version": "1.1",
  "chips": {
    "u7": {"origin":"reference"}, "u35": {"origin":"reference"},
    "u13": {"origin":"reference"}, "u26": {"origin":"reference"},
    "u33": {"origin":"reference"}, "u34": {"origin":"reference"}
  }
}
```

For each additional profile, add its ID to `available.json` and put its images
and manifest in a subdirectory named after the ID. Set `model` and `version`
as shown below, using strings. Keep the `CEC-I` layout and filenames.

| ID | Model | Version |
| --- | --- | --- |
| `cec-i-121` | CEC-I | 1.21 |
| `cec-ia` | CEC-IA | 1.1 (borrowed CEC-I images) |
| `cec-2000` | CEC-2000 | 3.0 |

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

Both `test-rom` and `test-web` require the CEC-I 1.1 and CEC-IA profiles.
Before the first browser test, run `mise run web-deps` followed by
`pnpm --dir web exec playwright install --only-shell chromium`.

## License

The emulator is released under the [MIT License](LICENSE). Third-party ROMs
are excluded. The build copies installed ROMs into `web/dist/roms/`, so check
redistribution permissions before publishing the site.
