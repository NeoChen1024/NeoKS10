// The picture of the front panel, one pixel for each clock of 74.25 MHz
// (docs/front-panel.md, "The drawing model"). The video mode is 1280 x 720 at
// 60 Hz, progressive (CEA-861, video code 4).
module panel_video
  import panel_pkg::*;
#(
    parameter string MAP_FILE   = "panel_map.hex",
    parameter string TILES_FILE = "panel_tiles.hex"
) (
    input logic clk,
    input logic rst,

    output logic       blank,  // the lines after the picture
    output logic [7:0] lamp,   // its brightness comes one clock later
    input  logic [7:0] bright,

    output logic       hs,
    output logic       vs,
    output logic       de,
    output logic [7:0] rgb[3]  // red, green, blue
);
  localparam int H_TOTAL = WIDTH + 110 + 40 + 220;
  localparam int V_TOTAL = HEIGHT + 5 + 5 + 20;
  localparam int HS_FIRST = WIDTH + 110;
  localparam int HS_END = HS_FIRST + 40;
  // The vertical sync changes with the start of the horizontal sync.
  localparam int VS_FIRST = HEIGHT + 5 - 1;
  localparam int VS_END = VS_FIRST + 5;
  localparam int CELLS = COLS * ROWS;

  (* rom_style = "block" *) logic [15:0] map[CELLS];
  (* rom_style = "block" *) logic [7:0] tiles[TILES*16];
  initial begin
    $readmemh(MAP_FILE, map);
    $readmemh(TILES_FILE, tiles);
  end

  logic [10:0] h;
  logic [9:0] v;
  logic v_sync;
  always_ff @(posedge clk) begin
    if (h == 11'(H_TOTAL - 1)) begin
      h <= '0;
      v <= v == 10'(V_TOTAL - 1) ? '0 : v + 10'd1;
    end else h <= h + 11'd1;
    if (h == 11'(HS_FIRST - 1)) begin
      if (v == 10'(VS_FIRST)) v_sync <= 1'b1;
      if (v == 10'(VS_END)) v_sync <= 1'b0;
    end
    blank <= v >= 10'(HEIGHT);
    if (rst) {h, v, v_sync} <= '0;
  end

  // The place and the sync signals of the pixel in each stage.
  typedef struct packed {
    logic [2:0] x;
    logic [3:0] y;
    logic hs, vs, de;
  } place_t;
  localparam int LAST = 8;
  place_t p[1:LAST];
  always_ff @(posedge clk) begin
    p[1].x <= h[2:0];
    p[1].y <= v[3:0];
    p[1].hs <= h >= 11'(HS_FIRST) && h < 11'(HS_END);
    p[1].vs <= v_sync;
    p[1].de <= h < 11'(WIDTH) && v < 10'(HEIGHT);
    for (int k = 2; k <= LAST; k++) p[k] <= p[k-1];
    if (rst) for (int k = 1; k <= LAST; k++) p[k] <= '0;
  end

  // 1 to 3: the cell.
  logic [12:0] map_a;
  logic [15:0] map_q, cell3;
  // Of a text cell: 0, the colours of the 1 pixels and of the 0 pixels.
  logic [6:0] kind4, kind5, kind6;
  always_ff @(posedge clk) begin
    map_a <= {v[9:4], 7'd0} + {2'd0, v[9:4], 5'd0} + {5'd0, h[10:3]};
    map_q <= map[map_a];
    cell3 <= map_q;
    kind4 <= cell3[15:9];
    kind5 <= kind4;
    kind6 <= kind5;
  end

  // 4 to 6: the bit of the tile, or the part and the level of the lamp.
  logic [12:0] tile_a;
  logic [7:0] tile_q, level5, level6, rest6;  // rest6 = 255 - level6
  logic [1:0] part4, part5;
  logic [23:0] off, on;
  logic one, lamp7;
  assign lamp = cell3[7:0];
  always_ff @(posedge clk) begin
    tile_a <= {cell3[8:0], p[3].y};
    part4 <= SHAPE[{p[3].y, cell3[14], p[3].x}];

    tile_q <= tiles[tile_a];
    part5 <= part4;
    level5 <= LEVEL[bright];

    one <= tile_q[~p[5].x];
    off <= LAMP_OFF[part5];
    on <= LAMP_ON[part5];
    level6 <= level5;
    rest6 <= ~level5;
  end

  // 7 and 8: the colour. The division by 255 is exact for each sum.
  logic [15:0] sum[3];
  logic [23:0] text;
  always_ff @(posedge clk) begin
    lamp7 <= kind6[6];
    text <= PALETTE[one?kind6[5:3] : kind6[2:0]];
    for (int c = 0; c < 3; c++) begin
      sum[c] <= off[23-8*c-:8] * 16'(rest6) + on[23-8*c-:8] * 16'(level6) + 16'd127;
      rgb[c] <= lamp7 ? 8'((sum[c] + 16'd1 + (sum[c] >> 8)) >> 8) : text[23-8*c-:8];
    end
  end
  assign {hs, vs, de} = {p[LAST].hs, p[LAST].vs, p[LAST].de};
endmodule
