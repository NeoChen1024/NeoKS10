// One way of the cache, or its tags: a block RAM with two ports. A read gives
// the word at the next clock, and keeps it until the next read of the port. A
// read at the clock of a write to the same word gives the old word.
module pdp10_ram #(
    parameter int BITS  = 13,
    parameter int WIDTH = 36
) (
    input  logic             clk,
    input  logic             a_en,
    input  logic [ BITS-1:0] a,
    output logic [WIDTH-1:0] a_q,
    input  logic             b_en,
    input  logic             b_we,
    input  logic [ BITS-1:0] b,
    input  logic [WIDTH-1:0] b_d,
    output logic [WIDTH-1:0] b_q
);
  (* ram_style = "block" *) logic [WIDTH-1:0] mem[1 << BITS];
  initial for (int k = 0; k < 1 << BITS; k++) mem[k] = '0;
  always_ff @(posedge clk) if (a_en) a_q <= mem[a];
  always_ff @(posedge clk)
    if (b_en) begin
      if (b_we) mem[b] <= b_d;
      b_q <= mem[b];
    end
endmodule
