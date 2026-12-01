/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The control RAM, the microinstruction register, the next address with
// the skip and dispatch mixers, the subroutine stack, and the page fail
// address ([manual] CRA1-CRA3; docs/pl-core.md, "Parts of the core"). The reference
// is emu/ks10-core-uop, `Machine::step_cycle`, `Machine::next_address` and
// `Machine::page_fail`.
//
// The control RAM is a block RAM. Its output register is the
// microinstruction register: the next address goes in at the edge that
// ends the microcycle. The PS writes whole microwords through the second
// port while the core is stopped (decision 9 of docs/pl-core.md). While the
// core is stopped, the first port reads the word at upc in each clock, so
// the microinstruction register is the word at upc in the control RAM, as
// the model reads it (`Machine::step_cycle`). A write thus reaches it one
// clock later: a microcycle that starts in the next clock runs the new word.
//
// CRAM_FILE gives the initial contents, the ITS microcode of `make gen`.
// With an empty name the control RAM is 0 at power on, for the
// co-simulation of a loaded microcode.
//
// Sources. A comment that names a sheet and its chips reads that drawing of
// MP00540 [manual]: M8622-0-CRA1 and CRA2 rev A1,
// M8622-0-CRA3 rev B, M8620-0-DPE3 rev B, M8616-0-CSL4 rev C and CSL5 rev D.
//
// Addresses and stack places have 12 bits; CRA address bit k (00 to 11) is
// bit 11-k. The control RAM has 2048 words: bit 00 takes no part in the
// read, as in the model (`upc & 0o3777`).
module ks10_cra
  import ks10_ucode_pkg::*;
#(
    parameter string CRAM_FILE = "rtl/gen/ks10_cram.mem"
) (
    input  logic         clk,
    input  logic         ce,
    input  logic         busy,
    // CYCLE_CLOCKS - 1 clocks without a microcycle passed (ks10_seq).
    input  logic         settled,
    // The port of the PS (port B of the block RAM): a microword in the form
    // of rtl/gen/ks10_cram.mem (bit 0 of MICRO in bit 107). The control RAM
    // keeps the bits that the RAM file carries (CRAM_CARRIED); the model
    // keeps the others, but no function reads them. A read gives the word
    // at cram_addr one clock later.
    input  logic         cram_we,
    input  logic [10:0]  cram_addr,
    input  logic [107:0] cram_wdata,
    output logic [107:0] cram_rdata,
    // The read port of the PS for the stack, without a clock.
    input  logic [3:0]   dbg_stack_index,
    output logic [11:0]  dbg_stack_data,
    // A page fail in this word: the stack takes the address of the word,
    // and the next address is 7777 [manual] (CRA2 E34, CRA1).
    input  logic         page_fail,
    // CTRL.MASTER_RESET while the core is stopped: upc goes to 0 (decision
    // 37 of docs/pl-core.md). It is the synchronous reset of the register
    // upc, so the address path of the control RAM gets no multiplexer.
    // The microinstruction register reloads after `settled`.
    input  logic         master_reset,
    // MULTI SHIFT with FE SIGN 1: the CRA clock stops, and the word runs
    // again [manual] (CSL5 E52, E33).
    input  logic         hold,
    // The values of this word.
    input  logic [39:0]  f,
    /* verilator lint_off UNUSEDSIGNAL */
    input  logic [39:0]  y,
    /* verilator lint_on UNUSEDSIGNAL */
    input  logic         carry_out,
    input  logic         carry_02,
    input  logic         scad_00,
    input  logic         jfcl_skip,
    // The dispatch ROM.
    input  logic         drom_txxx,  // DROM bit 9, the TXXX EN copy
    input  logic [3:0]   j_low,
    input  logic [3:0]   j_high,
    input  logic         a_eq_j,
    input  logic [3:0]   rom_a,
    input  logic [3:0]   rom_b,
    // State from before the edge.
    input  logic         flag_user,
    input  logic         flag_fpd,
    input  logic         flag_pcu,
    input  logic [8:0]   ir,
    input  logic [3:0]   ac,
    input  logic [3:0]   xr,
    input  logic         indirect,
    input  logic         interrupt_req,
    input  logic         trap_cycle,
    input  logic         sc_sign,
    input  logic         csl_execute,
    input  logic         csl_cont,
    input  logic         io_latch_skip,
    input  logic         one_ms_sync,
    input  logic         memory_cycle,
    input  logic [2:0]   nicond,
    input  logic         flag_qr_37,
    output logic [107:0] mir,
    output logic [11:0]  upc,
    output logic [3:0]   sp
);
  // No initializer in the declaration: with one, Vivado 2025.2.1 gave the
  // block RAM all 0 bits although $readmemh read the file [measured]
  // 2026-11-30 (INIT_xx of the routed design of b1fb54c; the board read 0
  // from the control RAM). build.tcl checks the contents after synthesis.
  (* ram_style = "block" *) logic [CRAM_WIDTH-1:0] cram[CRAM_WORDS];
  logic [11:0] stack[16] = '{default: 12'd0};

  // At power on upc, sp and the stack are 0 for each fill, and the
  // microinstruction register holds the word at 0.
  logic [11:0] upc_q = 12'd0;
  logic [3:0] sp_q = 4'd0;
  assign upc = upc_q;
  assign sp = sp_q;
  /* verilator lint_off MULTIDRIVEN */
  initial begin
    if (CRAM_FILE != "") $readmemh(CRAM_FILE, cram);
    else for (int k = 0; k < CRAM_WORDS; k++) cram[k] = '0;
    mir = cram[0];
  end
  /* verilator lint_on MULTIDRIVEN */

  // ---- AD=0 and the other conditions of F (ADL=0, ADR=0 and the signs).
  logic adl_zero, adr_zero, ad_zero;
  assign adl_zero = f[39:20] == 20'h0;
  assign adr_zero = f[19:0] == 20'h0;
  assign ad_zero = adl_zero & adr_zero;

  // ---- Skip: address bit 11. A group is enabled when its bit is 0 [manual]
  // (CRA2).
  logic [5:0] skip_field;
  logic [2:0] skip_sel;
  logic skip_bit, s40, s20, s10;
  assign skip_field = u_skip(mir);
  assign skip_sel = skip_field[2:0];
  always_comb begin
    case (skip_sel)
      3'd1: s40 = carry_out;
      3'd2: s40 = adl_zero;
      3'd3: s40 = adr_zero;
      3'd4: s40 = ~flag_user;
      3'd5: s40 = flag_fpd;
      3'd6: s40 = ac == 4'd0;
      3'd7: s40 = interrupt_req;
      default: s40 = 1'b0;
    endcase
    case (skip_sel)
      3'd1: s20 = carry_02;
      3'd2: s20 = f[39];  // ADL SIGN
      3'd3: s20 = f[19];  // ADR SIGN
      3'd4: s20 = flag_pcu;  // USER IOT
      3'd5: s20 = jfcl_skip;
      3'd6: s20 = (y[39] ^ y[37]) ^ carry_out;  // DP CRY1: DP is Y
      3'd7: s20 = drom_txxx ^ ad_zero;  // TXXX: DROM bit 9 (TXXX EN)
      default: s20 = 1'b0;
    endcase
    case (skip_sel)
      3'd1: s10 = trap_cycle;
      3'd2: s10 = ad_zero;
      3'd3: s10 = sc_sign;
      3'd4: s10 = csl_execute;
      3'd5: s10 = ~io_latch_skip;
      3'd6: s10 = ~csl_cont;
      3'd7: s10 = ~one_ms_sync;
      default: s10 = 1'b0;
    endcase
    skip_bit = (~skip_field[5] & s40) | (~skip_field[4] & s20) | (~skip_field[3] & s10);
  end

  // ---- Dispatch. Groups 40 and 10 give bits 08-11, group 20 bits 00-07
  // [manual] (CRA1, CRA2).
  logic [5:0] disp;
  logic [2:0] dsel;
  logic ret, call;
  logic [11:0] sbr_ret;
  logic [3:0] low40, low10;
  logic [7:0] high20;
  assign disp = u_disp(mir);
  assign dsel = disp[2:0];
  assign ret = ~disp[4] && dsel[1:0] == 2'b01;
  assign call = u_call(mir);
  assign sbr_ret = stack[sp];

  // BYTE DISP [manual] (DPE3): a byte pointer with S = 7 and P = 1, 8, 15, 22
  // or 29.
  logic [3:0] byte_disp;
  always_comb begin
    logic [5:0] p, s;
    p = y[37:32];  // DP 00-05
    s = y[31:26];  // DP 06-11
    if (s == 6'd7 && (p == 6'd1 || p == 6'd8 || p == 6'd15 || p == 6'd22 || p == 6'd29))
      byte_disp = {1'b0, ~y[36], ~y[35], ~y[33]};  // NOT DP 01, 02, 04
    else byte_disp = 4'd0;
  end

  always_comb begin
    case (dsel)
      3'd0: low40 = 4'd0;
      3'd1: low40 = y[19:16];  // DP 18-21
      3'd2: low40 = j_low;
      3'd3: low40 = a_eq_j ? j_low : rom_a;
      3'd4: low40 = {ad_zero, y[29], y[28], y[39]};  // AD=0, DP 08, DP 09, DP SIGN
      3'd5: low40 = y[5:2];  // DP 32-35
      3'd6: low40 = rom_a;
      default: low40 = rom_b;
    endcase
    // Input 0, DIAG ADR, reads 0: the core has no diagnostic address
    // (decision 37 of docs/pl-core.md).
    case (dsel[1:0])
      2'd0: high20 = 8'd0;
      2'd1: high20 = sbr_ret[11:4];
      2'd2: high20 = {4'b0011, j_high};
      default: high20 = a_eq_j ? {4'b0011, j_high} : 8'b0000_0010;
    endcase
    case (dsel)
      3'd1: low10 = sbr_ret[3:0];
      3'd2: low10 = {1'b0, flag_qr_37, 2'b00};  // MUL: FK2 is J bit 10
      3'd4: low10 = {memory_cycle, nicond};  // NICOND
      3'd5: low10 = byte_disp;
      3'd6: low10 = {~(ir == 9'o254 && ac == 4'd0), indirect, xr == 4'd0, 1'b0};  // EA MODE
      3'd7: low10 = {2'b00, scad_00, 1'b0};  // SCAD 00
      // Input 0 (DIAG ADR); input 3, PAGE FAIL: the backplane inputs EU1,
      // FE2, FL2 and FS2 are 0 (decision 33 of docs/pl-core.md).
      default: low10 = 4'd0;
    endcase
  end

  logic [11:0] next;
  assign next = u_j(mir)
      | (disp[4] ? 12'd0 : {high20, 4'd0})
      | (disp[5] ? 12'd0 : {8'd0, low40})
      | (disp[3] ? 12'd0 : {8'd0, low10})
      | {11'd0, skip_bit};

  // ---- The edge.
  logic [11:0] upc_next;
  logic [3:0] sp_up;
  assign sp_up = sp_q + 4'd1;
  always_comb begin
    if (page_fail) upc_next = 12'o7777;
    else if (hold) upc_next = upc_q;
    else upc_next = next;
  end

  /* verilator lint_off MULTIDRIVEN */
  always_ff @(posedge clk) begin
    if (cram_we && !busy) cram[cram_addr] <= cram_wdata & CRAM_CARRIED;
    cram_rdata <= cram[cram_addr];
  end

  // While the core is stopped, the reload of mir from upc waits for
  // `settled`: upc loads at the edge that ends a microcycle, and its path
  // to the address of the block RAM has CYCLE_CLOCKS clocks (decision 13
  // of docs/pl-core.md). In a run, the next microcycle starts before
  // `settled`; mir then keeps the word of upc_next.
  always_ff @(posedge clk) begin
    if (ce || (!busy && settled)) mir <= cram[ce ? upc_next[10:0] : upc_q[10:0]];
  end

  always_ff @(posedge clk) begin
    if (master_reset) upc_q <= 12'd0;
    else if (ce) upc_q <= upc_next;
    if (ce) begin
      if (page_fail || (!hold && call)) begin
        sp_q <= sp_up;
        stack[sp_up] <= upc_q;
      end else if (!hold && ret) begin
        sp_q <= sp_q - 4'd1;
      end
    end
  end
  /* verilator lint_on MULTIDRIVEN */

  assign dbg_stack_data = stack[dbg_stack_index];
endmodule
