	.text
	.intel_syntax noprefix
	.file	"t.c"
	.globl	f                               # -- Begin function f
	.p2align	4, 0x90
	.type	f,@function
f:                                      # @f
# %bb.0:
	test	esi, esi
	jle	.LBB0_1
# %bb.2:
	mov	ecx, esi
	cmp	esi, 8
	jb	.LBB0_4
# %bb.3:
	lea	rax, [rcx - 5]
	cmp	rax, -4
	jb	.LBB0_4
	.p2align	4, 0x90
.LBB0_11:                               # =>This Inner Loop Header: Depth=1
	jmp	.LBB0_11
.LBB0_1:
	xor	eax, eax
	ret
.LBB0_4:
	cmp	esi, 1
	jne	.LBB0_9
# %bb.5:
	xor	edx, edx
	xor	eax, eax
	jmp	.LBB0_6
.LBB0_9:
	mov	esi, ecx
	and	esi, 2147483646
	xor	edx, edx
	lea	r8, [rip + g]
	xor	eax, eax
	.p2align	4, 0x90
.LBB0_10:                               # =>This Inner Loop Header: Depth=1
	mov	r9d, dword ptr [rdi + 4*rdx]
	mov	r10d, dword ptr [rdi + 4*rdx + 4]
	lea	r9d, [r9 + 2*r9]
	mov	r11d, edx
	and	r11d, 2
	add	eax, dword ptr [r8 + 4*r11]
	add	eax, r9d
	lea	r9d, [rdx + 1]
	and	r9d, 3
	add	eax, dword ptr [r8 + 4*r9]
	lea	r9d, [r10 + 2*r10]
	add	eax, r9d
	add	rdx, 2
	cmp	rsi, rdx
	jne	.LBB0_10
.LBB0_6:
	test	cl, 1
	je	.LBB0_8
# %bb.7:
	mov	ecx, dword ptr [rdi + 4*rdx]
	lea	ecx, [rcx + 2*rcx]
	and	edx, 3
	lea	rsi, [rip + g]
	add	eax, dword ptr [rsi + 4*rdx]
	add	eax, ecx
.LBB0_8:
	ret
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
