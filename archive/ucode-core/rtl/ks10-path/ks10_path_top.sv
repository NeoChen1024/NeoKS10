// Top of the timing experiment of the microcycle (rtl/ks10-path/ks10_path.sv).
// FCLK0 of the PS7 cell (100 MHz) is the clock. EMIO GPIO gives the inputs of
// the path from parts outside it, and takes a hash of the state, so that the
// synthesis keeps the logic. The design has no I/O pin and no bitstream.
module ks10_path_top #(
    parameter int    CYCLE_CLOCKS = 2,  // clocks of a microcycle
    parameter string CRAM_FILE    = "ks10_cram.mem",
    parameter string DROM_FILE    = "ks10_drom.mem"
) ();
  logic [3:0] fclk, fclk_resetn;
  logic clk;
  logic [63:0] gpio_o, gpio_i;
  BUFG fclk0_bufg (
      .I(fclk[0]),
      .O(clk)
  );

  PS7 ps7_i (
      .FCLKCLK(fclk),
      .FCLKRESETN(fclk_resetn),
      .FCLKCLKTRIGN(4'b0),
      .EMIOGPIOO(gpio_o),
      .EMIOGPIOI(gpio_i)
  );

  // The clock enable of the state: 1 in the last clock of each microcycle.
  logic [3:0] phase = '0;
  logic ce;
  always_ff @(posedge clk) phase <= (phase == 4'(CYCLE_CLOCKS - 1)) ? 4'd0 : phase + 4'd1;
  assign ce = phase == 4'(CYCLE_CLOCKS - 1);

  // The inputs from EMIO GPIO and the probe pass through registers, so that
  // their paths to the PS7 cell are not the paths of the experiment.
  logic [63:0] ext, probe, probe_q;
  always_ff @(posedge clk) begin
    ext <= gpio_o;
    probe_q <= probe;
  end
  assign gpio_i = probe_q;

  ks10_path #(
      .CRAM_FILE(CRAM_FILE),
      .DROM_FILE(DROM_FILE)
  ) core (
      .clk(clk),
      .ce(ce),
      .ext_in(ext),
      .probe(probe)
  );

  wire unused_ok = &{1'b0, fclk[3:1], fclk_resetn};
endmodule
