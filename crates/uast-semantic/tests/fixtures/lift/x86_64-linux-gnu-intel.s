	.text
	.intel_syntax noprefix
	.file	"lift.c"
	.globl	sum                             # -- Begin function sum
	.p2align	4, 0x90
	.type	sum,@function
sum:                                    # @sum
# %bb.0:
	test	esi, esi
	jle	.LBB0_1
# %bb.3:
	mov	ecx, esi
	xor	edx, edx
	xor	eax, eax
	.p2align	4, 0x90
.LBB0_4:                                # =>This Inner Loop Header: Depth=1
	add	eax, dword ptr [rdi + 4*rdx]
	inc	rdx
	cmp	rcx, rdx
	jne	.LBB0_4
# %bb.2:
	ret
.LBB0_1:
	xor	eax, eax
	ret
.Lfunc_end0:
	.size	sum, .Lfunc_end0-sum
                                        # -- End function
	.globl	scale                           # -- Begin function scale
	.p2align	4, 0x90
	.type	scale,@function
scale:                                  # @scale
# %bb.0:
	mov	eax, edi
	cmp	edi, 101
	jb	.LBB1_2
# %bb.1:
	mov	edx, eax
	mov	ecx, esi
	shl	edx, cl
	shr	eax, 3
	xor	eax, edx
                                        # kill: def $eax killed $eax killed $rax
	ret
.LBB1_2:
	lea	eax, [rax + 2*rax]
	add	eax, 7
                                        # kill: def $eax killed $eax killed $rax
	ret
.Lfunc_end1:
	.size	scale, .Lfunc_end1-scale
                                        # -- End function
	.globl	widen                           # -- Begin function widen
	.p2align	4, 0x90
	.type	widen,@function
widen:                                  # @widen
# %bb.0:
	movsxd	rcx, edi
	movsxd	rax, esi
	add	rax, rcx
	mov	ecx, edx
	sub	rax, rcx
	ret
.Lfunc_end2:
	.size	widen, .Lfunc_end2-widen
                                        # -- End function
	.globl	clamp                           # -- Begin function clamp
	.p2align	4, 0x90
	.type	clamp,@function
clamp:                                  # @clamp
# %bb.0:
	mov	eax, edx
	cmp	edi, edx
	cmovl	eax, edi
	cmp	edi, esi
	cmovl	eax, esi
	ret
.Lfunc_end3:
	.size	clamp, .Lfunc_end3-clamp
                                        # -- End function
	.globl	call_twice                      # -- Begin function call_twice
	.p2align	4, 0x90
	.type	call_twice,@function
call_twice:                             # @call_twice
# %bb.0:
	push	rbp
	push	rbx
	push	rax
	mov	ebx, edi
	call	external
	mov	ebp, eax
	inc	ebx
	mov	edi, ebx
	call	external
	add	eax, ebp
	add	rsp, 8
	pop	rbx
	pop	rbp
	ret
.Lfunc_end4:
	.size	call_twice, .Lfunc_end4-call_twice
                                        # -- End function
	.globl	copy                            # -- Begin function copy
	.p2align	4, 0x90
	.type	copy,@function
copy:                                   # @copy
# %bb.0:
	test	edx, edx
	je	.LBB5_3
# %bb.1:
	mov	eax, edx
	xor	ecx, ecx
	.p2align	4, 0x90
.LBB5_2:                                # =>This Inner Loop Header: Depth=1
	movzx	edx, byte ptr [rsi + rcx]
	mov	byte ptr [rdi + rcx], dl
	inc	rcx
	cmp	eax, ecx
	jne	.LBB5_2
.LBB5_3:
	ret
.Lfunc_end5:
	.size	copy, .Lfunc_end5-copy
                                        # -- End function
	.globl	count_bits                      # -- Begin function count_bits
	.p2align	4, 0x90
	.type	count_bits,@function
count_bits:                             # @count_bits
# %bb.0:
	xor	eax, eax
	test	edi, edi
	je	.LBB6_3
# %bb.1:
	mov	ecx, edi
	.p2align	4, 0x90
.LBB6_2:                                # =>This Inner Loop Header: Depth=1
	mov	edx, edi
	and	edx, 1
	add	eax, edx
	shr	ecx
	cmp	edi, 1
	mov	edi, ecx
	ja	.LBB6_2
.LBB6_3:
	ret
.Lfunc_end6:
	.size	count_bits, .Lfunc_end6-count_bits
                                        # -- End function
	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
