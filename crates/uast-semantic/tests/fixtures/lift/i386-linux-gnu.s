	.text
	.file	"lift.c"
	.globl	sum                             # -- Begin function sum
	.p2align	4, 0x90
	.type	sum,@function
sum:                                    # @sum
# %bb.0:
	pushl	%esi
	movl	12(%esp), %ecx
	testl	%ecx, %ecx
	jle	.LBB0_1
# %bb.3:
	movl	8(%esp), %edx
	xorl	%esi, %esi
	xorl	%eax, %eax
	.p2align	4, 0x90
.LBB0_4:                                # =>This Inner Loop Header: Depth=1
	addl	(%edx,%esi,4), %eax
	incl	%esi
	cmpl	%esi, %ecx
	jne	.LBB0_4
# %bb.2:
	popl	%esi
	retl
.LBB0_1:
	xorl	%eax, %eax
	popl	%esi
	retl
.Lfunc_end0:
	.size	sum, .Lfunc_end0-sum
                                        # -- End function
	.globl	scale                           # -- Begin function scale
	.p2align	4, 0x90
	.type	scale,@function
scale:                                  # @scale
# %bb.0:
	movl	4(%esp), %eax
	cmpl	$101, %eax
	jb	.LBB1_2
# %bb.1:
	movl	8(%esp), %ecx
	movl	%eax, %edx
                                        # kill: def $cl killed $cl killed $ecx
	shll	%cl, %edx
	shrl	$3, %eax
	xorl	%edx, %eax
	retl
.LBB1_2:
	leal	(%eax,%eax,2), %eax
	addl	$7, %eax
	retl
.Lfunc_end1:
	.size	scale, .Lfunc_end1-scale
                                        # -- End function
	.globl	widen                           # -- Begin function widen
	.p2align	4, 0x90
	.type	widen,@function
widen:                                  # @widen
# %bb.0:
	movzbl	12(%esp), %ecx
	movswl	8(%esp), %eax
	addl	4(%esp), %eax
	subl	%ecx, %eax
	retl
.Lfunc_end2:
	.size	widen, .Lfunc_end2-widen
                                        # -- End function
	.globl	clamp                           # -- Begin function clamp
	.p2align	4, 0x90
	.type	clamp,@function
clamp:                                  # @clamp
# %bb.0:
	movl	8(%esp), %ecx
	movl	12(%esp), %eax
	movl	4(%esp), %edx
	cmpl	%eax, %edx
	cmovll	%edx, %eax
	cmpl	%ecx, %edx
	cmovll	%ecx, %eax
	retl
.Lfunc_end3:
	.size	clamp, .Lfunc_end3-clamp
                                        # -- End function
	.globl	call_twice                      # -- Begin function call_twice
	.p2align	4, 0x90
	.type	call_twice,@function
call_twice:                             # @call_twice
# %bb.0:
	pushl	%edi
	pushl	%esi
	pushl	%eax
	movl	16(%esp), %edi
	movl	%edi, (%esp)
	calll	external
	movl	%eax, %esi
	incl	%edi
	movl	%edi, (%esp)
	calll	external
	addl	%esi, %eax
	addl	$4, %esp
	popl	%esi
	popl	%edi
	retl
.Lfunc_end4:
	.size	call_twice, .Lfunc_end4-call_twice
                                        # -- End function
	.globl	copy                            # -- Begin function copy
	.p2align	4, 0x90
	.type	copy,@function
copy:                                   # @copy
# %bb.0:
	pushl	%ebx
	pushl	%esi
	movl	20(%esp), %eax
	testl	%eax, %eax
	je	.LBB5_3
# %bb.1:
	movl	16(%esp), %ecx
	movl	12(%esp), %edx
	xorl	%esi, %esi
	.p2align	4, 0x90
.LBB5_2:                                # =>This Inner Loop Header: Depth=1
	movzbl	(%ecx,%esi), %ebx
	movb	%bl, (%edx,%esi)
	incl	%esi
	cmpl	%esi, %eax
	jne	.LBB5_2
.LBB5_3:
	popl	%esi
	popl	%ebx
	retl
.Lfunc_end5:
	.size	copy, .Lfunc_end5-copy
                                        # -- End function
	.globl	count_bits                      # -- Begin function count_bits
	.p2align	4, 0x90
	.type	count_bits,@function
count_bits:                             # @count_bits
# %bb.0:
	pushl	%esi
	movl	8(%esp), %ecx
	xorl	%eax, %eax
	testl	%ecx, %ecx
	je	.LBB6_3
# %bb.1:
	movl	%ecx, %edx
	.p2align	4, 0x90
.LBB6_2:                                # =>This Inner Loop Header: Depth=1
	movl	%ecx, %esi
	andl	$1, %esi
	addl	%esi, %eax
	shrl	%edx
	cmpl	$1, %ecx
	movl	%edx, %ecx
	ja	.LBB6_2
.LBB6_3:
	popl	%esi
	retl
.Lfunc_end6:
	.size	count_bits, .Lfunc_end6-count_bits
                                        # -- End function
	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
