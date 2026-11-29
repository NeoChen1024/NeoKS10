// The timing experiment of the microcycle (step R1a of docs/pl-core.md,
// "Microcycle"): the longest path of the first core, alone.
//
// The path: the microinstruction register (the output of the control RAM)
// -> the RAM file address -> the RAM file -> the DBus -> the D input of the
// 2901 unit -> the 40-bit function -> the skip conditions and the dispatch
// -> the next control RAM address. The design also has the loads at the end
// of a microcycle that take DP: the 2901 registers and Q with the shifts,
// the RAM file write from the DBus, IR and the dispatch ROM, VMA and the
// page table, SC and FE.
//
// This is not the core. The functions follow emu/ks10-core-uop in their
// structure and their widths, so that the synthesis sees paths of the same
// length (decision 12 of docs/pl-core.md). Their details are not checked:
// the core of step R1 has its own co-simulation. Inputs that come from
// parts outside the path (memory data, APR, console) come from `ext_in`.
//
// The state loads only when `ce` is 1: a microcycle is CYCLE_CLOCKS clocks
// (decision 2). fpga/ks10-path/ks10_path.xdc gives the paths between the
// state registers CYCLE_CLOCKS clocks.
module ks10_path
  import ks10_ucode_pkg::*;
#(
    parameter string CRAM_FILE = "ks10_cram.mem",
    parameter string DROM_FILE = "ks10_drom.mem"
) (
    input  logic        clk,
    input  logic        ce,
    input  logic [63:0] ext_in,
    output logic [63:0] probe
);
  // The inputs from parts outside the path load at the end of a microcycle,
  // as the state of those parts does.
  logic [63:0] ext;
  always_ff @(posedge clk) if (ce) ext <= ext_in;
  // ---------------------------------------------------------------- stores
  (* rom_style = "block" *) logic [CRAM_WIDTH-1:0] cram[CRAM_WORDS];
  (* rom_style = "block" *) logic [DROM_WIDTH-1:0] drom[DROM_WORDS];
  initial begin
    $readmemh(CRAM_FILE, cram);
    $readmemh(DROM_FILE, drom);
  end
  (* ram_style = "distributed" *) logic [35:0] ram_file[1024];
  (* ram_style = "distributed" *) logic [39:0] r[16];
  (* ram_style = "block" *) logic [14:0] page_table[512];

  // ---------------------------------------------------------------- state
  logic [CRAM_WIDTH-1:0] mir;  // the control RAM output
  logic [DROM_WIDTH-1:0] dw;  // the dispatch ROM output
  logic [11:0] upc;
  logic [11:0] stack[16];
  logic [3:0] sp;
  logic [39:0] q;
  logic [8:0] ir;
  logic [3:0] ac, xr;
  logic indirect, xr_prev;
  logic [2:0] cur_block, prev_block;
  logic [35:0] vma, mb;
  logic vma_user, vma_physical, vma_previous;
  logic [14:0] pte;
  logic [9:0] sc, fe;
  logic [12:0] flags;  // PC flags 0..12
  logic carry_out_q, carry_02_q, fl_02_q, qr_37_q;

  // ------------------------------------------------------ microword fields
  wire [5:0] f_ad = u_ad(mir);
  wire [2:0] f_rsrc = u_rsrc(mir);
  wire [2:0] f_dest = u_dest(mir);
  wire [3:0] f_a = u_a(mir), f_b = u_b(mir);
  wire [2:0] f_ramadr = u_ramadr(mir);
  wire [1:0] f_dbus = u_dbus(mir);
  wire [2:0] f_dbm = u_dbm(mir);
  wire [5:0] f_spec = u_spec(mir), f_disp = u_disp(mir), f_skip = u_skip(mir);
  wire [17:0] f_num = u_num(mir);
  wire [11:0] f_j = u_j(mir);

  // ------------------------------------------------------ RAM file address
  // An AC reference: VMA 18-31 are 0 (DEC bits; bits 17:4 here).
  wire ac_ref = vma[17:4] == 14'd0 && !vma_physical;
  logic [9:0] rf_addr;
  always_comb begin
    unique case (f_ramadr)
      3'd0: rf_addr = {3'b000, cur_block, ac};
      3'd1:
      rf_addr = {3'b000, cur_block, u_acalu(mir) == 6'o25 ? u_acn(mir) : ac + u_acn(mir)};
      3'd2: rf_addr = {3'b000, xr_prev ? prev_block : cur_block, xr};
      3'd4:
      rf_addr = ac_ref ? {3'b000, vma_previous ? prev_block : cur_block, vma[3:0]}
                       : {1'b1, vma[8:0]};
      3'd6: rf_addr = vma[9:0];
      default: rf_addr = {f_num[9:7], f_num[6:0]};
    endcase
  end
  wire [35:0] rf_q = ram_file[rf_addr];

  // ------------------------------------------------------- DBM and DBus
  // The D input never takes DP (decision 5): dbm_d and dbus_d have no DP.
  logic [35:0] dbm_d;
  always_comb begin
    unique case (f_dbm)
      3'd0: dbm_d = {ext[35:28], 28'd0};  // APR flags, page fail dispatch
      3'd2: dbm_d = {sc[9:2], fe, 18'd0};  // EXP
      3'd5: dbm_d = vma;
      3'd6: dbm_d = mb;
      default: dbm_d = {f_num, f_num};  // #
    endcase
  end
  logic [35:0] dbus_d;
  always_comb begin
    unique case (f_dbus)
      2'd0: dbus_d = {flags[12:0], 5'd0, ext[17:0]};  // PC flags, PI new
      2'd2: dbus_d = rf_q;
      default: dbus_d = dbm_d;
    endcase
  end
  wire [39:0] d40 = {{2{dbus_d[35]}}, dbus_d, 2'b00};

  // ------------------------------------------------------- the 2901 unit
  wire [39:0] a = r[f_a];
  wire [39:0] b = r[f_b];
  function automatic logic [79:0] operands(input logic [2:0] src, input logic [39:0] a_,
                                           input logic [39:0] b_, input logic [39:0] q_,
                                           input logic [39:0] d_);
    unique case (src)
      3'd0: return {a_, q_};
      3'd1: return {a_, b_};
      3'd2: return {40'd0, q_};
      3'd3: return {40'd0, b_};
      3'd4: return {40'd0, a_};
      3'd5: return {d_, a_};
      3'd6: return {d_, q_};
      default: return {d_, 40'd0};
    endcase
  endfunction
  wire [79:0] opl = operands(f_ad[2:0], a, b, q, d40);
  wire [79:0] opr = operands(f_rsrc, a, b, q, d40);
  wire [39:0] rr = {opl[79:60], opr[59:40]};
  wire [39:0] ss = {opl[39:20], opr[19:0]};
  wire [2:0] func = f_ad[5:3];
  wire carry_in = u_cry38(mir) | (u_multi_prec(mir) & carry_02_q)
                | (u_divide(mir) & carry_out_q);
  wire inh18 = f_spec == U_SPEC_INHCRY18;
  // Add, R-S and S-R: one adder for each half, with the carry of the right
  // half into the left half.
  wire [39:0] gr = (func == 3'd1) ? ~rr : rr;
  wire [39:0] gs = (func == 3'd2) ? ~ss : ss;
  wire [20:0] sum_r = {1'b0, gr[19:0]} + {1'b0, gs[19:0]} + {20'd0, carry_in};
  wire into_left = sum_r[20] & !inh18;
  wire [20:0] sum_l = {1'b0, gr[39:20]} + {1'b0, gs[39:20]} + {20'd0, into_left};
  wire [16:0] sum_02 = {1'b0, gr[35:20]} + {1'b0, gs[35:20]} + {16'd0, into_left};
  logic [39:0] f;
  always_comb begin
    unique case (func)
      3'd0, 3'd1, 3'd2: f = {sum_l[19:0], sum_r[19:0]};
      3'd3: f = rr | ss;
      3'd4: f = rr & ss;
      3'd5: f = ~rr & ss;
      3'd6: f = rr ^ ss;
      default: f = ~(rr ^ ss);
    endcase
  end
  wire arith = func <= 3'd2;
  wire carry_out = arith & sum_l[20];
  wire carry_02 = arith & sum_02[16];
  wire [39:0] y = (f_dest == 3'd0) ? a : f;
  wire [35:0] dp = y[37:2];

  // The shifts of DEST and the shift style (SPEC, low 3 bits).
  wire [2:0] style = f_spec[2:0];
  wire left = !f_dest[1];
  wire shift_f = f_dest >= 3'd4;
  wire shift_q = f_dest == 3'd4 || f_dest == 3'd6;
  logic in_f01, in_f37, in_q37, in_f02, in_q02;
  always_comb begin
    unique case (style)
      3'd0, 3'd5, 3'd6: in_f01 = f[35];
      default: in_f01 = y[39];
    endcase
    unique case (style)
      3'd0: in_f37 = u_multi_prec(mir) & fl_02_q;
      3'd1: in_f37 = 1'b0;
      3'd2: in_f37 = 1'b1;
      3'd3: in_f37 = f[35];
      default: in_f37 = q[35];
    endcase
    unique case (style)
      3'd2: in_q37 = 1'b1;
      3'd3: in_q37 = q[35];
      3'd6: in_q37 = u_divide(mir) & carry_out_q;
      3'd7: in_q37 = f[35];
      default: in_q37 = 1'b0;
    endcase
    unique case (style)
      3'd0, 3'd4: in_f02 = f[36];
      3'd1, 3'd5: in_f02 = 1'b0;
      3'd2, 3'd6: in_f02 = 1'b1;
      default: in_f02 = f[0];
    endcase
    unique case (style)
      3'd3, 3'd7: in_q02 = q[0];
      3'd6: in_q02 = carry_out;
      default: in_q02 = f[0];
    endcase
  end
  wire [39:0] new_b = !shift_f ? f
                    : left ? {f[38:36], in_f01, f[34:0], in_f37}
                           : {f[39], f[39:37], in_f02, f[35:1]};
  wire [39:0] new_q = !shift_q ? f
                    : left ? {q[38:36], q[35], q[34:0], in_q37}
                           : {q[39], q[39:37], in_q02, q[35:1]};
  wire write_b = f_dest != 3'd1 && f_dest != 3'd0;
  wire write_q = f_dest == 3'd0 || shift_q;

  // ------------------------------------------------ skip and dispatch
  wire ad_zero = f[37:2] == 36'd0;
  wire adl_zero = f[39:20] == 20'd0;
  wire adr_zero = f[19:0] == 20'd0;
  wire [2:0] skip_en = f_skip[5:3];
  wire [2:0] skip_sel = f_skip[2:0];
  logic skip_bit;
  always_comb begin
    skip_bit = 1'b0;
    if (!skip_en[2])
      unique case (skip_sel)
        3'd1: skip_bit |= carry_out;
        3'd2: skip_bit |= adl_zero;
        3'd3: skip_bit |= adr_zero;
        3'd4: skip_bit |= !flags[5];
        3'd5: skip_bit |= flags[4];
        3'd6: skip_bit |= ac == 4'd0;
        3'd7: skip_bit |= ext[40];
        default: ;
      endcase
    if (!skip_en[1])
      unique case (skip_sel)
        3'd1: skip_bit |= carry_02;
        3'd2: skip_bit |= f[39];
        3'd3: skip_bit |= f[19];
        3'd4: skip_bit |= flags[6];
        3'd5: skip_bit |= |(flags[3:0] & ac);
        3'd6: skip_bit |= (y[39] ^ y[37]) ^ carry_out;
        3'd7: skip_bit |= dw[26] ^ ad_zero;
        default: ;
      endcase
    if (!skip_en[0])
      unique case (skip_sel)
        3'd1: skip_bit |= ext[41];
        3'd2: skip_bit |= ad_zero;
        3'd3: skip_bit |= sc[9];
        3'd4: skip_bit |= ext[42];
        3'd5: skip_bit |= !ext[43];
        3'd6: skip_bit |= !ext[44];
        3'd7: skip_bit |= !ext[45];
        default: ;
      endcase
  end

  wire [2:0] disp_en = f_disp[5:3];
  wire [2:0] disp_sel = f_disp[2:0];
  wire [11:0] sbr_ret = stack[sp];
  wire [11:0] rom_j = d_j(dw);
  wire [3:0] rom_a = d_a(dw), rom_b = d_b(dw);
  wire [3:0] j_low = d_acdisp(dw) ? ac : rom_j[3:0];
  wire a_eq_j = d_i(dw);
  logic [3:0] low;
  logic [7:0] high;
  always_comb begin
    low  = 4'd0;
    high = 8'd0;
    if (!disp_en[2])
      unique case (disp_sel)
        3'd0: ;
        3'd1: low |= dp[17:14];
        3'd2: low |= j_low;
        3'd3: low |= a_eq_j ? j_low : rom_a;
        3'd4: low |= {ad_zero, dp[27:26], y[39]};
        3'd5: low |= dp[3:0];
        3'd6: low |= rom_a;
        default: low |= rom_b;
      endcase
    if (!disp_en[1])
      unique case (disp_sel[1:0])
        2'd0: high |= ext[53:46];
        2'd1: high |= sbr_ret[11:4];
        2'd2: high |= {4'b0011, rom_j[7:4]};
        default: high |= a_eq_j ? {4'b0011, rom_j[7:4]} : 8'b0000_0010;
      endcase
    if (!disp_en[0])
      unique case (disp_sel)
        3'd0: low |= ext[57:54];
        3'd1: low |= sbr_ret[3:0];
        3'd2: low |= {1'b0, qr_37_q, 2'b00};
        3'd4: low |= {ext[58], ext[61:59]};
        3'd5: low |= {dp[35:33] == 3'd0, dp[32:30]};
        3'd6: low |= {!(ir == 9'o254 && ac == 4'd0), indirect, xr == 4'd0, 1'b0};
        3'd7: low |= {2'b00, sc[9], 1'b0};
        default: ;
      endcase
  end
  wire [11:0] next = f_j | {high, 4'd0} | {8'd0, low} | {11'd0, skip_bit};

  // ------------------------------------------------- SCAD (simplified)
  wire [9:0] scad_a = u_scada(mir) == 3'd0 ? sc : u_scada(mir) == 3'd1 ? f_num[9:0]
                    : {4'd0, dp[35:30]};
  wire [9:0] scad_b = u_scadb(mir) == 2'd0 ? fe : u_scadb(mir) == 2'd1 ? {dp[34:27], 2'd0}
                    : dp[9:0];
  logic [9:0] scad;
  always_comb begin
    unique case (u_scad(mir))
      3'd3: scad = scad_a - scad_b;
      3'd4: scad = scad_a + scad_b;
      3'd5: scad = scad_a & scad_b;
      3'd1: scad = scad_a | scad_b;
      3'd6: scad = scad_a - 10'd1;
      default: scad = scad_a;
    endcase
  end

  // ------------------------------------------------- the loads
  wire ram_write = u_fmwrite(mir) || (f_dbus == 2'd2 && f_spec[5]);
  // The data of a RAM file write can be DP (DBus DP).
  wire [35:0] dbus = f_dbus == 2'd1 ? dp : dbus_d;
  wire ir_load = f_spec == U_SPEC_LOADIR;
  wire xr_load = f_spec == U_SPEC_LOADXR;
  wire vma_load = u_mem(mir) && u_ldvma(mir);

  always_ff @(posedge clk) begin
    if (ce) begin
      mir <= cram[next[10:0]];
      upc <= next;
      if (u_call(mir)) begin
        stack[sp+4'd1] <= upc;
        sp <= sp + 4'd1;
      end else if (!disp_en[1] && disp_sel[1:0] == 2'd1) sp <= sp - 4'd1;
      if (write_b && (u_clkl(mir) || u_clkr(mir))) r[f_b] <= new_b;
      if (write_q) q <= new_q;
      if (ram_write) ram_file[rf_addr] <= dbus;
      if (ir_load) begin
        ir <= dbus[35:27];
        ac <= dbus[26:23];
        dw <= drom[dbus[35:27]];
      end
      if (xr_load) begin
        xr <= dbus[17:14];
        indirect <= dbus[22];
        xr_prev <= ext[62];
      end
      if (vma_load) begin
        vma <= dp;
        vma_user <= ext[63];
        vma_physical <= f_num[8];
        vma_previous <= f_num[9];
        pte <= page_table[dp[17:9]];
      end
      if (f_spec == 6'o14) page_table[vma[17:9]] <= {dp[17], dp[14:13], dp[11:0]};
      if (u_loadsc(mir)) sc <= scad;
      if (u_loadfe(mir)) fe <= scad;
      if (u_ld_flags(mir)) flags <= {dp[35:23]};
      if (f_spec == 6'o47) {cur_block, prev_block} <= dp[8:3];
      if (u_mem(mir)) mb <= ext[35:0];
      carry_out_q <= carry_out;
      carry_02_q <= carry_02;
      fl_02_q <= f[35];
      qr_37_q <= q[0];
    end
  end

  // All state reaches the output, so that the synthesis keeps it.
  assign probe = {mir[107:64] ^ mir[63:20] ^ {mir[19:0], 24'd0}, upc, 8'd0}
               ^ {q[39:0], 24'd0} ^ {28'd0, vma} ^ {mb, 28'd0} ^ {pte, sc, fe, flags, 16'd0}
               ^ {dw, 28'd0} ^ {ir, ac, xr, cur_block, prev_block, sp, 37'd0}
               ^ {indirect, xr_prev, vma_user, vma_physical, vma_previous, carry_out_q,
                  carry_02_q, fl_02_q, qr_37_q, 55'd0};
endmodule
