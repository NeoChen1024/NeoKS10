// The floating point unit: FAD, FSB, FMP, FDV, their double precision forms,
// FSC, FIX, FIXR and FLTR. It is beside the pipeline, as pdp10_long. Stage X
// gives the operands: `load` with the AC and C(E), and `take` with AC+1 and
// C(E+1), or `load` and `take` together for a single precision instruction.
// `go` comes with `take` if the instruction does not start again: it starts
// the work. The operands do not wait for this late signal.
//
// A single precision operand is a double precision operand with the low word
// 0. The unit keeps the twos complement: a negative word is the twos
// complement of the positive one, also with its exponent. So the result
// without rounding is the sum without its low bits, and the rounding adds 1
// if the part that is dropped is 1/2 or more of a positive number, and more
// than 1/2 of a negative one.
//
// `ready` is 1 for one clock when a pass that leaves D in the next clock can
// read `hi` and `lo` in M. That pass can use `none` in D, and `set` in X.
module pdp10_float
  import pdp10_pkg::*;
(
    input  logic   clk,
    input  logic   rst,
    input  logic   load,
    input  logic   take,
    input  logic   go,
    input  float_e op,
    input  logic   round,
    input  word_t  a,
    input  word_t  b,
    input  half_t  e,      // FSC: the change of the exponent
    output logic   ready,
    output word_t  hi,
    output word_t  lo,
    output flags_t set,
    output logic   none    // no divide, or FIX of a number that is too large
);
  typedef enum logic [3:0] {
    IDLE,
    ALIGN,      // the operand with the smaller exponent
    PRODUCTS,   // the parts of the product
    ROWS,       // the parts in two sums
    MAGNITUDE,  // the operands of a division without their signs
    COMPARE,    // does the quotient fit
    DIVIDE,
    ADD,
    NORMALIZE,  // to the left, by 4 bits
    FINISH,     // the last 3 bits, the rounding, the exponent
    NONE
  } state_e;
  state_e state;
  float_e f;
  logic   rounds, double;
  assign ready = state == ADD || state == NONE;

  // ------------------------------------------------------- the operands
  // A fraction has 62 bits after the point, with the sign: -1 to 1.
  typedef logic signed [63:0] frac_t;
  typedef logic signed [10:0] exp_t;
  function automatic exp_t exponent(input word_t w);
    return {3'b0, w[34:27] ^ {8{w[35]}}};
  endfunction
  function automatic frac_t fraction(input word_t w, input word_t low);
    return {{2{w[35]}}, w[26:0], low[34:0]};
  endfunction
  word_t a_hi, b_hi, a1, b1;
  exp_t  ea, eb;
  frac_t fa, fb, fc;
  logic  a_larger, too_large;
  always_comb begin
    a1 = load ? a : a_hi;
    b1 = load ? b : b_hi;
    ea = exponent(a1);
    eb = exponent(b1);
    fa = fraction(a1, load ? '0 : a);
    fb = fraction(b1, load ? '0 : b);
    fc = op == FL_SUB ? -fb : fb;
    a_larger = ea >= eb;
    too_large = eb > 11'sd163;  // FIX
  end

  // The sums have 124 bits after the point, and the range -2 to 2.
  typedef logic signed [125:0] sum_t;
  frac_t p, q;
  exp_t  ex;
  logic [7:0] distance;
  sum_t  x, y, s;
  logic  carry;

  // -------------------------------------------------------- the product
  logic signed [42:0] part[3][4];
  logic signed [24:0] pa[3];
  logic signed [17:0] qb[4];
  always_comb begin
    pa[0] = {1'b0, p[23:0]};
    pa[1] = {1'b0, p[47:24]};
    pa[2] = {{10{p[62]}}, p[62:48]};
    for (int k = 0; k < 3; k++) qb[k] = {1'b0, q[17*k+:17]};
    qb[3] = {{6{q[62]}}, q[62:51]};
  end
  always_ff @(posedge clk)
    for (int i = 0; i < 3; i++) for (int k = 0; k < 4; k++) part[i][k] <= 43'(pa[i]) * 43'(qb[k]);
  function automatic sum_t row(input logic signed [42:0] m0, input logic signed [42:0] m1,
                               input logic signed [42:0] m2);
    return 126'(m0) + (126'(m1) <<< 24) + (126'(m2) <<< 48);
  endfunction

  // ------------------------------------------------------- the quotient
  // The dividend is halved if its fraction is not below that of the divisor.
  logic negative, big, too_big;
  logic [5:0] left;
  logic [64:0] quotient, remainder;
  assign big = $unsigned(p) >= $unsigned(q);
  assign too_big = $unsigned(p) >= {q[62:0], 1'b0};
  pdp10_divide #(
      .W(65)
  ) divide (
      .clk(clk),
      .load(state == COMPARE),
      .rest(big ? {1'b0, p} : {p, 1'b0}),
      .low('0),
      .divisor({q, 1'b0}),
      .steps(double ? 6'd32 : 6'd14),
      .left(left),
      .q(quotient),
      .r(remainder)
  );
  // 28 bits, with a last bit for the remainder, or 63 bits.
  sum_t size;
  assign size = double ? {2'b0, quotient[63:1], 61'b0} : {2'b0, quotient[27:0], 95'b0, remainder != 0};

  // --------------------------------------------------------- the result
  // The number of equal groups of 4 bits after the sign.
  logic [4:0] fours, c;
  always_comb begin
    fours = 5'd31;
    for (int k = 30; k >= 0; k--)
    if (!(s[125-4*k-:5] == '0 || s[125-4*k-:5] == '1)) fours = 5'(k);
  end
  logic [1:0] ones;
  sum_t n;
  logic zero, sign, half, below, dropped, up, wraps;
  logic [61:0] frac, sum;
  exp_t e0, e1;
  word_t r_hi, r_lo;
  always_comb begin
    sign = s[125];
    ones = s[124] != sign ? 2'd0 : s[123] != sign ? 2'd1 : s[122] != sign ? 2'd2 : 2'd3;
    n = s << ones;
    half = double ? n[62] : n[97];
    below = double ? s[58:0] != '0 || n[61:59] != '0 : s[93:0] != '0 || n[96:94] != '0;
    dropped = half || below;
    up = rounds && half && (!sign || below);
    frac = double ? n[124:63] : {n[124:98], {35{1'b1}}};
    sum = frac + 62'(up);
    // The fraction becomes 0: from the rounding of a positive number, or as
    // -1. It is 1/2 with the next exponent.
    if (double) wraps = up ? frac == '1 : frac == '0;
    else wraps = up ? frac == '1 : frac[61:35] == '0;
    if (!rounds && dropped) wraps = 1'b0;
    e0 = ex + 11'sd1 - exp_t'({c, ones});
    e1 = wraps ? e0 + 11'sd1 : e0;
    r_hi = {sign, e1[7:0] ^ {8{sign}}, wraps || sum[61], sum[60:35]};
    r_lo = {1'b0, sum[34:0]};
  end

  always_ff @(posedge clk) begin
    if (load) begin
      a_hi <= a;
      b_hi <= b;
    end
    unique case (state)
      ALIGN: begin
        // FIX adds almost 1 to a negative number, and FIXR adds 1/2, before
        // the bits after the point are dropped.
        unique case (f)
          FL_FIX: x <= q < 0 ? 126'h1FF_FFFF_FFFF_FFFF_FFFF_FFFF : '0;
          FL_FIXR: x <= 126'd1 << 88;
          default: x <= {p, 62'b0};
        endcase
        y <= $signed({q, 62'b0}) >>> distance;
        // The bits below 2^-62, or 2^-122, are lost.
        if (double) y[1:0] <= '0;
        else y[61:0] <= '0;
        state <= ADD;
      end
      PRODUCTS: state <= ROWS;
      ROWS: begin
        x <= row(part[0][0], part[1][0], part[2][0]) + (row(part[0][1], part[1][1], part[2][1]) <<< 17);
        y <= (row(part[0][2], part[1][2], part[2][2]) <<< 34) + (row(part[0][3], part[1][3], part[2][3]) <<< 51);
        state <= ADD;
      end
      MAGNITUDE: begin
        negative <= (p < 0) ^ (q < 0);
        if (p < 0) p <= -p;
        if (q < 0) q <= -q;
        state <= COMPARE;
      end
      COMPARE: begin
        if (big) ex <= ex + 11'sd1;
        none <= too_big;
        if (too_big) begin
          set[FL_AROV] <= 1'b1;
          set[FL_FOV] <= 1'b1;
          set[FL_NODIV] <= 1'b1;
          set[FL_TRAP1] <= 1'b1;
        end
        state <= too_big ? NONE : DIVIDE;
      end
      DIVIDE: begin
        x <= negative ? ~size : size;
        y <= '0;
        carry <= negative;
        if (left == 0) state <= ADD;
      end
      ADD: begin
        s <= x + y + 126'(carry);
        state <= NORMALIZE;
      end
      NORMALIZE: begin
        c <= fours;
        s <= s << {fours, 2'b0};
        zero <= s == '0;
        hi <= s[124:89];  // FIX, FIXR
        state <= f == FL_FIX || f == FL_FIXR ? IDLE : FINISH;
      end
      FINISH: begin
        hi <= zero ? '0 : r_hi;
        lo <= zero || !double ? '0 : r_lo;
        if (!zero && (e1 < 0 || e1 > 11'sd255)) begin
          set[FL_AROV] <= 1'b1;
          set[FL_FOV] <= 1'b1;
          set[FL_TRAP1] <= 1'b1;
          set[FL_FXU] <= e1 < 0;
        end
        state <= IDLE;
      end
      default: state <= IDLE;
    endcase
    if (take) begin
      f <= op;
      rounds <= round;
      double <= !load;
      carry <= 1'b0;
      set <= '0;
      none <= 1'b0;
      distance <= '0;
      p <= fa;
      q <= fc;
      unique case (op)
        FL_ADD, FL_SUB: begin
          if (!a_larger) begin
            p <= fc;
            q <= fa;
          end
          distance <= a_larger ? 8'(ea - eb) : 8'(eb - ea);
          ex <= a_larger ? ea : eb;
        end
        FL_MUL: begin
          ex <= ea + eb - 11'sd128;
        end
        FL_DIV: begin
          ex <= ea - eb + 11'sd128;
        end
        FL_SCALE: begin
          p <= '0;
          q <= fa;
          ex <= ea + $signed({{3{e[17]}}, e[7:0]});
        end
        FL_FLOAT: begin  // an integer is a fraction of 35 bits
          p <= '0;
          q <= {b[35], b, 27'b0};
          ex <= 11'sd163;
        end
        FL_FIX, FL_FIXR: begin
          distance <= 8'(11'sd163 - eb);
          none <= too_large;
          set[FL_AROV] <= too_large;
          set[FL_TRAP1] <= too_large;
        end
      endcase
    end
    if (go) begin
      unique case (op)
        FL_MUL: state <= PRODUCTS;
        FL_DIV: state <= MAGNITUDE;
        FL_FIX, FL_FIXR: state <= too_large ? NONE : ALIGN;
        default: state <= ALIGN;
      endcase
    end
    if (rst) state <= IDLE;
  end
endmodule
