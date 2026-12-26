// The top for the PYNQ-Z2 (docs/core.md, "Step P6"). It follows the rules of the
// board interface (docs/pl-interface.md of the board repository, tag
// pl-interface-v1): the PS7 cell is here, FCLK0 (100 MHz) is the only clock, the
// registers are on M_AXI_GP0, the memory port is S_AXI_HP0 with 64 bits, and the
// interrupt is IRQF2P[0]. The only pins are those of the HDMI output, for the
// front panel (docs/front-panel.md).
module pdp10_top #(
    parameter logic [31:0] BUILD = 32'h0
) (
    output logic       hdmi_tx_clk_p,
    output logic       hdmi_tx_clk_n,
    output logic [2:0] hdmi_tx_d_p,
    output logic [2:0] hdmi_tx_d_n
);
  logic [3:0] fclk, fclk_resetn;
  logic clk;
  BUFG fclk0_bufg (
      .I(fclk[0]),
      .O(clk)
  );
  logic [1:0] ready;
  always_ff @(posedge clk or negedge fclk_resetn[0])
    if (!fclk_resetn[0]) ready <= '0;
    else ready <= {ready[0], 1'b1};
  logic rst;
  always_ff @(posedge clk) rst <= !ready[1];

  logic [31:0] gp_awaddr, gp_araddr;
  logic [19:0] s_awaddr, s_araddr;
  logic [31:0] s_wdata, s_rdata;
  logic [11:0] s_awid, s_arid, s_bid, s_rid;
  logic [3:0] s_arlen;
  logic s_awvalid, s_awready, s_wvalid, s_wready, s_wlast, s_bvalid, s_bready;
  logic s_arvalid, s_arready, s_rvalid, s_rready, s_rlast, irq;
  assign s_awaddr = gp_awaddr[19:0];
  assign s_araddr = gp_araddr[19:0];
  logic arvalid, arready, rvalid, rlast, awvalid, awready, wvalid, wready, bvalid;
  logic [31:0] araddr, awaddr;
  logic [63:0] rdata, wdata;
  logic [1:0] rresp, bresp;
  PS7 ps7_i (
      .FCLKCLK(fclk),
      .FCLKRESETN(fclk_resetn),
      .FCLKCLKTRIGN(4'b0),
      .IRQF2P({19'b0, irq}),

      .MAXIGP0ACLK(clk),
      .MAXIGP0AWADDR(gp_awaddr), .MAXIGP0AWID(s_awid), .MAXIGP0AWVALID(s_awvalid), .MAXIGP0AWREADY(s_awready),
      .MAXIGP0WDATA(s_wdata), .MAXIGP0WLAST(s_wlast), .MAXIGP0WVALID(s_wvalid), .MAXIGP0WREADY(s_wready),
      .MAXIGP0BID(s_bid), .MAXIGP0BRESP(2'b00), .MAXIGP0BVALID(s_bvalid), .MAXIGP0BREADY(s_bready),
      .MAXIGP0ARADDR(gp_araddr), .MAXIGP0ARID(s_arid), .MAXIGP0ARLEN(s_arlen), .MAXIGP0ARVALID(s_arvalid),
      .MAXIGP0ARREADY(s_arready),
      .MAXIGP0RDATA(s_rdata), .MAXIGP0RID(s_rid), .MAXIGP0RRESP(2'b00), .MAXIGP0RLAST(s_rlast),
      .MAXIGP0RVALID(s_rvalid), .MAXIGP0RREADY(s_rready),

      // Each read is a WRAP burst of 8 words, and each write is one word.
      .SAXIHP0ACLK(clk),
      .SAXIHP0ARADDR(araddr), .SAXIHP0ARID(6'd0), .SAXIHP0ARLEN(4'd7),
      .SAXIHP0ARSIZE(2'b11), .SAXIHP0ARBURST(2'b10), .SAXIHP0ARCACHE(4'b0011),
      .SAXIHP0ARPROT(3'b000), .SAXIHP0ARLOCK(2'b00), .SAXIHP0ARQOS(4'd0),
      .SAXIHP0ARVALID(arvalid), .SAXIHP0ARREADY(arready),
      .SAXIHP0RDATA(rdata), .SAXIHP0RRESP(rresp),
      .SAXIHP0RLAST(rlast), .SAXIHP0RVALID(rvalid), .SAXIHP0RREADY(1'b1),
      .SAXIHP0AWADDR(awaddr), .SAXIHP0AWID(6'd0), .SAXIHP0AWLEN(4'd0),
      .SAXIHP0AWSIZE(2'b11), .SAXIHP0AWBURST(2'b01), .SAXIHP0AWCACHE(4'b0011),
      .SAXIHP0AWPROT(3'b000), .SAXIHP0AWLOCK(2'b00), .SAXIHP0AWQOS(4'd0),
      .SAXIHP0AWVALID(awvalid), .SAXIHP0AWREADY(awready),
      .SAXIHP0WDATA(wdata), .SAXIHP0WID(6'd0), .SAXIHP0WSTRB(8'hff),
      .SAXIHP0WLAST(1'b1), .SAXIHP0WVALID(wvalid), .SAXIHP0WREADY(wready),
      .SAXIHP0BRESP(bresp), .SAXIHP0BVALID(bvalid), .SAXIHP0BREADY(1'b1),
      .SAXIHP0RDISSUECAP1EN(1'b0), .SAXIHP0WRISSUECAP1EN(1'b0)
  );

  logic pix_clk, pix_blank;
  logic [7:0] pix_a, pix_q;
  pdp10_pl #(.BUILD(BUILD)) pl (.*);
  panel_hdmi hdmi (.clk_100(clk), .*);
endmodule
