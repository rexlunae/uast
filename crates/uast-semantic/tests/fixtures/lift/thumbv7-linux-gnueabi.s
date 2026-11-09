	.text
	.syntax unified
	.eabi_attribute	67, "2.09"	@ Tag_conformance
	.eabi_attribute	6, 10	@ Tag_CPU_arch
	.eabi_attribute	7, 65	@ Tag_CPU_arch_profile
	.eabi_attribute	8, 1	@ Tag_ARM_ISA_use
	.eabi_attribute	9, 2	@ Tag_THUMB_ISA_use
	.eabi_attribute	34, 1	@ Tag_CPU_unaligned_access
	.eabi_attribute	17, 1	@ Tag_ABI_PCS_GOT_use
	.eabi_attribute	20, 1	@ Tag_ABI_FP_denormal
	.eabi_attribute	21, 0	@ Tag_ABI_FP_exceptions
	.eabi_attribute	23, 3	@ Tag_ABI_FP_number_model
	.eabi_attribute	24, 1	@ Tag_ABI_align_needed
	.eabi_attribute	25, 1	@ Tag_ABI_align_preserved
	.eabi_attribute	38, 1	@ Tag_ABI_FP_16bit_format
	.eabi_attribute	18, 4	@ Tag_ABI_PCS_wchar_t
	.eabi_attribute	26, 2	@ Tag_ABI_enum_size
	.eabi_attribute	14, 0	@ Tag_ABI_PCS_R9_use
	.file	"lift.c"
	.globl	sum                             @ -- Begin function sum
	.p2align	1
	.type	sum,%function
	.code	16                              @ @sum
	.thumb_func
sum:
	.fnstart
@ %bb.0:
	cmp	r1, #1
	blt	.LBB0_4
@ %bb.1:
	mov	r2, r0
	movs	r0, #0
.LBB0_2:                                @ =>This Inner Loop Header: Depth=1
	ldr	r3, [r2], #4
	add	r0, r3
	subs	r1, #1
	bne	.LBB0_2
@ %bb.3:
	bx	lr
.LBB0_4:
	movs	r0, #0
	bx	lr
.Lfunc_end0:
	.size	sum, .Lfunc_end0-sum
	.cantunwind
	.fnend
                                        @ -- End function
	.globl	scale                           @ -- Begin function scale
	.p2align	1
	.type	scale,%function
	.code	16                              @ @scale
	.thumb_func
scale:
	.fnstart
@ %bb.0:
	lsl.w	r2, r0, r1
	add.w	r1, r0, r0, lsl #1
	adds	r1, #7
	cmp	r0, #100
	it	hi
	eorhi.w	r1, r2, r0, lsr #3
	mov	r0, r1
	bx	lr
.Lfunc_end1:
	.size	scale, .Lfunc_end1-scale
	.cantunwind
	.fnend
                                        @ -- End function
	.globl	widen                           @ -- Begin function widen
	.p2align	1
	.type	widen,%function
	.code	16                              @ @widen
	.thumb_func
widen:
	.fnstart
@ %bb.0:
	add	r0, r1
	subs	r0, r0, r2
	bx	lr
.Lfunc_end2:
	.size	widen, .Lfunc_end2-widen
	.cantunwind
	.fnend
                                        @ -- End function
	.globl	clamp                           @ -- Begin function clamp
	.p2align	1
	.type	clamp,%function
	.code	16                              @ @clamp
	.thumb_func
clamp:
	.fnstart
@ %bb.0:
	cmp	r0, r2
	it	lt
	movlt	r2, r0
	cmp	r0, r1
	it	lt
	movlt	r2, r1
	mov	r0, r2
	bx	lr
.Lfunc_end3:
	.size	clamp, .Lfunc_end3-clamp
	.cantunwind
	.fnend
                                        @ -- End function
	.globl	call_twice                      @ -- Begin function call_twice
	.p2align	1
	.type	call_twice,%function
	.code	16                              @ @call_twice
	.thumb_func
call_twice:
	.fnstart
@ %bb.0:
	.save	{r4, r5, r7, lr}
	push	{r4, r5, r7, lr}
	mov	r4, r0
	bl	external
	mov	r5, r0
	adds	r0, r4, #1
	bl	external
	add	r0, r5
	pop	{r4, r5, r7, pc}
.Lfunc_end4:
	.size	call_twice, .Lfunc_end4-call_twice
	.cantunwind
	.fnend
                                        @ -- End function
	.globl	copy                            @ -- Begin function copy
	.p2align	1
	.type	copy,%function
	.code	16                              @ @copy
	.thumb_func
copy:
	.fnstart
@ %bb.0:
	cmp	r2, #0
	it	eq
	bxeq	lr
.LBB5_1:                                @ =>This Inner Loop Header: Depth=1
	ldrb	r3, [r1], #1
	strb	r3, [r0], #1
	subs	r2, #1
	bne	.LBB5_1
@ %bb.2:
	bx	lr
.Lfunc_end5:
	.size	copy, .Lfunc_end5-copy
	.cantunwind
	.fnend
                                        @ -- End function
	.globl	count_bits                      @ -- Begin function count_bits
	.p2align	1
	.type	count_bits,%function
	.code	16                              @ @count_bits
	.thumb_func
count_bits:
	.fnstart
@ %bb.0:
	cmp	r0, #0
	itt	eq
	moveq	r0, #0
	bxeq	lr
.LBB6_1:
	mov	r1, r0
	movs	r0, #0
.LBB6_2:                                @ =>This Inner Loop Header: Depth=1
	and	r2, r1, #1
	add	r0, r2
	lsrs	r1, r1, #1
	bne	.LBB6_2
@ %bb.3:
	bx	lr
.Lfunc_end6:
	.size	count_bits, .Lfunc_end6-count_bits
	.cantunwind
	.fnend
                                        @ -- End function
	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",%progbits
	.addrsig
	.eabi_attribute	30, 1	@ Tag_ABI_optimization_goals
