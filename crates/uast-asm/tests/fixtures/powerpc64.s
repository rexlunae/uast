	.text
	.abiversion 2
	.file	"t.c"
	.globl	f                               # -- Begin function f
	.p2align	4
	.type	f,@function
f:                                      # @f
.Lfunc_begin0:
.Lfunc_gep0:
	addis 2, 12, .TOC.-.Lfunc_gep0@ha
	addi 2, 2, .TOC.-.Lfunc_gep0@l
.Lfunc_lep0:
	.localentry	f, .Lfunc_lep0-.Lfunc_gep0
# %bb.0:
	cmpwi	4, 0
	ble 0, .LBB0_4
# %bb.1:
	cmplwi	4, 32
	clrldi	6, 4, 32
	li 7, -4
	addi 5, 6, -5
	bc 12, 0, .LBB0_5
# %bb.2:
	cmpld	5, 7
	bc 12, 0, .LBB0_5
	.p2align	4
.LBB0_3:                                # =>This Inner Loop Header: Depth=1
	b .LBB0_3
.LBB0_4:
	li 6, 0
	extsw 3, 6
	blr
.LBB0_5:
	cmplwi	4, 4
	clrldi	5, 6, 62
	bge 0, .LBB0_7
# %bb.6:
	li 6, 0
	li 4, 0
	b .LBB0_9
.LBB0_7:
	rlwinm 4, 6, 0, 1, 29
	addis 6, 2, g@toc@ha
	addi 11, 3, -16
	addi 4, 4, -4
	addi 10, 6, g@toc@l
	lwz 7, g@toc@l(6)
	lwz 8, g@toc@l+4(6)
	li 6, 0
	rldicl 4, 4, 62, 2
	lwz 9, 8(10)
	lwz 10, 12(10)
	addi 4, 4, 1
	mtctr 4
	li 4, 0
	.p2align	4
.LBB0_8:                                # =>This Inner Loop Header: Depth=1
	lwzu 12, 16(11)
	add 6, 7, 6
	addi 4, 4, 4
	slwi 0, 12, 1
	add 12, 12, 0
	add 6, 6, 12
	lwz 12, 4(11)
	add 6, 8, 6
	slwi 0, 12, 1
	add 12, 12, 0
	add 6, 6, 12
	lwz 12, 8(11)
	add 6, 9, 6
	slwi 0, 12, 1
	add 12, 12, 0
	add 6, 6, 12
	lwz 12, 12(11)
	add 6, 10, 6
	slwi 0, 12, 1
	add 12, 12, 0
	add 6, 6, 12
	bdnz .LBB0_8
.LBB0_9:
	cmpldi	5, 0
	beq	0, .LBB0_12
# %bb.10:
	sldi 7, 4, 2
	mtctr 5
	addis 5, 2, g@toc@ha
	add 3, 7, 3
	addi 5, 5, g@toc@l
	addi 3, 3, -4
	.p2align	4
.LBB0_11:                               # =>This Inner Loop Header: Depth=1
	lwzu 7, 4(3)
	slwi 8, 7, 1
	add 7, 7, 8
	rlwinm 8, 4, 2, 28, 29
	addi 4, 4, 1
	lwzx 8, 5, 8
	add 6, 8, 6
	add 6, 6, 7
	bdnz .LBB0_11
.LBB0_12:
	extsw 3, 6
	blr
	.long	0
	.quad	0
.Lfunc_end0:
	.size	f, .Lfunc_end0-.Lfunc_begin0
                                        # -- End function
	.type	g,@object                       # @g
	.section	.bss,"aw",@nobits
	.globl	g
	.p2align	4, 0x0
g:
	.space	16
	.size	g, 16

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
