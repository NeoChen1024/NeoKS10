// Top of the design of step R1c for the PYNQ-Z2 (docs/pl-core.md): the PS7
// cell and the system ks10_sys. It follows the rules of the board interface
// (docs/pl-interface.md of the board repository, tag pl-interface-v1):
//   - the PS7 cell is instantiated directly; IRQF2P[19:16] stay 0
//   - FCLK0 (100 MHz) clocks M_AXI_GP0, the register block and the core
//     (decision 1 of docs/pl-core.md)
//   - the interrupt is IRQF2P[0]
// The design has no HP port and no I/O pin.
module ks10_top #(
    parameter logic [31:0] BUILD        = 32'h0,
    parameter logic [39:0] FILL         = 40'h0,
    parameter int          CYCLE_CLOCKS = 3,
    parameter string       CRAM_FILE    = "ks10_cram.mem",
    parameter string       DROM_FILE    = "ks10_drom.mem"
) ();
  logic [3:0] fclk, fclk_resetn;
  logic clk;
  BUFG fclk0_bufg (
      .I(fclk[0]),
      .O(clk)
  );

  // FCLKRESETN[0] is 0 while FPGA_RST_CTRL[0] is 1. The reset of the
  // register block releases on the clock. The core has no reset (decision
  // 14 of docs/pl-core.md).
  logic [1:0] rst_sync;
  always_ff @(posedge clk or negedge fclk_resetn[0])
    if (!fclk_resetn[0]) rst_sync <= '0;
    else rst_sync <= {rst_sync[0], 1'b1};

  logic [31:0] gp_awaddr, gp_araddr, gp_wdata, gp_rdata;
  logic [11:0] gp_awid, gp_arid, gp_bid, gp_rid;
  logic [3:0] gp_awlen, gp_arlen, gp_wstrb;
  logic [1:0] gp_bresp, gp_rresp;
  logic gp_awvalid, gp_awready, gp_wvalid, gp_wready, gp_wlast;
  logic gp_bvalid, gp_bready, gp_arvalid, gp_arready, gp_rvalid, gp_rready, gp_rlast;
  logic irq;

  PS7 ps7_i (
      .FCLKCLK(fclk),
      .FCLKRESETN(fclk_resetn),
      .FCLKCLKTRIGN(4'b0),
      .IRQF2P({19'b0, irq}),
      .MAXIGP0ACLK(clk),
      .MAXIGP0AWADDR(gp_awaddr),
      .MAXIGP0AWID(gp_awid),
      .MAXIGP0AWLEN(gp_awlen),
      .MAXIGP0AWVALID(gp_awvalid),
      .MAXIGP0AWREADY(gp_awready),
      .MAXIGP0WDATA(gp_wdata),
      .MAXIGP0WSTRB(gp_wstrb),
      .MAXIGP0WLAST(gp_wlast),
      .MAXIGP0WVALID(gp_wvalid),
      .MAXIGP0WREADY(gp_wready),
      .MAXIGP0BID(gp_bid),
      .MAXIGP0BRESP(gp_bresp),
      .MAXIGP0BVALID(gp_bvalid),
      .MAXIGP0BREADY(gp_bready),
      .MAXIGP0ARADDR(gp_araddr),
      .MAXIGP0ARID(gp_arid),
      .MAXIGP0ARLEN(gp_arlen),
      .MAXIGP0ARVALID(gp_arvalid),
      .MAXIGP0ARREADY(gp_arready),
      .MAXIGP0RDATA(gp_rdata),
      .MAXIGP0RID(gp_rid),
      .MAXIGP0RRESP(gp_rresp),
      .MAXIGP0RLAST(gp_rlast),
      .MAXIGP0RVALID(gp_rvalid),
      .MAXIGP0RREADY(gp_rready)
  );

  ks10_sys #(
      .BUILD(BUILD),
      .FILL(FILL),
      .CYCLE_CLOCKS(CYCLE_CLOCKS),
      .CRAM_FILE(CRAM_FILE),
      .DROM_FILE(DROM_FILE)
  ) sys (
      .clk,
      .rst(!rst_sync[1]),
      .awaddr(gp_awaddr[19:0]),
      .awid(gp_awid),
      .awlen(gp_awlen),
      .awvalid(gp_awvalid),
      .awready(gp_awready),
      .wdata(gp_wdata),
      .wstrb(gp_wstrb),
      .wlast(gp_wlast),
      .wvalid(gp_wvalid),
      .wready(gp_wready),
      .bid(gp_bid),
      .bresp(gp_bresp),
      .bvalid(gp_bvalid),
      .bready(gp_bready),
      .araddr(gp_araddr[19:0]),
      .arid(gp_arid),
      .arlen(gp_arlen),
      .arvalid(gp_arvalid),
      .arready(gp_arready),
      .rdata(gp_rdata),
      .rid(gp_rid),
      .rresp(gp_rresp),
      .rlast(gp_rlast),
      .rvalid(gp_rvalid),
      .rready(gp_rready),
      .irq
  );

  wire unused_ok = &{1'b0, fclk[3:1], fclk_resetn[3:1], gp_awaddr[31:20], gp_araddr[31:20]};
endmodule
