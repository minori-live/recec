; CEC-I 1.1, western Monitor. Load $2000..$21FF and run 2000G.
; Edit the inclusive block range at $2003..$2004 (default 00..00).
; Keep stack and code in low RAM. No calls into ROM while banking.
.setcpu "6502"

COUT    = $FDED
PRBYTE  = $FDDA
WRITE   = $FECD
ERROR   = $FF2D
A1      = $3C
A2      = $3E
HEADER  = $2FF0
ID      = HEADER + 4
CHIP    = HEADER + 5
CONTROL = HEADER + 6
SOURCE  = HEADER + 7
PAGES   = HEADER + 8
CRCLO   = HEADER + 14
CRCHI   = HEADER + 15
BUFFER  = $3000

.segment "CODE"
        jmp start
first:  .byte 0
last:   .byte 0
current:.byte 0

start:  php
        sei
        cld
        lda last
        cmp #$50
        bcs invalid
        cmp first
        bcs ready
invalid:plp
        jmp ERROR

ready:  lda first
        sta current
        ; Preserve which ROM supplies the Cx pages after the copy.
        ldx #$06
        bit $C015
        bpl :+
        inx
:       stx restore_cx+1
        ldx #$0A
        bit $C017
        bpl :+
        inx
:       stx restore_c3+1
        bit $C010
block:  lda current
        jsr PRBYTE
        lda #$A0
        jsr COUT
        jsr capture
        jsr checksum
        ; A1/A2 are the Monitor's inclusive source range.
        lda #<HEADER
        sta A1
        lda #>HEADER
        sta A1+1
        lda #$FF
        sta A2
        lda store+2
        sec
        sbc #1
        sta A2+1
        ldx #0
        sec
        jsr WRITE
        lda $C000
        cmp #$9B                  ; ESC is safe between records
        beq done
        lda current
        cmp last
        beq done
        inc current
        jmp block
done:   bit $C010
        plp
        rts

template: .byte "CEC1", 0, 0, $10, 0, 16, 0, 0, 0, 0, 0
capture:
        ldy #13
:       lda template,y
        sta HEADER,y
        dey
        bpl :-
        lda #>BUFFER
        sta store+2
        lda current
        sta ID
        cmp #$10
        bcc system
        ; Four consecutive 4 KiB windows per font bank.
        sbc #$10
        lsr a
        lsr a
        ora #$10
        sta CONTROL
        lda current
        and #3
        ora #4
        bne page
system: cmp #8
        bcs u35
        lda #$30
        sta CONTROL
        lda #7
        bne chip
u35:    lda #35
chip:   sta CHIP
        lda current
        and #7
        ora #8
page:   asl a
        asl a
        asl a
        asl a
        cmp #$C0
        bne select
        ; $C000..$C0FF is I/O even with INTCXROM. Never read it.
        dec PAGES
        lda #$C1
select: sta SOURCE
        sta read+2
        lda CONTROL
        sta $C0B0
        lda SOURCE
        cmp #$C0
        bcs upper
        sta $C003                  ; RAMRD maps the auxiliary ROM windows
        bne copy
upper:  lda CHIP
        cmp #7
        bne chinese
        sta $C007                  ; internal Cx ROM
        bit $C082                  ; system ROM at $D000..$FFFF
        jmp copy
chinese:sta $C006
        sta $C00B
        sta $C009                  ; ALTZP + LC read-RAM selects upper U35
        bit $C080
copy:   ldy #0
        ldx PAGES
read:   lda $8000,y
store:  sta BUFFER,y
        iny
        bne read
        inc read+2
        inc store+2
        dex
        bne read
        sta $C002
        sta $C008
        bit $C082
restore_cx: sta $C006
restore_c3: sta $C00A
        lda #$10
        sta $C0B0                  ; western default, write-only latch
        rts

; CRC-16/CCITT-FALSE over header[0..14) then payload. The Monitor
; appends its own XOR check byte to the entire transmitted record.
checksum:
        lda #$FF
        sta CRCLO
        sta CRCHI
        ldy #0
:       lda HEADER,y
        jsr add_byte
        iny
        cpy #14
        bne :-
        ldy #0
        lda #>BUFFER
        sta data+2
data:   lda BUFFER,y
        jsr add_byte
        iny
        bne data
        inc data+2
        lda data+2
        cmp store+2
        bne data
        rts
add_byte:
        eor CRCHI
        sta CRCHI
        ldx #8
:       asl CRCLO
        rol CRCHI
        bcc :+
        lda CRCLO
        eor #$21
        sta CRCLO
        lda CRCHI
        eor #$10
        sta CRCHI
:       dex
        bne :--
        rts
