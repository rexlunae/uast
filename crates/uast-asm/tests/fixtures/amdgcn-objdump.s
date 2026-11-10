
kernels.o:	file format elf64-amdgpu

Disassembly of section .text:

0000000000000000 <scale>:
	s_load_b64 s[2:3], s[0:1], 0x10                            // 000000000000: F4040080 F8000010
	v_lshl_add_u32 v0, s15, 6, v0                              // 000000000008: D6460000 04010C0F
	s_waitcnt lgkmcnt(0)                                       // 000000000010: BF89FC07
	s_delay_alu instid0(VALU_DEP_1)                            // 000000000014: BF870001
	v_cmp_gt_i32_e32 vcc_lo, s3, v0                            // 000000000018: 7C880003
	s_and_saveexec_b32 s3, vcc_lo                              // 00000000001C: BE83206A
	s_cbranch_execz 21                                         // 000000000020: BFA50015 <scale+0x78>
	s_load_b128 s[4:7], s[0:1], null                           // 000000000024: F4080100 F8000000
	v_ashrrev_i32_e32 v1, 31, v0                               // 00000000002C: 3402009F
	s_delay_alu instid0(VALU_DEP_1) | instskip(SKIP_1) | instid1(VALU_DEP_1)// 000000000030: BF8700A1
	v_lshlrev_b64 v[0:1], 2, v[0:1]                            // 000000000034: D73C0000 00020082
	s_waitcnt lgkmcnt(0)                                       // 00000000003C: BF89FC07
	v_add_co_u32 v2, vcc_lo, s6, v0                            // 000000000040: D7006A02 00020006
	s_delay_alu instid0(VALU_DEP_2)                            // 000000000048: BF870002
	v_add_co_ci_u32_e32 v3, vcc_lo, s7, v1, vcc_lo             // 00000000004C: 40060207
	v_add_co_u32 v0, vcc_lo, s4, v0                            // 000000000050: D7006A00 00020004
	v_add_co_ci_u32_e32 v1, vcc_lo, s5, v1, vcc_lo             // 000000000058: 40020205
	global_load_b32 v2, v[2:3], off                            // 00000000005C: DC520000 027C0002
	s_waitcnt vmcnt(0)                                         // 000000000064: BF8903F7
	v_fmaak_f32 v2, s2, v2, 0x40200000                         // 000000000068: 5A040402 40200000
	global_store_b32 v[0:1], v2, off                           // 000000000070: DC6A0000 007C0200
	s_nop 0                                                    // 000000000078: BF800000
	s_sendmsg sendmsg(MSG_DEALLOC_VGPRS)                       // 00000000007C: BFB60003
	s_endpgm                                                   // 000000000080: BFB00000
	s_nop 0                                                    // 000000000084: BF800000
	s_nop 0                                                    // 000000000088: BF800000
	s_nop 0                                                    // 00000000008C: BF800000
	s_nop 0                                                    // 000000000090: BF800000
	s_nop 0                                                    // 000000000094: BF800000
	s_nop 0                                                    // 000000000098: BF800000
	s_nop 0                                                    // 00000000009C: BF800000
	s_nop 0                                                    // 0000000000A0: BF800000
	s_nop 0                                                    // 0000000000A4: BF800000
	s_nop 0                                                    // 0000000000A8: BF800000
	s_nop 0                                                    // 0000000000AC: BF800000
	s_nop 0                                                    // 0000000000B0: BF800000
	s_nop 0                                                    // 0000000000B4: BF800000
	s_nop 0                                                    // 0000000000B8: BF800000
	s_nop 0                                                    // 0000000000BC: BF800000
	s_nop 0                                                    // 0000000000C0: BF800000
	s_nop 0                                                    // 0000000000C4: BF800000
	s_nop 0                                                    // 0000000000C8: BF800000
	s_nop 0                                                    // 0000000000CC: BF800000
	s_nop 0                                                    // 0000000000D0: BF800000
	s_nop 0                                                    // 0000000000D4: BF800000
	s_nop 0                                                    // 0000000000D8: BF800000
	s_nop 0                                                    // 0000000000DC: BF800000
	s_nop 0                                                    // 0000000000E0: BF800000
	s_nop 0                                                    // 0000000000E4: BF800000
	s_nop 0                                                    // 0000000000E8: BF800000
	s_nop 0                                                    // 0000000000EC: BF800000
	s_nop 0                                                    // 0000000000F0: BF800000
	s_nop 0                                                    // 0000000000F4: BF800000
	s_nop 0                                                    // 0000000000F8: BF800000
	s_nop 0                                                    // 0000000000FC: BF800000

0000000000000100 <sum>:
	s_clause 0x1                                               // 000000000100: BF850001
	s_load_b32 s5, s[0:1], 0x10                                // 000000000104: F4000140 F8000010
	s_load_b128 s[0:3], s[0:1], null                           // 00000000010C: F4080000 F8000000
	s_mov_b32 s4, 0                                            // 000000000114: BE840080
	s_waitcnt lgkmcnt(0)                                       // 000000000118: BF89FC07
	s_cmp_lt_i32 s5, 1                                         // 00000000011C: BF048105
	s_cbranch_scc1 12                                          // 000000000120: BFA2000C <sum+0x54>
	s_load_b32 s6, s[2:3], null                                // 000000000124: F4000181 F8000000
	s_add_i32 s5, s5, -1                                       // 00000000012C: 8105C105
	s_waitcnt lgkmcnt(0)                                       // 000000000130: BF89FC07
	s_xor_b32 s6, s6, 0x12345                                  // 000000000134: 8D06FF06 00012345
	s_delay_alu instid0(SALU_CYCLE_1)                          // 00000000013C: BF870009
	s_add_i32 s4, s6, s4                                       // 000000000140: 81040406
	s_add_u32 s2, s2, 4                                        // 000000000144: 80028402
	s_addc_u32 s3, s3, 0                                       // 000000000148: 82038003
	s_cmp_eq_u32 s5, 0                                         // 00000000014C: BF068005
	s_cbranch_scc0 65524                                       // 000000000150: BFA1FFF4 <sum+0x24>
	v_dual_mov_b32 v0, 0 :: v_dual_mov_b32 v1, s4              // 000000000154: CA100080 00000004
	global_store_b32 v0, v1, s[0:1]                            // 00000000015C: DC6A0000 00000100
	s_nop 0                                                    // 000000000164: BF800000
	s_sendmsg sendmsg(MSG_DEALLOC_VGPRS)                       // 000000000168: BFB60003
	s_endpgm                                                   // 00000000016C: BFB00000
	s_code_end                                                 // 000000000170: BF9F0000
	s_code_end                                                 // 000000000174: BF9F0000
	s_code_end                                                 // 000000000178: BF9F0000
	s_code_end                                                 // 00000000017C: BF9F0000
	s_code_end                                                 // 000000000180: BF9F0000
	s_code_end                                                 // 000000000184: BF9F0000
	s_code_end                                                 // 000000000188: BF9F0000
	s_code_end                                                 // 00000000018C: BF9F0000
	s_code_end                                                 // 000000000190: BF9F0000
	s_code_end                                                 // 000000000194: BF9F0000
	s_code_end                                                 // 000000000198: BF9F0000
	s_code_end                                                 // 00000000019C: BF9F0000
	s_code_end                                                 // 0000000001A0: BF9F0000
	s_code_end                                                 // 0000000001A4: BF9F0000
	s_code_end                                                 // 0000000001A8: BF9F0000
	s_code_end                                                 // 0000000001AC: BF9F0000
	s_code_end                                                 // 0000000001B0: BF9F0000
	s_code_end                                                 // 0000000001B4: BF9F0000
	s_code_end                                                 // 0000000001B8: BF9F0000
	s_code_end                                                 // 0000000001BC: BF9F0000
	s_code_end                                                 // 0000000001C0: BF9F0000
	s_code_end                                                 // 0000000001C4: BF9F0000
	s_code_end                                                 // 0000000001C8: BF9F0000
	s_code_end                                                 // 0000000001CC: BF9F0000
	s_code_end                                                 // 0000000001D0: BF9F0000
	s_code_end                                                 // 0000000001D4: BF9F0000
	s_code_end                                                 // 0000000001D8: BF9F0000
	s_code_end                                                 // 0000000001DC: BF9F0000
	s_code_end                                                 // 0000000001E0: BF9F0000
	s_code_end                                                 // 0000000001E4: BF9F0000
	s_code_end                                                 // 0000000001E8: BF9F0000
	s_code_end                                                 // 0000000001EC: BF9F0000
	s_code_end                                                 // 0000000001F0: BF9F0000
	s_code_end                                                 // 0000000001F4: BF9F0000
	s_code_end                                                 // 0000000001F8: BF9F0000
	s_code_end                                                 // 0000000001FC: BF9F0000
	s_code_end                                                 // 000000000200: BF9F0000
	s_code_end                                                 // 000000000204: BF9F0000
	s_code_end                                                 // 000000000208: BF9F0000
	s_code_end                                                 // 00000000020C: BF9F0000
	s_code_end                                                 // 000000000210: BF9F0000
	s_code_end                                                 // 000000000214: BF9F0000
	s_code_end                                                 // 000000000218: BF9F0000
	s_code_end                                                 // 00000000021C: BF9F0000
	s_code_end                                                 // 000000000220: BF9F0000
	s_code_end                                                 // 000000000224: BF9F0000
	s_code_end                                                 // 000000000228: BF9F0000
	s_code_end                                                 // 00000000022C: BF9F0000
	s_code_end                                                 // 000000000230: BF9F0000
	s_code_end                                                 // 000000000234: BF9F0000
	s_code_end                                                 // 000000000238: BF9F0000
	s_code_end                                                 // 00000000023C: BF9F0000
	s_code_end                                                 // 000000000240: BF9F0000
	s_code_end                                                 // 000000000244: BF9F0000
	s_code_end                                                 // 000000000248: BF9F0000
	s_code_end                                                 // 00000000024C: BF9F0000
	s_code_end                                                 // 000000000250: BF9F0000
	s_code_end                                                 // 000000000254: BF9F0000
	s_code_end                                                 // 000000000258: BF9F0000
	s_code_end                                                 // 00000000025C: BF9F0000
	s_code_end                                                 // 000000000260: BF9F0000
	s_code_end                                                 // 000000000264: BF9F0000
	s_code_end                                                 // 000000000268: BF9F0000
	s_code_end                                                 // 00000000026C: BF9F0000
	s_code_end                                                 // 000000000270: BF9F0000
	s_code_end                                                 // 000000000274: BF9F0000
	s_code_end                                                 // 000000000278: BF9F0000
	s_code_end                                                 // 00000000027C: BF9F0000
	s_code_end                                                 // 000000000280: BF9F0000
	s_code_end                                                 // 000000000284: BF9F0000
	s_code_end                                                 // 000000000288: BF9F0000
	s_code_end                                                 // 00000000028C: BF9F0000
	s_code_end                                                 // 000000000290: BF9F0000
	s_code_end                                                 // 000000000294: BF9F0000
	s_code_end                                                 // 000000000298: BF9F0000
	s_code_end                                                 // 00000000029C: BF9F0000
	s_code_end                                                 // 0000000002A0: BF9F0000
	s_code_end                                                 // 0000000002A4: BF9F0000
	s_code_end                                                 // 0000000002A8: BF9F0000
	s_code_end                                                 // 0000000002AC: BF9F0000
	s_code_end                                                 // 0000000002B0: BF9F0000
	s_code_end                                                 // 0000000002B4: BF9F0000
	s_code_end                                                 // 0000000002B8: BF9F0000
	s_code_end                                                 // 0000000002BC: BF9F0000
	s_code_end                                                 // 0000000002C0: BF9F0000
	s_code_end                                                 // 0000000002C4: BF9F0000
	s_code_end                                                 // 0000000002C8: BF9F0000
	s_code_end                                                 // 0000000002CC: BF9F0000
	s_code_end                                                 // 0000000002D0: BF9F0000
	s_code_end                                                 // 0000000002D4: BF9F0000
	s_code_end                                                 // 0000000002D8: BF9F0000
	s_code_end                                                 // 0000000002DC: BF9F0000
	s_code_end                                                 // 0000000002E0: BF9F0000
	s_code_end                                                 // 0000000002E4: BF9F0000
	s_code_end                                                 // 0000000002E8: BF9F0000
	s_code_end                                                 // 0000000002EC: BF9F0000
	s_code_end                                                 // 0000000002F0: BF9F0000
	s_code_end                                                 // 0000000002F4: BF9F0000
	s_code_end                                                 // 0000000002F8: BF9F0000
	s_code_end                                                 // 0000000002FC: BF9F0000
