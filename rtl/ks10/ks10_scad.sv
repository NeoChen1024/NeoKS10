/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// SCAD, SC and FE ([manual] DPM3, DPM4; docs/pl-core.md, "Parts of the core"). The
// reference is emu/ks10-core-uop, `Machine::scad`.
//
// SCAD, SC and FE are [9:0]: SCAD bit 0k is bit 9-k. DP is a 36-bit word,
// DEC bit k is bit 35-k.
//
// Sources. A comment that names a sheet and its chips reads that drawing of
// MP00540 [manual]: M8621-0-DPM3 and DPM4 rev B.
//
// The unit has two copies of SCAD (docs/pl-core.md, decision 5), as the
// model has two uses of `Machine::scad`:
// - `scad_e` takes DP before the clock (`dp_e`, `Alu::early`), for the DBM
//   inputs 0, 1, 2 and 3 (`Machine::dbm`);
// - `scad_l` takes DP of this word (`dp_l`), for the loads of SC and FE,
//   the dispatch on SCAD 00 and EXP TEST.
// If the model defines DP before the clock, the two DP values are equal.
// Else the model takes DP of the word for the loads and the dispatch, and
// it stops if a DBM input needs SCAD of DP.
module ks10_scad #(
    parameter logic [9:0] SC_INIT = 10'd0,
    parameter logic [9:0] FE_INIT = 10'd0
) (
    input  logic        clk,
    input  logic        ce,
    input  logic        clock_en,  // the DPM clock runs in this microcycle
    input  logic [17:0] num,       // the # field
    input  logic        load_sc,
    input  logic        load_fe,
    input  logic [35:0] dp_e,
    input  logic [35:0] dp_l,
    output logic [9:0]  scad_e,
    output logic [9:0]  scad_l,
    output logic [9:0]  sc = SC_INIT,
    output logic [9:0]  fe = FE_INIT
);
  // The fields in #: SCAD #00-02, SCADA #03-05, SCADB #06-07, S# #08-17
  // [microcode] (ks10, "MICROCODE FIELDS -- SCAD").
  function automatic logic [9:0] scad_fn(input logic [17:0] n, input logic [9:0] scv,
                                         input logic [9:0] fev, input logic [35:0] dp);
    logic [9:0] ends, va, vb;
    logic [2:0] sel_a;
    int first;
    sel_a = n[14:12];
    // SCADA bits 00, 08 and 09: SC if #05 is 0, else #08, #16 and #17
    // [manual] (DPM3, DPM4; E28).
    ends = n[12] ? {n[9], 7'd0, n[1], n[0]} : {scv[9], 7'd0, scv[1:0]};
    // The SCADA and SCADB inputs [manual] (DPM3, DPM4).
    case (sel_a)
      3'd0: va = scv;
      3'd1: va = n[9:0];
      3'd2: va = ends | 10'b01_0010_0000 | {7'd0, dp[29], 2'd0};  // PTR44: 1001000, DP 06
      default: begin
        first = 7 * (int'(sel_a) - 3);
        va = ends;
        for (int k = 1; k <= 7; k++) va[9-k] = dp[35-(first+k-1)];
      end
    endcase
    case (n[11:10])
      2'd0: vb = fev;
      2'd1: vb = {2'b00, dp[34:27] ^ {8{dp[35]}}};  // EXP: DP 01-08 XOR DP 00
      2'd2: vb = {dp[17], dp[17], dp[7:0]};  // SHIFT: DP 18, DP 18, DP 28-35
      default: vb = {1'b0, dp[29:24], 3'd0};  // SIZE: DP 06-11
    endcase
    case (n[17:15])
      3'd0: return va << 1;
      3'd1: return va | vb;
      3'd2: return va - vb - 10'd1;
      3'd3: return va - vb;
      3'd4: return va + vb;
      3'd5: return va & vb;
      3'd6: return va - 10'd1;
      default: return va;
    endcase
  endfunction

  assign scad_e = scad_fn(num, sc, fe, dp_e);
  assign scad_l = scad_fn(num, sc, fe, dp_l);

  always_ff @(posedge clk) begin
    if (ce && clock_en) begin
      if (load_sc) sc <= scad_l;
      if (load_fe) fe <= scad_l;
    end
  end
endmodule
