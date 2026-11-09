	.text
	.file	"t.c"
	.globl	f                               # -- Begin function f
	.p2align	3
	.type	f,@function
f:                                      # @f
# %bb.0:
	r0 = 0
	r2 <<= 32
	r3 = r2
	r3 s>>= 32
	r4 = 1
	if r4 s> r3 goto LBB0_3
# %bb.1:
	r3 = 0
	r2 >>= 32
	r4 = 0
LBB0_2:                                 # =>This Inner Loop Header: Depth=1
	r5 = r3
	r5 &= 3
	r5 <<= 2
	r0 = g ll
	r0 += r5
	r0 = *(u32 *)(r0 + 0)
	r0 += r4
	r4 = *(u32 *)(r1 + 0)
	r4 *= 3
	r0 += r4
	r1 += 4
	r3 += 1
	r4 = r0
	if r2 > r3 goto LBB0_2
LBB0_3:
	exit
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
                                        # -- End function
	.type	g,@object                       # @g
	.section	.bss,"aw",@nobits
	.globl	g
	.p2align	2, 0x0
g:
	.zero	16
	.size	g, 16

	.addrsig
