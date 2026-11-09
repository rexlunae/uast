	.text
	.attribute	4, 16
	.attribute	5, "rv64i2p1_m2p0_a2p1_f2p2_d2p2_c2p0_zicsr2p0"
	.file	"t.c"
	.globl	f                               # -- Begin function f
	.p2align	1
	.type	f,@function
f:                                      # @f
# %bb.0:
	blez	a1, .LBB0_4
# %bb.1:
	li	a2, 0
	li	a6, 0
.Lpcrel_hi0:
	auipc	a4, %pcrel_hi(g)
	addi	a7, a4, %pcrel_lo(.Lpcrel_hi0)
.LBB0_2:                                # =>This Inner Loop Header: Depth=1
	lw	a4, 0(a0)
	andi	a3, a2, 3
	slli	a3, a3, 2
	add	a3, a3, a7
	lw	a3, 0(a3)
	slli	a5, a4, 1
	add	a4, a4, a5
	add	a4, a4, a6
	addw	a6, a3, a4
	addi	a2, a2, 1
	addi	a0, a0, 4
	bne	a1, a2, .LBB0_2
# %bb.3:
	mv	a0, a6
	ret
.LBB0_4:
	li	a6, 0
	mv	a0, a6
	ret
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
                                        # -- End function
	.type	g,@object                       # @g
	.bss
	.globl	g
	.p2align	2, 0x0
g:
	.zero	16
	.size	g, 16

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
