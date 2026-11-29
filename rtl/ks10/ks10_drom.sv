/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The dispatch ROM, AREAD and the AC dispatch of DPEA (docs/pl-core.md,
// "Parts of the core"). The reference is emu/ks10-core-uop,
// `Machine::next_address`.
//
// Sources. A comment that names a sheet and its chips reads that drawing of
// MP00540 [manual]: M8620-0-DPEA rev A1.
//
// The ROM is a block RAM: its address is the value that loads into IR, at
// the edge that ends the microcycle, so `dw` is always the word of IR.
module ks10_drom
  import ks10_ucode_pkg::*;
#(
    parameter string DROM_FILE = "rtl/gen/ks10_drom.mem",
    parameter logic [8:0] IR_INIT = 9'd0  // IR at power on
) (
    input  logic        clk,
    input  logic        ce,
    input  logic [8:0]  ir_next,  // IR after this microcycle
    input  logic [3:0]  ac,       // the AC field of IR
    output logic [35:0] dw,       // the dispatch ROM word of IR
    output logic [3:0]  j_low,    // [manual] DPEA E118: J 08-11, or AC with ACDISP
    output logic [3:0]  j_high,   // J 04-07
    output logic        a_eq_j,   // DROM I (A=J)
    output logic [3:0]  rom_a,
    output logic [3:0]  rom_b,
    // The read port of the PS (port B): the word at drom_raddr one clock
    // later.
    input  logic [8:0]  drom_raddr,
    output logic [35:0] drom_rdata
);
  (* rom_style = "block" *) logic [DROM_WIDTH-1:0] drom[DROM_WORDS];

  // The output register at power on holds the word of IR.
  /* verilator lint_off MULTIDRIVEN */
  initial begin
    $readmemh(DROM_FILE, drom);
    dw = drom[IR_INIT];
  end
  always_ff @(posedge clk) if (ce) dw <= drom[ir_next];
  always_ff @(posedge clk) drom_rdata <= drom[drom_raddr];
  /* verilator lint_on MULTIDRIVEN */

  // The model uses DROM J bits 04-11 only; the dispatch gives 0011 in
  // address bits 00-03 (Machine::next_address) [manual] (CRA1, CRA2, DPEA).
  /* verilator lint_off UNUSEDSIGNAL */
  logic [11:0] j;
  /* verilator lint_on UNUSEDSIGNAL */
  assign j = d_j(dw);
  assign j_low = d_acdisp(dw) ? ac : j[3:0];
  assign j_high = j[7:4];
  assign a_eq_j = d_i(dw);
  assign rom_a = d_a(dw);
  assign rom_b = d_b(dw);
endmodule
