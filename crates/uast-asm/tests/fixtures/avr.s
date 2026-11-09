	.text
.set __tmp_reg__, 0
.set __zero_reg__, 1
.set __SREG__, 63
.set __SP_H__, 62
.set __SP_L__, 61
	.file	"t.c"
	.globl	f                               ; -- Begin function f
	.p2align	1
	.type	f,@function
f:                                      ; @f
; %bb.0:
	push	r8
	push	r9
	push	r10
	push	r11
	push	r12
	push	r13
	push	r14
	push	r15
	push	r16
	push	r17
	mov	r16, r22
	mov	r17, r23
	mov	r14, r24
	mov	r15, r25
	cp	r1, r16
	cpc	r1, r17
	brlt	.LBB0_1
	rjmp	.LBB0_3
.LBB0_1:
	ldi	r30, 0
	ldi	r31, 0
	ldi	r24, 3
	ldi	r25, 0
	mov	r8, r24
	mov	r9, r25
	mov	r12, r30
	mov	r13, r31
.LBB0_2:                                ; =>This Inner Loop Header: Depth=1
	mov	r24, r30
	mov	r25, r31
	lsl	r24
	rol	r25
	add	r24, r14
	adc	r25, r15
	mov	r10, r30
	mov	r11, r31
	mov	r30, r24
	mov	r31, r25
	ld	r24, Z
	ldd	r25, Z+1
	mov	r22, r8
	mov	r23, r9
	rcall	__mulhi3
	mov	r18, r24
	mov	r19, r25
	mov	r24, r10
	mov	r25, r11
	andi	r24, 3
	andi	r25, 0
	lsl	r24
	rol	r25
	subi	r24, lo8(-(g))
	sbci	r25, hi8(-(g))
	mov	r30, r24
	mov	r31, r25
	ld	r24, Z
	ldd	r25, Z+1
	mov	r30, r10
	mov	r31, r11
	add	r24, r12
	adc	r25, r13
	add	r24, r18
	adc	r25, r19
	adiw	r30, 1
	cp	r30, r16
	cpc	r31, r17
	mov	r12, r24
	mov	r13, r25
	brge	.LBB0_4
	rjmp	.LBB0_2
.LBB0_3:
	ldi	r24, 0
	ldi	r25, 0
.LBB0_4:
	pop	r17
	pop	r16
	pop	r15
	pop	r14
	pop	r13
	pop	r12
	pop	r11
	pop	r10
	pop	r9
	pop	r8
	ret
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
                                        ; -- End function
	; Declaring this symbol tells the CRT that it should
	;clear the zeroed data section on startup
	.globl	__do_clear_bss
	.type	g,@object                       ; @g
	.section	.bss,"aw",@nobits
	.globl	g
g:
	.zero	8
	.size	g, 8

	.addrsig
