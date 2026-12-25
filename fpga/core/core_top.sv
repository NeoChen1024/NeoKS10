// A top for the timing of the pipelined core with its memory bridge
// (rtl/core/pdp10_cpu.sv). The bridge has the port HP0 of the PS. FCLK0 of the
// PS7 cell is the clock, and EMIO GPIO gives and takes the rest. The design has
// no I/O pin and no bitstream.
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
  logic arvalid, arready, rvalid, rlast, awvalid, awready, wvalid, wready, bvalid;
  logic [31:0] araddr, awaddr;
  logic [63:0] rdata, wdata;
  logic [1:0] rresp;
  PS7 ps7_i (
      .FCLKCLK(fclk),
      .FCLKRESETN(),
      .FCLKCLKTRIGN(4'b0),
      .EMIOGPIOO(gpio_o),
      .EMIOGPIOI(gpio_i),
      // Each read is a WRAP burst of 8 words, and each write is one word.
      .SAXIHP0ACLK(clk),
      .SAXIHP0ARADDR(araddr), .SAXIHP0ARID(6'd0), .SAXIHP0ARLEN(4'd7),
      .SAXIHP0ARSIZE(2'b11), .SAXIHP0ARBURST(2'b10), .SAXIHP0ARCACHE(4'b0011),
      .SAXIHP0ARPROT(3'b000), .SAXIHP0ARLOCK(2'b00), .SAXIHP0ARQOS(4'd0),
      .SAXIHP0ARVALID(arvalid), .SAXIHP0ARREADY(arready),
      .SAXIHP0RDATA(rdata), .SAXIHP0RID(), .SAXIHP0RRESP(rresp),
      .SAXIHP0RLAST(rlast), .SAXIHP0RVALID(rvalid), .SAXIHP0RREADY(1'b1),
      .SAXIHP0AWADDR(awaddr), .SAXIHP0AWID(6'd0), .SAXIHP0AWLEN(4'd0),
      .SAXIHP0AWSIZE(2'b11), .SAXIHP0AWBURST(2'b01), .SAXIHP0AWCACHE(4'b0011),
      .SAXIHP0AWPROT(3'b000), .SAXIHP0AWLOCK(2'b00), .SAXIHP0AWQOS(4'd0),
      .SAXIHP0AWVALID(awvalid), .SAXIHP0AWREADY(awready),
      .SAXIHP0WDATA(wdata), .SAXIHP0WID(6'd0), .SAXIHP0WSTRB(8'hff),
      .SAXIHP0WLAST(1'b1), .SAXIHP0WVALID(wvalid), .SAXIHP0WREADY(wready),
      .SAXIHP0BRESP(), .SAXIHP0BID(), .SAXIHP0BVALID(bvalid), .SAXIHP0BREADY(1'b1),
      .SAXIHP0RDISSUECAP1EN(1'b0), .SAXIHP0WRISSUECAP1EN(1'b0)
  );
  always_ff @(posedge clk) begin
    in <= gpio_o;
    gpio_i <= out;
  end

  logic rec_valid, stopped, stop_instr;
  word_t st_q;
  record_t rec;
  // The registers of the PS.
  logic [31:0] base;
  logic [11:0] pages;
  always_ff @(posedge clk) if (in[49]) {base[31:23], pages} <= in[20:0];
  assign base[22:0] = '0;

  pdp10_cpu cpu (
      .clk(clk),
      .rst(in[63]),
      .rst_mem(in[62]),
      .start(in[60]),
      .run(in[59]),
      .stopped(stopped),
      .stop_instr(stop_instr),
      .st_we(in[58]),
      .st_a(in[57:50]),
      .st_d(in[35:0]),
      .mem_pages(pages),
      .clr(in[48]),
      .clr_a(in[19:0]),
      .clr_n(in[30:20]),
      .*
  );
  // One register before the reduction: these paths are not the core.
  record_t rec_q;
  always_ff @(posedge clk) begin
    rec_q <= rec;
    out <= {stopped, stop_instr, rec_valid, 25'd0, st_q} ^ {rec_q[181:118]} ^ {rec_q[117:54]} ^ {5'd0, rec_q[186:182], rec_q[53:0]};
  end
endmodule
