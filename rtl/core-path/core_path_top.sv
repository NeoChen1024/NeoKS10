// Top of the timing experiment of the pipelined core
// (rtl/core-path/core_path.sv). FCLK0 of the PS7 cell is the clock. EMIO
// GPIO gives the inputs from the parts outside the paths, and takes a part
// of the state, so that the synthesis keeps the logic. The design has no I/O
// pin and no bitstream.
module core_path_top #(
    parameter int STAGES = 6,
    parameter bit EARLY  = 1'b1
) ();
  logic [3:0] fclk;
  logic clk;
  logic [63:0] gpio_o, gpio_i, ext, probe, probe_q;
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

  // Registers, so that the paths to the PS7 cell are not the paths of the
  // experiment.
  always_ff @(posedge clk) begin
    ext <= gpio_o;
    probe_q <= probe;
  end
  assign gpio_i = probe_q;

  core_path #(
      .STAGES(STAGES),
      .EARLY(EARLY)
  ) core (
      .clk(clk),
      .ext_in(ext),
      .probe(probe)
  );

  wire unused_ok = &{1'b0, fclk[3:1]};
endmodule
