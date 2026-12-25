// The unit of the long functions: IMUL, MUL, IDIV, DIV, ASHC and CIRC. It is
// beside the pipeline. Stage X gives the operands: `load` with the AC, the
// operand and E, and `go` with the last operand (AC+1 for DIV, ASHC and CIRC;
// `load` and `go` together for the others).
//
// `ready` is 1 for one clock when a pass that leaves D in the next clock can
// read `hi` and `lo` in M. That pass can use `nodiv` in D, and `set` in X.
module pdp10_long
  import pdp10_pkg::*;
(
    input  logic   clk,
    input  logic   rst,
    input  logic   load,
    input  logic   go,
    input  long_e  op,
    input  word_t  a,
    input  word_t  b,
    input  half_t  e,
    output logic   ready,
    output word_t  hi,
    output word_t  lo,
    output flags_t set,
    output logic   nodiv
);
  typedef enum logic [1:0] {
    IDLE,
    MAGNITUDE,  // IDIV, DIV: the operands without their signs
    CHECK,      // IDIV, DIV: does the quotient fit
    RUN         // `left` steps, then the result
  } state_e;
  state_e state;
  long_e f;
  logic [8:0] left;
  logic told;       // `ready` is given
  logic to_right;
  logic sign_a, sign_b, signs, over, last, top;
  word_t d;         // the multiplier or the divisor

  // The product: the parts, their sums in two rows, the total.
  logic signed [42:0] pl0, pl1, pl2, ph0, ph1, ph2;
  logic signed [71:0] row_l, row_h, total;
  function automatic logic signed [42:0] part(input logic signed [24:0] x, input logic signed [17:0] y);
    return 43'(x) * 43'(y);
  endfunction
  always_ff @(posedge clk) begin
    pl0 <= part({1'b0, hi[23:0]}, {1'b0, d[16:0]});
    pl1 <= part({1'b0, hi[23:0]}, {1'b0, d[33:17]});
    pl2 <= part({1'b0, hi[23:0]}, {{16{d[35]}}, d[35:34]});
    ph0 <= part({{13{hi[35]}}, hi[35:24]}, {1'b0, d[16:0]});
    ph1 <= part({{13{hi[35]}}, hi[35:24]}, {1'b0, d[33:17]});
    ph2 <= part({{13{hi[35]}}, hi[35:24]}, {{16{d[35]}}, d[35:34]});
    row_l <= 72'(pl0) + (72'(pl1) <<< 17) + (72'(pl2) <<< 34);
    row_h <= 72'(ph0) + (72'(ph1) <<< 17) + (72'(ph2) <<< 34);
  end
  assign total = row_l + (row_h <<< 24);

  // The dividend, 72 bits.
  logic [71:0] wide;
  assign wide = f == LG_DIV ? {hi[35], hi, lo[34:0]} : {hi, lo};
  // One bit of the quotient.
  logic [36:0] rest;
  assign rest = {hi, lo[35]} - {1'b0, d};
  // The next 6 bits of the quotient are 0.
  logic skip;
  assign skip = (f == LG_IDIV || f == LG_DIV) && left >= 9'd6 && hi == '0 && lo[35:30] == '0;
  // The high word of the dividend is not below the divisor.
  logic big;
  assign big = {hi[34:0], lo[35]} >= d;
  logic refuse;
  assign refuse = d == '0 || !signs && big;
  assign nodiv = set[FL_NODIV];
  assign ready = !told && (state == RUN && left <= 9'd2 || state == CHECK && refuse);

  logic lost;
  assign lost = hi[34] ^ hi[35];
  always_ff @(posedge clk) begin
    if (load) begin
      hi <= op == LG_IDIV ? {36{a[35]}} : a;
      lo <= a;
      d <= b;
      f <= op;
      sign_a <= a[35];
      sign_b <= b[35];
      to_right <= e[17];
      left <= op == LG_IMUL || op == LG_MUL ? 9'd3 : e[17] ? 9'd256 - {1'b0, e[7:0]} : {1'b0, e[7:0]};
      over <= 1'b0;
      last <= 1'b0;
      set <= '0;
    end else if (go) lo <= a;
    if (go) begin
      state <= op == LG_IDIV || op == LG_DIV ? MAGNITUDE : RUN;
      told <= 1'b0;
    end
    if (ready) told <= 1'b1;
    unique case (state)
      IDLE: ;
      MAGNITUDE: begin
        {hi, lo} <= sign_a ? -wide : wide;
        if (sign_b) d <= -d;
        // DIV does not make the check if the high word has only sign bits.
        signs <= f == LG_IDIV || hi == '0 || hi == '1;
        left <= 9'd36;
        state <= CHECK;
      end
      CHECK: begin
        state <= refuse ? IDLE : RUN;
        if (refuse) begin
          set[FL_NODIV] <= 1'b1;
          set[FL_AROV] <= 1'b1;
          set[FL_TRAP1] <= 1'b1;
        end
      end
      RUN: begin
        left <= left - (skip ? 9'd6 : 9'd1);
        if (left == 0) state <= IDLE;
        unique case (f)
          LG_IMUL, LG_MUL:
          if (left == 9'd1) begin
            {top, hi} <= total[71:35];
            lo <= {total[70], total[34:0]};
          end else if (left == 0) begin
            if (f == LG_IMUL) hi <= lo;
            if (f == LG_IMUL ? !({top, hi} == '0 || {top, hi} == '1) : top != hi[35]) begin
              set[FL_AROV] <= 1'b1;
              set[FL_TRAP1] <= 1'b1;
            end
          end
          LG_IDIV, LG_DIV:
          if (skip) lo <= lo << 6;
          else if (left != 0) begin
            hi <= rest[36] ? {hi[34:0], lo[35]} : rest[35:0];
            lo <= {lo[34:0], !rest[36]};
          end else begin
            hi <= sign_a ^ sign_b ? -lo : lo;
            lo <= sign_a ? -hi : hi;
          end
          LG_ASHC:
          if (left != 0) begin
            if (to_right) begin
              hi <= {hi[35], hi[35:1]};
              lo <= {hi[35], hi[0], lo[34:1]};
            end else begin
              hi <= {hi[35], hi[33:0], lo[34]};
              lo <= {hi[35], lo[33:0], 1'b0};
              over <= over | lost;
              last <= lost;
            end
          end else begin
            set[FL_AROV] <= over;
            set[FL_TRAP1] <= last;
          end
          default:  // CIRC: AC+1 turns the other way
          if (left != 0) begin
            if (to_right) {hi, lo} <= {lo[35], hi[35:1], lo[34:0], hi[0]};
            else {hi, lo} <= {hi[34:0], lo[0], hi[35], lo[35:1]};
          end
        endcase
      end
    endcase
    if (rst) state <= IDLE;
  end
endmodule
