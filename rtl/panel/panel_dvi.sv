// The picture of the front panel as TMDS characters. HDMI shows a DVI signal:
// it has no sound and no data between the lines.
module panel_dvi #(
    parameter string MAP_FILE   = "panel_map.hex",
    parameter string TILES_FILE = "panel_tiles.hex"
) (
    input  logic       clk,
    input  logic       rst,
    output logic       blank,
    output logic [7:0] lamp,
    input  logic [7:0] bright,
    output logic [9:0] tmds[3]  // channels 0 (blue), 1 (green), 2 (red)
);
  logic hs, vs, de;
  logic [7:0] rgb[3];
  panel_video #(.MAP_FILE(MAP_FILE), .TILES_FILE(TILES_FILE)) video (.*);
  panel_tmds blue (.clk(clk), .de(de), .d(rgb[2]), .c({vs, hs}), .q(tmds[0]));
  panel_tmds green (.clk(clk), .de(de), .d(rgb[1]), .c(2'b00), .q(tmds[1]));
  panel_tmds red (.clk(clk), .de(de), .d(rgb[0]), .c(2'b00), .q(tmds[2]));
endmodule
