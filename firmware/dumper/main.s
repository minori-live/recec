; Build probe only. JSR $2000 returns "CEC" in A, X, Y.
.setcpu "6502"
.segment "CODE"

    lda #'C'
    ldx #'E'
    ldy #'C'
    rts
