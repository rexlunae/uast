	.text
	.abicalls
	.option	pic0
	.section	.mdebug.abi32,"",@progbits
	.nan	legacy
	.module	fp=xx
	.module	nooddspreg
	.text
	.file	"data.c"
	.globl	bump                            # -- Begin function bump
	.p2align	2
	.type	bump,@function
	.set	nomicromips
	.set	nomips16
	.ent	bump
bump:                                   # @bump
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	lui	$1, %hi(counter)
	lw	$2, %lo(counter)($1)
	addu	$2, $2, $4
	jr	$ra
	sw	$2, %lo(counter)($1)
	.set	at
	.set	macro
	.set	reorder
	.end	bump
$func_end0:
	.size	bump, ($func_end0)-bump
                                        # -- End function
	.globl	lookup                          # -- Begin function lookup
	.p2align	2
	.type	lookup,@function
	.set	nomicromips
	.set	nomips16
	.ent	lookup
lookup:                                 # @lookup
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	lui	$1, %hi(table)
	addiu	$1, $1, %lo(table)
	andi	$2, $4, 3
	sll	$2, $2, 2
	addu	$1, $1, $2
	lw	$2, 0($1)
	jr	$ra
	nop
	.set	at
	.set	macro
	.set	reorder
	.end	lookup
$func_end1:
	.size	lookup, ($func_end1)-lookup
                                        # -- End function
	.globl	sum_bytes                       # -- Begin function sum_bytes
	.p2align	2
	.type	sum_bytes,@function
	.set	nomicromips
	.set	nomips16
	.ent	sum_bytes
sum_bytes:                              # @sum_bytes
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	lui	$1, %hi(bytes)
	lbu	$2, %lo(bytes)($1)
	addiu	$1, $1, %lo(bytes)
	lbu	$3, 1($1)
	addu	$2, $3, $2
	lbu	$1, 2($1)
	jr	$ra
	addu	$2, $2, $1
	.set	at
	.set	macro
	.set	reorder
	.end	sum_bytes
$func_end2:
	.size	sum_bytes, ($func_end2)-sum_bytes
                                        # -- End function
	.globl	store                           # -- Begin function store
	.p2align	2
	.type	store,@function
	.set	nomicromips
	.set	nomips16
	.ent	store
store:                                  # @store
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	lui	$1, %hi(zeroed)
	addiu	$2, $1, %lo(zeroed)
	andi	$3, $4, 7
	sll	$3, $3, 2
	addu	$2, $2, $3
	sw	$5, 0($2)
	lw	$1, %lo(zeroed)($1)
	jr	$ra
	addu	$2, $1, $5
	.set	at
	.set	macro
	.set	reorder
	.end	store
$func_end3:
	.size	store, ($func_end3)-store
                                        # -- End function
	.globl	get_big                         # -- Begin function get_big
	.p2align	2
	.type	get_big,@function
	.set	nomicromips
	.set	nomips16
	.ent	get_big
get_big:                                # @get_big
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	lui	$1, %hi(big)
	lw	$2, %lo(big)($1)
	addiu	$1, $1, %lo(big)
	jr	$ra
	lw	$3, 4($1)
	.set	at
	.set	macro
	.set	reorder
	.end	get_big
$func_end4:
	.size	get_big, ($func_end4)-get_big
                                        # -- End function
	.globl	nth_char                        # -- Begin function nth_char
	.p2align	2
	.type	nth_char,@function
	.set	nomicromips
	.set	nomips16
	.ent	nth_char
nth_char:                               # @nth_char
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	andi	$1, $4, 1
	lui	$2, %hi(greeting)
	addiu	$2, $2, %lo(greeting)
	addu	$1, $2, $1
	lb	$2, 0($1)
	jr	$ra
	nop
	.set	at
	.set	macro
	.set	reorder
	.end	nth_char
$func_end5:
	.size	nth_char, ($func_end5)-nth_char
                                        # -- End function
	.type	counter,@object                 # @counter
	.data
	.globl	counter
	.p2align	2, 0x0
counter:
	.4byte	5                               # 0x5
	.size	counter, 4

	.type	table,@object                   # @table
	.section	.rodata,"a",@progbits
	.globl	table
	.p2align	2, 0x0
table:
	.4byte	10                              # 0xa
	.4byte	20                              # 0x14
	.4byte	30                              # 0x1e
	.4byte	40                              # 0x28
	.size	table, 16

	.type	bytes,@object                   # @bytes
	.data
	.globl	bytes
	.p2align	2, 0x0
bytes:
	.ascii	"\001\002\377"
	.size	bytes, 3

	.type	big,@object                     # @big
	.globl	big
	.p2align	3, 0x0
big:
	.8byte	4886718345                      # 0x123456789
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
	.space	32
	.size	zeroed, 32

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
	.text
