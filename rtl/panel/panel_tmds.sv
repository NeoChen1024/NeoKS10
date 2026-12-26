// The TMDS encoder of one channel (DVI 1.0, 3.2.2 "Encode algorithm"). Bit 0 of
// `q` goes out first. The delay is 3 clocks.
module panel_tmds (
    input  logic       clk,
    input  logic       de,
    input  logic [7:0] d,
    input  logic [1:0] c,   // the control bits, if `de` is 0
    output logic [9:0] q
);
  function automatic logic [3:0] ones(input logic [7:0] x);
    ones = '0;
    for (int k = 0; k < 8; k++) ones += 4'(x[k]);
  endfunction

  // The least number of changes. Bit k is the exclusive or of the bits 0 to k of
  // `x`, and with XNOR each second one is inverted.
  function automatic logic [8:0] minimal(input logic [7:0] x);
    logic by_xnor;
    by_xnor = ones(x) > 4'd4 || ones(x) == 4'd4 && !x[0];
    for (int k = 0; k < 8; k++) minimal[k] = ^(x & 8'((9'd2 << k) - 9'd1)) ^ (by_xnor && k[0]);
    minimal[8] = !by_xnor;
  endfunction
  logic [8:0] m1, m2;

  logic de1, de2;
  logic [1:0] c1, c2;
  logic signed [4:0] more;  // the ones of m2[7:0] less its zeros
  always_ff @(posedge clk) begin
    {de1, c1, m1} <= {de, c, minimal(d)};
    {de2, c2, m2} <= {de1, c1, m1};
    more <= $signed({ones(m1[7:0]), 1'b0}) - 5'sd8;
  end

  // The balance of the ones and the zeros that went out.
  logic signed [4:0] sent;
  always_ff @(posedge clk) begin
    if (!de2) begin
      sent <= '0;
      unique case (c2)
        2'b00: q <= 10'b1101010100;
        2'b01: q <= 10'b0010101011;
        2'b10: q <= 10'b0101010100;
        2'b11: q <= 10'b1010101011;
      endcase
    end else if (sent == 0 || more == 0) begin
      q <= {!m2[8], m2[8], m2[7:0] ^ {8{!m2[8]}}};
      sent <= m2[8] ? sent + more : sent - more;
    end else if ((sent > 0) == (more > 0)) begin
      q <= {1'b1, m2[8], ~m2[7:0]};
      sent <= sent + (m2[8] ? 5'sd2 : 5'sd0) - more;
    end else begin
      q <= {1'b0, m2[8], m2[7:0]};
      sent <= sent - (m2[8] ? 5'sd0 : 5'sd2) + more;
    end
  end
endmodule
