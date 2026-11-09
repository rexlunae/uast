	.text
	.attribute	4, 16
	.attribute	5, "rv64i2p1_m2p0_a2p1_f2p2_d2p2_c2p0_zicsr2p0"
	.file	"lift.c"
	.globl	sum                             # -- Begin function sum
	.p2align	1
	.type	sum,@function
sum:                                    # @sum
# %bb.0:
	li	a2, 0
	blez	a1, .LBB0_3
# %bb.1:
	slli	a1, a1, 2
	add	a1, a1, a0
.LBB0_2:                                # =>This Inner Loop Header: Depth=1
	lw	a3, 0(a0)
	addi	a0, a0, 4
	addw	a2, a2, a3
	bne	a0, a1, .LBB0_2
.LBB0_3:
	mv	a0, a2
	ret
.Lfunc_end0:
	.size	sum, .Lfunc_end0-sum
                                        # -- End function
	.globl	scale                           # -- Begin function scale
	.p2align	1
	.type	scale,@function
scale:                                  # @scale
# %bb.0:
	li	a2, 101
	bltu	a0, a2, .LBB1_2
# %bb.1:
	sllw	a1, a0, a1
	srliw	a0, a0, 3
	xor	a0, a0, a1
	ret
.LBB1_2:
	slli	a1, a0, 1
	add	a0, a0, a1
	addiw	a0, a0, 7
	ret
.Lfunc_end1:
	.size	scale, .Lfunc_end1-scale
                                        # -- End function
	.globl	widen                           # -- Begin function widen
	.p2align	1
	.type	widen,@function
widen:                                  # @widen
# %bb.0:
	add	a0, a0, a1
	sub	a0, a0, a2
	ret
.Lfunc_end2:
	.size	widen, .Lfunc_end2-widen
                                        # -- End function
	.globl	clamp                           # -- Begin function clamp
	.p2align	1
	.type	clamp,@function
clamp:                                  # @clamp
# %bb.0:
	mv	a3, a0
	bge	a0, a2, .LBB3_3
# %bb.1:
	bge	a0, a1, .LBB3_4
.LBB3_2:
	mv	a0, a1
	ret
.LBB3_3:
	mv	a3, a2
	blt	a0, a1, .LBB3_2
.LBB3_4:
	mv	a1, a3
	mv	a0, a1
	ret
.Lfunc_end3:
	.size	clamp, .Lfunc_end3-clamp
                                        # -- End function
	.globl	call_twice                      # -- Begin function call_twice
	.p2align	1
	.type	call_twice,@function
call_twice:                             # @call_twice
# %bb.0:
	addi	sp, sp, -32
	sd	ra, 24(sp)                      # 8-byte Folded Spill
	sd	s0, 16(sp)                      # 8-byte Folded Spill
	sd	s1, 8(sp)                       # 8-byte Folded Spill
	mv	s0, a0
	call	external
	mv	s1, a0
	addiw	a0, s0, 1
	call	external
	addw	a0, a0, s1
	ld	ra, 24(sp)                      # 8-byte Folded Reload
	ld	s0, 16(sp)                      # 8-byte Folded Reload
	ld	s1, 8(sp)                       # 8-byte Folded Reload
	addi	sp, sp, 32
	ret
.Lfunc_end4:
	.size	call_twice, .Lfunc_end4-call_twice
                                        # -- End function
	.globl	copy                            # -- Begin function copy
	.p2align	1
	.type	copy,@function
copy:                                   # @copy
# %bb.0:
	beqz	a2, .LBB5_3
# %bb.1:
	addi	a2, a2, -1
	slli	a2, a2, 32
	srli	a2, a2, 32
	add	a2, a2, a0
	addi	a2, a2, 1
.LBB5_2:                                # =>This Inner Loop Header: Depth=1
	lbu	a3, 0(a1)
	addi	a1, a1, 1
	addi	a4, a0, 1
	sb	a3, 0(a0)
	mv	a0, a4
	bne	a4, a2, .LBB5_2
.LBB5_3:
	ret
.Lfunc_end5:
	.size	copy, .Lfunc_end5-copy
                                        # -- End function
	.globl	count_bits                      # -- Begin function count_bits
	.p2align	1
	.type	count_bits,@function
count_bits:                             # @count_bits
# %bb.0:
	li	a1, 0
	beqz	a0, .LBB6_2
.LBB6_1:                                # =>This Inner Loop Header: Depth=1
	andi	a2, a0, 1
	srliw	a0, a0, 1
	addw	a1, a1, a2
	bnez	a0, .LBB6_1
.LBB6_2:
	mv	a0, a1
	ret
.Lfunc_end6:
	.size	count_bits, .Lfunc_end6-count_bits
                                        # -- End function
	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
