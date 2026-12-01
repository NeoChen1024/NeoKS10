/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The I/O bus of the core (step R2d of docs/pl-core.md): I/O LATCH, its copy
// for SKIP/-IO BUSY, and the request of an I/O cycle to the PS (decisions 6
// and 34). The reference is emu/ks10-core-uop, `Machine::bus_clock`,
// `Machine::io_command`, `Machine::io_read_data` and the I/O write of
// `Machine::step_word`; the answers come from ks10_machine::bus on the PS.
//
// The devices are on the PS (decision 6). An I/O cycle stops the core, and
// the PS answers with the word and one bit, "sets I/O LATCH" (decision 34):
//   - A read, WRU or vector cycle sends its command at the edge that ends
//     the word that starts it (`cmd`). `cmd_wait` then holds the core
//     between microcycles until the PS answers (`reply`). The answer word
//     goes to MB in the word that completes the cycle: ks10_mem takes it
//     from the register IO_REPLY of the register block. The bit sets I/O
//     LATCH at the answer, so the state after the microcycle of the command
//     is that of the model.
//   - A write sends its data in the word that completes it. ks10_seq holds
//     that word before its edge (`io_wait`) until the PS answers whether a
//     controller took the word; the bit then sets I/O LATCH at the edge.
// There is no I/O BUSY time and no data cycle, and CLR IO BUSY has no
// effect (decision 34). A cycle with no answer leaves the latch at 0.
//
// At the edge of each word [manual] (M8622-0-CRA2 rev B, E98, E148, E183,
// E184): the copy E98 takes I/O LATCH, CLR IO LATCH clears it, and a write
// that a controller took sets it. In a page fail word (also NXM) only the
// copy loads: the CRA clock runs, and the word has no special function
// (`Machine::page_fail` calls `bus_clock` without CLR IO LATCH). A MULTI
// SHIFT word with FE SIGN 0 has the whole bus clock.
//
// `read_pending` is bit 2 of ks10_ucycle.bus: a read, WRU or vector cycle
// sent its command, and the word that completes it has not run. The
// master reset clears the bus state (decision 37).
//
// The request (IO_REQUEST of spec/regmap.toml): the bus address of VMA
// (bits 14-17 only with VMA EXTENDED; `Machine::bus_address`), VMA I/O BYTE,
// WRU and VECTOR of the VMA flags, and the PI level of a WRU or vector
// cycle. VMA holds while the core waits: for a read it is VMA after the
// load of the word, for a write VMA before the edge, as in the model. The
// PI level is PI CURRENT before the edge (DPEB E134): `io_command` runs
// before SPEC/LOAD PI of the word. It loads at the edge of the command.
//
// The data of a write is DP of the word. `io_data` takes it in the last
// clock of the microcycle while the word waits (`io_wait`), as the guest
// memory takes the data of a memory write, so the path from the state has
// CYCLE_CLOCKS clocks; the register block reads it from a register.
//
// Paths from the register block: `reply` and `reply_latch` come from its
// registers and load the cells here at the answer, one clock path each.
// The core is then stopped: the next edge of a microcycle comes at least
// one clock later (ks10_regs, `resume_q`; ks10_seq, `io_done`).
module ks10_bus (
    input  logic        clk,
    input  logic        ce,
    input  logic        page_fail,    // the word page-fails: no bus clock
    input  logic        clock_en,     // the DPE/M clock runs (ks10_core)
    input  logic        clr_latch,    // SPEC/CLR IO LATCH (group 10, code 2)
    input  logic        cmd,          // the word starts a read, WRU or vector cycle (ks10_mem)
    input  logic        io_read,      // the word completes an I/O read (ks10_seq)
    input  logic        io_write,     // the word completes an I/O write (ks10_seq)
    input  logic        io_wait,      // the write waits for the answer (ks10_seq)
    input  logic [35:0] dp,           // DP of the word
    input  logic [35:0] pi,           // the PI register (ks10_ucycle.pi)
    input  logic [21:0] vma,          // VMA 14-35
    // VMA EXTENDED, I/O BYTE, VECTOR and WRU (ks10_ucycle.vma_flags bits 8 to 5).
    input  logic [3:0]  vma_flags,
    input  logic        master_reset,
    // The answer of the PS (ks10_regs): a pulse, and the bit of IO_REPLY.
    input  logic        reply,
    input  logic        reply_latch,
    output logic        io_latch_skip,
    output logic [2:0]  bus,          // ks10_ucycle.bus
    output logic        cmd_wait = 1'b0,
    output logic [21:0] req_address,
    output logic        req_byte,
    output logic        req_wru,
    output logic        req_vector,
    output logic [2:0]  req_level,
    output logic [35:0] io_data = '0
);
  logic latch = 1'b0, skip = 1'b0, pending = 1'b0;
  logic [2:0] level_q = 3'd0;

  // PI CURRENT [manual] (M8620-0-DPEB rev B, E134): the highest level in
  // progress, the first n of 1 to 7 with PI bit 20 + n at 0 (the register
  // holds the complement; `Machine::pi_current`). 0 if none.
  logic [2:0] level;
  always_comb begin
    level = 3'd0;
    for (int n = 7; n >= 1; n--)
      if (!pi[35-(20+n)]) level = 3'(n);
  end

  always_ff @(posedge clk) begin
    if (ce) skip <= latch;
    if (ce && !page_fail) begin
      latch <= (latch & ~clr_latch) | (io_write & reply_latch);
      // The word that completes a read takes the answer; a new command in
      // the same word starts the next one.
      if (cmd && clock_en) pending <= 1'b1;
      else if (io_read) pending <= 1'b0;
    end
    if (ce && cmd && clock_en && !page_fail) begin
      cmd_wait <= 1'b1;
      level_q <= level;
    end
    if (reply && cmd_wait) begin
      cmd_wait <= 1'b0;
      if (reply_latch) latch <= 1'b1;
    end
    if (io_wait) io_data <= dp;
    if (master_reset) begin
      latch <= 1'b0;
      skip <= 1'b0;
      pending <= 1'b0;
      cmd_wait <= 1'b0;
    end
  end

  assign io_latch_skip = skip;
  assign bus = {pending, skip, latch};
  assign req_address = {vma_flags[3] ? vma[21:18] : 4'd0, vma[17:0]};
  assign req_byte = vma_flags[2];
  assign req_wru = vma_flags[0];
  assign req_vector = vma_flags[1] & ~vma_flags[0];
  // The level goes with a WRU or vector cycle of the VMA flags after the
  // edge; a read has 0.
  assign req_level = vma_flags[0] || vma_flags[1] ? level_q : 3'd0;
endmodule
