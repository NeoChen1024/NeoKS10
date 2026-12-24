/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The DBus and DBM mixers with the byte insertion ([manual] DPE3, DPE4, DPM1, DPM2;
// docs/pl-core.md, "Parts of the core"). The reference is
// emu/ks10-core-uop, `Machine::dbus`, `Machine::dbm`, `Machine::dbm_apr`,
// `Machine::dbm_exp` and `Machine::dbus_pc_flags`.
//
// Words are [35:0], DEC bit k is bit 35-k.
//
// Sources. A comment that names a sheet and its chips reads that drawing of
// MP00540 [manual]: M8620-0-DPE3 and DPE4 rev B,
// M8621-0-DPM1, DPM2, DPM5 rev B and DPMC rev D.
//
// The model computes the DBus once in a word, with DP before the clock
// (`Machine::step_word`, `Alu::early`), and uses it for the D input of the
// 2901 unit, the RAM file write, IR and XR. DP before the clock is `dp_e`,
// Y of the 2901 unit with D = 0, in each word, and `scad_e` is SCAD of it
// (decisions 5 and 30 of docs/pl-core.md): the DBus, the DBM inputs of DP,
// the byte insertion outside the byte and SCAD of the DBM inputs take
// them. No input depends on F, so the netlist has no loop.
//
// The unit gives the DBus twice (decision 26 of docs/pl-core.md). `dbus`
// takes DP before the clock from the 2901 unit in the same microcycle: it
// goes to the RAM file write, IR and XR. `dbus_d` takes it from the
// register of ks10_core (`dp_q`, `scad_q`): it goes to the D input of the
// 2901 unit. A word that needs DP before the clock there has the long
// form, and the register loads in its middle; in the other words, nothing
// that `dbus_d` gives depends on it.
module ks10_dbus
  import ks10_core_pkg::*;
(
    input  logic [1:0]  dbus_sel,       // DBUS
    input  logic [2:0]  dbm_sel,        // DBM
    input  logic [2:0]  spec_low,       // SPEC bits 2:0: BYTE
    input  logic        force_ramfile,  // [manual] DPM5 E14: DBUS 3 takes the RAM file
    input  logic [17:0] num,
    input  logic [35:0] dp_e,
    input  logic [9:0]  scad_e,
    input  logic [35:0] dp_q,           // the same two from the register
    input  logic [9:0]  scad_q,
    input  logic [35:0] ram_word,       // the RAM file at the read address
    input  logic [35:0] pc_flags_word,  // DBus input 0
    input  logic [17:0] apr_right,      // DBM input 0, DEC bits 18-35
    input  logic [9:0]  msec_count,     // [manual] DPMC MSEC COUNT 11:2 (DEC 24-33)
    input  logic [35:0] vma_word,       // DBM input 5: VMA flags,,VMA
    input  logic [35:0] mb,
    output logic [35:0] dbus,
    output logic [35:0] dbus_d
);
  function automatic logic [35:0] dbm(input logic [2:0] sel, input logic [2:0] low,
                                      input logic [17:0] n, input logic [35:0] dp,
                                      input logic [9:0] scad,
                                      input logic [17:0] apr, input logic [9:0] count,
                                      input logic [35:0] vw, input logic [35:0] mbv);
    logic [35:0] by, mask;
    by = bytes(scad);
    case (sel)
      // APR: bytes of SCAD in DEC 0-16, SCAD 00 in DEC 17 [manual] (DPM1, DPM2).
      3'd0: return {by[35:19], scad[9], apr};
      // BYTES, and DP 35 in bit 35 [manual] (DPM1, DPM2).
      3'd1: return {by[35:1], dp[0]};
      // EXP: SCAD 02-09 in DEC 1-8, DP 09-17, MSEC COUNT 24-33 [manual] (DPM1,
      // DPM2, DPMC).
      3'd2: return {1'b0, scad[7:0], dp[26:18], 6'd0, count, 2'b00};
      3'd3: begin
        // SPEC 1 to 5 insert byte 1 to 5 of BYTES; 0, 6 and 7 give DP. Bit 35
        // stays DP 35 [manual] (DPM2 E188). The other bits are DP before
        // the clock (decision 30 of docs/pl-core.md).
        // Byte n is DEC bits 7(n-1) to 7(n-1)+6: SV bits 35-7(n-1) down.
        case (low)
          3'd1: mask = 36'h7F << 29;
          3'd2: mask = 36'h7F << 22;
          3'd3: mask = 36'h7F << 15;
          3'd4: mask = 36'h7F << 8;
          3'd5: mask = 36'h7F << 1;
          default: mask = 36'h0;
        endcase
        return (dp & ~mask) | (by & mask);
      end
      3'd4: return {dp[17:0], dp[35:18]};  // DP SWAP
      3'd5: return vw;
      3'd6: return mbv;
      default: return {n, n};
    endcase
  endfunction

  function automatic logic [35:0] mix(input logic [1:0] dsel, input logic force_rf,
                                      input logic [35:0] dp, input logic [35:0] dmw,
                                      input logic [35:0] ram, input logic [35:0] pcf);
    logic [1:0] s;
    s = force_rf && dsel == 2'd3 ? 2'd2 : dsel;
    case (s)
      2'd0: return pcf;
      2'd1: return dp;
      2'd2: return ram;
      default: return dmw;
    endcase
  endfunction

  logic [35:0] dbm_word, dbm_rd;
  assign dbm_word = dbm(dbm_sel, spec_low, num, dp_e, scad_e, apr_right, msec_count, vma_word, mb);
  assign dbus = mix(dbus_sel, force_ramfile, dp_e, dbm_word, ram_word, pc_flags_word);
  assign dbm_rd = dbm(dbm_sel, spec_low, num, dp_q, scad_q, apr_right, msec_count, vma_word, mb);
  assign dbus_d = mix(dbus_sel, force_ramfile, dp_q, dbm_rd, ram_word, pc_flags_word);
endmodule
