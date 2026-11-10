	.text
	.intel_syntax noprefix
	.file	"data.c"
	.globl	bump                            # -- Begin function bump
	.p2align	4, 0x90
	.type	bump,@function
bump:                                   # @bump
# %bb.0:
	mov	eax, edi
	add	eax, dword ptr [rip + counter]
	mov	dword ptr [rip + counter], eax
	ret
.Lfunc_end0:
	.size	bump, .Lfunc_end0-bump
                                        # -- End function
	.globl	lookup                          # -- Begin function lookup
	.p2align	4, 0x90
	.type	lookup,@function
lookup:                                 # @lookup
# %bb.0:
                                        # kill: def $edi killed $edi def $rdi
	and	edi, 3
	mov	eax, dword ptr [4*rdi + table]
	ret
.Lfunc_end1:
	.size	lookup, .Lfunc_end1-lookup
                                        # -- End function
	.globl	sum_bytes                       # -- Begin function sum_bytes
	.p2align	4, 0x90
	.type	sum_bytes,@function
sum_bytes:                              # @sum_bytes
# %bb.0:
	movzx	eax, byte ptr [rip + bytes]
	movzx	ecx, byte ptr [rip + bytes+1]
	add	ecx, eax
	movzx	eax, byte ptr [rip + bytes+2]
	add	eax, ecx
	ret
.Lfunc_end2:
	.size	sum_bytes, .Lfunc_end2-sum_bytes
                                        # -- End function
	.globl	store                           # -- Begin function store
	.p2align	4, 0x90
	.type	store,@function
store:                                  # @store
# %bb.0:
	mov	eax, esi
                                        # kill: def $edi killed $edi def $rdi
	and	edi, 7
	mov	dword ptr [4*rdi + zeroed], esi
	add	eax, dword ptr [rip + zeroed]
	ret
.Lfunc_end3:
	.size	store, .Lfunc_end3-store
                                        # -- End function
	.globl	get_big                         # -- Begin function get_big
	.p2align	4, 0x90
	.type	get_big,@function
get_big:                                # @get_big
# %bb.0:
	mov	rax, qword ptr [rip + big]
	ret
.Lfunc_end4:
	.size	get_big, .Lfunc_end4-get_big
                                        # -- End function
	.globl	nth_char                        # -- Begin function nth_char
	.p2align	4, 0x90
	.type	nth_char,@function
nth_char:                               # @nth_char
# %bb.0:
                                        # kill: def $edi killed $edi def $rdi
	and	edi, 1
	movsx	eax, byte ptr [rdi + greeting]
	ret
.Lfunc_end5:
	.size	nth_char, .Lfunc_end5-nth_char
                                        # -- End function
	.type	counter,@object                 # @counter
	.data
	.globl	counter
	.p2align	2, 0x0
counter:
	.long	5                               # 0x5
	.size	counter, 4

	.type	table,@object                   # @table
	.section	.rodata,"a",@progbits
	.globl	table
	.p2align	4, 0x0
table:
	.long	10                              # 0xa
	.long	20                              # 0x14
	.long	30                              # 0x1e
	.long	40                              # 0x28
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
	.quad	4886718345                      # 0x123456789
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
	.p2align	4, 0x0
zeroed:
	.zero	32
	.size	zeroed, 32

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
