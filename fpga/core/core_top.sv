// A top for the timing of the pipelined core alone (rtl/core): the core with
// a block RAM of 16 Ki words for each read port, in place of the cache. The
// tags and the memory bridge do not exist yet, so the paths
// of the fetch and of the data are shorter than in the complete core. FCLK0
// of the PS7 cell is the clock, and EMIO GPIO gives and takes the rest. The
// design has no I/O pin and no bitstream.
module core_top
  import pdp10_pkg::*;
();
  logic [3:0] fclk;
  logic clk;
  logic [63:0] gpio_o, gpio_i, in, out;
  BUFG fclk0_bufg (
      .I(fclk[0]),
      .O(clk)
  );
  PS7 ps7_i (
      .FCLKCLK(fclk),
      .FCLKRESETN(),
      .FCLKCLKTRIGN(4'b0),
      .EMIOGPIOO(gpio_o),
      .EMIOGPIOI(gpio_i)
  );
  always_ff @(posedge clk) begin
    in <= gpio_o;
    gpio_i <= out;
  end

  logic im_en, dm_en, wm_en, im_ok, dm_ok, rec_valid, stopped, stop_instr;
  phys_t im_a, dm_a, wm_a;
  word_t im_d, dm_d, wm_d, st_q;
  record_t rec;
  logic [11:0] pages;
  core_ram im (
      .clk(clk),
      .we(wm_en),
      .wa(wm_a[13:0]),
      .d(wm_d),
      .en(im_en),
      .a(im_a[13:0]),
      .q(im_d)
  );
  core_ram dm (
      .clk(clk),
      .we(wm_en),
      .wa(wm_a[13:0]),
      .d(wm_d),
      .en(dm_en),
      .a(dm_a[13:0]),
      .q(dm_d)
  );
  always_ff @(posedge clk) begin
    im_ok <= in[62];
    dm_ok <= in[61];
    pages <= in[47:36];
  end

  pdp10_core core (
      .clk(clk),
      .rst(in[63]),
      .start(in[60]),
      .run(in[59]),
      .stopped(stopped),
      .stop_instr(stop_instr),
      .st_we(in[58]),
      .st_a(in[57:50]),
      .st_d(in[35:0]),
      .mem_pages(pages),
      .*
  );
  // One register before the reduction: these paths are not the core.
  record_t rec_q;
  always_ff @(posedge clk) begin
    rec_q <= rec;
    out <= {stopped, stop_instr, rec_valid, 25'd0, st_q} ^ {rec_q[181:118]} ^ {rec_q[117:54]} ^ {5'd0, rec_q[186:182], rec_q[53:0]};
  end
endmodule

module core_ram (
    input  logic        clk,
    input  logic        we,
    input  logic [13:0] wa,
    input  logic [35:0] d,
    input  logic        en,
    input  logic [13:0] a,
    output logic [35:0] q
);
  (* ram_style = "block" *) logic [35:0] mem[16384];
  always_ff @(posedge clk) begin
    if (we) mem[wa] <= d;
    if (en) q <= mem[a];
  end
endmodule
