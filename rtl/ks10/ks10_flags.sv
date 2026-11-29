/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The program flags, JFCL and the overflow ([manual] DPE9; docs/pl-core.md, "Parts of
// the core"). The reference is emu/ks10-core-uop, `Machine::new_flags` and
// `Machine::jfcl`.
//
// `flags` has the form of the left half of a PC word (record::flag_half):
// bit 17 OV, 16 CRY0, 15 CRY1, 14 FOV, 13 FPD, 12 USER, 11 PCU (USER IOT),
// 8 TRAP 2, 7 TRAP 1, 6 FXU, 5 NODIV; the other bits are 0.
//
// Sources. A comment that names a sheet and its chips reads that drawing of
// MP00540 [manual]: M8620-0-DPE9 rev A1.
module ks10_flags #(
    parameter logic [17:0] FLAGS_INIT = 18'd0
) (
    input  logic        clk,
    input  logic        ce,
    input  logic        clock_en,
    input  logic        pc_flags,   // SPEC/FLAGS
    input  logic        ash_test,   // SPEC/ASHOV
    input  logic        exp_test,   // SPEC/EXPTST
    // The DBM for SPEC/FLAGS. Each SPEC/FLAGS word of the microcode has DBM
    // 7 (#,,#) [microcode] (USED_* of rtl/gen/ks10_ucode_pkg.sv), so DBM bit i
    // (0 to 17) is # bit i (decision 12).
    input  logic [17:0] num,
    input  logic [3:0]  ac,
    input  logic [39:0] y,
    input  logic        carry_out,
    input  logic [1:0]  scad_00_01, // SCAD 00 and 01 of this word, for EXP TEST
    // The test port: the flags of a single-instruction program, while the
    // core is stopped (no register of spec/regmap.toml has this path yet).
    input  logic        port_we,
    input  logic [17:0] port_data,
    output logic [17:0] flags = FLAGS_INIT & 18'o774740,
    output logic        jfcl_skip,
    output logic        user,
    output logic        pcu,
    output logic        fpd,
    output logic        trap1,
    output logic        trap2,
    output logic        user_next,  // USER and PCU after this word
    output logic        pcu_next
);
  localparam logic [17:0] FLAG_BITS = 18'o774740;

  // PC word bit k is bit 17-k of the half.
  logic f_ov, f_cry0, f_cry1, f_fov, f_fpd, f_user, f_pcu, f_trap2, f_trap1, f_fxu, f_nodiv;
  assign {f_ov, f_cry0, f_cry1, f_fov, f_fpd, f_user, f_pcu} = flags[17:11];
  assign {f_trap2, f_trap1, f_fxu, f_nodiv} = flags[8:5];

  // n(i): DBM bit i with SPEC/FLAGS, else 0. DP bit k is y[37-k].
  function automatic logic nbit(input logic [17:0] nv, input int i);
    return nv[17-i];
  endfunction
  logic [17:0] n;
  assign n = pc_flags ? num : 18'd0;
  logic [17:0] flags_next;
  assign user_next = flags_next[17-5];
  assign pcu_next = flags_next[17-6];
  logic load, carry, jfcl_en, overflow;
  assign load = nbit(n, 15);
  assign carry = nbit(n, 17);
  assign jfcl_en = nbit(n, 14);
  assign overflow = y[39] ^ y[37];  // DP SIGN XOR DP 00 [manual] (DPE9)

  // JFCL 09-12 [manual] (DPE9 E107, E109): the flags before the clock and the AC.
  logic [3:0] jfcl;
  assign jfcl = {f_ov & ac[3], f_cry0 & ac[2], f_cry1 & ac[1], f_fov & ac[0]} & {4{jfcl_en}};
  assign jfcl_skip = |jfcl;

  function automatic logic pick(input logic ld, input logic [39:0] yv, input int k,
                                input logic flag);
    return ld ? yv[37-k] : flag;
  endfunction

  always_comb begin
    logic g_ov, g_cry0, g_cry1, g_fov, g_fpd, g_user, g_pcu, g_trap2, g_trap1, g_fxu, g_nodiv;
    logic x, u, p;
    {g_ov, g_cry0, g_cry1, g_fov, g_fpd, g_user, g_pcu} = flags[17:11];
    {g_trap2, g_trap1, g_fxu, g_nodiv} = flags[8:5];
    if (pc_flags) begin
      // [manual] DPE9 E305, E306, E204, E401.
      g_cry0 = (pick(load, y, 1, f_cry0) & ~jfcl[2]) | (carry & carry_out);
      g_cry1 = (pick(load, y, 2, f_cry1) & ~jfcl[1]) | (carry & (overflow ^ carry_out));
      g_fpd = (pick(load, y, 4, f_fpd) | nbit(n, 4)) & ~nbit(n, 3);
      // [manual] DPE9 E210, E211, E106, E110, E302.
      g_user = (f_user & nbit(n, 5)) | (load & y[37-5]);
      g_pcu = (load & y[37-6] & ~f_user) | (~load & f_pcu) | (f_user & nbit(n, 9))
          | (nbit(n, 5) & f_pcu & y[37-6] & load);
      g_trap2 = (y[37-9] & nbit(n, 15)) | nbit(n, 7);
      g_nodiv = nbit(n, 2) | pick(load, y, 12, f_nodiv);
    end
    // [manual] DPE9 E209, E205, E107, E207, E206, E501, E208. EXP TEST tests
    // SCAD 01 and SCAD 00.
    x = exp_test & scad_00_01[0];
    u = exp_test & scad_00_01[1];
    p = (ash_test & (y[37-1] ^ y[37-2])) | (carry & overflow);
    g_ov = p | x | (pick(load, y, 0, f_ov) & ~jfcl[3]) | nbit(n, 0);
    g_trap1 = p | x | (load & y[37-10]) | nbit(n, 8);
    g_fov = x | (pick(load, y, 3, f_fov) & ~jfcl[0]) | nbit(n, 1);
    g_fxu = pick(load, y, 11, f_fxu) | u;
    if (pc_flags || ash_test || exp_test)
      flags_next = {g_ov, g_cry0, g_cry1, g_fov, g_fpd, g_user, g_pcu, 2'b00,
                    g_trap2, g_trap1, g_fxu, g_nodiv, 5'd0};
    else flags_next = flags;
  end

  always_ff @(posedge clk) begin
    if (ce) begin
      if (clock_en) flags <= flags_next;
    end else if (port_we) begin
      flags <= port_data & FLAG_BITS;
    end
  end

  assign user = f_user;
  assign pcu = f_pcu;
  assign fpd = f_fpd;
  assign trap1 = f_trap1;
  assign trap2 = f_trap2;
endmodule
