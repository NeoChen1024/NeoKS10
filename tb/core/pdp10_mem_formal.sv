// Formal properties of the memory bridge (rtl/core/pdp10_mem.sv), with a cache
// of 2 sets. tb/core/pdp10_mem.sby has the tasks.
//
// Assumptions, the contract of the core:
//   - a store comes only if the queue has a place, and never during a fill;
//   - its hit and its way are those of a look at the same address, with no fill
//     after the look;
//   - an address stays the same while its request waits, and the data asks
//     only if no older store is on its way to the same word;
//   - the clear of lines comes only while the core is stopped.
// Assumptions, the AXI port: 8 beats for each read, and one answer for each
// write after its address and its word.
//
// Properties:
//   PROPS_ORDER: a read address goes out only if each store has its answer.
//     VALID stays until READY, and the payload does not change.
//   PROPS_QUEUE: the store number N goes out as the write number N, with its
//     address, its word and its check bits.
//   PROPS_DATA: each word that the bridge gives for the address A is the last one
//     that was stored there.
module pdp10_mem_formal (
    input logic clk,
    input logic rst,
    input logic im_en, dm_en, i_req, i_first, d_req, d_store, wm_en, wm_hit, wm_way, clr,
    input pdp10_pkg::phys_t im_a, dm_a, i_a, d_a, wm_a, clr_a,
    input pdp10_pkg::word_t wm_d,
    input logic [10:0] clr_n,
    input logic arready, rvalid, awready, wready, bvalid,
    input logic [63:0] rdata,
    input logic [1:0] rresp
);
  logic im_hit, dm_hit, dm_way, i_done, i_bad, d_done, d_bad, d_way, filling, wm_ok, idle;
  logic arvalid, awvalid, wvalid, rlast;
  pdp10_pkg::word_t im_d, dm_d, i_word, d_word;
  logic [31:0] araddr, awaddr;
  logic [63:0] wdata;
  logic [4:0] f_queue, f_writes;
  logic [3:0] f_in, f_out, f_slot;
  logic [55:0] f_word;
  logic [1:0] f_fill;  // 0 none, 1 the address, 2 the words, 3 the tag
  localparam logic [31:0] BASE = 32'h1000_0000;
  pdp10_mem #(.SET_BITS(1)) dut (
      .clk(clk), .rst(rst), .base(BASE), .mem_pages(12'd1024),
      .im_en(im_en), .im_a(im_a), .im_hit(im_hit), .im_d(im_d),
      .dm_en(dm_en), .dm_a(dm_a), .dm_hit(dm_hit), .dm_way(dm_way), .dm_d(dm_d),
      .i_req(i_req), .i_first(i_first), .i_a(i_a), .i_done(i_done), .i_bad(i_bad), .i_word(i_word),
      .d_req(d_req), .d_store(d_store), .d_a(d_a), .d_done(d_done), .d_bad(d_bad),
      .d_word(d_word), .d_way(d_way), .filling(filling),
      .wm_en(wm_en), .wm_a(wm_a), .wm_d(wm_d), .wm_hit(wm_hit), .wm_way(wm_way), .wm_ok(wm_ok),
      .clr(clr), .clr_a(clr_a), .clr_n(clr_n), .idle(idle),
      .arvalid(arvalid), .arready(arready), .araddr(araddr), .rvalid(rvalid), .rdata(rdata), .rresp(rresp),
      .rlast(rlast), .awvalid(awvalid), .awready(awready), .awaddr(awaddr), .wvalid(wvalid), .wready(wready),
      .wdata(wdata), .bvalid(bvalid), .f_queue(f_queue), .f_writes(f_writes), .f_fill(f_fill),
      .f_in(f_in), .f_out(f_out), .f_slot(f_slot), .f_word(f_word));

  logic init = 1'b1;
  always_ff @(posedge clk) init <= 1'b0;
  always_comb if (init) assume (rst); else assume (!rst);

  // ------------------------------------------------------------ the core
  always_comb begin
    if (!init) begin
      assume (!(wm_en && (!wm_ok || filling)));
      assume (!(clr && (!idle || i_req || d_req || wm_en || im_en || dm_en)));
      if (!idle || clr) assume (1'b1);
      assume (clr_n <= 11'd1024 && clr_n != 0);
    end else assume (!(wm_en || i_req || d_req || im_en || dm_en || clr));
  end
  logic clearing;  // from a clear until the bridge is idle
  always_ff @(posedge clk) clearing <= !rst && (clr || clearing && !idle);
  always_comb if (clearing) assume (!(wm_en || i_req || d_req || im_en || dm_en || clr));
  // The look of a store.
  logic l_read, l_ok, l_hit, l_way;
  pdp10_pkg::phys_t l_a;
  always_ff @(posedge clk) begin
    l_read <= dm_en && !filling && !rst;
    if (dm_en) l_a <= dm_a;
    if (l_read) {l_hit, l_way} <= {dm_hit, dm_way};
    l_ok <= !rst && !clr && !filling && !dm_en && (l_read || l_ok);
  end
`ifdef PROPS_QUEUE
  // The queue does not depend on the cache.
  always_comb assume (!(im_en || dm_en || i_req || d_req || clr));
`else
  always_comb if (wm_en) assume (l_ok && wm_a == l_a && wm_hit == l_hit && wm_way == l_way);
`endif
  // The requests wait.
  logic p_i, p_d, p_store;
  logic q_full;  // the queue was full since the request
  always_ff @(posedge clk) q_full <= !rst && d_req && !wm_ok && !wm_en;
  pdp10_pkg::phys_t p_ia, p_da;
  always_ff @(posedge clk) begin
    p_i <= i_req && !i_done && !rst;
    p_d <= d_req && !d_done && !rst;
    {p_ia, p_da, p_store} <= {i_a, d_a, d_store};
  end
  always_comb begin
    if (p_i && i_req) assume (i_a == p_ia);
    if (p_d) assume (d_req && d_a == p_da && d_store == p_store);
    if (d_req) assume (!(wm_en && wm_a == d_a));
    // `first`: no store can come.
    if (i_req && i_first && !d_req) assume (!wm_en);
    // An older store is in the queue one clock after the request, or it waits for
    // a place.
    if (p_d && !q_full) assume (!wm_en);
  end

  // ------------------------------------------------------------ the port
  logic [3:0] beats;  // the beats that must come
  logic [5:0] aws, ws;  // the addresses and the words without an answer
  assign rlast = beats == 4'd1;
  always_ff @(posedge clk) begin
    if (rst) {beats, aws, ws} <= '0;
    else begin
      beats <= arvalid && arready ? 4'd8 : beats - 4'(rvalid);
      aws <= aws + 6'(awvalid && awready) - 6'(bvalid);
      ws <= ws + 6'(wvalid && wready) - 6'(bvalid);
    end
  end
  always_comb begin
    if (rvalid) assume (beats != 0);
    if (bvalid) assume (aws != 0 && ws != 0);
    if (rst) assume (!rvalid && !bvalid);
  end

`ifdef PROPS_ORDER
  logic [5:0] pending;  // the stores without an answer
  logic q_ar, q_aw, q_w;
  logic [31:0] q_ara, q_awa;
  logic [63:0] q_wd;
  always_ff @(posedge clk) begin
    pending <= rst ? '0 : pending + 6'(wm_en) - 6'(bvalid);
    {q_ar, q_aw, q_w} <= {arvalid && !arready, awvalid && !awready, wvalid && !wready} & {3{!rst}};
    {q_ara, q_awa, q_wd} <= {araddr, awaddr, wdata};
  end
  always_comb
    if (!init && !rst) begin
      if (arvalid || beats != 0) assert (pending == 0);
      assert (!(arvalid && beats != 0));
      // The invariants for the induction.
      assert (f_queue <= 5'd16 && f_writes <= 5'd16 && aws <= 6'd16 && ws <= 6'd16);
      assert (pending == 6'(f_queue) + 6'(f_writes));
      assert (6'(f_writes) == aws + 6'(awvalid) && 6'(f_writes) == ws + 6'(wvalid));
      if (f_fill != 0) assert (f_queue == 0 && f_writes == 0);
      assert (arvalid == (f_fill == 2'd1));
      if (beats != 0) assert (f_fill == 2'd2);
      if (q_ar) assert (arvalid && araddr == q_ara);
      if (q_aw) assert (awvalid && awaddr == q_awa);
      if (q_w) assert (wvalid && wdata == q_wd);
    end
  always_comb if (!init) begin
    cover (arvalid && arready);
    cover (beats == 1 && rvalid);
  end
`endif

`ifdef PROPS_QUEUE
  (* anyconst *) logic [5:0] n;
  logic [5:0] stores, awn, wn;
  logic seen;
  pdp10_pkg::phys_t n_a;
  pdp10_pkg::word_t n_d;
  always_ff @(posedge clk)
    if (rst) {stores, awn, wn, seen} <= '0;
    else begin
      stores <= stores + 6'(wm_en);
      awn <= awn + 6'(awvalid && awready);
      wn <= wn + 6'(wvalid && wready);
      if (wm_en && stores == n) {seen, n_a, n_d} <= {1'b1, wm_a, wm_d};
    end
  assign f_slot = n[3:0];
  logic [5:0] popped;  // the stores that left the queue
  assign popped = stores - 6'(f_queue);
  always_comb
    if (!init && !rst) begin
      // The invariants for the induction: the store N is in its slot, until it
      // leaves the queue.
      assert (f_queue <= 5'd16 && f_in == stores[3:0] && f_out == popped[3:0]);
      if (6'(n - popped) < 6'(f_queue)) assert (seen && f_word == {n_a, n_d});
      assert (6'(popped - awn) == 6'(awvalid) && 6'(popped - wn) == 6'(wvalid));
      if (awvalid && awn == n) assert (seen && awaddr == (BASE | {9'd0, n_a, 3'd0}));
      if (wvalid && wn == n) assert (seen && wdata == {21'd0, ks10_ecc_pkg::check_bits(n_d), n_d});
    end
`endif

`ifndef PROPS_QUEUE
  assign f_slot = '0;
`endif

`ifdef PROPS_DATA
  (* anyconst *) pdp10_pkg::phys_t a;
  pdp10_pkg::word_t last;   // the last word at A
  pdp10_pkg::word_t inside; // that of the memory behind the port
  logic [5:0] on_way;
  logic [2:0] at;  // the word of the next beat
  logic a_line;
  always_comb if (init) assume (last == inside && a[19:9] < 11'd1024);
  assign a_line = araddr[22:6] == a[19:3];
  logic r_line;
  always_ff @(posedge clk) begin
    if (wm_en && wm_a == a) last <= wm_d;
    on_way <= rst ? '0 : on_way + 6'(wm_en) - 6'(bvalid);
    if (arvalid && arready) {at, r_line} <= {araddr[5:3], a_line};
    else at <= at + 3'(rvalid);
    // With PROPS_ORDER, no store is on its way at a read.
    if (arvalid && arready) inside <= last;
  end
  always_comb
    if (rvalid && r_line && at == a[2:0] && rresp == 0)
      assume (rdata == {21'd0, ks10_ecc_pkg::check_bits(inside), inside});
  // The reads, one clock later, and the answers.
  logic c_i, c_d, c_ia, c_da;
  pdp10_pkg::word_t c_last;
  always_ff @(posedge clk) begin
    {c_i, c_d} <= {im_en && im_a == a, dm_en && dm_a == a} & {2{!rst && !(wm_en && wm_a == a)}};
    {c_ia, c_da} <= {i_req && i_a == a, d_req && d_a == a} & {2{!rst && !(wm_en && wm_a == a)}};
    c_last <= last;
  end
  always_comb
    if (!init && !rst) begin
      if (c_i && im_hit) assert (im_d == c_last);
      if (c_d && dm_hit) assert (dm_d == c_last);
      if (c_ia && i_done && !i_bad && i_req && !c_new) assert (i_word == c_last);
      if (c_da && d_done && !d_bad) assert (d_word == c_last);
    end
  // A store after the second look of the fetch: the core starts again.
  logic c_new;
  always_ff @(posedge clk) c_new <= !rst && i_req && (c_new || wm_en && wm_a == a);
`endif
endmodule
