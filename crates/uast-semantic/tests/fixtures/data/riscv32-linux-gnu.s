	.text
	.attribute	4, 16
	.attribute	5, "rv32i2p1_m2p0_a2p1_f2p2_d2p2_c2p0_zicsr2p0"
	.file	"data.c"
	.globl	bump                            # -- Begin function bump
	.p2align	1
	.type	bump,@function
bump:                                   # @bump
# %bb.0:
	lui	a1, %hi(counter)
	lw	a2, %lo(counter)(a1)
	add	a0, a0, a2
	sw	a0, %lo(counter)(a1)
	ret
.Lfunc_end0:
	.size	bump, .Lfunc_end0-bump
                                        # -- End function
	.globl	lookup                          # -- Begin function lookup
	.p2align	1
	.type	lookup,@function
lookup:                                 # @lookup
# %bb.0:
	andi	a0, a0, 3
	lui	a1, %hi(table)
	addi	a1, a1, %lo(table)
	slli	a0, a0, 2
	add	a0, a0, a1
	lw	a0, 0(a0)
	ret
.Lfunc_end1:
	.size	lookup, .Lfunc_end1-lookup
                                        # -- End function
	.globl	sum_bytes                       # -- Begin function sum_bytes
	.p2align	1
	.type	sum_bytes,@function
sum_bytes:                              # @sum_bytes
# %bb.0:
	lui	a0, %hi(bytes)
	lbu	a1, %lo(bytes)(a0)
	addi	a0, a0, %lo(bytes)
	lbu	a2, 1(a0)
	lbu	a0, 2(a0)
	add	a1, a1, a2
	add	a0, a0, a1
	ret
.Lfunc_end2:
	.size	sum_bytes, .Lfunc_end2-sum_bytes
                                        # -- End function
	.globl	store                           # -- Begin function store
	.p2align	1
	.type	store,@function
store:                                  # @store
# %bb.0:
	andi	a0, a0, 7
	lui	a2, %hi(zeroed)
	addi	a3, a2, %lo(zeroed)
	slli	a0, a0, 2
	add	a0, a0, a3
	sw	a1, 0(a0)
	lw	a0, %lo(zeroed)(a2)
	add	a0, a0, a1
	ret
.Lfunc_end3:
	.size	store, .Lfunc_end3-store
                                        # -- End function
	.globl	get_big                         # -- Begin function get_big
	.p2align	1
	.type	get_big,@function
get_big:                                # @get_big
# %bb.0:
	lui	a1, %hi(big)
	lw	a0, %lo(big)(a1)
	lw	a1, %lo(big+4)(a1)
	ret
.Lfunc_end4:
	.size	get_big, .Lfunc_end4-get_big
                                        # -- End function
	.globl	nth_char                        # -- Begin function nth_char
	.p2align	1
	.type	nth_char,@function
nth_char:                               # @nth_char
# %bb.0:
	andi	a0, a0, 1
	lui	a1, %hi(greeting)
	addi	a1, a1, %lo(greeting)
	add	a0, a0, a1
	lbu	a0, 0(a0)
	ret
.Lfunc_end5:
	.size	nth_char, .Lfunc_end5-nth_char
                                        # -- End function
	.type	counter,@object                 # @counter
	.section	.sdata,"aw",@progbits
	.globl	counter
	.p2align	2, 0x0
counter:
	.word	5                               # 0x5
	.size	counter, 4

	.type	table,@object                   # @table
	.section	.rodata,"a",@progbits
	.globl	table
	.p2align	2, 0x0
table:
	.word	10                              # 0xa
	.word	20                              # 0x14
	.word	30                              # 0x1e
	.word	40                              # 0x28
	.size	table, 16

	.type	bytes,@object                   # @bytes
	.section	.sdata,"aw",@progbits
	.globl	bytes
bytes:
	.ascii	"\001\002\377"
	.size	bytes, 3

	.type	big,@object                     # @big
	.globl	big
	.p2align	3, 0x0
big:
	.quad	4886718345                      # 0x123456789
	.size	big, 8

	.type	greeting,@object                # @greeting
	.section	.rodata,"a",@progbits
	.globl	greeting
greeting:
	.asciz	"hi"
	.size	greeting, 3

	.type	zeroed,@object                  # @zeroed
	.bss
	.globl	zeroed
	.p2align	2, 0x0
zeroed:
	.zero	32
	.size	zeroed, 32

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
