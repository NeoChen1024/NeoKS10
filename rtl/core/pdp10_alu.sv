// The execution of the pipelined core: stage X. Combinational.
module pdp10_alu
  import pdp10_pkg::*;
(
    input  ctl_t       c,
    input  logic [3:0] ac_n,     // the AC field (JFCL)
    input  word_t      a,        // the AC
    input  word_t      b,        // the operand: C(E) or 0,,E
    input  half_t      e,
    input  half_t      pc1,      // PC+1
    input  flags_t     flags,
    input  logic [5:0] rot,      // the shift count modulo 36, to the left
    input  logic [8:0] places,     // the absolute shift count, 0 to 256
    output word_t      res,
    output logic       take,     // the condition of a skip or a jump
    output flags_t     fl_set,
    output flags_t     fl_clr
);
  // The operand of the functions of one operand.
  word_t s;
  assign s = c.src_ac ? a : b;

  // The adder: a + b, a - b, s + 1, s - 1, 0 - s.
  logic cry0, cry1;
  word_t p, q, sum;
  assign p = c.negate ? 36'd0 : c.one ? s : a;
  assign q = (c.one ? 36'd1 : c.negate ? s : b) ^ {36{c.minus}};
  assign {cry1, sum[34:0]} = {1'b0, p[34:0]} + {1'b0, q[34:0]} + 36'(c.minus);
  assign {cry0, sum[35]} = {1'b0, p[35]} + {1'b0, q[35]} + 2'(cry1);

  // The halfwords.
  half_t half, other;
  word_t dest, half_r;
  always_comb begin
    half = (c.sub[3] == c.sub[0]) ? s[35:18] : s[17:0];
    dest = c.when_[1] ? b : a;  // the memory and self modes change E
    unique case (c.sub[2:1])
      2'd0: other = c.sub[3] ? dest[35:18] : dest[17:0];
      2'd1: other = '0;
      2'd2: other = '1;
      2'd3: other = {18{half[17]}};
    endcase
    half_r = c.sub[3] ? {other, half} : {half, other};
  end

  // The Boolean functions.
  word_t logic_r;
  always_comb begin
    for (int k = 0; k < 36; k++) begin
      unique case ({a[k], b[k]})
        2'b11: logic_r[k] = c.sub[0];
        2'b01: logic_r[k] = c.sub[1];
        2'b10: logic_r[k] = c.sub[2];
        2'b00: logic_r[k] = c.sub[3];
      endcase
    end
  end

  // The tests.
  word_t mask, test_r;
  logic  none;  // no bit of the mask is 1 in the AC
  assign mask = c.sub[0] ? {b[17:0], b[35:18]} : b;
  assign none = (a & mask) == 0;
  always_comb begin
    unique case (c.sub[2:1])
      2'd0: test_r = a;
      2'd1: test_r = a & ~mask;
      2'd2: test_r = a ^ mask;
      2'd3: test_r = a | mask;
    endcase
  end

  // The shifts: one rotation to the left, then a mask.
  logic left, sign, lost, last;
  word_t turned, keep_l, keep_r, shift_r;
  logic [71:0] twice;
  logic [34:0] differ, gone;
  assign left = !e[17];
  assign sign = a[35];
  assign twice = {a, a} << rot;
  assign turned = twice[71:36];
  assign keep_l = 36'hF_FFFF_FFFF << places;
  assign keep_r = 36'hF_FFFF_FFFF >> places;
  // ASH to the left: a bit that leaves bit 1 differs from the sign. The
  // zeros that came in at bit 35 leave it after 35 places.
  assign differ = a[34:0] ^ {35{sign}};
  assign gone = ~(35'h7_FFFF_FFFF >> places);
  assign lost = (differ & gone) != 0 || sign && places > 9'd35;
  always_comb begin
    last = sign && places > 9'd35;
    for (int k = 0; k < 35; k++) if (places == 9'(35 - k)) last = differ[k];
  end
  always_comb begin
    unique case (c.sub[1:0])
      2'd0: shift_r = left ? {sign, turned[34:0] & keep_l[34:0]} : (turned & keep_r) | (sign ? ~keep_r : '0);
      2'd1: shift_r = turned;
      default: shift_r = turned & (left ? keep_l : keep_r);
    endcase
  end

  // JFFO.
  logic [5:0] zeros;
  always_comb begin
    zeros = '0;
    for (int k = 0; k < 36; k++) if (a[k]) zeros = 6'(35 - k);
  end

  word_t aob;
  assign aob = {a[35:18] + 18'd1, a[17:0] + 18'd1};

  always_comb begin
    unique case (c.fn)
      FN_MOVE:
      unique case (c.sub[1:0])
        2'd0: res = s;
        2'd1: res = {s[17:0], s[35:18]};
        2'd2: res = sum;
        2'd3: res = s[35] ? sum : s;
      endcase
      FN_ADD: res = sum;
      FN_LOGIC: res = logic_r;
      FN_HALF: res = half_r;
      FN_TEST: res = test_r;
      FN_SHIFT: res = shift_r;
      FN_AOB: res = aob;
      FN_JFFO: res = {30'd0, zeros};
      FN_PC: res = {flags, 5'd0, pc1};
      FN_JSA: res = {e, pc1};
      default: res = s;
    endcase
  end

  // The compare: CAI and CAM have two operands, the others compare the
  // operand, or the operand plus or minus 1, with 0. The sign after the
  // count does not need the adder: it changes if the carry or the borrow
  // goes through all the other bits.
  logic two, less, equal, sign_1;
  assign sign_1 = s[35] ^ (c.minus ? s[34:0] == '0 : s[34:0] == '1);
  assign two = c.skip && c.rd_ac;
  assign less = two ? $signed(a) < $signed(b) : c.one ? sign_1 : s[35];
  assign equal = (two ? a : s) == (two ? b : !c.one ? 36'd0 : c.minus ? 36'd1 : '1);

  flags_t chosen;  // JFCL
  always_comb begin
    chosen = '0;
    chosen[FL_AROV] = ac_n[3];
    chosen[FL_CRY0] = ac_n[2];
    chosen[FL_CRY1] = ac_n[1];
    chosen[FL_FOV] = ac_n[0];
  end

  always_comb begin
    unique case (c.fn)
      FN_TEST: take = c.when_[2] ^ (c.when_[1] && none);
      FN_JFFO: take = a != 0;
      FN_AOB: take = (a[35] ^ (a[34:18] == '1)) == c.when_[0];
      FN_JFCL: take = (flags & chosen) != 0;
      default: take = c.when_[2] ^ (c.when_[0] && less || c.when_[1] && equal);
    endcase
    if (c.jump) take = 1'b1;
  end

  logic arith;
  assign arith = c.fn == FN_ADD || c.negate && (!c.sub[0] || s[35]);
  always_comb begin
    fl_set = '0;
    fl_clr = '0;
    if (arith) begin
      fl_set[FL_CRY0] = cry0;
      fl_set[FL_CRY1] = cry1;
      fl_set[FL_AROV] = cry0 ^ cry1;
      fl_set[FL_TRAP1] = cry0 ^ cry1;
    end
    if (c.fn == FN_SHIFT && c.sub[1:0] == 0 && left) begin
      fl_set[FL_AROV] = lost;
      fl_set[FL_TRAP1] = last;
    end
    if (c.fn == FN_JFCL) fl_clr = chosen;
    if (c.fn == FN_PC) begin
      fl_clr[FL_FPD] = 1'b1;
      fl_clr[FL_TRAP2] = 1'b1;
      fl_clr[FL_TRAP1] = 1'b1;
    end
  end
endmodule
