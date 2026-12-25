// The memory bridge (docs/core.md, "Step P5"): the cache in two copies, one for
// the fetch and one for the data, the write queue, and the AXI master.
//
// - Both copies always have the same content. A store writes the line in both,
//   if it is there, and always goes to the queue.
// - The hit of a read is late in the clock, so the core puts it in a register.
//   After a miss, the core asks with `i_req` or `d_req`, and waits for `done`.
//   The bridge first looks again in the cache: the line can be there now.
// - A fill starts only if no older instruction can store, the queue is empty and
//   each write has its answer. So a read never passes a write, and a store
//   never meets a line that changes. `filling` stops the stores in M.
// - During a fill, the words of the line come from a buffer, each as soon as it
//   is there. The line is valid at the end.
// - A word with a wrong check bit gives `bad`, and its line is not valid.
//
// The names from the packages are complete, because Yosys cannot import a
// package in the header of a module.
module pdp10_mem #(
    parameter int SET_BITS = 10  // two ways of 2**SET_BITS lines of 8 words
) (
    input logic clk,
    // Not the reset of the core: an AXI transaction must end.
    input logic rst,

    input logic [31:0] base,      // the byte address of word 0, a multiple of 8 Mi
    input logic [11:0] mem_pages, // the size of the memory, in pages of 512 words

    // The fetch and the data: the last read of each.
    input  logic  im_en,
    input  pdp10_pkg::phys_t im_a,
    output logic  im_hit,
    output pdp10_pkg::word_t im_d,
    input  logic  dm_en,
    input  pdp10_pkg::phys_t dm_a,
    output logic  dm_hit,
    output logic  dm_way,
    output pdp10_pkg::word_t dm_d,

    // After a miss. `i_first`: no older instruction can store. At a request of
    // the data, the last older store is in W, so it is in the queue one clock
    // later, or the queue is full. `d_store`: a store to the same word follows,
    // so the answer comes when the line is valid.
    input  logic  i_req,
    input  logic  i_first,
    input  pdp10_pkg::phys_t i_a,
    output logic  i_done,
    output logic  i_bad,
    output pdp10_pkg::word_t i_word,
    input  logic  d_req,
    input  logic  d_store,
    input  pdp10_pkg::phys_t d_a,
    output logic  d_done,
    output logic  d_bad,
    output pdp10_pkg::word_t d_word,
    output logic  d_way,
    output logic  filling,

    // The stores, with the hit of the line.
    input  logic  wm_en,
    input  pdp10_pkg::phys_t wm_a,
    input  pdp10_pkg::word_t wm_d,
    input  logic  wm_hit,
    input  logic  wm_way,
    output logic  wm_ok,

    // While the core is stopped: clear the `clr_n` lines from the word `clr_a`,
    // each in 2 clocks. 1024 lines are the complete cache, also for other
    // addresses, in 1024 clocks.
    input  logic        clr,
    input  pdp10_pkg::phys_t       clr_a,
    input  logic [10:0] clr_n,
    output logic        idle,
    output logic        drops,      // it clears the line `drops_a`
    output logic        drops_all,  // the complete cache
    output logic [16:0] drops_a,

    output logic        arvalid,
    input  logic        arready,
    output logic [31:0] araddr,
    input  logic        rvalid,
    input  logic [63:0] rdata,
    input  logic [ 1:0] rresp,
    input  logic        rlast,
    output logic        awvalid,
    input  logic        awready,
    output logic [31:0] awaddr,
    output logic        wvalid,
    input  logic        wready,
    output logic [63:0] wdata,
    input  logic        bvalid
`ifdef FORMAL
    ,
    // For the invariants of tb/core/pdp10_mem_formal.sv.
    output logic [4:0] f_queue,
    output logic [4:0] f_writes,
    output logic [1:0] f_fill,
    output logic [3:0] f_in,
    output logic [3:0] f_out,
    input logic [3:0] f_slot,
    output logic [55:0] f_word
`endif
);
  localparam int TAG = 17 - SET_BITS;
  typedef logic [SET_BITS-1:0] set_t;
  typedef logic [TAG:0] tag_t;  // the valid bit, and the high bits of the address
  function automatic logic [SET_BITS-1:0] set_of(input logic [19:0] a);
    set_of = a[3+:SET_BITS];
  endfunction
  function automatic logic [TAG:0] tag_of(input logic [19:0] a);  // a valid tag
    tag_of = {1'b1, a[19-:TAG]};
  endfunction

  logic [10:0] sweep_n;  // the lines to clear
  logic sweeping;
  assign sweeping = sweep_n != 0;
  assign drops = sweeping;

  // --------------------------------------------------------- the two copies
  pdp10_pkg::phys_t i_q, d_q;
  always_ff @(posedge clk) begin
    if (im_en) i_q <= im_a;
    if (dm_en) d_q <= dm_a;
  end
  // Port B: a store, a word of a fill, or the second look after a miss.
  logic look;
  pdp10_pkg::phys_t look_a;
  logic [1:0] db_we, tb_we;
  logic [SET_BITS+2:0] db_a;
  pdp10_pkg::word_t db_d;
  set_t tb_a;
  tag_t tb_d;
  logic [1:0][TAG:0] ti_q, td_q, tb_q;
  logic [1:0][35:0] di_q, dd_q, db_q;
  logic [1:0][TAG:0] ti_b;  // not used
  logic [1:0][35:0] di_b;   // not used
  for (genvar w = 0; w < 2; w++) begin : g_way
    pdp10_ram #(.BITS(SET_BITS), .WIDTH(TAG + 1)) tag_i (
        .clk(clk), .a_en(im_en), .a(set_of(im_a)), .a_q(ti_q[w]),
        .b_en(tb_we[w]), .b_we(tb_we[w]), .b(tb_a), .b_d(tb_d), .b_q(ti_b[w]));
    pdp10_ram #(.BITS(SET_BITS), .WIDTH(TAG + 1)) tag_d (
        .clk(clk), .a_en(dm_en), .a(set_of(dm_a)), .a_q(td_q[w]),
        .b_en(tb_we[w] || look || sweeping), .b_we(tb_we[w]), .b(tb_a), .b_d(tb_d), .b_q(tb_q[w]));
    pdp10_ram #(.BITS(SET_BITS + 3)) data_i (
        .clk(clk), .a_en(im_en), .a(im_a[SET_BITS+2:0]), .a_q(di_q[w]),
        .b_en(db_we[w]), .b_we(db_we[w]), .b(db_a), .b_d(db_d), .b_q(di_b[w]));
    pdp10_ram #(.BITS(SET_BITS + 3)) data_d (
        .clk(clk), .a_en(dm_en), .a(dm_a[SET_BITS+2:0]), .a_q(dd_q[w]),
        .b_en(db_we[w] || look), .b_we(db_we[w]), .b(db_a), .b_d(db_d), .b_q(db_q[w]));
  end
  logic [1:0] ih, dh, lh;
  always_comb
    for (int w = 0; w < 2; w++) begin
      ih[w] = ti_q[w] == tag_of(i_q);
      dh[w] = td_q[w] == tag_of(d_q);
      lh[w] = tb_q[w] == tag_of(look_a);
    end
  assign im_hit = |ih;
  assign im_d   = ih[1] ? di_q[1] : di_q[0];
  assign dm_hit = |dh;
  assign dm_way = dh[1];
  assign dm_d   = dh[1] ? dd_q[1] : dd_q[0];

  // ------------------------------------------------------------- the queue
  (* ram_style = "distributed" *) logic [55:0] queue[16];
  logic [3:0] q_in, q_out;
  logic [4:0] q_count;
  logic [4:0] writes;  // on their way, without an answer
  logic q_pop, drained;
  pdp10_pkg::phys_t q_a;
  pdp10_pkg::word_t q_d;
  assign wm_ok = !q_count[4];
  assign {q_a, q_d} = queue[q_out];
  assign q_pop = q_count != 0 && !writes[4] && (!awvalid || awready) && (!wvalid || wready);
  assign drained = q_count == 0 && writes == 0 && !wm_en;
  always_ff @(posedge clk) begin
    if (wm_en) queue[q_in] <= {wm_a, wm_d};
    if (awready) awvalid <= 1'b0;
    if (wready) wvalid <= 1'b0;
    if (q_pop) begin
      {awvalid, wvalid} <= '1;
      awaddr <= base | {9'd0, q_a, 3'd0};
      wdata <= {21'd0, ks10_ecc_pkg::check_bits(q_d), q_d};
    end
    q_in <= q_in + 4'(wm_en);
    q_out <= q_out + 4'(q_pop);
    q_count <= q_count + 5'(wm_en) - 5'(q_pop);
    writes <= writes + 5'(q_pop) - 5'(bvalid);
    if (rst) {awvalid, wvalid, q_in, q_out, q_count, writes} <= '0;
  end

  // -------------------------------------------------------------- the fill
  enum logic [1:0] {
    NONE,
    ADDR,
    DATA,
    LAST   // the tag becomes valid
  } fill;
  pdp10_pkg::phys_t f_a;            // the word that the core asked for first
  logic  f_way, f_bad;
  logic [7:0] f_have;    // the good words in the buffer
  (* ram_style = "distributed" *) pdp10_pkg::word_t buffer[8];
  logic [2:0] f_next;    // the word of the next beat
  // A beat, one clock after the port.
  logic        b_valid, b_error, b_last, b_good;
  logic [2:0]  b_n;
  logic [63:0] b_d;
  assign b_good = !b_error && ks10_ecc_pkg::check_bits(b_d[35:0]) == b_d[42:36];
  assign filling = fill != NONE;
`ifdef FORMAL
  // At power on, each register of the FPGA is 0. So no part writes the tags
  // before the reset.
  initial begin
    fill = NONE;
    sweep_n = '0;
  end
  assign f_queue = q_count;
  assign f_writes = writes;
  assign f_fill = fill;
  assign f_in = q_in;
  assign f_out = q_out;
  assign f_word = queue[f_slot];
`endif
  logic start;
  logic start_way;
  pdp10_pkg::phys_t start_a;
  always_ff @(posedge clk) begin
    b_valid <= rvalid;
    b_d <= rdata;
    b_error <= rresp != 0;
    b_last <= rlast;
    b_n <= f_next;
    if (rvalid) f_next <= f_next + 3'd1;
    if (b_valid) begin
      buffer[b_n] <= b_d[35:0];
      f_have[b_n] <= b_good;
      if (!b_good) f_bad <= 1'b1;
    end
    unique case (fill)
      NONE:
      if (start) begin
        fill <= ADDR;
        f_a <= start_a;
        f_way <= start_way;
        f_bad <= 1'b0;
        f_have <= '0;
        f_next <= start_a[2:0];
        arvalid <= 1'b1;
        araddr <= base | {9'd0, start_a, 3'd0};
      end
      ADDR:
      if (arready) begin
        arvalid <= 1'b0;
        fill <= DATA;
      end
      DATA: if (b_valid && b_last) fill <= LAST;
      LAST: fill <= NONE;
    endcase
    if (rst) begin
      fill <= NONE;
      arvalid <= 1'b0;
      b_valid <= 1'b0;
    end
  end

  // ------------------------------------------------------------ the misses
  // The request of the data goes first: the fetch waits for the instructions
  // before it.
  enum logic [1:0] {
    ASK,
    LOOK,
    WAIT
  } state;
  logic  for_d;            // the request in LOOK and WAIT
  logic  want_i, want_d, want, ask_d;
  pdp10_pkg::phys_t ask_a;
  assign want_i = i_req && !i_done;
  assign want_d = d_req && !d_done;
  assign ask_d = state == ASK ? want_d : for_d;
  assign ask_a = ask_d ? d_a : i_a;
  assign want = ask_d ? want_d : want_i && !want_d;
  assign look_a = ask_a;

  logic same, arrives, there, wrong, answer, a_bad;
  pdp10_pkg::word_t a_word;
  assign same = filling && ask_a[19:3] == f_a[19:3];
  assign arrives = b_valid && b_n == ask_a[2:0];
  assign there = f_have[ask_a[2:0]] || arrives && b_good;
  assign wrong = arrives && !b_good || fill == LAST && !f_have[ask_a[2:0]];
  assign look = state == ASK && want && !filling && !wm_en;
  logic beyond, may_start;
  assign beyond = {1'b0, ask_a[19:9]} >= mem_pages;
  assign may_start = state == WAIT && want && !filling && (ask_d || i_first) && drained;
  assign start = may_start && !beyond;
  assign start_a = ask_a;
  always_comb begin
    answer = 1'b0;
    a_bad = 1'b0;
    a_word = arrives ? b_d[35:0] : buffer[ask_a[2:0]];
    if (same) begin
      answer = want && (there || wrong) && (fill == LAST || !(ask_d && d_store));
      a_bad = !there;
    end else if (state == LOOK) begin
      answer = want && lh != 0;
      a_word = lh[1] ? db_q[1] : db_q[0];
    end else if (may_start && beyond) begin
      answer = 1'b1;
      a_bad = 1'b1;
    end
  end
  // The way for a fill: an empty one, or the one that was not the last to hit.
  (* ram_style = "distributed" *) logic used[1 << SET_BITS];
  initial for (int k = 0; k < 1 << SET_BITS; k++) used[k] = 1'b0;
  logic d_read, i_read, u_we, u_way;
  set_t u_set;
  always_ff @(posedge clk) begin
    d_read <= dm_en;
    i_read <= im_en;
    // Of two hits in one clock, one is enough.
    u_we <= d_read && dm_hit || i_read && im_hit;
    u_set <= d_read && dm_hit ? set_of(d_q) : set_of(i_q);
    u_way <= d_read && dm_hit ? dh[1] : ih[1];
    if (u_we) used[u_set] <= u_way;
  end
  always_ff @(posedge clk) begin
    i_done <= answer && !ask_d;
    d_done <= answer && ask_d;
    {i_bad, d_bad} <= {2{a_bad}};
    i_word <= a_word;
    d_word <= a_word;
    d_way <= same ? f_way : lh[1];
    unique case (state)
      ASK: if (look) state <= LOOK;
      LOOK: state <= lh != 0 ? ASK : WAIT;
      WAIT: if (may_start) state <= ASK;
      default: state <= ASK;
    endcase
    if (state == ASK) for_d <= want_d;
    if (state == LOOK) start_way <= tb_q[0][TAG] && (!tb_q[1][TAG] || !used[set_of(ask_a)]);
    // The request went away, or an older one came.
    if (!want) state <= ASK;
    if (rst) state <= ASK;
  end

  // ------------------------------------------------- the writes of the cache
  logic [16:0] sweep;
  logic sweep_all;
  logic swept;  // the tags of the line are at port B
  assign drops_all = sweep_all;
  assign drops_a = sweep;
  always_ff @(posedge clk) begin
    swept <= sweeping && !swept && !sweep_all;
    if (clr) {sweep, sweep_n, sweep_all} <= {clr_a[19:3], clr_n, clr_n[10]};
    else if (sweeping && (swept || sweep_all)) {sweep, sweep_n} <= {sweep + 17'd1, sweep_n - 11'd1};
    if (rst) sweep_n <= '0;
  end
  always_comb begin
    db_we = '0;
    db_a = look_a[SET_BITS+2:0];
    db_d = wm_d;
    if (b_valid) begin
      db_we[f_way] = 1'b1;
      db_a = {set_of(f_a), b_n};
      db_d = b_d[35:0];
    end else if (wm_en) begin
      db_we[wm_way] = wm_hit;
      db_a = wm_a[SET_BITS+2:0];
    end
    tb_we = '0;
    tb_a = set_of(look_a);
    tb_d = '0;
    if (start) tb_we[start_way] = 1'b1;
    else if (fill == LAST) begin
      tb_we[f_way] = !f_bad;
      tb_a = set_of(f_a);
      tb_d = tag_of(f_a);
    end else if (sweeping) begin
      for (int w = 0; w < 2; w++) tb_we[w] = sweep_all || swept && tb_q[w] == tag_of({sweep, 3'd0});
      tb_a = set_of({sweep, 3'd0});
    end
  end
  assign idle = drained && !filling && !sweeping && !clr;

`ifndef FORMAL
  always_ff @(posedge clk)
    if (!rst) begin
      assert (!(wm_en && !wm_ok)) else $error("a store to a full queue");
      assert (!(wm_en && filling)) else $error("a store during a fill");
      assert (!(&ih) && !(&dh)) else $error("a line in both ways");
      assert (!sweeping || !(im_en || dm_en)) else $error("a read during a clear");
    end
`endif
endmodule
