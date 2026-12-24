/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The signature of the microcycles and the trace of the last 1024
// microcycles (docs/pl-core.md, decision 23 and step R1c).
//
// The register block gives `sample` once for each microcycle, after its
// last wait (docs/pl-core.md, decision 49): in the clock after the end of
// the microcycle if it has no read, WRU, vector or device stop; else in
// the clock after the last answer of the PS, or in the clock of a master
// reset that ends a read, WRU or vector wait. In that clock the outputs of
// the core hold the state after the microcycle, with the presets of the
// answers (I/O LATCH, the device part of DPEB E167, INT 10). At the end of
// that clock the signature takes one step over the packed record of the
// table signature of spec/capi.toml (rtl/gen/ks10_sig_pkg.sv), and the
// trace takes one entry. All paths start at registers and take one clock;
// they are outside the core, so the multicycle constraint of the core does
// not cover them.
//
// A trace entry has 4 words: w0 upc in 11:0, sp in 15:12, writes in 19:16,
// csl in 27:20, e603 bit 0 in 28; w1 DEC bits 4 to 35 of dp; w2 DEC bits 0
// to 3 of dp in 3:0, mem_address in 25:4, e603 bits 1 to 4 in 29:26; w3 the
// signature after the microcycle. Word i of the memory TRACE is word i mod 4 of entry
// (ptr + i / 4) mod 1024, so entry 0 is the oldest.
module ks10_sig
  import ks10_sig_pkg::*;
(
    input  logic        clk,
    input  logic        sample,
    input  logic [11:0] upc,
    input  logic [3:0]  sp,
    input  logic [39:0] q,
    input  logic [35:0] dp,
    input  logic [9:0]  sc,
    input  logic [9:0]  fe,
    input  logic [12:0] ir,
    input  logic [4:0]  xr,
    input  logic [5:0]  blocks,
    input  logic [35:0] vma,
    input  logic [8:0]  vma_flags,
    input  logic [4:0]  cycle,
    input  logic [35:0] mb,
    input  logic [17:0] flags,
    input  logic [35:0] apr_enables,
    input  logic [7:0]  apr_flags,
    input  logic [35:0] pi,
    input  logic [3:0]  writes,
    input  logic [9:0]  ram_address,
    input  logic [21:0] mem_address,
    input  logic [35:0] ram_word,
    input  logic [7:0]  csl,
    input  logic [27:0] latches,
    input  logic [4:0]  e603,
    output logic [31:0] signature = '0,
    input  logic [11:0] trace_addr,
    output logic [31:0] trace_rdata
);
  logic [9:0] ptr = '0;
  (* ram_style = "block" *) logic [127:0] trace[1024] = '{default: '0};

  logic [31:0] next;
  assign next = ks10_sig_next(signature, ks10_sig_pack(
      upc, sp, q, dp, sc, fe, ir, xr, blocks, vma, vma_flags, cycle, mb, flags, apr_enables,
      apr_flags, pi, writes, ram_address, mem_address, ram_word, csl, latches, e603));

  logic [127:0] entry;
  assign entry = {next, 2'd0, e603[4:1], mem_address, dp[35:32], dp[31:0],
                  3'd0, e603[0], csl, writes, sp, upc};

  always_ff @(posedge clk) begin
    if (sample) begin
      signature <= next;
      trace[ptr] <= entry;
      ptr <= ptr + 10'd1;
    end
  end

  // The read port: the entry and the word, one clock after the address.
  logic [127:0] t_q;
  logic [1:0] part_q;
  always_ff @(posedge clk) begin
    t_q <= trace[ptr + trace_addr[11:2]];
    part_q <= trace_addr[1:0];
  end
  assign trace_rdata = t_q[32*part_q+:32];
endmodule
