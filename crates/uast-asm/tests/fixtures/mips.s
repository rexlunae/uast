	.text
	.abicalls
	.section	.mdebug.abi32,"",@progbits
	.nan	legacy
	.module	fp=xx
	.module	nooddspreg
	.text
	.file	"t.c"
	.globl	f                               # -- Begin function f
	.p2align	2
	.type	f,@function
	.set	nomicromips
	.set	nomips16
	.ent	f
f:                                      # @f
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	lui	$2, %hi(_gp_disp)
	addiu	$2, $2, %lo(_gp_disp)
	blez	$5, $BB0_4
	addu	$2, $2, $25
# %bb.1:
	addiu	$3, $zero, 0
	lw	$6, %got(g)($2)
	addiu	$2, $zero, 0
$BB0_2:                                 # =>This Inner Loop Header: Depth=1
	lw	$1, 0($4)
	sll	$7, $1, 1
	addu	$1, $7, $1
	andi	$7, $3, 3
	sll	$7, $7, 2
	addu	$7, $6, $7
	lw	$7, 0($7)
	addu	$2, $7, $2
	addu	$2, $2, $1
	addiu	$3, $3, 1
	bne	$5, $3, $BB0_2
	addiu	$4, $4, 4
# %bb.3:
	jr	$ra
	nop
$BB0_4:
	jr	$ra
	addiu	$2, $zero, 0
	.set	at
	.set	macro
	.set	reorder
	.end	f
$func_end0:
	.size	f, ($func_end0)-f
                                        # -- End function
	.type	g,@object                       # @g
	.bss
	.globl	g
	.p2align	2, 0x0
g:
	.space	16
	.size	g, 16

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
	.text
