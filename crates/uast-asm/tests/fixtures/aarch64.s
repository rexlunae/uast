	.text
	.file	"t.c"
	.globl	f                               // -- Begin function f
	.p2align	2
	.type	f,@function
f:                                      // @f
// %bb.0:
	cmp	w1, #1
	b.lt	.LBB0_4
// %bb.1:
	cmp	w1, #8
	mov	w9, w1
	b.lo	.LBB0_5
// %bb.2:
	sub	x8, x9, #5
	cmn	x8, #5
	b.ls	.LBB0_5
.LBB0_3:                                // =>This Inner Loop Header: Depth=1
	b	.LBB0_3
.LBB0_4:
	mov	w0, wzr
	ret
.LBB0_5:
	mov	x10, xzr
	mov	w8, wzr
	adrp	x11, g
	add	x11, x11, :lo12:g
.LBB0_6:                                // =>This Inner Loop Header: Depth=1
	ldr	w12, [x0, x10, lsl #2]
	and	x13, x10, #0x3
	add	x10, x10, #1
	ldr	w13, [x11, x13, lsl #2]
	cmp	x9, x10
	add	w12, w12, w12, lsl #1
	add	w8, w13, w8
	add	w8, w8, w12
	b.ne	.LBB0_6
// %bb.7:
	mov	w0, w8
	ret
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
                                        // -- End function
	.type	g,@object                       // @g
	.bss
	.globl	g
	.p2align	4, 0x0
g:
	.zero	16
	.size	g, 16

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
