	.text
	.abicalls
	.section	.mdebug.abi64,"",@progbits
	.nan	legacy
	.text
	.file	"lift.c"
	.globl	sum                             # -- Begin function sum
	.p2align	3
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
	blez	$5, .LBB0_4
	nop
# %bb.1:
	dext $3, $5, 0, 32
	addiu	$2, $zero, 0
.LBB0_2:                                # =>This Inner Loop Header: Depth=1
	lw	$1, 0($4)
	addu	$2, $1, $2
	daddiu	$3, $3, -1
	bnez	$3, .LBB0_2
	daddiu	$4, $4, 4
# %bb.3:
	jr	$ra
	sll	$2, $2, 0
.LBB0_4:
	addiu	$2, $zero, 0
	jr	$ra
	sll	$2, $2, 0
	.set	at
	.set	macro
	.set	reorder
	.end	sum
.Lfunc_end0:
	.size	sum, .Lfunc_end0-sum
                                        # -- End function
	.globl	scale                           # -- Begin function scale
	.p2align	3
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
	bnez	$1, .LBB1_2
	nop
# %bb.1:
	sllv	$1, $4, $5
	srl	$2, $4, 3
	xor	$2, $1, $2
	jr	$ra
	sll	$2, $2, 0
.LBB1_2:
	sll	$1, $4, 1
	addu	$1, $1, $4
	addiu	$2, $1, 7
	jr	$ra
	sll	$2, $2, 0
	.set	at
	.set	macro
	.set	reorder
	.end	scale
.Lfunc_end1:
	.size	scale, .Lfunc_end1-scale
                                        # -- End function
	.globl	widen                           # -- Begin function widen
	.p2align	3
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
	daddu	$1, $5, $4
	jr	$ra
	dsubu	$2, $1, $6
	.set	at
	.set	macro
	.set	reorder
	.end	widen
.Lfunc_end2:
	.size	widen, .Lfunc_end2-widen
                                        # -- End function
	.globl	clamp                           # -- Begin function clamp
	.p2align	3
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
	sll	$2, $6, 0
	.set	at
	.set	macro
	.set	reorder
	.end	clamp
.Lfunc_end3:
	.size	clamp, .Lfunc_end3-clamp
                                        # -- End function
	.globl	call_twice                      # -- Begin function call_twice
	.p2align	3
	.type	call_twice,@function
	.set	nomicromips
	.set	nomips16
	.ent	call_twice
call_twice:                             # @call_twice
	.frame	$sp,32,$ra
	.mask 	0x00000000,0
	.fmask	0x00000000,0
	.set	noreorder
	.set	nomacro
	.set	noat
# %bb.0:
	daddiu	$sp, $sp, -32
	sd	$ra, 24($sp)                    # 8-byte Folded Spill
	sd	$gp, 16($sp)                    # 8-byte Folded Spill
	sd	$17, 8($sp)                     # 8-byte Folded Spill
	sd	$16, 0($sp)                     # 8-byte Folded Spill
	lui	$1, %hi(%neg(%gp_rel(call_twice)))
	daddu	$1, $1, $25
	daddiu	$gp, $1, %lo(%neg(%gp_rel(call_twice)))
	ld	$25, %call16(external)($gp)
	.reloc .Ltmp0, R_MIPS_JALR, external
.Ltmp0:
	jalr	$25
	move	$16, $4
	move	$17, $2
	ld	$25, %call16(external)($gp)
	.reloc .Ltmp1, R_MIPS_JALR, external
.Ltmp1:
	jalr	$25
	addiu	$4, $16, 1
	addu	$2, $2, $17
	ld	$16, 0($sp)                     # 8-byte Folded Reload
	ld	$17, 8($sp)                     # 8-byte Folded Reload
	ld	$gp, 16($sp)                    # 8-byte Folded Reload
	ld	$ra, 24($sp)                    # 8-byte Folded Reload
	jr	$ra
	daddiu	$sp, $sp, 32
	.set	at
	.set	macro
	.set	reorder
	.end	call_twice
.Lfunc_end4:
	.size	call_twice, .Lfunc_end4-call_twice
                                        # -- End function
	.globl	copy                            # -- Begin function copy
	.p2align	3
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
	beqz	$6, .LBB5_2
	nop
.LBB5_1:                                # =>This Inner Loop Header: Depth=1
	lbu	$1, 0($5)
	sb	$1, 0($4)
	daddiu	$4, $4, 1
	addiu	$6, $6, -1
	bnez	$6, .LBB5_1
	daddiu	$5, $5, 1
.LBB5_2:
	jr	$ra
	nop
	.set	at
	.set	macro
	.set	reorder
	.end	copy
.Lfunc_end5:
	.size	copy, .Lfunc_end5-copy
                                        # -- End function
	.globl	count_bits                      # -- Begin function count_bits
	.p2align	3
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
	beqz	$4, .LBB6_2
	addiu	$2, $zero, 0
.LBB6_1:                                # =>This Inner Loop Header: Depth=1
	andi	$1, $4, 1
	addu	$2, $2, $1
	srl	$1, $4, 1
	sltiu	$3, $4, 2
	beqz	$3, .LBB6_1
	move	$4, $1
.LBB6_2:
	jr	$ra
	sll	$2, $2, 0
	.set	at
	.set	macro
	.set	reorder
	.end	count_bits
.Lfunc_end6:
	.size	count_bits, .Lfunc_end6-count_bits
                                        # -- End function
	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
	.text
