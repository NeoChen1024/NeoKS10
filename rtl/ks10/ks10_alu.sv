/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The arithmetic unit of the first core: one 40-bit unit in place of the
// ten Am2901 slices (docs/pl-core.md, decisions 4 and 12), the 16
// registers, Q, the shift mixers and the register E603 of DPE5 [manual]. The
// reference is emu/ks10-core-uop, alu.rs and `Machine::step_word`.
//
// Bits: [39:0], DEC bit k (-2 to 37) is bit 37-k (ks10_core_pkg). LEFT is
// [39:20] (bits -2 to 17, DPE1), RIGHT is [19:0] (bits 18 to 37, DPE2)
// [manual].
// Slice j (0 is the rightmost) is [4j+3:4j].
//
// Sources. A comment that names a sheet and its chips reads that drawing of
// MP00540 [manual]: M8620-0-DPE1, DPE2 and DPE5
// rev A1. The 2901 and 2902 chips are those of the Am2900 data book
// [manual] (The Am2900 Family Data Book, 1978).
module ks10_alu #(
    parameter logic [39:0] FILL = 40'h0
) (
    input  logic        clk,
    input  logic        ce,          // the end of a microcycle
    input  logic        clock_en,    // the DPE clock runs in this microcycle
    // The fields of the microword.
    input  logic [5:0]  ad,
    input  logic [2:0]  rsrc,
    input  logic [2:0]  dest,
    input  logic [3:0]  a,
    input  logic [3:0]  b,
    input  logic        cry38,
    input  logic        inhibit_18,  // SPEC/INHCRY18
    input  logic        clkl,
    input  logic        clkr,
    input  logic [2:0]  shstyle,     // SPEC bits 2:0, in every word
    input  logic        multi_prec,
    input  logic        divide,
    input  logic [39:0] d,
    input  logic        busy,        // a microcycle is in progress
    // The write port of the PS (decision 9 of docs/pl-core.md), while the
    // core is stopped: register 0 to 15, or Q for 16.
    input  logic        port_we,
    input  logic [4:0]  port_index,
    input  logic [39:0] port_data,
    // The read port of the PS (decision 22 of docs/pl-core.md): register 0
    // to 15, Q for 16, 0 above. It reads without a clock.
    input  logic [4:0]  dbg_index,
    output logic [39:0] dbg_data,
    output logic [39:0] f,
    output logic [39:0] y,
    // DP before the clock (`Alu::early`): Y with D = 0, and whether the
    // model takes it as DP before the clock (Y does not depend on D).
    output logic [39:0] y0,
    output logic        early_ok,
    output logic        carry_out,
    output logic        carry_02,
    output logic        flag_qr_37,  // E603 FLAG QR 37 of the last word (DISP/MUL)
    output logic [39:0] q_out,
    // E603: bit 0 FUNC 01, 1 CARRY 02, 2 CARRY OUT, 3 FL 02, 4 QR 37.
    output logic [4:0]  e603_out
);
  localparam logic [39:0] LEFT = {20'hFFFFF, 20'h0};
  localparam logic [39:0] RIGHT = {20'h0, 20'hFFFFF};

  logic [39:0] r[16] = '{default: FILL};
  logic [39:0] q = FILL;
  // E603 of DPE5: the values of the last word. At power on FUNC 01 is 0; the
  // others are not defined in the model (Flags603::default), and a word
  // that reads one stops the model.
  logic e_func_01 = 1'b0, e_carry_02 = 1'b0, e_carry_out = 1'b0, e_fl_02 = 1'b0, e_qr_37 = 1'b0;

  // ---- Controls (Machine::step_word).
  // MULTI PREC and DIVIDE OR into the weight-1 bit of the function and into
  // CARRY IN [manual] (DPE5 E503, E602).
  logic func_01, carry_in, multi_shift, divide_shift;
  logic [2:0] func;
  assign func_01 = ad[3] | (multi_prec & e_func_01) | (divide & e_carry_out);
  assign func = {ad[5:4], func_01};
  assign carry_in = cry38 | (multi_prec & e_carry_02) | (divide & e_carry_out);
  // MULTI SHIFT reaches only F 37 of a left shift of F with style 0 [manual]
  // (DPE5).
  assign multi_shift = multi_prec & e_fl_02;
  assign divide_shift = divide & e_carry_out;

  // ---- Operands.
  logic [39:0] ra, rb;
  assign ra = r[a];
  assign rb = r[b];

  function automatic logic [79:0] operands(input logic [2:0] src, input logic [39:0] av,
                                           input logic [39:0] bv, input logic [39:0] qv,
                                           input logic [39:0] dv);
    case (src)
      3'd0: return {av, qv};
      3'd1: return {av, bv};
      3'd2: return {40'h0, qv};
      3'd3: return {40'h0, bv};
      3'd4: return {40'h0, av};
      3'd5: return {dv, av};
      3'd6: return {dv, qv};
      default: return {dv, 40'h0};
    endcase
  endfunction

  // The R and S of the G and P definitions [manual] (Am2901A, Figure 8):
  // the complement of R for S-R, NOT R AND S and R XOR S, of S for R-S.
  function automatic logic [79:0] g_operands(input logic [2:0] fn, input logic [39:0] rv,
                                             input logic [39:0] sv);
    case (fn)
      3'd1, 3'd5, 3'd6: return {~rv, sv};
      3'd2: return {rv, ~sv};
      default: return {rv, sv};
    endcase
  endfunction

  // The function output F (alu.rs, `Alu::function`). The right half gives
  // the carry into the left half, unless SPEC/INHCRY18 stops it.
  function automatic logic [39:0] function_f(input logic [2:0] fn, input logic [39:0] rv,
                                             input logic [39:0] sv, input logic cin,
                                             input logic inh);
    logic [79:0] g;
    logic [20:0] lo;
    /* verilator lint_off UNUSEDSIGNAL */
    logic [20:0] hi;  // the carry out of the left half is not part of F
    /* verilator lint_on UNUSEDSIGNAL */
    g = g_operands(fn, rv, sv);
    lo = {1'b0, g[59:40]} + {1'b0, g[19:0]} + {20'h0, cin};
    hi = {1'b0, g[79:60]} + {1'b0, g[39:20]} + {20'h0, lo[20] & ~inh};
    case (fn)
      3'd0, 3'd1, 3'd2: return {hi[19:0], lo[19:0]};
      3'd3: return rv | sv;
      3'd4: return rv & sv;
      3'd5: return ~rv & sv;
      3'd6: return rv ^ sv;
      default: return ~(rv ^ sv);
    endcase
  endfunction

  logic [79:0] opl, opr;
  logic [39:0] rr, ss, gr, gs;
  assign opl = operands(ad[2:0], ra, rb, q, d);
  assign opr = operands(rsrc, ra, rb, q, d);
  assign rr = (opl[79:40] & LEFT) | (opr[79:40] & RIGHT);
  assign ss = (opl[39:0] & LEFT) | (opr[39:0] & RIGHT);
  assign {gr, gs} = g_operands(func, rr, ss);

  // ---- DP before the clock (alu.rs, `Alu::early`). The model takes Y with
  // D = 0 as DP before the clock if no source uses D, with DEST/A, or if
  // F is the same for D = 0 and for D of all ones. D is R in each source
  // that uses it (5 DA, 6 DQ, 7 DZ). So for a half that uses D, this holds
  // only for OR with S all ones, and for AND and NOT R AND S with S = 0;
  // the sums, the differences and the exclusive ORs differ for the two
  // values. The core has no other use of Y with D = 0 than the inputs of
  // the DBus and DBM (decision 5 of docs/pl-core.md).
  logic [79:0] opl0, opr0;
  logic [39:0] rr0, ss0;
  logic uses_l, uses_r, same_l, same_r;
  assign opl0 = operands(ad[2:0], ra, rb, q, 40'h0);
  assign opr0 = operands(rsrc, ra, rb, q, 40'h0);
  assign rr0 = (opl0[79:40] & LEFT) | (opr0[79:40] & RIGHT);
  assign ss0 = (opl0[39:0] & LEFT) | (opr0[39:0] & RIGHT);
  assign y0 = dest == 3'd0 ? ra : function_f(func, rr0, ss0, carry_in, inhibit_18);
  assign uses_l = ad[2:0] >= 3'd5;
  assign uses_r = rsrc >= 3'd5;
  assign same_l = ~uses_l | (func == 3'd3 && ss0[39:20] == 20'hFFFFF)
      | ((func == 3'd4 || func == 3'd5) && ss0[39:20] == 20'h0);
  assign same_r = ~uses_r | (func == 3'd3 && ss0[19:0] == 20'hFFFFF)
      | ((func == 3'd4 || func == 3'd5) && ss0[19:0] == 20'h0);
  assign early_ok = dest == 3'd0 || (same_l && same_r);

  // ---- The carries of the arithmetic functions: ADD, SUBR, SUBS.
  /* verilator lint_off UNUSEDSIGNAL */
  logic [20:0] sum_lo, sum_hi;  // only the carries are used; F comes from function_f
  logic [16:0] sum_02;
  /* verilator lint_on UNUSEDSIGNAL */
  logic into_left;
  assign sum_lo = {1'b0, gr[19:0]} + {1'b0, gs[19:0]} + {20'h0, carry_in};
  assign into_left = sum_lo[20] & ~inhibit_18;
  assign sum_hi = {1'b0, gr[39:20]} + {1'b0, gs[39:20]} + {20'h0, into_left};
  assign sum_02 = {1'b0, gr[35:20]} + {1'b0, gs[35:20]} + {16'h0, into_left};

  // ---- The carries of the logic functions: G and P of Figure 8, the carry
  // chain of the 2902 chips of DPE2 [manual].
  logic logic_carry_out, logic_carry_02;
  always_comb begin
    logic [39:0] p, g;
    logic gj, pj, c;
    p = gr | gs;
    g = gr & gs;
    c = carry_in;
    logic_carry_02 = 1'b0;
    for (int j = 0; j < 10; j++) begin
      case (func)
        3'd3: begin gj = ~&p[4*j+:4]; pj = 1'b1; end
        3'd4, 3'd5: begin gj = |g[4*j+:4]; pj = 1'b1; end
        // The last term has P0, not G0 [manual] (Am2901A, Figure 8).
        default: begin
          gj = ~(g[4*j+3] | (p[4*j+3] & g[4*j+2]) | (p[4*j+3] & p[4*j+2] & g[4*j+1])
                 | (p[4*j+3] & p[4*j+2] & p[4*j+1] & p[4*j]));
          pj = ~|g[4*j+:4];
        end
      endcase
      c = gj | (pj & c);
      if (j == 8) logic_carry_02 = c;
      // SPEC/INHCRY18 stops the carry out of the slice of bits 18-21 [manual]
      // (DPE2).
      if (j == 4) c = c & ~inhibit_18;
    end
    logic_carry_out = c;
  end

  logic arith;
  assign arith = func <= 3'd2;
  assign f = function_f(func, rr, ss, carry_in, inhibit_18);
  assign carry_out = arith ? sum_hi[20] : logic_carry_out;
  assign carry_02 = arith ? sum_02[16] : logic_carry_02;

  // ---- Y: the A register for DEST 0 (RAMA), else F [manual] (Am2901A).
  assign y = dest == 3'd0 ? ra : f;

  // ---- Destinations and the shift mixers [manual] (DPE1, DPE5). DEST bit 2
  // (the weight 2 of the field) gives the direction: 0 left, 1 right.
  logic left, shift_f, shift_q;
  assign left = ~dest[1];
  assign shift_f = dest[2];
  assign shift_q = dest == 3'd4 || dest == 3'd6;

  logic into_f01, into_f37, into_q37, into_f02, into_q02;
  always_comb begin
    case (shstyle)
      3'd0, 3'd5, 3'd6: into_f01 = f[35];
      default: into_f01 = y[39];
    endcase
    case (shstyle)
      3'd0: into_f37 = multi_shift;
      3'd1: into_f37 = 1'b0;
      3'd2: into_f37 = 1'b1;
      3'd3: into_f37 = f[35];
      default: into_f37 = q[35];
    endcase
    case (shstyle)
      3'd0, 3'd1, 3'd4, 3'd5: into_q37 = 1'b0;
      3'd2: into_q37 = 1'b1;
      3'd3: into_q37 = q[35];
      3'd6: into_q37 = divide_shift;
      default: into_q37 = f[35];
    endcase
    case (shstyle)
      3'd0, 3'd4: into_f02 = f[36];
      3'd1, 3'd5: into_f02 = 1'b0;
      3'd2, 3'd6: into_f02 = 1'b1;
      3'd3: into_f02 = f[0];
      default: into_f02 = q[0];
    endcase
    case (shstyle)
      3'd0: into_q02 = q[36];
      3'd1: into_q02 = 1'b0;
      3'd2: into_q02 = 1'b1;
      3'd3: into_q02 = q[0];
      default: into_q02 = f[0];
    endcase
  end

  logic [39:0] new_b, new_q;
  logic b_we, q_we;
  always_comb begin
    if (!shift_f) new_b = f;
    else if (left) new_b = {f[38:36], into_f01, f[34:0], into_f37};
    else new_b = {f[39], f[39:37], into_f02, f[35:1]};
    if (dest == 3'd2) new_q = f;
    else if (left) new_q = {q[38:0], into_q37};
    else new_q = {1'b0, q[39:37], into_q02, q[35:1]};
  end
  assign b_we = dest == 3'd0 || dest == 3'd1 || shift_f;
  assign q_we = dest == 3'd2 || shift_q;

  // The lines of E603 that nothing drives in a word are not defined in the
  // model; the model stops if a later word reads one. These take a value.
  logic fl_02, qr_37;
  assign fl_02 = left ? f[35] : into_f02;
  assign qr_37 = left ? into_q37 : q[0];

  logic [39:0] mask;
  assign mask = (clkl ? LEFT : 40'h0) | (clkr ? RIGHT : 40'h0);

  // The 16 registers have one write address: B while a microcycle is in
  // progress, the index of the port of the PS otherwise. They have three
  // read addresses: A, B and the read port of the PS (RAM32M: ADDRA, ADDRB,
  // ADDRC; ADDRD is the write address).
  logic [3:0] r_wa;
  logic r_we;
  logic [39:0] r_wd;
  assign r_wa = busy ? b : port_index[3:0];
  assign r_we = busy ? ce && clock_en && b_we : port_we && !port_index[4];
  assign r_wd = busy ? (rb & ~mask) | (new_b & mask) : port_data;

  always_ff @(posedge clk) begin
    if (r_we) r[r_wa] <= r_wd;
  end

  always_ff @(posedge clk) begin
    if (ce && clock_en) begin
      if (q_we) q <= (q & ~mask) | (new_q & mask);
      e_func_01 <= func_01;
      e_carry_02 <= carry_02;
      e_carry_out <= carry_out;
      e_fl_02 <= fl_02;
      e_qr_37 <= qr_37;
    end else if (port_we && !busy && port_index[4]) begin
      q <= port_data;
    end
  end

  always_comb begin
    if (!dbg_index[4]) dbg_data = r[dbg_index[3:0]];
    else if (dbg_index[3:0] == 4'd0) dbg_data = q;
    else dbg_data = 40'h0;
  end

  assign flag_qr_37 = e_qr_37;
  assign q_out = q;
  assign e603_out = {e_qr_37, e_fl_02, e_carry_out, e_carry_02, e_func_01};
endmodule
