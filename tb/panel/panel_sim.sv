// The front panel without the core and without the cells of the FPGA, for
// tb/panel/tb_panel.cpp.
/* verilator lint_off ASCRANGE */
module panel_sim
  import panel_pkg::*;
#(
    parameter int    STEP       = 8,
    parameter string MAP_FILE   = "panel_map.hex",
    parameter string TILES_FILE = "panel_tiles.hex"
) (
    input  logic             clk,
    input  logic [0:LAMPS-1] lamps,
    input  logic [7:0]       a,
    output logic [7:0]       q,
    input  logic             rst,
    input  logic             pix_clk,
    input  logic             pix_rst,
    output logic             pix_blank,
    output logic [9:0]       tmds[3]
);
  logic [7:0] pix_a, pix_q;
  panel_lamps #(.STEP(STEP)) brightness (.*);
  panel_dvi #(.MAP_FILE(MAP_FILE), .TILES_FILE(TILES_FILE)) dvi (
      .clk(pix_clk), .rst(pix_rst), .blank(pix_blank), .lamp(pix_a), .bright(pix_q), .tmds(tmds));
endmodule
