// The brightness of the lamps of the front panel (docs/front-panel.md, "In the
// PL"). In each sweep, it looks at each lamp once, and moves the brightness by
// 1 / 2**STEP of the distance to 0 or to 255: an exponential moving average.
/* verilator lint_off ASCRANGE */  // lamp 0 is the first one
module panel_lamps
  import panel_pkg::*;
#(
    parameter int STEP = SHIFT
) (
    input logic             clk,
    input logic             rst,
    input logic [0:LAMPS-1] lamps,

    // The brightness of lamp `a`, one clock later.
    input  logic [7:0] a,
    output logic [7:0] q,

    // The same for the picture, in its clock. The values change only for a short
    // time after `pix_blank` goes to 1, so all lamps of a picture are of one
    // sweep, and no read comes at the time of a write.
    input  logic       pix_clk,
    input  logic       pix_blank,
    input  logic [7:0] pix_a,
    output logic [7:0] pix_q
);
  localparam int BITS = 8 + STEP + 2;
  // sum: all ones is the full brightness.
  (* ram_style = "block" *) logic [BITS-1:0] sums[256];
  (* ram_style = "block" *) logic [7:0] seen[256];
  (* ram_style = "block" *) logic [7:0] shown[256]  /* verilator public_flat_rd */;
  initial begin
    sums = '{default: '0};
    seen = '{default: '0};
    shown = '{default: '0};
  end

  logic [7:0] n0, n1, n2;
  logic v1, v2, on;
  logic [BITS-1:0] old, sum;
  always_ff @(posedge clk) begin
    n0 <= n0 == 8'(SWEEP - 1) ? '0 : n0 + 8'd1;

    n1 <= n0;
    v1 <= n0 < 8'(LAMPS);
    on <= n0 < 8'(LAMPS) && lamps[n0];
    old <= sums[n0];

    n2 <= n1;
    v2 <= v1;
    sum <= on ? old + (~old >> STEP) : old - (old >> STEP);
    if (rst) {n0, v1, v2} <= '0;
  end

  // The start of the blank lines, and the sweep after it.
  (* ASYNC_REG = "TRUE" *) logic [1:0] sync;
  logic blank, wants, copies;
  always_ff @(posedge clk) begin
    sync <= {sync[0], pix_blank};
    blank <= sync[1];
    if (sync[1] && !blank) wants <= 1'b1;
    // The last clocks of a sweep have no lamp.
    if (n0 == 8'(SWEEP - 1)) begin
      copies <= wants;
      wants <= 1'b0;
    end
    if (rst) {wants, copies} <= '0;
  end

  always_ff @(posedge clk) begin
    if (v2) sums[n2] <= sum;
    if (v2) seen[n2] <= sum[BITS-1-:8];
    if (v2 && copies) shown[n2] <= sum[BITS-1-:8];
    q <= seen[a];
  end
  always_ff @(posedge pix_clk) pix_q <= shown[pix_a];
endmodule
