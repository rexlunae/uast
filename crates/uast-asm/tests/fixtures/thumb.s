	.text
	.syntax unified
	.eabi_attribute	67, "2.09"	@ Tag_conformance
	.cpu	cortex-m3
	.eabi_attribute	6, 10	@ Tag_CPU_arch
	.eabi_attribute	7, 77	@ Tag_CPU_arch_profile
	.eabi_attribute	8, 0	@ Tag_ARM_ISA_use
	.eabi_attribute	9, 2	@ Tag_THUMB_ISA_use
	.eabi_attribute	34, 0	@ Tag_CPU_unaligned_access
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
	.file	"t.c"
	.globl	f                               @ -- Begin function f
	.p2align	2
	.type	f,%function
	.code	16                              @ @f
	.thumb_func
f:
	.fnstart
@ %bb.0:
	cmp	r1, #1
	itt	lt
	movlt	r0, #0
	bxlt	lr
.LBB0_1:
	.save	{r4, r5, r6, r7, lr}
	push	{r4, r5, r6, r7, lr}
	.setfp	r7, sp, #12
	add	r7, sp, #12
	.save	{r8, r9, r10, r11}
	push.w	{r8, r9, r10, r11}
	movw	r6, :lower16:g
	and	lr, r1, #3
	lsrs	r1, r1, #2
	mov.w	r3, #0
	movt	r6, :upper16:g
	beq	.LBB0_5
@ %bb.2:
	ldm.w	r6, {r8, r9, r10, r11}
	bic	r1, r1, #-536870912
	sub.w	r2, r0, #16
	sub.w	r4, r3, r1, lsl #2
	movs	r1, #0
	.p2align	2
.LBB0_3:                                @ =>This Inner Loop Header: Depth=1
	ldr	r5, [r2, #16]!
	add	r1, r8
	add.w	r5, r5, r5, lsl #1
	add.w	r12, r2, #4
	add	r1, r5
	ldm.w	r12, {r5, r6, r12}
	add	r1, r9
	add.w	r5, r5, r5, lsl #1
	add	r1, r5
	add.w	r5, r6, r6, lsl #1
	add	r1, r10
	add	r1, r5
	add.w	r6, r12, r12, lsl #1
	add	r1, r11
	subs	r3, #4
	cmp	r4, r3
	add	r1, r6
	bne	.LBB0_3
@ %bb.4:
	movw	r6, :lower16:g
	rsbs	r3, r3, #0
	movt	r6, :upper16:g
	cmp.w	lr, #0
	bne	.LBB0_6
	b	.LBB0_9
.LBB0_5:
	movs	r1, #0
	cmp.w	lr, #0
	beq	.LBB0_9
.LBB0_6:
	and	r4, r3, #3
	ldr.w	r2, [r0, r3, lsl #2]
	ldr.w	r4, [r6, r4, lsl #2]
	add.w	r2, r2, r2, lsl #1
	add	r1, r4
	cmp.w	lr, #1
	add	r1, r2
	beq	.LBB0_9
@ %bb.7:
	adds	r2, r3, #1
	ldr.w	r4, [r0, r2, lsl #2]
	and	r2, r2, #3
	ldr.w	r2, [r6, r2, lsl #2]
	add.w	r4, r4, r4, lsl #1
	add	r1, r2
	cmp.w	lr, #2
	add	r1, r4
	beq	.LBB0_9
@ %bb.8:
	adds	r2, r3, #2
	ldr.w	r0, [r0, r2, lsl #2]
	and	r2, r2, #3
	ldr.w	r2, [r6, r2, lsl #2]
	add.w	r0, r0, r0, lsl #1
	add	r1, r2
	add	r1, r0
.LBB0_9:
	pop.w	{r8, r9, r10, r11}
	pop.w	{r4, r5, r6, r7, lr}
	mov	r0, r1
	bx	lr
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
	.cantunwind
	.fnend
                                        @ -- End function
	.type	g,%object                       @ @g
	.bss
	.globl	g
	.p2align	2, 0x0
g:
	.zero	16
	.size	g, 16

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",%progbits
	.addrsig
	.eabi_attribute	30, 1	@ Tag_ABI_optimization_goals
