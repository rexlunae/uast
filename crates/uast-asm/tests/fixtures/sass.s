	.headerflags	@"EF_CUDA_TEXMODE_UNIFIED EF_CUDA_64BIT_ADDRESS EF_CUDA_SM70 EF_CUDA_VIRTUAL_SM(EF_CUDA_SM70)"
	.elftype	@"ET_EXEC"


//--------------------- .text._Z3sumPfS_S_i       --------------------------
	.section	.text._Z3sumPfS_S_i,"ax",@progbits
	.sectioninfo	@"SHI_REGISTERS=10"
	.align	128
        .global         _Z3sumPfS_S_i
        .type           _Z3sumPfS_S_i,@function
        .size           _Z3sumPfS_S_i,(.L_x_1 - _Z3sumPfS_S_i)
        .other          _Z3sumPfS_S_i,@"STO_CUDA_ENTRY STV_DEFAULT"
_Z3sumPfS_S_i:
.text._Z3sumPfS_S_i:
        /*0000*/                   MOV R1, c[0x0][0x28] ;                       /* 0x00000a0000017a02 */
                                                                                /* 0x000fc40000000f00 */
        /*0010*/                   S2R R6, SR_CTAID.X ;                         /* 0x0000000000067919 */
                                                                                /* 0x000e280000002500 */
        /*0020*/                   S2R R3, SR_TID.X ;                           /* 0x0000000000037919 */
                                                                                /* 0x000e240000002100 */
        /*0030*/                   IMAD R6, R6, c[0x0][0x0], R3 ;               /* 0x0000000006067a24 */
                                                                                /* 0x001fca00078e0203 */
        /*0040*/                   ISETP.GE.AND P0, PT, R6, c[0x0][0x178], PT ; /* 0x00005e0006007a0c */
                                                                                /* 0x000fda0003f06270 */
        /*0050*/               @P0 EXIT ;                                       /* 0x000000000000094d */
                                                                                /* 0x000fea0003800000 */
        /*0060*/                   MOV R7, 0x4 ;                                /* 0x0000000400077802 */
                                                                                /* 0x000fe20000000f00 */
        /*0070*/                   IMAD.WIDE R2, R6.reuse, R7.reuse, c[0x0][0x160] ; /* 0x0000580006027625 */
                                                                                /* 0x0c0fc800078e0207 */
        /*0080*/                   IMAD.WIDE R4, R6, R7, c[0x0][0x168] ;        /* 0x00005a0006047625 */
                                                                                /* 0x000fe400078e0207 */
        /*0090*/                   LDG.E.SYS R2, [R2] ;                         /* 0x0000000002027381 */
                                                                                /* 0x000ea800001ee900 */
        /*00a0*/                   LDG.E.SYS R5, [R4+0x4] ;                     /* 0x0000040004057381 */
                                                                                /* 0x000ea200001ee900 */
        /*00b0*/                   IMAD.WIDE R6, R6, R7, c[0x0][0x170] ;        /* 0x00005c0006067625 */
                                                                                /* 0x000fe200078e0207 */
        /*00c0*/                   FADD R9, -R2, |R5| ;                         /* 0x0000000502097221 */
                                                                                /* 0x004fd00000000100 */
        /*00d0*/                   STG.E.SYS [R6], R9 ;                         /* 0x0000000906007386 */
                                                                                /* 0x000fe2000010e900 */
        /*00e0*/                   EXIT ;                                       /* 0x000000000000794d */
                                                                                /* 0x000fea0003800000 */
.L_x_0:
        /*00f0*/                   BRA `(.L_x_0);                               /* 0xfffffff000007947 */
                                                                                /* 0x000fc0000383ffff */
        /*0100*/              @!PT NOP;                                         /* 0x0000000000007918 */
                                                                                /* 0x000fc00000000000 */
.L_x_1:
