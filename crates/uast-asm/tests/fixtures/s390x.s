	.text
	.file	"t.c"
	.globl	f                               # -- Begin function f
	.p2align	4
	.type	f,@function
f:                                      # @f
# %bb.0:
	stmg	%r11, %r15, 88(%r15)
	cijle	%r3, 0, .LBB0_9
# %bb.1:
	llgfr	%r1, %r3
	lhi	%r0, 0
	lghi	%r4, 0
	clijl	%r3, 4, .LBB0_6
# %bb.2:
	lay	%r3, -5(%r1)
	lghi	%r5, -4
	clgrjl	%r3, %r5, .LBB0_6
# %bb.3:
	larl	%r3, g
	vl	%v1, 0(%r3), 3
	risbgn	%r4, %r1, 61, 189, 0
	vgbm	%v0, 0
	vrepif	%v2, 3
	lgr	%r0, %r4
	lgr	%r3, %r2
.LBB0_4:                                # =>This Inner Loop Header: Depth=1
	vl	%v3, 0(%r3)
	vaf	%v0, %v1, %v0
	la	%r3, 16(%r3)
	vmalf	%v0, %v3, %v2, %v0
	aghi	%r0, -4
	jne	.LBB0_4
# %bb.5:
	vmrlg	%v1, %v0, %v0
	vaf	%v0, %v0, %v1
	vrepf	%v1, %v0, 1
	vaf	%v0, %v0, %v1
	vlgvf	%r0, %v0, 0
	cgrje	%r4, %r1, .LBB0_14
.LBB0_6:
	tmll	%r1, 3
	je	.LBB0_10
# %bb.7:
	risbgn	%r3, %r1, 62, 191, 0
	sllg	%r5, %r4, 2
	agr	%r5, %r2
	sllg	%r14, %r3, 2
	lghi	%r13, 0
	larl	%r12, g
	lgr	%r3, %r4
.LBB0_8:                                # =>This Inner Loop Header: Depth=1
	lhi	%r11, 3
	ms	%r11, 0(%r13,%r5)
	a	%r0, 0(%r13,%r12)
	ar	%r0, %r11
	la	%r3, 1(%r3)
	la	%r13, 4(%r13)
	cgrjlh	%r14, %r13, .LBB0_8
	j	.LBB0_11
.LBB0_9:
	lhi	%r0, 0
	j	.LBB0_14
.LBB0_10:
	lgr	%r3, %r4
.LBB0_11:
	sgr	%r4, %r1
	lghi	%r5, -4
	clgrjh	%r4, %r5, .LBB0_14
# %bb.12:
	risbgn	%r14, %r3, 62, 191, 0
	la	%r5, 1(%r3)
	xilf	%r14, 2
	lay	%r13, -1(%r3)
	risbgn	%r4, %r3, 60, 189, 2
	larl	%r12, g
	risbgn	%r5, %r5, 60, 189, 2
	sllg	%r14, %r14, 2
	risbgn	%r13, %r13, 60, 189, 2
	l	%r4, 0(%r4,%r12)
	l	%r5, 0(%r5,%r12)
	l	%r14, 0(%r14,%r12)
	l	%r13, 0(%r13,%r12)
	sllg	%r12, %r3, 2
	agr	%r2, %r12
	sgr	%r1, %r3
.LBB0_13:                               # =>This Inner Loop Header: Depth=1
	lhi	%r3, 3
	ms	%r3, 0(%r2)
	ar	%r0, %r4
	ar	%r0, %r3
	lhi	%r3, 3
	ms	%r3, 4(%r2)
	ar	%r0, %r5
	ar	%r0, %r3
	lhi	%r3, 3
	ms	%r3, 8(%r2)
	ar	%r0, %r14
	ar	%r0, %r3
	lhi	%r3, 3
	ms	%r3, 12(%r2)
	ar	%r0, %r13
	ar	%r0, %r3
	la	%r2, 16(%r2)
	aghi	%r1, -4
	jne	.LBB0_13
.LBB0_14:
	lgfr	%r2, %r0
	lmg	%r11, %r15, 88(%r15)
	br	%r14
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
                                        # -- End function
	.type	g,@object                       # @g
	.section	.bss,"aw",@nobits
	.globl	g
	.p2align	3, 0x0
g:
	.space	16
	.size	g, 16

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
