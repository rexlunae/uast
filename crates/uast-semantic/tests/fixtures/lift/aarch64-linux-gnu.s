	.text
	.file	"lift.c"
	.globl	sum                             // -- Begin function sum
	.p2align	2
	.type	sum,@function
sum:                                    // @sum
// %bb.0:
	cmp	w1, #1
	b.lt	.LBB0_4
// %bb.1:
	mov	x8, x0
	mov	w0, wzr
	mov	w9, w1
.LBB0_2:                                // =>This Inner Loop Header: Depth=1
	ldr	w10, [x8], #4
	subs	x9, x9, #1
	add	w0, w10, w0
	b.ne	.LBB0_2
// %bb.3:
	ret
.LBB0_4:
	mov	w0, wzr
	ret
.Lfunc_end0:
	.size	sum, .Lfunc_end0-sum
                                        // -- End function
	.globl	scale                           // -- Begin function scale
	.p2align	2
	.type	scale,@function
scale:                                  // @scale
// %bb.0:
	lsl	w8, w0, w1
	add	w9, w0, w0, lsl #1
	cmp	w0, #101
	eor	w8, w8, w0, lsr #3
	add	w9, w9, #7
	csel	w0, w9, w8, lo
	ret
.Lfunc_end1:
	.size	scale, .Lfunc_end1-scale
                                        // -- End function
	.globl	widen                           // -- Begin function widen
	.p2align	2
	.type	widen,@function
widen:                                  // @widen
// %bb.0:
                                        // kill: def $w1 killed $w1 def $x1
	sxth	x8, w1
                                        // kill: def $w2 killed $w2 def $x2
	add	x8, x8, w0, sxtw
	sub	x0, x8, w2, uxtb
	ret
.Lfunc_end2:
	.size	widen, .Lfunc_end2-widen
                                        // -- End function
	.globl	clamp                           // -- Begin function clamp
	.p2align	2
	.type	clamp,@function
clamp:                                  // @clamp
// %bb.0:
	cmp	w0, w2
	csel	w8, w0, w2, lt
	cmp	w0, w1
	csel	w0, w1, w8, lt
	ret
.Lfunc_end3:
	.size	clamp, .Lfunc_end3-clamp
                                        // -- End function
	.globl	call_twice                      // -- Begin function call_twice
	.p2align	2
	.type	call_twice,@function
call_twice:                             // @call_twice
// %bb.0:
	stp	x29, x30, [sp, #-32]!           // 16-byte Folded Spill
	stp	x20, x19, [sp, #16]             // 16-byte Folded Spill
	mov	x29, sp
	mov	w19, w0
	bl	external
	mov	w20, w0
	add	w0, w19, #1
	bl	external
	add	w0, w0, w20
	ldp	x20, x19, [sp, #16]             // 16-byte Folded Reload
	ldp	x29, x30, [sp], #32             // 16-byte Folded Reload
	ret
.Lfunc_end4:
	.size	call_twice, .Lfunc_end4-call_twice
                                        // -- End function
	.globl	copy                            // -- Begin function copy
	.p2align	2
	.type	copy,@function
copy:                                   // @copy
// %bb.0:
	cbz	w2, .LBB5_2
.LBB5_1:                                // =>This Inner Loop Header: Depth=1
	ldrb	w8, [x1], #1
	subs	w2, w2, #1
	strb	w8, [x0], #1
	b.ne	.LBB5_1
.LBB5_2:
	ret
.Lfunc_end5:
	.size	copy, .Lfunc_end5-copy
                                        // -- End function
	.globl	count_bits                      // -- Begin function count_bits
	.p2align	2
	.type	count_bits,@function
count_bits:                             // @count_bits
// %bb.0:
	cbz	w0, .LBB6_3
// %bb.1:
	mov	w8, w0
	mov	w0, wzr
.LBB6_2:                                // =>This Inner Loop Header: Depth=1
	lsr	w9, w8, #1
	and	w10, w8, #0x1
	cmp	w8, #1
	add	w0, w0, w10
	mov	w8, w9
	b.hi	.LBB6_2
.LBB6_3:
	ret
.Lfunc_end6:
	.size	count_bits, .Lfunc_end6-count_bits
                                        // -- End function
	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
