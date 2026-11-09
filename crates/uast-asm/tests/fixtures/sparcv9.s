	.text
	.file	"t.c"
	.globl	f                               ! -- Begin function f
	.p2align	2
	.type	f,@function
f:                                      ! @f
	.register %g2, #scratch
! %bb.0:
	save %sp, -128, %sp
	cmp	%i1, 1
.Ltmp0:
	rd %pc, %o7
.Ltmp2:
	sethi %hi(_GLOBAL_OFFSET_TABLE_+(.Ltmp2-.Ltmp0)), %i2
.Ltmp1:
	or %i2, %lo(_GLOBAL_OFFSET_TABLE_+(.Ltmp1-.Ltmp0)), %i2
	add %i2, %o7, %i2
	bl %icc, .LBB0_3
	nop
! %bb.1:
	sethi %hi(g), %i3
	add %i3, %lo(g), %i3
	ldx [%i2+%i3], %i2
	mov	%g0, %i4
	mov	%g0, %i3
	srl %i1, 0, %i1
.LBB0_2:                                ! =>This Inner Loop Header: Depth=1
	ldsw [%i0], %i5
	and %i4, 3, %g2
	sllx %g2, 2, %g2
	ld [%i2+%g2], %g2
	mulx %i5, 3, %i5
	add %g2, %i3, %i3
	add %i3, %i5, %i3
	add %i4, 1, %i4
	cmp	%i1, %i4
	bne %xcc, .LBB0_2
	add %i0, 4, %i0
	ba .LBB0_4
	nop
.LBB0_3:
	mov	%g0, %i3
.LBB0_4:
	sra %i3, 0, %i0
	ret
	restore
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
                                        ! -- End function
	.type	g,@object                       ! @g
	.section	.bss,"aw",@nobits
	.globl	g
	.p2align	2, 0x0
g:
	.skip	16
	.size	g, 16

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
