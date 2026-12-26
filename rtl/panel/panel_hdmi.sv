// The front panel on the HDMI output: the clocks, the picture and the
// serializers of the FPGA. The pixel clock is 100 MHz x 37.125 / 5 / 10 =
// 74.25 MHz, and the serial clock has 5 times its frequency, with a bit at each
// edge.
module panel_hdmi (
    input  logic       clk_100,
    output logic       pix_clk,
    output logic       pix_blank,
    output logic [7:0] pix_a,
    input  logic [7:0] pix_q,
    output logic       hdmi_tx_clk_p,
    output logic       hdmi_tx_clk_n,
    output logic [2:0] hdmi_tx_d_p,
    output logic [2:0] hdmi_tx_d_n
);
  logic feedback, pix_mmcm, bit_mmcm, bit_clk, locked;
  MMCME2_BASE #(
      .CLKIN1_PERIOD(10.0),
      .DIVCLK_DIVIDE(5),
      .CLKFBOUT_MULT_F(37.125),
      .CLKOUT0_DIVIDE_F(10.0),
      .CLKOUT1_DIVIDE(2)
  ) mmcm (
      .CLKIN1(clk_100),
      .CLKFBIN(feedback),
      .CLKFBOUT(feedback),
      .CLKOUT0(pix_mmcm),
      .CLKOUT1(bit_mmcm),
      .LOCKED(locked),
      .RST(1'b0),
      .PWRDWN(1'b0)
  );
  BUFG pix_bufg (.I(pix_mmcm), .O(pix_clk));
  BUFG bit_bufg (.I(bit_mmcm), .O(bit_clk));

  // The reset ends with the pixel clock, as the serializers need it.
  (* ASYNC_REG = "TRUE" *) logic [2:0] ready;
  logic rst;
  always_ff @(posedge pix_clk or negedge locked)
    if (!locked) ready <= '0;
    else ready <= {ready[1:0], 1'b1};
  assign rst = !ready[2];

  logic [9:0] tmds[3];
  logic [9:0] word[4];
  panel_dvi dvi (.clk(pix_clk), .rst(rst), .blank(pix_blank), .lamp(pix_a), .bright(pix_q), .tmds(tmds));
  assign word[0] = tmds[0];
  assign word[1] = tmds[1];
  assign word[2] = tmds[2];
  assign word[3] = 10'b0000011111;  // the clock
  logic [3:0] line, p, n;
  assign {hdmi_tx_clk_p, hdmi_tx_d_p} = p;
  assign {hdmi_tx_clk_n, hdmi_tx_d_n} = n;
  for (genvar k = 0; k < 4; k++) begin : g_line
    logic more1, more2;
    OSERDESE2 #(
        .DATA_RATE_OQ("DDR"), .DATA_RATE_TQ("SDR"), .DATA_WIDTH(10), .SERDES_MODE("MASTER"), .TRISTATE_WIDTH(1)
    ) first (
        .CLK(bit_clk), .CLKDIV(pix_clk), .RST(rst), .OCE(1'b1), .TCE(1'b0), .OQ(line[k]),
        .D1(word[k][0]), .D2(word[k][1]), .D3(word[k][2]), .D4(word[k][3]),
        .D5(word[k][4]), .D6(word[k][5]), .D7(word[k][6]), .D8(word[k][7]),
        .SHIFTIN1(more1), .SHIFTIN2(more2), .TBYTEIN(1'b0), .T1(1'b0), .T2(1'b0), .T3(1'b0), .T4(1'b0)
    );
    OSERDESE2 #(
        .DATA_RATE_OQ("DDR"), .DATA_RATE_TQ("SDR"), .DATA_WIDTH(10), .SERDES_MODE("SLAVE"), .TRISTATE_WIDTH(1)
    ) second (
        .CLK(bit_clk), .CLKDIV(pix_clk), .RST(rst), .OCE(1'b1), .TCE(1'b0),
        .D1(1'b0), .D2(1'b0), .D3(word[k][8]), .D4(word[k][9]),
        .D5(1'b0), .D6(1'b0), .D7(1'b0), .D8(1'b0),
        .SHIFTIN1(1'b0), .SHIFTIN2(1'b0), .TBYTEIN(1'b0), .T1(1'b0), .T2(1'b0), .T3(1'b0), .T4(1'b0),
        .SHIFTOUT1(more1), .SHIFTOUT2(more2)
    );
    OBUFDS #(.IOSTANDARD("TMDS_33")) buffer (.I(line[k]), .O(p[k]), .OB(n[k]));
  end
endmodule
