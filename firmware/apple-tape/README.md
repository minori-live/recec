# Apple II bootstrap tape

Run `mise run apple-tape` from the repository root. This assembles the
[6502 loader](loader.s) and records `target/apple-tape.wav` with CEC-I 1.21
BASIC's own `SAVE`.

1. Start **CEC-I 1.21** or **CEC-2000 3.0** at a fresh `]` prompt.
2. Mount `apple-tape.wav` in the cassette deck, enter `LOAD` and press Play.
3. Wait for `]` after `BLK 02`, enter `RUN`, then click the screen and press
   **1** or **2**. Esc exits.

**1 · Apple II Plus ROM** — At `PLAY 12K ROM`, mount your own 12,288-byte
Apple II Plus system image as a `.bin` in the cassette deck and press Play.
The loader checks the tape checksum, maps RAM over `$D000–$FFFF` and starts
Applesoft at `$E000`. On `BAD ROM TAPE`, enter `RUN` to retry.
To make a second WAV instead, run this command.

```sh
cargo run --locked --release -p recec-core --example tape -- encode Apple2_Plus.rom target/Apple2_Plus.wav
```

**2 · Apple II tapes** — This copies the CEC firmware into upper RAM and
redirects BASIC `LOAD` and Monitor `READ` to its built-in Apple tape routines.
No Apple ROM is required.

After either choice, mount an [Apple II Game Server](https://asciiexpress.net/gameserver/)
`]` WAV, enter `LOAD` and press Play. For a `*` WAV, enter `CALL -151`, then
`800.A00R 800G` and press Play.

Reset restores the CEC firmware. Both modes use language-card RAM, so software
that switches it out can expose the original ROM. Testing covers the emulator
only. Run `mise run test-apple-tape` to check both modes with synthetic tapes.
