	.text
	.file	"lift.c"
	.globl	sum                             # -- Begin function sum
	.p2align	4, 0x90
	.type	sum,@function
sum:                                    # @sum
# %bb.0:
	testl	%esi, %esi
	jle	.LBB0_1
# %bb.3:
	movl	%esi, %ecx
	xorl	%edx, %edx
	xorl	%eax, %eax
	.p2align	4, 0x90
.LBB0_4:                                # =>This Inner Loop Header: Depth=1
	addl	(%rdi,%rdx,4), %eax
	incq	%rdx
	cmpq	%rdx, %rcx
	jne	.LBB0_4
# %bb.2:
	retq
.LBB0_1:
	xorl	%eax, %eax
	retq
.Lfunc_end0:
	.size	sum, .Lfunc_end0-sum
                                        # -- End function
	.globl	scale                           # -- Begin function scale
	.p2align	4, 0x90
	.type	scale,@function
scale:                                  # @scale
# %bb.0:
	movl	%edi, %eax
	cmpl	$101, %edi
	jb	.LBB1_2
# %bb.1:
	movl	%eax, %edx
	movl	%esi, %ecx
	shll	%cl, %edx
	shrl	$3, %eax
	xorl	%edx, %eax
                                        # kill: def $eax killed $eax killed $rax
	retq
.LBB1_2:
	leal	(%rax,%rax,2), %eax
	addl	$7, %eax
                                        # kill: def $eax killed $eax killed $rax
	retq
.Lfunc_end1:
	.size	scale, .Lfunc_end1-scale
                                        # -- End function
	.globl	widen                           # -- Begin function widen
	.p2align	4, 0x90
	.type	widen,@function
widen:                                  # @widen
# %bb.0:
	movslq	%edi, %rcx
	movslq	%esi, %rax
	addq	%rcx, %rax
	movl	%edx, %ecx
	subq	%rcx, %rax
	retq
.Lfunc_end2:
	.size	widen, .Lfunc_end2-widen
                                        # -- End function
	.globl	clamp                           # -- Begin function clamp
	.p2align	4, 0x90
	.type	clamp,@function
clamp:                                  # @clamp
# %bb.0:
	movl	%edx, %eax
	cmpl	%edx, %edi
	cmovll	%edi, %eax
	cmpl	%esi, %edi
	cmovll	%esi, %eax
	retq
.Lfunc_end3:
	.size	clamp, .Lfunc_end3-clamp
                                        # -- End function
	.globl	call_twice                      # -- Begin function call_twice
	.p2align	4, 0x90
	.type	call_twice,@function
call_twice:                             # @call_twice
# %bb.0:
	pushq	%rbp
	pushq	%rbx
	pushq	%rax
	movl	%edi, %ebx
	callq	external
	movl	%eax, %ebp
	incl	%ebx
	movl	%ebx, %edi
	callq	external
	addl	%ebp, %eax
	addq	$8, %rsp
	popq	%rbx
	popq	%rbp
	retq
.Lfunc_end4:
	.size	call_twice, .Lfunc_end4-call_twice
                                        # -- End function
	.globl	copy                            # -- Begin function copy
	.p2align	4, 0x90
	.type	copy,@function
copy:                                   # @copy
# %bb.0:
	testl	%edx, %edx
	je	.LBB5_3
# %bb.1:
	movl	%edx, %eax
	xorl	%ecx, %ecx
	.p2align	4, 0x90
.LBB5_2:                                # =>This Inner Loop Header: Depth=1
	movzbl	(%rsi,%rcx), %edx
	movb	%dl, (%rdi,%rcx)
	incq	%rcx
	cmpl	%ecx, %eax
	jne	.LBB5_2
.LBB5_3:
	retq
.Lfunc_end5:
	.size	copy, .Lfunc_end5-copy
                                        # -- End function
	.globl	count_bits                      # -- Begin function count_bits
	.p2align	4, 0x90
	.type	count_bits,@function
count_bits:                             # @count_bits
# %bb.0:
	xorl	%eax, %eax
	testl	%edi, %edi
	je	.LBB6_3
# %bb.1:
	movl	%edi, %ecx
	.p2align	4, 0x90
.LBB6_2:                                # =>This Inner Loop Header: Depth=1
	movl	%edi, %edx
	andl	$1, %edx
	addl	%edx, %eax
	shrl	%ecx
	cmpl	$1, %edi
	movl	%ecx, %edi
	ja	.LBB6_2
.LBB6_3:
	retq
.Lfunc_end6:
	.size	count_bits, .Lfunc_end6-count_bits
                                        # -- End function
	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
