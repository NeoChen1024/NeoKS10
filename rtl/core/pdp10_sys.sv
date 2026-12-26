// The executive state of the core in the form of ITS (docs/core.md, "The
// boundary for the DEC systems"): the process tables, the AC blocks, the
// page table pointers, the APR, the PI system, and the instructions 700 to
// 702 that read and write them.
//
// Only W and the PS (while the core is stopped) write the state. The formats
// of the words are those of ks10-core-soft: apr.rs for the APR and the PI
// system, pag.rs for the others.
module pdp10_sys
  import pdp10_pkg::*;
(
    input  logic clk,

    // The word that an instruction reads.
    input  sys_e       rd,
    input  logic [1:0] rd_n,  // the number of a page table pointer
    output word_t      q,

    // The write of W: `word` is C(E), and LPMR has two words before it.
    input logic       we,
    input sys_e       wr,
    input logic [1:0] wr_n,
    input half_t      e,
    input word_t      word,
    input word_t      word_1,
    input word_t      word_0,
    input logic [2:0] level,  // of the interrupt that starts

    // The PS.
    input  logic       st_we,
    input  logic [3:0] st_a,  // ST_*
    input  word_t      st_d,
    output word_t      st_q,

    output logic [2:0] block,  // the current AC block
    output logic [2:0] prev_block,
    output logic       paging, // the page table and the traps are on
    output word_t      dbr[4],
    output logic       sweep,  // W changes the page tables
    output logic [1:0] moved,  // new pointers of the executive (0) or of the user (1)
    output phys_t      ept,    // the process tables
    output phys_t      upt,

    // For the front panel: as RDAPR and RDPI, and the requests of the devices.
    output word_t      apr_word,
    output word_t      pi_word,
    output logic [6:0] bus,

    // An interrupt that the next instruction must wait for.
    output logic       irq,
    output logic       irq_ps,  // of a device of the PS, which has its vector
    output logic [2:0] irq_n
);
  word_t ubr, ebr, pcst, quantum;
  // The levels 1 to 7 are the bits 6 to 0.
  logic [7:0] apr_enabled, apr_flags;
  logic [2:0] apr_level;
  logic pi_on;
  logic [6:0] pi_active, pi_requested, pi_progress;

  assign block = ubr[29:27];
  assign prev_block = ubr[26:24];
  assign paging = ebr[22];
  assign sweep = we && wr inside {SYS_UBR, SYS_EBR, SYS_DBR, SYS_LPMR};
  always_comb begin
    moved = '0;
    if (we && wr == SYS_DBR) moved[!wr_n[1]] = {2'd0, e} != dbr[wr_n][19:0];
    if (we && wr == SYS_LPMR) moved[1] = word_0[19:0] != dbr[0][19:0] || word_1[19:0] != dbr[1][19:0];
    if (st_we && st_a inside {ST_DBR1, ST_DBR2}) moved[1] = 1'b1;
    if (st_we && st_a inside {ST_DBR3, ST_DBR4}) moved[0] = 1'b1;
  end
  assign ept = ebr[19:0];
  assign upt = ubr[19:0];

  assign apr_word = {4'd0, 2'd0, apr_enabled, 4'd0, 6'd0, apr_flags, (apr_enabled & apr_flags) != 0, apr_level};
  assign pi_word = {11'd0, pi_requested, 3'd0, pi_progress, pi_on, pi_active};
  always_comb begin
    unique case (rd)
      SYS_APR: q = apr_word;
      SYS_PI: q = pi_word;
      SYS_UBR: q = ubr;
      SYS_EBR: q = {9'd0, ebr[35:9]} & 36'o63777;
      SYS_PCST: q = pcst;
      SYS_QUANTUM: q = quantum;
      SYS_DBR1: q = dbr[0];
      SYS_DBR2: q = dbr[1];
      default: q = dbr[rd_n];
    endcase
  end

  // WRUBR: bit 0 of the word sets the AC blocks, and bit 2 the address. UBR
  // has only the bits that RDUBR gives, also from the PS.
  function automatic word_t new_ubr(input word_t old, input word_t w);
    localparam word_t BLOCKS = 36'o407700_000000;
    localparam word_t BASE = 36'o100003_777777;
    return (w[35] ? w & BLOCKS : old & BLOCKS) | (w[33] ? w & BASE : old & BASE);
  endfunction

  // The bit of the lowest level number.
  function automatic logic [6:0] highest(input logic [6:0] x);
    highest = '0;
    for (int k = 0; k < 7; k++) if (x[k]) highest = 7'd1 << k;
  endfunction

  logic [6:0] pi_sel;
  logic [7:0] apr_sel;
  assign pi_sel = e[6:0];
  assign apr_sel = e[11:4];
  always_ff @(posedge clk) begin
    if (we) begin
      unique case (wr)
        SYS_APR: begin
          apr_enabled <= (apr_enabled | {8{e[15]}} & apr_sel) & ~({8{e[14]}} & apr_sel);
          apr_flags <= apr_flags & ~({8{e[13]}} & apr_sel) | {8{e[12]}} & apr_sel;
          apr_level <= e[2:0];
        end
        SYS_PI: begin
          pi_requested <= {7{!e[12]}} & pi_requested & ~({7{e[13]}} & pi_sel) | {7{e[11]}} & pi_sel;
          pi_active <= ({7{!e[12]}} & pi_active | {7{e[10]}} & pi_sel) & ~({7{e[9]}} & pi_sel);
          pi_on <= (!e[12] && pi_on || e[7]) && !e[8];
          if (e[12]) pi_progress <= '0;
        end
        SYS_UBR: ubr <= new_ubr(ubr, word);
        // E bit 22 turns the page table and the traps on.
        SYS_EBR: ebr <= {e[14], 8'd0, e, 9'd0};
        SYS_PCST: pcst <= word;
        SYS_DBR: dbr[wr_n] <= {18'd0, e};
        SYS_LPMR: begin
          dbr[0] <= word_0;
          dbr[1] <= word_1;
          quantum <= word;
        end
        SYS_DISMISS: pi_progress <= pi_progress & ~highest(pi_progress);
        SYS_INTERRUPT: pi_progress <= pi_progress | 7'd1 << (3'd7 - level);
        default: ;
      endcase
    end
    if (st_we) begin
      unique case (st_a)
        ST_UBR: ubr <= st_d;
        ST_EBR: ebr <= st_d;
        ST_DBR1: dbr[0] <= st_d;
        ST_DBR2: dbr[1] <= st_d;
        ST_DBR3: dbr[2] <= st_d;
        ST_DBR4: dbr[3] <= st_d;
        ST_APR: {apr_enabled, apr_flags, apr_level} <= {st_d[29:22], st_d[11:4], st_d[2:0]};
        ST_PI: {pi_requested, pi_progress, pi_on, pi_active} <= {st_d[24:18], st_d[14:0]};
        ST_PCST: pcst <= st_d;
        ST_QUANTUM: quantum <= st_d;
        ST_BUS: bus <= st_d[6:0];
        default: ;
      endcase
    end
  end
  always_comb begin
    unique case (st_a)
      ST_UBR: st_q = ubr;
      ST_EBR: st_q = ebr;
      ST_DBR1: st_q = dbr[0];
      ST_DBR2: st_q = dbr[1];
      ST_DBR3: st_q = dbr[2];
      ST_DBR4: st_q = dbr[3];
      ST_APR: st_q = apr_word;
      ST_PI: st_q = pi_word;
      ST_PCST: st_q = pcst;
      ST_QUANTUM: st_q = quantum;
      default: st_q = {29'd0, bus};
    endcase
  end

  // The interrupt: the first level with a request that is on, if no level in
  // progress is before it or equal. The register is late by one clock, but
  // D has no instruction in the two clocks after a change.
  logic [6:0] wants, first;
  assign wants = (pi_requested | bus
                  // The level 0 is no level: its bit is not in the word.
                  | ((apr_enabled & apr_flags) != 0 ? 7'd1 << (3'd7 - apr_level) : 7'd0)) & pi_active;
  assign first = highest(wants);
  always_ff @(posedge clk) begin
    irq <= pi_on && first > pi_progress;
    irq_ps <= (first & bus) != 0;
    irq_n <= '0;
    for (int k = 0; k < 7; k++) if (first[k]) irq_n <= 3'(7 - k);
  end
endmodule
