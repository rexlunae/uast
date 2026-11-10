	.text
	.abicalls
	.section	.mdebug.abi64,"",@progbits
	.nan	legacy
	.text
	.file	"data.c"
	.globl	bump                            # -- Begin function bump
	.p2align	3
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
	lui	$1, %hi(%neg(%gp_rel(bump)))
	daddu	$1, $1, $25
	daddiu	$1, $1, %lo(%neg(%gp_rel(bump)))
	ld	$1, %got_disp(counter)($1)
	lw	$2, 0($1)
	addu	$2, $2, $4
	jr	$ra
	sw	$2, 0($1)
	.set	at
	.set	macro
	.set	reorder
	.end	bump
.Lfunc_end0:
	.size	bump, .Lfunc_end0-bump
                                        # -- End function
	.globl	lookup                          # -- Begin function lookup
	.p2align	3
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
	lui	$1, %hi(%neg(%gp_rel(lookup)))
	daddu	$1, $1, $25
	daddiu	$1, $1, %lo(%neg(%gp_rel(lookup)))
	andi	$2, $4, 3
	dsll	$2, $2, 2
	ld	$1, %got_disp(table)($1)
	daddu	$1, $1, $2
	lw	$2, 0($1)
	jr	$ra
	nop
	.set	at
	.set	macro
	.set	reorder
	.end	lookup
.Lfunc_end1:
	.size	lookup, .Lfunc_end1-lookup
                                        # -- End function
	.globl	sum_bytes                       # -- Begin function sum_bytes
	.p2align	3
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
	lui	$1, %hi(%neg(%gp_rel(sum_bytes)))
	daddu	$1, $1, $25
	daddiu	$1, $1, %lo(%neg(%gp_rel(sum_bytes)))
	ld	$1, %got_disp(bytes)($1)
	lbu	$2, 0($1)
	lbu	$3, 1($1)
	addu	$2, $3, $2
	lbu	$1, 2($1)
	addu	$1, $2, $1
	jr	$ra
	dext $2, $1, 0, 32
	.set	at
	.set	macro
	.set	reorder
	.end	sum_bytes
.Lfunc_end2:
	.size	sum_bytes, .Lfunc_end2-sum_bytes
                                        # -- End function
	.globl	store                           # -- Begin function store
	.p2align	3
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
	lui	$1, %hi(%neg(%gp_rel(store)))
	daddu	$1, $1, $25
	daddiu	$1, $1, %lo(%neg(%gp_rel(store)))
	andi	$2, $4, 7
	dsll	$2, $2, 2
	ld	$1, %got_disp(zeroed)($1)
	daddu	$2, $1, $2
	sw	$5, 0($2)
	lw	$1, 0($1)
	jr	$ra
	addu	$2, $1, $5
	.set	at
	.set	macro
	.set	reorder
	.end	store
.Lfunc_end3:
	.size	store, .Lfunc_end3-store
                                        # -- End function
	.globl	get_big                         # -- Begin function get_big
	.p2align	3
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
	lui	$1, %hi(%neg(%gp_rel(get_big)))
	daddu	$1, $1, $25
	daddiu	$1, $1, %lo(%neg(%gp_rel(get_big)))
	ld	$1, %got_disp(big)($1)
	jr	$ra
	ld	$2, 0($1)
	.set	at
	.set	macro
	.set	reorder
	.end	get_big
.Lfunc_end4:
	.size	get_big, .Lfunc_end4-get_big
                                        # -- End function
	.globl	nth_char                        # -- Begin function nth_char
	.p2align	3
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
	lui	$1, %hi(%neg(%gp_rel(nth_char)))
	daddu	$1, $1, $25
	daddiu	$1, $1, %lo(%neg(%gp_rel(nth_char)))
	andi	$2, $4, 1
	ld	$1, %got_disp(greeting)($1)
	daddu	$1, $1, $2
	lb	$2, 0($1)
	jr	$ra
	nop
	.set	at
	.set	macro
	.set	reorder
	.end	nth_char
.Lfunc_end5:
	.size	nth_char, .Lfunc_end5-nth_char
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
