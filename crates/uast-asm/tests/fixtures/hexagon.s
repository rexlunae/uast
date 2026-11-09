	.text
	.file	"t.c"
	.globl	f                               // -- Begin function f
	.p2align	4
	.type	f,@function
f:                                      // @f
// %bb.0:
	{
		p0 = cmp.gt(r1,#0)
		r0 = #0
		r2 = r0
		allocframe(#8)
	}
	{
		if (!p0) jump:nt .LBB0_9
		memd(r29+#0) = r17:16
	}                                       // 8-byte Folded Spill
// %bb.1:
	{
		p0 = cmp.gtu(r1,#7)
		r4 = and(r1,#7)
		r7 = #0
	}
	{
		r3 = add(pc,##g@PCREL)
		if (!p0) jump:nt .LBB0_5
	}
// %bb.2:
	{
		r8 = add(r2,#16)
		r9 = and(r1,##2147483640)
		r1 = memw(r3+#0)
	}
	{
		r9 = lsr(r9,#3)
		r6 = memw(r3+#8)
		r12 = memw(r8+#-16)
	}
	{
		r15 = add(r1,r7)
		r16 = add(r9,#-1)
		r5 = memw(r3+#4)
		r13 = memw(r8+#-12)
	}
	{
		r9 = +mpyi(r12,#3)
		p0 = cmp.gtu(r9,#1)
		r14 = r5
		r10 = memw(r8+#-8)
	}
	{
		r12 = +mpyi(r13,#3)
		r14 += add(r15,r9)
		r28 = r6
		r0 = memw(r3+#12)
	}
	{
		r28 += add(r14,r12)
		r17 = r0
		r11 = memw(r8+#-4)
		r13 = memw(r8+#0)
	}
	{
		r9 = +mpyi(r10,#3)
		r14 = memw(r8+#8)
		r15 = memw(r8+#4)
	}
	{
		r12 = +mpyi(r11,#3)
		r17 += add(r28,r9)
		r11:10 = combine(r5,r1)
	}
	{
		r10 += add(r17,r12)
		r13 = +mpyi(r13,#3)
		r9 = r6
		r12 = memw(r8+#12)
	}
	{
		r11 += add(r10,r13)
		r15 = +mpyi(r15,#3)
		r7 = add(r7,#8)
		r8 = add(r8,#32)
	}
	{
		r13 = +mpyi(r14,#3)
		r9 += add(r11,r15)
	}
	{
		loop0(.LBB0_3,r16)
		if (!p0) jump:nt .LBB0_4
	}
	.p2align	4
.LBB0_3:                                // =>This Inner Loop Header: Depth=1
	{
		r14 = r0
		r10 = r5
		r17 = r6
		r15 = memw(r8+#-16)
	}
	{
		r14 += add(r9,r13)
		r7 = add(r7,#8)
		r28 = memw(r8+#-12)
		r9 = memw(r8+#-8)
	}
	{
		r14 += mpyi(r12,#3)
		r13 = +mpyi(r15,#3)
		r15 = r1
		r12 = memw(r8+#-4)
	}
	{
		r16 = +mpyi(r28,#3)
		r9 = +mpyi(r9,#3)
		r14 = add(r1,r14)
		r11 = memw(r8+#0)
	}
	{
		r10 += add(r14,r13)
		r12 = +mpyi(r12,#3)
		r13 = r0
		r14 = memw(r8+#4)
	}
	{
		r17 += add(r10,r16)
		r10 = +mpyi(r11,#3)
		r16 = memw(r8+#8)
	}
	{
		r13 += add(r17,r9)
		r14 = +mpyi(r14,#3)
		r17 = r5
		r9 = r6
	}
	{
		r15 += add(r13,r12)
		r13 = +mpyi(r16,#3)
		r8 = add(r8,#32)
		r12 = memw(r8+#12)
	}
	{
		r17 += add(r15,r10)
	}
	{
		r9 += add(r17,r14)
		nop
	} :endloop0
.LBB0_4:
	{
		r0 += add(r9,r13)
	}
	{
		r0 += mpyi(r12,#3)
	}
.LBB0_5:
	{
		p0 = cmp.eq(r4,#0)
		if (p0.new) r17:16 = memd(r29+#0)
		if (p0.new) r31:30 = dealloc_return(r30):t:raw
	}                                       // 8-byte Folded Reload
.LBB0_6:
	{
		r1 = addasl(r2,r7,#2)
		r5 = and(r7,#3)
		r6 = add(r4,#-1)
		p0 = cmp.gtu(r4,#1)
	}
	{
		loop0(.LBB0_7,r6)
		r4 = add(r7,#1)
		r5 = memw(r3+r5<<#2)
	}
	{
		if (!p0) jump:nt .LBB0_8
		r2 = memw(r1++#4)
	}
	.p2align	4
.LBB0_7:                                // =>This Inner Loop Header: Depth=1
	{
		r0 = add(r5,r0)
		r5 = and(r4,#3)
		r4 = add(r4,#1)
	}
	{
		r0 += mpyi(r2,#3)
		r2 = memw(r1++#4)
		r5 = memw(r3+r5<<#2)
	} :endloop0
.LBB0_8:
	{
		r0 = add(r5,r0)
	}
	{
		r0 += mpyi(r2,#3)
	}
.LBB0_9:
	{
		r17:16 = memd(r29+#0)
		dealloc_return
	}                                       // 8-byte Folded Reload
.Lfunc_end0:
	.size	f, .Lfunc_end0-f
                                        // -- End function
	.type	g,@object                       // @g
	.section	.bss,"aw",@nobits
	.globl	g
	.p2align	3, 0x0
g:
	.space	16
	.size	g, 16

	.ident	"Ubuntu clang version 18.1.3 (1ubuntu1)"
	.section	".note.GNU-stack","",@progbits
	.addrsig
