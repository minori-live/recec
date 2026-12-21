; CEC-I 1.21 / CEC-2000 3.0. The native BASIC line "10 CALL 2061"
; and its null link occupy $0801..$080C.
.setcpu "6502"

COUT    = $FDED
RDKEY   = $FD0C
READ    = $D156
LENGTH  = $D184 - READ
READER  = $0300
START   = $3C
LAST    = $3E

.segment "CODE"
        ldx #0
        jsr print
key:    jsr RDKEY
        cmp #$B1
        beq plus
        cmp #$B2
        beq games
        cmp #$9B
        bne key
        rts

; Use the firmware's Apple tape reader through CMP $2E. The original
; tail prints ERR and beeps, losing the result. Return with Z intact.
plus:   ldx #(play - menu)
        jsr print
        ldx #(LENGTH - 1)
copy:   lda READ,x
        sta READER,x
        dex
        bpl copy
        lda #$60                ; RTS
        sta READER + LENGTH

        lda #0
        sta START
        lda #$D0
        sta START+1
        lda #$FF
        sta LAST
        sta LAST+1
        jsr unlock
        jsr READER
        bne bad
        sta $C008               ; main zero page and language card
        bit $C080               ; read bank 2, write protect
        lda $E000
        cmp #$4C                ; expect a JMP at the Applesoft entry
        bne bad
        ldx #(boot - menu)
        jsr print
        jmp $E000               ; Applesoft cold start, skip slot scan
bad:    bit $C082
        ldx #(error - menu)
        jmp print

; Shadow the CEC firmware in language-card RAM. Redirect BASIC LOAD to
; the resident Applesoft routine and Monitor READ to the Apple reader.
games:  jsr unlock
        ldy #0
        sty START
        lda #$D0
        sta START+1
shadow: lda (START),y
        sta (START),y
        iny
        bne shadow
        inc START+1
        bne shadow
        lda #$06
        sta $D26D               ; STA $C006 keeps slot ROMs visible
        lda #$C9
        sta $D270
        lda #$D8
        sta $D271               ; JMP $D8C9
        lda #<READ
        sta $FEFE               ; JMP $D156
        bit $C080
        ldx #(ready - menu)
        jmp print

unlock: bit $C081               ; read ROM, enable writes to bank 2
        bit $C081
        rts

print:  lda menu,x
        beq done
        ora #$80
        jsr COUT
        inx
        bne print
done:   rts
menu:   .byte "1 APPLE II PLUS ROM",13,"2 APPLE II TAPES",13,0
play:   .byte "PLAY 12K ROM",13,0
boot:   .byte "STARTING APPLESOFT",13,0
error:  .byte "BAD ROM TAPE",13,0
ready:  .byte "APPLE TAPE READY. TYPE LOAD.",13,0
