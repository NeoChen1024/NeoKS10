// The execution of the pipelined core: stage X. Combinational.
module pdp10_alu
  import pdp10_pkg::*;
(
    input  ctl_t       c,
    input  logic [3:0] ac_n,     // the AC field (JFCL)
    input  word_t      a,        // the AC
    input  word_t      b,        // the operand: C(E) or 0,,E
    input  half_t      e,
    input  logic       common,   // the state and E have a common bit (FN_CONS)
    input  word_t      uuo,      // the word of an UUO for location 40 or the process table
    input  half_t      pc1,      // PC+1
    input  flags_t     flags,
    input  flags_t     unit,     // the flags of the unit of the long functions
    input  word_t      t,        // the result of a pass before
    input  logic       carry,    // the carry into bit 0 of the pass before
    input  logic [5:0] rot,      // the rotation to the left
    input  word_t      mask_s,   // the bits from the rotated operand
    input  word_t      mask_o,   // the bits from the other word
    input  logic [8:0] places,   // the absolute shift count, 0 to 256
    output word_t      res,
    output word_t      later,    // the word for `t` of a later pass
    output word_t      other,    // the value for E, if it is not the result
    output word_t      ptr,      // the byte pointer
    output logic   ptr_next,  // it is in the next word
    output logic       cry1,
    output logic       take,     // the condition of a skip or a jump
    output flags_t     fl_set,
    output flags_t     fl_clr
);
  // The operand of the functions of one operand.
  word_t s;
  assign s = c.src_ac ? a : b;

  // The adder: a + b, a - b, s + 1, s - 1, 0 - s.
  logic cry0, cin;
  word_t p, q, sum;
  assign cin = c.chain ? carry : c.minus;
  assign p = c.negate ? 36'd0 : c.one ? s : a;
  assign q = (c.one ? 36'd1 : c.negate ? s : b) ^ {36{c.minus}};
  assign {cry1, sum[34:0]} = {1'b0, p[34:0]} + {1'b0, q[34:0]} + 36'(cin);
  assign {cry0, sum[35]} = {1'b0, p[35]} + {1'b0, q[35]} + 2'(cry1);

  // The halfwords.
  half_t half, side;
  word_t dest, half_r;
  always_comb begin
    half = (c.sub[3] == c.sub[0]) ? s[35:18] : s[17:0];
    dest = c.when_[1] ? b : a;  // the memory and self modes change E
    unique case (c.sub[2:1])
      2'd0: side = c.sub[3] ? dest[35:18] : dest[17:0];
      2'd1: side = '0;
      2'd2: side = '1;
      2'd3: side = {18{half[17]}};
    endcase
    half_r = c.sub[3] ? {side, half} : {half, side};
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

  // The shifts and the bytes: one rotation to the left, and the rotated
  // operand or another word for each bit.
  logic left, sign, lost, last;
  word_t turned, beside, shift_r;
  logic [71:0] twice;
  logic [34:0] differ, gone;
  assign left = !e[17];
  assign sign = a[35];
  assign twice = {s, s} << rot;
  assign turned = twice[71:36];
  assign beside = c.sub[2:0] == SH_ASH[2:0] ? {36{sign}} : c.sub[2:0] == SH_DPB[2:0] ? b : t;
  assign shift_r = turned & mask_s | beside & mask_o;
  // ASH to the left: a bit that leaves bit 1 differs from the sign. The
  // zeros that came in at bit 35 leave it after 35 places.
  assign differ = a[34:0] ^ {35{sign}};
  assign gone = ~(35'h7_FFFF_FFFF >> places);
  assign lost = (differ & gone) != 0 || sign && places > 9'd35;
  always_comb begin
    last = sign && places > 9'd35;
    for (int k = 0; k < 35; k++) if (places == 9'(35 - k)) last = differ[k];
  end

  // JFFO.
  logic [5:0] zeros;
  always_comb begin
    zeros = '0;
    for (int k = 0; k < 36; k++) if (a[k]) zeros = 6'(35 - k);
  end

  // The same number to each half of the AC.
  word_t aob;
  half_t each;
  logic stack_trap;
  always_comb begin
    unique case (c.sub[1:0])
      AOB_E[1:0]: each = e;
      AOB_POP[1:0]: each = '1;
      default: each = 18'd1;
    endcase
    aob = {a[35:18] + each, a[17:0] + each};
    unique case (c.sub[1:0])
      AOB_ONE[1:0]: stack_trap = 1'b0;
      AOB_PUSH[1:0]: stack_trap = a[35:18] == '1;
      AOB_POP[1:0]: stack_trap = a[35:18] == '0;
      AOB_E[1:0]: stack_trap = a[35] != aob[35];
    endcase
  end

  // The next byte (PRM 2.12). With First Part Done, the pointer is already
  // that of the next byte.
  logic [5:0] pos, size;
  assign {pos, size} = b[35:24];
  always_comb begin
    ptr = b;
    ptr_next = 1'b0;
    if (c.sub[0] && !flags[FL_FPD]) begin
      if (pos >= size) ptr[35:30] = pos - size;
      else begin
        ptr[35:30] = 6'd36 - size;
        ptr[17:0] = b[17:0] + 18'd1;
        ptr_next = 1'b1;
      end
    end
  end

  assign later = c.fn == FN_SHIFT ? turned : c.fn == FN_ADD ? sum : s;

  word_t pc_word;
  assign pc_word = {flags, 5'd0, pc1};
  always_comb begin
    unique case (c.v)
      V_AC: other = a;
      V_PC: other = pc_word;
      V_PCU: other = {flags & ~TRAPS, 5'd0, pc1};
      V_FLAGS: other = {flags, 23'd0};
      V_UUO: other = uuo;
      V_PTR: other = ptr;
      default: other = b;
    endcase
  end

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
      FN_PC: res = pc_word;
      FN_JSA: res = {e, pc1};
      default: res = s;
    endcase
  end

  // The compare: CAI and CAM have two operands, the others compare the
  // operand, or the operand plus or minus 1, with 0. The sign after the
  // count does not need the adder: it changes if the carry or the borrow
  // goes through all the other bits.
  // Each compare has its own gates, and the choice between them is the last
  // step: this is the longest path of the core.
  logic two, less, equal, sign_1;
  logic a_0, a_1, a_m1, b_0, b_1, b_m1, a_b;
  assign a_0 = a == '0;
  assign a_1 = a == 36'd1;
  assign a_m1 = a == '1;
  assign b_0 = b == '0;
  assign b_1 = b == 36'd1;
  assign b_m1 = b == '1;
  assign a_b = a == b;
  assign sign_1 = s[35] ^ (c.minus ? s[34:0] == '0 : s[34:0] == '1);
  assign two = c.skip && c.rd_ac;
  assign less = two ? $signed(a) < $signed(b) : c.one ? sign_1 : s[35];
  always_comb begin
    if (two) equal = a_b;
    else if (!c.one) equal = c.src_ac ? a_0 : b_0;
    else if (c.minus) equal = c.src_ac ? a_1 : b_1;
    else equal = c.src_ac ? a_m1 : b_m1;
  end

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
      FN_CONS: take = c.sub[0] ^ !common;
      default: take = c.when_[2] ^ (c.when_[0] && less || c.when_[1] && equal);
    endcase
    if (c.jump) take = 1'b1;
  end

  // The flags from a word. A user program cannot leave user mode, and
  // cannot give itself the I/O instructions. At the start of an executive
  // program, bit 6 has the mode before it.
  word_t  from;
  flags_t loaded;
  always_comb begin
    unique case (c.sub[1:0])
      LF_A[1:0]: from = a;
      LF_T[1:0]: from = t;
      default: from = b;
    endcase
    loaded = from[35:23];
    loaded[10:9] = '0;
    if (c.sub[2]) loaded[FL_USERIO] = from[18+FL_USERIO] || flags[FL_USER];
    else if (flags[FL_USER]) begin
      loaded[FL_USER] = 1'b1;
      loaded[FL_USERIO] = from[18+FL_USERIO] && flags[FL_USERIO];
    end
  end

  logic arith;
  assign arith = c.fn == FN_ADD && !c.quiet || c.fn == FN_MOVE && c.negate && (!c.sub[0] || s[35]);
  always_comb begin
    fl_set = '0;
    fl_clr = '0;
    if (arith) begin
      fl_set[FL_CRY0] = cry0;
      fl_set[FL_CRY1] = cry1;
      fl_set[FL_AROV] = cry0 ^ cry1;
      fl_set[FL_TRAP1] = cry0 ^ cry1;
    end
    if (c.fn == FN_SHIFT && c.sub == SH_ASH && left) begin
      fl_set[FL_AROV] = lost;
      fl_set[FL_TRAP1] = last;
    end
    if (c.fn == FN_JFCL) fl_clr = chosen;
    if (c.call) begin
      fl_clr[FL_FPD] = 1'b1;
      fl_clr[FL_TRAP2] = 1'b1;
      fl_clr[FL_TRAP1] = 1'b1;
    end
    if (c.fn == FN_AOB) fl_set[FL_TRAP2] = stack_trap;
    if (c.result) fl_set = unit;
    if (c.fpd_set) fl_set[FL_FPD] = 1'b1;
    if (c.fpd_clr) fl_clr[FL_FPD] = 1'b1;
    if (c.fn == FN_FLAGS) begin
      fl_set = loaded;
      fl_clr = '1;
    end
    if (c.clr_all) fl_clr = '1;
  end
endmodule
