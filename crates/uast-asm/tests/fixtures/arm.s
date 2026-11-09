	.text
	.syntax unified
	.eabi_attribute	67, "2.09"	@ Tag_conformance
	.eabi_attribute	6, 10	@ Tag_CPU_arch
	.eabi_attribute	7, 65	@ Tag_CPU_arch_profile
	.eabi_attribute	8, 1	@ Tag_ARM_ISA_use
	.eabi_attribute	9, 2	@ Tag_THUMB_ISA_use
	.fpu	vfpv3-d16
	.eabi_attribute	34, 1	@ Tag_CPU_unaligned_access
	.eabi_attribute	15, 1	@ Tag_ABI_PCS_RW_data
	.eabi_attribute	16, 1	@ Tag_ABI_PCS_RO_data
	.eabi_attribute	17, 2	@ Tag_ABI_PCS_GOT_use
	.eabi_attribute	20, 1	@ Tag_ABI_FP_denormal
	.eabi_attribute	21, 0	@ Tag_ABI_FP_exceptions
	.eabi_attribute	23, 3	@ Tag_ABI_FP_number_model
	.eabi_attribute	24, 1	@ Tag_ABI_align_needed
	.eabi_attribute	25, 1	@ Tag_ABI_align_preserved
	.eabi_attribute	28, 1	@ Tag_ABI_VFP_args
	.eabi_attribute	38, 1	@ Tag_ABI_FP_16bit_format
	.eabi_attribute	18, 4	@ Tag_ABI_PCS_wchar_t
	.eabi_attribute	26, 2	@ Tag_ABI_enum_size
	.eabi_attribute	14, 0	@ Tag_ABI_PCS_R9_use
	.file	"t.c"
	.globl	f                               @ -- Begin function f
	.p2align	2
	.type	f,%function
	.code	32                              @ @f
f:
	.fnstart
@ %bb.0:
	cmp	r1, #1
	movlt	r0, #0
	bxlt	lr
.LBB0_1:
	.save	{r4, lr}
	push	{r4, lr}
	ldr	r12, .LCPI0_0
	mov	r3, #0
	mov	r2, #0
.LPC0_0:
	add	r12, pc, r12
.LBB0_2:                                @ =>This Inner Loop Header: Depth=1
	and	r4, r3, #3
	ldr	lr, [r0, r3, lsl #2]
	add	r3, r3, #1
	ldr	r4, [r12, r4, lsl #2]
	cmp	r1, r3
	add	r2, r4, r2
	add	r4, lr, lr, lsl #1
	add	r2, r2, r4
	bne	.LBB0_2
@ %bb.3:
	pop	{r4, lr}
	mov	r0, r2
	bx	lr
	.p2align	2
@ %bb.4:
.LCPI0_0:
	.long	g-(.LPC0_0+8)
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
