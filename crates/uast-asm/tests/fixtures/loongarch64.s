	.text
	.file	"t.c"
	.globl	f                               # -- Begin function f
	.p2align	5
	.type	f,@function
f:                                      # @f
# %bb.0:
	ori	$a2, $zero, 1
	blt	$a1, $a2, .LBB0_4
# %bb.1:
	pcalau12i	$a2, %pc_hi20(g)
	addi.d	$a2, $a2, %pc_lo12(g)
	move	$a3, $zero
	move	$a4, $zero
	.p2align	4, , 16
.LBB0_2:                                # =>This Inner Loop Header: Depth=1
	andi	$a5, $a3, 3
	slli.d	$a5, $a5, 2
	ldx.w	$a5, $a2, $a5
	add.d	$a4, $a5, $a4
	ld.w	$a5, $a0, 0
	alsl.d	$a5, $a5, $a5, 1
	add.d	$a4, $a4, $a5
	addi.d	$a0, $a0, 4
	addi.d	$a3, $a3, 1
	bne	$a1, $a3, .LBB0_2
# %bb.3:
	addi.w	$a0, $a4, 0
	ret
.LBB0_4:
	move	$a4, $zero
	addi.w	$a0, $a4, 0
	ret
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
                                        # -- End function
	.type	g,@object                       # @g
	.bss
	.globl	g
	.p2align	2, 0x0
g:
	.space	16
	.size	g, 16

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
