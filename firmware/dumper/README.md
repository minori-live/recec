# CEC-I ROM capture

[The capture program](capture.s) copies ROM banks into RAM and uses the CEC-I
1.1 Monitor to write them to cassette. Testing so far covers only the emulator.

## Record

1. Run `mise run capture` from the repository root to build `target/capture.bin`
   and `target/capture.wav`. You need a C compiler. On Windows, install the
   Visual Studio x86 C++ tools and Windows SDK.
2. Disconnect expansion cards, including printers. A card can replace part of
   block `0C` even when the checksum passes. Start with a fresh BASIC session.
   The program uses `$2000–$21FF`, `$2FF0–$3FFF` and `$3C–$3F`.
3. Enter `CALL -151` at the BASIC prompt, then `2000.21FFR` at the Monitor
   prompt (`*`). Play `target/capture.wav` when prompted. Retry on `ERR`.
4. When `*` returns, eject the loader tape. Start a blank recording and enter
   `2000G` to capture block `00`. Stop when `*` returns, about 45 seconds at 1×.
   Save and decode this recording before proceeding.
5. Enter a range below, start a new recording and run `2000G` again.
   Press Esc to stop after the current block. Enter `2005` to see its number.

| Monitor command | Blocks to capture |
| --- | --- |
| `2003:00 07` | U7 |
| `2003:08 0F` | U35 |
| `2003:10 4F` | U33 and U34 font banks |
| `2003:00 4F` | All 80 blocks, about an hour at 1× |

## Decode the recording

Keep the original WAV or `.pulse` files. Use a fresh directory for each take.

```sh
cargo run --locked --release -p recec-core --example tape -- decode take.wav target/take
```

The decoder saves records that pass the Monitor's XOR checksum as `0000.bin`,
`0001.bin` and so on, in playback order. The block number is at offset 4 in
each 16-byte `CEC1` header. The decoder leaves the capture program's CRC-16
unchecked.

A full capture reads **327,168 bytes**. U13 and U26 are inaccessible, and I/O
hides offsets `$4000–$40FF` on U7 and U35. Blocks `04` and `0C` each contain
3,840 bytes of data. All other blocks contain 4,096 bytes.

`mise run test-capture` checks the 80-record WAV round trip in the emulator.
Chip image reconstruction is outside the scope of this test.
