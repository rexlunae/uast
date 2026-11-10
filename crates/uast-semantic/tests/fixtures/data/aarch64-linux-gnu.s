	.text
	.file	"data.c"
	.globl	bump                            // -- Begin function bump
	.p2align	2
	.type	bump,@function
bump:                                   // @bump
// %bb.0:
	adrp	x8, counter
	ldr	w9, [x8, :lo12:counter]
	add	w0, w9, w0
	str	w0, [x8, :lo12:counter]
	ret
.Lfunc_end0:
	.size	bump, .Lfunc_end0-bump
                                        // -- End function
	.globl	lookup                          // -- Begin function lookup
	.p2align	2
	.type	lookup,@function
lookup:                                 // @lookup
// %bb.0:
	and	w8, w0, #0x3
	adrp	x9, table
	add	x9, x9, :lo12:table
	ldr	w0, [x9, w8, uxtw #2]
	ret
.Lfunc_end1:
	.size	lookup, .Lfunc_end1-lookup
                                        // -- End function
	.globl	sum_bytes                       // -- Begin function sum_bytes
	.p2align	2
	.type	sum_bytes,@function
sum_bytes:                              // @sum_bytes
// %bb.0:
	adrp	x8, bytes
	add	x8, x8, :lo12:bytes
	ldrb	w9, [x8]
	ldrb	w10, [x8, #1]
	ldrb	w8, [x8, #2]
	add	w9, w10, w9
	add	w0, w9, w8
	ret
.Lfunc_end2:
	.size	sum_bytes, .Lfunc_end2-sum_bytes
                                        // -- End function
	.globl	store                           // -- Begin function store
	.p2align	2
	.type	store,@function
store:                                  // @store
// %bb.0:
	and	w8, w0, #0x7
	adrp	x9, zeroed
	add	x9, x9, :lo12:zeroed
	str	w1, [x9, w8, uxtw #2]
	ldr	w8, [x9]
	add	w0, w8, w1
	ret
.Lfunc_end3:
	.size	store, .Lfunc_end3-store
                                        // -- End function
	.globl	get_big                         // -- Begin function get_big
	.p2align	2
	.type	get_big,@function
get_big:                                // @get_big
// %bb.0:
	adrp	x8, big
	ldr	x0, [x8, :lo12:big]
	ret
.Lfunc_end4:
	.size	get_big, .Lfunc_end4-get_big
                                        // -- End function
	.globl	nth_char                        // -- Begin function nth_char
	.p2align	2
	.type	nth_char,@function
nth_char:                               // @nth_char
// %bb.0:
                                        // kill: def $w0 killed $w0 def $x0
	and	x8, x0, #0x1
	adrp	x9, greeting
	add	x9, x9, :lo12:greeting
	ldrb	w0, [x9, x8]
	ret
.Lfunc_end5:
	.size	nth_char, .Lfunc_end5-nth_char
                                        // -- End function
	.type	counter,@object                 // @counter
	.data
	.globl	counter
	.p2align	2, 0x0
counter:
	.word	5                               // 0x5
	.size	counter, 4

	.type	table,@object                   // @table
	.section	.rodata,"a",@progbits
	.globl	table
	.p2align	2, 0x0
table:
	.word	10                              // 0xa
	.word	20                              // 0x14
	.word	30                              // 0x1e
	.word	40                              // 0x28
	.size	table, 16

	.type	bytes,@object                   // @bytes
	.data
	.globl	bytes
	.p2align	2, 0x0
bytes:
	.ascii	"\001\002\377"
	.size	bytes, 3

	.type	big,@object                     // @big
	.globl	big
	.p2align	3, 0x0
big:
	.xword	4886718345                      // 0x123456789
	.size	big, 8

	.type	greeting,@object                // @greeting
	.section	.rodata,"a",@progbits
	.globl	greeting
greeting:
	.asciz	"hi"
	.size	greeting, 3

	.type	zeroed,@object                  // @zeroed
	.bss
	.globl	zeroed
	.p2align	2, 0x0
zeroed:
	.zero	32
	.size	zeroed, 32

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
