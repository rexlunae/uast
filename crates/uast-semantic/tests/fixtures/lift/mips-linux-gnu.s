	.text
	.abicalls
	.option	pic0
	.section	.mdebug.abi32,"",@progbits
	.nan	legacy
	.module	fp=xx
	.module	nooddspreg
	.text
	.file	"lift.c"
	.globl	sum                             # -- Begin function sum
	.p2align	2
	.type	sum,@function
	.set	nomicromips
	.set	nomips16
	.ent	sum
sum:                                    # @sum
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	blez	$5, $BB0_2
	addiu	$2, $zero, 0
$BB0_1:                                 # =>This Inner Loop Header: Depth=1
	lw	$1, 0($4)
	addu	$2, $1, $2
	addiu	$5, $5, -1
	bnez	$5, $BB0_1
	addiu	$4, $4, 4
$BB0_2:
	jr	$ra
	nop
	.set	at
	.set	macro
	.set	reorder
	.end	sum
$func_end0:
	.size	sum, ($func_end0)-sum
                                        # -- End function
	.globl	scale                           # -- Begin function scale
	.p2align	2
	.type	scale,@function
	.set	nomicromips
	.set	nomips16
	.ent	scale
scale:                                  # @scale
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	sltiu	$1, $4, 101
	bnez	$1, $BB1_2
	nop
# %bb.1:
	sllv	$1, $4, $5
	srl	$2, $4, 3
	jr	$ra
	xor	$2, $1, $2
$BB1_2:
	sll	$1, $4, 1
	addu	$1, $1, $4
	jr	$ra
	addiu	$2, $1, 7
	.set	at
	.set	macro
	.set	reorder
	.end	scale
$func_end1:
	.size	scale, ($func_end1)-scale
                                        # -- End function
	.globl	widen                           # -- Begin function widen
	.p2align	2
	.type	widen,@function
	.set	nomicromips
	.set	nomips16
	.ent	widen
widen:                                  # @widen
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	addu	$1, $5, $4
	jr	$ra
	subu	$2, $1, $6
	.set	at
	.set	macro
	.set	reorder
	.end	widen
$func_end2:
	.size	widen, ($func_end2)-widen
                                        # -- End function
	.globl	clamp                           # -- Begin function clamp
	.p2align	2
	.type	clamp,@function
	.set	nomicromips
	.set	nomips16
	.ent	clamp
clamp:                                  # @clamp
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	slt	$1, $4, $6
	movn	$6, $4, $1
	slt	$1, $4, $5
	movn	$6, $5, $1
	jr	$ra
	move	$2, $6
	.set	at
	.set	macro
	.set	reorder
	.end	clamp
$func_end3:
	.size	clamp, ($func_end3)-clamp
                                        # -- End function
	.globl	call_twice                      # -- Begin function call_twice
	.p2align	2
	.type	call_twice,@function
	.set	nomicromips
	.set	nomips16
	.ent	call_twice
call_twice:                             # @call_twice
	.frame	$sp,32,$ra
	.mask 	0x80030000,-4
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	addiu	$sp, $sp, -32
	sw	$ra, 28($sp)                    # 4-byte Folded Spill
	sw	$17, 24($sp)                    # 4-byte Folded Spill
	sw	$16, 20($sp)                    # 4-byte Folded Spill
	jal	external
	move	$16, $4
	move	$17, $2
	jal	external
	addiu	$4, $16, 1
	addu	$2, $2, $17
	lw	$16, 20($sp)                    # 4-byte Folded Reload
	lw	$17, 24($sp)                    # 4-byte Folded Reload
	lw	$ra, 28($sp)                    # 4-byte Folded Reload
	jr	$ra
	addiu	$sp, $sp, 32
	.set	at
	.set	macro
	.set	reorder
	.end	call_twice
$func_end4:
	.size	call_twice, ($func_end4)-call_twice
                                        # -- End function
	.globl	copy                            # -- Begin function copy
	.p2align	2
	.type	copy,@function
	.set	nomicromips
	.set	nomips16
	.ent	copy
copy:                                   # @copy
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	beqz	$6, $BB5_2
	nop
$BB5_1:                                 # =>This Inner Loop Header: Depth=1
	lbu	$1, 0($5)
	sb	$1, 0($4)
	addiu	$4, $4, 1
	addiu	$6, $6, -1
	bnez	$6, $BB5_1
	addiu	$5, $5, 1
$BB5_2:
	jr	$ra
	nop
	.set	at
	.set	macro
	.set	reorder
	.end	copy
$func_end5:
	.size	copy, ($func_end5)-copy
                                        # -- End function
	.globl	count_bits                      # -- Begin function count_bits
	.p2align	2
	.type	count_bits,@function
	.set	nomicromips
	.set	nomips16
	.ent	count_bits
count_bits:                             # @count_bits
	.frame	$sp,0,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	beqz	$4, $BB6_2
	addiu	$2, $zero, 0
$BB6_1:                                 # =>This Inner Loop Header: Depth=1
	andi	$1, $4, 1
	addu	$2, $2, $1
	srl	$1, $4, 1
	sltiu	$3, $4, 2
	beqz	$3, $BB6_1
	move	$4, $1
$BB6_2:
	jr	$ra
	nop
	.set	at
	.set	macro
	.set	reorder
	.end	count_bits
$func_end6:
	.size	count_bits, ($func_end6)-count_bits
                                        # -- End function
	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
	.text
