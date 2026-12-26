// Properties of the registers of the core (rtl/core/pdp10_regs.sv), for
// pdp10_regs.sby. The master of the registers and the core are free inputs, with
// the rules below.
import core_regmap_pkg::*;
module pdp10_regs_formal (
    input logic clk,
    input logic rst
);
  (* anyseq *) logic [19:0] s_awaddr, s_araddr;
  (* anyseq *) logic [11:0] s_awid, s_arid;
  (* anyseq *) logic [31:0] s_wdata;
  (* anyseq *) logic [3:0] s_arlen;
  (* anyseq *) logic s_awvalid, s_wlast, s_wvalid, s_bready, s_arvalid, s_rready;
  (* anyseq *) logic idle, stop_now, stop_instr, io_req, io_write, io_byte, rec_valid, bus_error;
  (* anyseq *) logic [31:0] done;
  (* anyseq *) logic [8:0] dirty;
  (* anyseq *) logic [30:0] pc_word;
  (* anyseq *) logic [21:0] io_a;
  (* anyseq *) pdp10_pkg::word_t io_d, other;
  (* anyseq *) pdp10_pkg::record_t rec;
  logic s_awready, s_wready, s_bvalid, s_arready, s_rvalid, s_rlast, irq;
  logic [11:0] s_bid, s_rid;
  logic [31:0] s_rdata, limit, base;
  logic rst_core, run, start, st_we, clr, io_done, io_bad;
  logic [7:0] st_a;
  pdp10_pkg::word_t st_d, st_q, io_word;
  logic [11:0] mem_pages;
  pdp10_pkg::phys_t clr_a;
  logic [10:0] clr_n;

  // The core: it runs after `start` until `stop_now`. `stopped` also needs an idle
  // bridge, which is not idle at the clock of a clear (rtl/core/pdp10_mem.sv).
  logic running, stopped;
  always_ff @(posedge clk) running <= !rst && !rst_core && (start || running && !stop_now);
  assign stopped = !running && idle && !clr;
  // One word of the state.
  (* anyconst *) logic [7:0] k;
  (* anyconst *) pdp10_pkg::word_t v;
  assign st_q = st_a == k ? v : other;
  // One lamp of the front panel. Its brightness comes one clock after the number.
  logic [31:0] panel;
  logic [7:0] lamp_a, lamp_q;
  (* anyconst *) logic [7:0] lamp_n, lamp_v;
  (* anyseq *) logic [7:0] lamp_other;
  always_ff @(posedge clk) lamp_q <= lamp_a == lamp_n ? lamp_v : lamp_other;

  logic [1:0] f_state;  // 0 halted, 1 starts, 2 runs
  logic f_clears;
  logic [19:0] f_wa, f_ra;
  logic [3:0] f_left;
  pdp10_regs dut (.*);

  logic init = 1'b1;
  always_ff @(posedge clk) init <= 1'b0;
  always_comb if (init) assume (rst);

  // ------------------------------------------------- the rules of the master
  always_ff @(posedge clk)
    if (!init && !$past(rst) && !rst) begin
      if ($past(s_awvalid && !s_awready)) assume (s_awvalid && $stable(s_awaddr) && $stable(s_awid));
      if ($past(s_wvalid && !s_wready)) assume (s_wvalid && $stable(s_wdata) && $stable(s_wlast));
      if ($past(s_arvalid && !s_arready)) assume (s_arvalid && $stable(s_araddr) && $stable(s_arlen) && $stable(s_arid));
    end

  // ------------------------------------------------------------------ AXI
  always_ff @(posedge clk)
    if (!init && !$past(rst) && !rst) begin
      if ($past(s_bvalid && !s_bready)) assert (s_bvalid && $stable(s_bid));
      if ($past(s_rvalid && !s_rready)) assert (s_rvalid && $stable(s_rdata) && $stable(s_rid) && $stable(s_rlast));
    end
  // The beats of a read: `left_n` is the number of the ones to come.
  logic reads;
  logic [4:0] left_n;
  logic [11:0] rid_n;
  logic [19:0] ra_n;
  always_ff @(posedge clk)
    if (rst) reads <= 1'b0;
    else if (s_arvalid && s_arready) {reads, left_n, rid_n, ra_n} <= {1'b1, 5'(s_arlen) + 5'd1, s_arid, s_araddr[19:2], 2'b00};
    else if (s_rvalid && s_rready) {reads, left_n, ra_n} <= {left_n != 5'd1, left_n - 5'd1, ra_n + 20'd4};
  always_comb
    if (!init && !rst) begin
      assert (s_arready == !reads);
      if (s_rvalid) assert (reads && s_rlast == (left_n == 5'd1) && s_rid == rid_n);
      if (reads) assert (f_ra == ra_n && f_left == 4'(left_n - 5'd1) && left_n != 0 && left_n <= 5'd16 && s_rid == rid_n);
    end
  // A read of a word of the state gives the word, also with a write at the same
  // time.
  always_comb
    if (!init && !rst && s_rvalid && ra_n[19:11] == STATE_OFFSET[19:11] && ra_n[10:3] == k)
      assert (s_rdata == (ra_n[2] ? 32'(v[35:32]) : v[31:0]));
  // The same for the brightness of a lamp.
  always_comb
    if (!init && !rst && s_rvalid && ra_n[19:10] == PANEL_LAMPS_OFFSET[19:10] && ra_n[9:2] == lamp_n)
      assert (s_rdata == 32'(lamp_v));
  // The lamps of the PS change only with a write of PANEL, to the word of it.
  always_ff @(posedge clk)
    if (!init && !$past(rst) && !rst) begin
      if ($past(s_wvalid && s_wready && f_wa == PANEL_OFFSET[19:0])) assert (panel == ($past(s_wdata) & PANEL_MASK));
      else assert ($stable(panel));
    end

  // ------------------------------------------------------------- the core
  logic writes;  // between the address and the answer of a write
  always_ff @(posedge clk)
    if (rst) writes <= 1'b0;
    else if (s_awvalid && s_awready) writes <= 1'b1;
    else if (s_bvalid && s_bready) writes <= 1'b0;
  logic clears;  // a CLEAR that the bridge did not get yet
  logic takes;
  assign takes = s_wvalid && s_wready && f_wa == CLEAR_OFFSET[19:0] && f_state == 2'd0;
  always_ff @(posedge clk) clears <= !rst && (takes || clears && !clr);
  always_comb
    if (!init && !rst) begin
      assert (s_awready == !writes);
      // The bridge gets each CLEAR, one time, while it has no work, and before the
      // answer to the write.
      if (clr) assert (clears && !running);
      if (s_bvalid) assert (!clears || clr);
      assert (f_clears == (clears && !clr));
      if (f_clears) assert (f_state == 2'd0 && writes && !running);
      // The start waits for the bridge.
      if (start) assert (stopped && !clears);
      if (f_state == 2'd2 || running) assert (!clr);
      if (running) assert (f_state == 2'd2);
    end
  always_ff @(posedge clk)
    if (!init && !$past(rst) && !rst) begin
      // The limit and the memory do not change while the core runs, except that
      // the limit can change while it waits for the PS.
      if (running && $past(running) && !$past(io_req)) assert ($stable(limit));
      if (running && $past(running)) assert ($stable(base) && $stable(mem_pages));
      if (io_done) assert ($past(io_req && running || io_req && f_state == 2'd2));
      // One answer for one request.
      if ($past(io_done)) assert (!io_done || $past(io_req));
    end

  always_ff @(posedge clk)
    if (!rst) begin
      cover (start && $past(clr, 3));
      cover (io_done && io_bad);
      cover (s_rvalid && s_rready && s_rlast && $past(s_rvalid && s_rready, 3));
    end
endmodule
