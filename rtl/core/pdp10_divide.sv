// The divider: 2 bits of the quotient in each clock. `load` takes the
// dividend, rest and low, with rest below the divisor, and the number of
// steps. The quotient and the remainder are there when `left` is 0.
module pdp10_divide #(
    parameter int W = 36
) (
    input  logic         clk,
    input  logic         load,
    input  logic [W-1:0] rest,
    input  logic [W-1:0] low,
    input  logic [W-1:0] divisor,
    input  logic [  5:0] steps,
    output logic [  5:0] left,
    output logic [W-1:0] q,
    output logic [W-1:0] r
);
  logic [W-1:0] d;
  logic [W+1:0] d3;
  // The rest with 2 more bits, minus 1, 2 and 3 times the divisor. Bit W+2
  // is the borrow.
  logic [W+2:0] t, t1, t2, t3;
  assign t  = {1'b0, r, q[W-1:W-2]};
  assign t1 = t - {3'b0, d};
  assign t2 = t - {2'b0, d, 1'b0};
  assign t3 = t - {1'b0, d3};
  // The next 6 bits of the quotient are 0.
  logic skip;
  assign skip = left >= 6'd3 && r == '0 && q[W-1:W-6] == '0;
  always_ff @(posedge clk) begin
    if (load) begin
      r <= rest;
      q <= low;
      d <= divisor;
      d3 <= {2'b0, divisor} + {1'b0, divisor, 1'b0};
      left <= steps;
    end else if (skip) begin
      q <= q << 6;
      left <= left - 6'd3;
    end else if (left != 0) begin
      left <= left - 6'd1;
      r <= !t3[W+2] ? t3[W-1:0] : !t2[W+2] ? t2[W-1:0] : !t1[W+2] ? t1[W-1:0] : t[W-1:0];
      q <= {q[W-3:0], !t2[W+2], !t3[W+2] || t2[W+2] && !t1[W+2]};
    end
  end
endmodule
