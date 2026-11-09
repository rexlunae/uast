	.text
	.file	"t.c"
	.globl	f                               ; -- Begin function f
	.p2align	1
	.type	f,@function
f:                                      ; @f
; %bb.0:
	link.w	%a6, #-12
	movem.l	%d2-%d4, (-12,%a6)              ; 16-byte Folded Spill
	move.l	(12,%a6), %d1
	cmpi.l	#0, %d1
	ble	.LBB0_1
; %bb.3:
	move.l	(8,%a6), %a1
	move.l	#0, %d2
	lea	(g,%pc), %a0
	move.l	%d2, %d0
.LBB0_4:                                ; =>This Inner Loop Header: Depth=1
	move.l	%d2, %d3
	and.l	#3, %d3
	lsl.l	#2, %d3
	add.l	(0,%a0,%d3), %d0
	move.l	(%a1), %d3
	move.l	%d3, %d4
	lsl.l	#1, %d4
	add.l	%d3, %d4
	add.l	%d4, %d0
	move.l	%a1, %d3
	add.l	#4, %d3
	add.l	#1, %d2
	move.l	%d1, %d4
	sub.l	%d2, %d4
	move.l	%d3, %a1
	beq	.LBB0_2
	bra	.LBB0_4
.LBB0_1:
	move.l	#0, %d0
.LBB0_2:
	movem.l	(-12,%a6), %d2-%d4              ; 16-byte Folded Reload
	unlk	%a6
	rts
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
                                        ; -- End function
	.type	g,@object                       ; @g
	.bss
	.globl	g
	.p2align	2, 0x0
g:
	.zero	16
	.size	g, 16

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
