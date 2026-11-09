	.text
	.file	"t.c"
	.globl	f                               ; -- Begin function f
	.p2align	1
	.type	f,@function
f:                                      ; @f
; %bb.0:
	push	r7
	push	r8
	push	r9
	push	r10
	mov	r13, r10
	mov	r12, r9
	cmp	#1, r10
	jl	.LBB0_3
; %bb.1:
	clr	r7
	clr	r8
.LBB0_2:                                ; =>This Inner Loop Header: Depth=1
	mov	@r9+, r12
	mov	#3, r13
	call	#__mspabi_mpyi
	mov	r7, r13
	and	#3, r13
	add	r13, r13
	add	g(r13), r8
	add	r12, r8
	inc	r7
	cmp	r7, r10
	jne	.LBB0_2
	jmp	.LBB0_4
.LBB0_3:
	clr	r8
.LBB0_4:
	mov	r8, r12
	pop	r10
	pop	r9
	pop	r8
	pop	r7
	ret
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
                                        ; -- End function
	.type	g,@object                       ; @g
	.section	.bss,"aw",@nobits
	.globl	g
	.p2align	1, 0x0
g:
	.zero	8
	.size	g, 8

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
