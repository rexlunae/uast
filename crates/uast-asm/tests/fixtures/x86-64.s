	.text
	.file	"t.c"
	.globl	f                               # -- Begin function f
	.p2align	4, 0x90
	.type	f,@function
f:                                      # @f
# %bb.0:
	testl	%esi, %esi
	jle	.LBB0_1
# %bb.2:
	movl	%esi, %ecx
	cmpl	$8, %esi
	jb	.LBB0_4
# %bb.3:
	leaq	-5(%rcx), %rax
	cmpq	$-4, %rax
	jb	.LBB0_4
	.p2align	4, 0x90
.LBB0_11:                               # =>This Inner Loop Header: Depth=1
	jmp	.LBB0_11
.LBB0_1:
	xorl	%eax, %eax
	retq
.LBB0_4:
	cmpl	$1, %esi
	jne	.LBB0_9
# %bb.5:
	xorl	%edx, %edx
	xorl	%eax, %eax
	jmp	.LBB0_6
.LBB0_9:
	movl	%ecx, %esi
	andl	$2147483646, %esi               # imm = 0x7FFFFFFE
	xorl	%edx, %edx
	leaq	g(%rip), %r8
	xorl	%eax, %eax
	.p2align	4, 0x90
.LBB0_10:                               # =>This Inner Loop Header: Depth=1
	movl	(%rdi,%rdx,4), %r9d
	movl	4(%rdi,%rdx,4), %r10d
	leal	(%r9,%r9,2), %r9d
	movl	%edx, %r11d
	andl	$2, %r11d
	addl	(%r8,%r11,4), %eax
	addl	%r9d, %eax
	leal	1(%rdx), %r9d
	andl	$3, %r9d
	addl	(%r8,%r9,4), %eax
	leal	(%r10,%r10,2), %r9d
	addl	%r9d, %eax
	addq	$2, %rdx
	cmpq	%rdx, %rsi
	jne	.LBB0_10
.LBB0_6:
	testb	$1, %cl
	je	.LBB0_8
# %bb.7:
	movl	(%rdi,%rdx,4), %ecx
	leal	(%rcx,%rcx,2), %ecx
	andl	$3, %edx
	leaq	g(%rip), %rsi
	addl	(%rsi,%rdx,4), %eax
	addl	%ecx, %eax
.LBB0_8:
	retq
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
                                        # -- End function
	.type	g,@object                       # @g
	.bss
	.globl	g
	.p2align	4, 0x0
g:
	.zero	16
	.size	g, 16

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
