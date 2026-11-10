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
	.file	"data.c"
	.globl	bump                            @ -- Begin function bump
	.p2align	1
	.type	bump,%function
	.code	16                              @ @bump
	.thumb_func
bump:
	.fnstart
@ %bb.0:
	movw	r1, :lower16:counter
	movt	r1, :upper16:counter
	ldr	r2, [r1]
	add	r0, r2
	str	r0, [r1]
	bx	lr
.Lfunc_end0:
	.size	bump, .Lfunc_end0-bump
	.cantunwind
	.fnend
                                        @ -- End function
	.globl	lookup                          @ -- Begin function lookup
	.p2align	1
	.type	lookup,%function
	.code	16                              @ @lookup
	.thumb_func
lookup:
	.fnstart
@ %bb.0:
	and	r0, r0, #3
	movw	r1, :lower16:table
	movt	r1, :upper16:table
	ldr.w	r0, [r1, r0, lsl #2]
	bx	lr
.Lfunc_end1:
	.size	lookup, .Lfunc_end1-lookup
	.cantunwind
	.fnend
                                        @ -- End function
	.globl	sum_bytes                       @ -- Begin function sum_bytes
	.p2align	1
	.type	sum_bytes,%function
	.code	16                              @ @sum_bytes
	.thumb_func
sum_bytes:
	.fnstart
@ %bb.0:
	movw	r0, :lower16:bytes
	movt	r0, :upper16:bytes
	ldrb	r1, [r0]
	ldrb	r2, [r0, #1]
	ldrb	r0, [r0, #2]
	add	r1, r2
	add	r0, r1
	bx	lr
.Lfunc_end2:
	.size	sum_bytes, .Lfunc_end2-sum_bytes
	.cantunwind
	.fnend
                                        @ -- End function
	.globl	store                           @ -- Begin function store
	.p2align	1
	.type	store,%function
	.code	16                              @ @store
	.thumb_func
store:
	.fnstart
@ %bb.0:
	and	r0, r0, #7
	movw	r2, :lower16:zeroed
	movt	r2, :upper16:zeroed
	str.w	r1, [r2, r0, lsl #2]
	ldr	r0, [r2]
	add	r0, r1
	bx	lr
.Lfunc_end3:
	.size	store, .Lfunc_end3-store
	.cantunwind
	.fnend
                                        @ -- End function
	.globl	get_big                         @ -- Begin function get_big
	.p2align	1
	.type	get_big,%function
	.code	16                              @ @get_big
	.thumb_func
get_big:
	.fnstart
@ %bb.0:
	movw	r0, :lower16:big
	movt	r0, :upper16:big
	ldrd	r0, r1, [r0]
	bx	lr
.Lfunc_end4:
	.size	get_big, .Lfunc_end4-get_big
	.cantunwind
	.fnend
                                        @ -- End function
	.globl	nth_char                        @ -- Begin function nth_char
	.p2align	1
	.type	nth_char,%function
	.code	16                              @ @nth_char
	.thumb_func
nth_char:
	.fnstart
@ %bb.0:
	and	r0, r0, #1
	movw	r1, :lower16:greeting
	movt	r1, :upper16:greeting
	ldrb	r0, [r1, r0]
	bx	lr
.Lfunc_end5:
	.size	nth_char, .Lfunc_end5-nth_char
	.cantunwind
	.fnend
                                        @ -- End function
	.type	counter,%object                 @ @counter
	.data
	.globl	counter
	.p2align	2, 0x0
counter:
	.long	5                               @ 0x5
	.size	counter, 4

	.type	table,%object                   @ @table
	.section	.rodata,"a",%progbits
	.globl	table
	.p2align	2, 0x0
table:
	.long	10                              @ 0xa
	.long	20                              @ 0x14
	.long	30                              @ 0x1e
	.long	40                              @ 0x28
	.size	table, 16

	.type	bytes,%object                   @ @bytes
	.data
	.globl	bytes
bytes:
	.ascii	"\001\002\377"
	.size	bytes, 3

	.type	big,%object                     @ @big
	.globl	big
	.p2align	3, 0x0
big:
	.long	591751049                       @ 0x123456789
	.long	1
	.size	big, 8

	.type	greeting,%object                @ @greeting
	.section	.rodata,"a",%progbits
	.globl	greeting
greeting:
	.asciz	"hi"
	.size	greeting, 3

	.type	zeroed,%object                  @ @zeroed
	.bss
	.globl	zeroed
	.p2align	2, 0x0
zeroed:
	.zero	32
	.size	zeroed, 32

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",%progbits
	.addrsig
	.eabi_attribute	30, 1	@ Tag_ABI_optimization_goals
