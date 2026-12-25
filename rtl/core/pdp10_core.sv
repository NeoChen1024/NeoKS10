// The pipelined core (docs/core.md): F D A M X W, in order, with form 1 of
// "Waits and bypasses". No paging, traps or interrupts yet.
//
// - D waits until each AC that the instruction reads is in the AC file. The
//   fetch waits at each instruction that can change the PC.
// - An instruction can have more than one pass (docs/core.md, "The passes").
//   It stays in D until the last pass leaves.
// - Only W changes the state. An instruction that a stage before W found too
//   early (`replay`) or that a store changed starts again from the fetch.
// - At an instruction that the logic does not have, and at `run` 0, the core
//   stops before the instruction with an empty pipeline. The PS then reads
//   and writes the state through `st_*`.
//
// The memory ports: `*_en` starts an access at the clock edge. `*_ok` is 1
// when the word of the last access is on `*_d`; both stay until the next
// access. A read that starts at the same edge as a write of the word gives
// the new word.
module pdp10_core
  import pdp10_pkg::*;
(
    input logic clk,
    input logic rst,

    input  logic start,       // start at the PC; only while `stopped`
    input  logic run,
    output logic stopped,
    output logic stop_instr,  // the stop is for the instruction at the PC

    // The state, while `stopped`: 0 to 17 the ACs, 20 the PC, 21 the flags.
    input  logic       st_we,
    input  logic [4:0] st_a,
    input  word_t      st_d,
    output word_t      st_q,

    output logic  im_en,
    output half_t im_a,
    input  logic  im_ok,
    input  word_t im_d,
    output logic  dm_en,
    output half_t dm_a,
    input  logic  dm_ok,
    input  word_t dm_d,
    output logic  wm_en,
    output half_t wm_a,
    output word_t wm_d,

    output logic    rec_valid,
    output record_t rec
);
  // An instruction after D.
  typedef struct packed {
    logic       valid;
    ctl_t       c;
    logic [3:0] ac;
    logic [3:0] dst;     // the AC of the result
    half_t      pc;
    word_t      word;
    word_t      a;       // C(AC) or C(AC+1)
  } uop_t;
  typedef struct packed {
    logic  replay;
    half_t e;
    logic  e_ac;         // E is an AC
  } addr_t;

  half_t  pc;
  flags_t flags;
  logic   running;

  uop_t        a_u, m_u, x_u;
  addr_t       a_ad, m_ad, x_ad;
  logic        w_valid;
  record_t     w;         // without the values and the flags
  word_t       w_res, w_other;
  logic        w_v_other, w_sign_0, w_sign_hi;
  flags_t      w_set, w_clr, w_flags;
  logic        w_second;  // the second clock of a W that writes two ACs

  // The stages move if no stage after them must hold.
  logic w_hold, m_hold, x_go, a_go;
  assign w_hold = w_valid && w.e_ac && w.ac && !w_second;
  assign m_hold = m_u.valid && m_u.c.rd_e && !m_ad.e_ac && !dm_ok;
  assign x_go = !w_hold;
  assign a_go = x_go && !m_hold;

  logic w_restart, x_restart, kill;
  assign kill = w_restart || x_restart;

  // ------------------------------------------------------------- the ACs
  (* ram_style = "distributed" *) word_t ac_x[16];
  (* ram_style = "distributed" *) word_t ac_a[16];
  (* ram_style = "distributed" *) word_t ac_e[16];
  (* ram_style = "distributed" *) word_t ac_f[16];
  logic       ac_we;
  logic [3:0] ac_wa;
  word_t      ac_wd;
  always_comb begin
    ac_we = 1'b0;
    ac_wa = st_a[3:0];
    ac_wd = st_d;
    if (stopped) ac_we = st_we && !st_a[4];
    else if (w_valid && !rst) begin
      ac_we = w.ac || w.e_ac;
      if (w.e_ac && !w_second) {ac_wa, ac_wd} = {rec.e[3:0], rec.e_val};
      else {ac_wa, ac_wd} = {rec.ac_n, rec.ac_val};
    end
  end
  always_ff @(posedge clk)
    if (ac_we) begin
      ac_x[ac_wa] <= ac_wd;
      ac_a[ac_wa] <= ac_wd;
      ac_e[ac_wa] <= ac_wd;
      ac_f[ac_wa] <= ac_wd;
    end

  // ------------------------------------------------------------------- D
  word_t      ir;       // the instruction, then with the last indirect word
  word_t      ir_word;  // the word at the PC
  half_t      ir_pc;
  logic       ir_valid;
  logic [1:0] step;     // the number of the pass
  logic       hold;     // D waits for a pass that gives it something
  ctl_t       d_op, d_c;
  logic [3:0] d_ac, d_next, d_xr;
  half_t      d_y;
  assign d_ac = ir[26:23];
  assign d_next = d_ac + 4'd1;
  assign d_xr = ir[21:18];
  assign d_y  = ir[17:0];
  pdp10_decode decode (
      .op(ir[35:27]),
      .ac(d_ac),
      .step(step),
      .indexed(d_xr != 0),
      .c(d_op)
  );
  half_t src, dst, words;  // BLT: the addresses, and E minus the destination
  logic  above;            // the destination was above E at the start
  logic  fill;             // the source is the word before the destination
  logic  near;             // it is two words before
  logic  nodiv;            // a unit has no result
  always_comb begin
    d_c = d_op;
    if (ir[22]) begin  // a level of an indirect address
      d_c = '0;
      d_c.known = d_op.known;
      d_c.rd_e = 1'b1;
      d_c.ld = LD_EA;
    end else begin
      if (d_op.adr == AD_DST) d_c.last = words == 0 || above;
      if (d_op.result && nodiv) begin
        d_c.last = 1'b1;
        d_c.wr_ac = 1'b0;
        d_c.wr_e = 1'b0;
      end
    end
  end

  // An instruction before W will write AC k. In A, an indexed E is not
  // known yet: it can be each AC.
  logic  a_used;  // E has an index register or a stack pointer
  logic  a_plus;
  half_t a_y, a_xv;
  function automatic logic later(input uop_t u, input addr_t ad, input logic [3:0] k);
    return u.valid && (u.c.wr_ac && u.dst == k || u.c.wr_e && ad.e_ac && ad.e[3:0] == k);
  endfunction
  function automatic logic w_writes(input logic [3:0] k);
    return w_valid && (w.ac && w.ac_n == k || w.e_ac && w.e[3:0] == k);
  endfunction
  function automatic logic busy(input logic [3:0] k);
    return a_u.valid && (a_u.c.wr_ac && a_u.dst == k
                         || a_u.c.wr_e && (a_used || a_y[17:4] == 0 && a_y[3:0] == k))
        || later(m_u, m_ad, k) || later(x_u, x_ad, k) || w_writes(k);
  endfunction
  logic behind;  // an instruction is after D
  assign behind = a_u.valid || m_u.valid || x_u.valid || w_valid;
  // After the first pass, the instruction ends in the logic: a stop would
  // divide it.
  logic d_can, d_wait, d_go, d_done, d_changes;
  logic d_index, d_stack;
  assign d_index = (d_c.adr == AD_E || d_c.adr == AD_E1) && d_xr != 0;
  assign d_stack = d_c.adr == AD_SP || d_c.adr == AD_SP1;
  assign d_can = d_c.known && (run || step != 0);
  assign d_wait = !d_c.free
      && (d_index && busy(d_xr)
          || (d_c.rd_ac && !d_c.rd_next || d_c.both) && busy(d_ac)
          || (d_c.rd_ac && d_c.rd_next || d_c.both) && busy(d_next)
          || d_c.rd_e && d_c.adr == AD_E && d_xr == 0 && d_y[17:4] == 0 && busy(d_y[3:0]))
      || d_c.adr == AD_SRC && near && behind;
  assign d_go = ir_valid && !hold && d_can && !d_wait && a_go && !kill;
  assign d_done = d_go && d_c.last;
  assign d_changes = d_go && (d_c.skip || d_c.cond || d_c.jump);

  // ------------------------------------------------------------------- F
  logic  f_valid, f_ac, f_ok, f_go, d_stop;
  half_t f_pc;
  word_t f_word;
  logic  x_take;
  half_t x_next, x_pc1;
  // A word in the ACs is there when all instructions before it are done.
  assign f_ac = f_pc[17:4] == 0;
  assign f_ok = f_ac ? !ir_valid && !behind : im_ok;
  word_t f_acv;
  assign f_acv = ac_f[stopped ? st_a[3:0] : f_pc[3:0]];
  assign f_word = f_ac ? f_acv : im_d;
  assign f_go = f_valid && f_ok && (!ir_valid || d_done) && !kill && !d_changes;
  assign d_stop = ir_valid && !d_can && !behind;

  logic  f_new;
  half_t f_next;
  always_comb begin
    f_new = start || kill || f_go;
    if (w_restart) f_next = w.next;
    else if (x_restart) f_next = x_ad.replay ? x_u.pc : x_next;
    else if (start) f_next = pc;
    else f_next = f_pc + 18'd1;
  end
  // The memory also reads for an address in the ACs; nothing uses the word.
  assign im_en = f_new;
  assign im_a  = f_next;

  always_ff @(posedge clk) begin
    if (f_new) f_pc <= f_next;
    if (f_new) f_valid <= 1'b1;
    else if (d_changes || d_stop) f_valid <= 1'b0;
    if (x_gives) begin
      unique case (x_u.c.ld)
        LD_EA: ir[22:0] <= x_b[22:0];
        LD_XCT: ir <= x_b;
        LD_PTR: ir[22:0] <= x_ptr[22:0];
        default: ;
      endcase
    end
    if (f_go) begin
      ir <= f_word;
      ir_word <= f_word;
      ir_pc <= f_pc;
      ir_valid <= 1'b1;
    end else if (d_done || kill || d_stop) ir_valid <= 1'b0;
    if (d_go) begin
      hold <= d_c.ld != LD_NONE;
      if (d_c.last) step <= '0;
      else if (d_c.adr == AD_DST) step <= fill ? 2'd3 : 2'd2;
      else if (d_c.ld != LD_EA && d_c.ld != LD_XCT) step <= step + 2'd1;
    end else if (x_gives && x_u.c.ld != LD_LONG || unit_ready) hold <= 1'b0;
    if (kill) begin
      hold <= 1'b0;
      step <= '0;
    end
    if (start) running <= 1'b1;
    else if (d_stop) running <= 1'b0;
    if (d_stop) stop_instr <= run;
    if (rst) begin
      f_valid <= 1'b0;
      ir_valid <= 1'b0;
      running <= 1'b0;
      stop_instr <= 1'b0;
      hold <= 1'b0;
      step <= '0;
    end
  end
  assign stopped = !running;
  assign st_q = !st_a[4] ? f_acv : st_a[0] ? {flags, 23'd0} : {18'd0, pc};

  // ------------------------------------------------------------------- A
  always_ff @(posedge clk) begin
    if (a_go) begin
      a_u.valid <= d_go;
      a_u.c <= d_c;
      a_u.ac <= d_ac;
      a_u.dst <= d_c.next_ac ? d_next : d_ac;
      a_u.pc <= ir_pc;
      a_u.word <= ir_word;
      a_u.a <= ac_a[d_c.rd_next ? d_next : d_ac];
      a_used <= d_index || d_stack;
      a_plus <= d_c.adr == AD_E1 || d_c.adr == AD_SP1;
      a_xv <= ac_x[d_stack ? d_ac : d_xr][17:0];
      unique case (d_c.adr)
        AD_SP, AD_SP1: a_y <= '0;
        AD_SRC: a_y <= src;
        AD_DST: a_y <= dst;
        default: a_y <= d_y;
      endcase
    end
    if (rst || kill) a_u.valid <= 1'b0;
  end
  // E for a jump that another pass makes.
  half_t held_e;
  always_ff @(posedge clk) begin
    if (a_go && a_u.valid && a_u.c.hold_e) held_e <= a_ad.e;
    else if (d_go && d_c.to_held && step == 0) held_e <= d_y;
  end
  // A store to E that is not in the memory or in the AC file yet: the
  // instruction starts again. The store in W is in the memory for a read
  // that starts now.
  function automatic logic stores(input uop_t u, input addr_t ad, input half_t e);
    return u.valid && u.c.wr_e && !ad.e_ac && ad.e == e;
  endfunction
  always_comb begin
    a_ad.e = a_y + (a_used ? a_xv : 18'd0) + 18'(a_plus);
    a_ad.e_ac = a_ad.e[17:4] == 0;
    a_ad.replay = a_u.c.rd_e && (a_ad.e_ac
        ? later(m_u, m_ad, a_ad.e[3:0]) || later(x_u, x_ad, a_ad.e[3:0]) || w_writes(a_ad.e[3:0])
        : stores(m_u, m_ad, a_ad.e) || stores(x_u, x_ad, a_ad.e));
  end
  assign dm_en = a_go && a_u.valid && a_u.c.rd_e && !a_ad.e_ac && !kill;
  assign dm_a  = a_ad.e;

  // ------------------------------------------------------------------- M
  word_t m_b, x_b, x_ptr;
  always_ff @(posedge clk) begin
    if (a_go) begin
      m_u <= a_u;
      m_ad <= a_ad;
      m_b <= a_u.c.rd_e ? ac_e[a_ad.e[3:0]] : {18'd0, a_ad.e};
    end
    if (rst || kill) m_u.valid <= 1'b0;
  end

  // The rotation and the two masks. The shift count has 9 bits, -256 to 255
  // (PRM 2.5). `turn` is the count modulo 72 as a rotation to the left; its
  // part above 35 exchanges the two words of ROTC and LSHC.
  logic [5:0] x_rot, byte_rot, turn;
  logic [8:0] places, x_places, count;
  logic       exchange;
  word_t      x_mask_s, x_mask_o, byte_mask, mask_s, mask_o, high, keep_l, keep_r;
  assign places = m_ad.e[17] ? 9'd256 - {1'b0, m_ad.e[7:0]} : {1'b0, m_ad.e[7:0]};
  assign count = m_ad.e[17] ? {1'b0, m_ad.e[7:0]} + 9'd32 : {1'b0, m_ad.e[7:0]};
  assign turn = 6'(count % 9'd36);
  assign exchange = 1'(count / 9'd36);
  assign high = '1 << turn;
  assign keep_l = '1 << places;
  assign keep_r = 36'hF_FFFF_FFFF >> places;
  always_comb begin
    mask_o = '0;
    unique case (m_u.c.sub)
      SH_ASH: begin
        mask_s = m_ad.e[17] ? keep_r : {1'b0, keep_l[34:0]};
        mask_o = m_ad.e[17] ? ~keep_r : 36'o400000_000000;
      end
      SH_LSH: mask_s = m_ad.e[17] ? keep_r : keep_l;
      SH_ROTC: begin
        mask_s = exchange ? high : ~high;
        mask_o = ~mask_s;
      end
      // The high word: from the low word (turned here) and the high word.
      SH_LSHC_HI:
      if (!m_ad.e[17]) begin
        if (places < 9'd72) mask_s = exchange ? high : ~high;
        else mask_s = '0;
        if (places < 9'd36) mask_o = high;
      end else begin
        mask_s = '0;
        if (places <= 9'd36) mask_o = ~high;
      end
      // The low word: from the high word (turned here) and the low word.
      SH_LSHC_LO:
      if (!m_ad.e[17]) begin
        mask_s = '0;
        if (places < 9'd36) mask_o = high;
      end else begin
        if (places < 9'd72) mask_s = exchange ? high : ~high;
        else mask_s = '0;
        if (places <= 9'd36) mask_o = ~high;
      end
      SH_LDB: mask_s = byte_mask;
      SH_DPB: begin
        mask_s = byte_mask;
        mask_o = ~byte_mask;
      end
      default: mask_s = '1;
    endcase
  end
  // The position and the size of the byte, from the pointer.
  logic [5:0] pos, size;
  logic       to_mem;
  word_t      ones;
  assign ones = ~(36'hF_FFFF_FFFF << size);
  always_ff @(posedge clk) begin
    if (x_gives && x_u.c.ld == LD_PTR) begin
      {pos, size} <= x_ptr[35:24];
      to_mem <= ir[28];  // IDPB, DPB
    end
    byte_mask <= to_mem ? ones << pos : ones & 36'hF_FFFF_FFFF >> pos;
    byte_rot <= to_mem || pos == 0 ? pos : 6'd36 - pos;
  end

  // ------------------------------------------------------------------- X
  half_t x_there;  // the next PC if the condition is true
  word_t x_t, unit_hi, unit_lo;
  logic  x_carry;
  always_ff @(posedge clk) begin
    if (x_go) begin
      x_u <= m_u;
      x_u.valid <= m_u.valid && !m_hold;
      x_ad <= m_ad;
      x_pc1 <= m_u.pc + 18'd1;
      x_there <= m_u.c.to_held ? held_e : m_u.c.skip ? m_u.pc + 18'd2 : m_u.c.past_e ? m_ad.e + 18'd1 : m_ad.e;
      x_places <= places;
      x_rot <= m_u.c.sub == SH_LDB || m_u.c.sub == SH_DPB ? byte_rot : turn;
      x_mask_s <= mask_s;
      x_mask_o <= mask_o;
      if (m_u.valid && !m_hold) begin
        unique case (m_u.c.b)
          B_KEEP: ;
          B_T: x_b <= x_t;
          B_HI: x_b <= unit_hi;
          B_LO: x_b <= unit_lo;
          B_BLT: x_b <= {src + words + 18'd1, dst + words + 18'd1};
          default: x_b <= m_u.c.rd_e && !m_ad.e_ac ? dm_d : m_b;
        endcase
      end
    end
    if (rst || kill) x_u.valid <= 1'b0;
  end
  word_t  x_res, x_later, x_other;
  flags_t x_set, x_clr, unit_set, flags_now;
  logic   x_cry1;
  pdp10_alu alu (
      .c(x_u.c),
      .ac_n(x_u.ac),
      .a(x_u.a),
      .b(x_b),
      .e(x_ad.e),
      .pc1(x_pc1),
      .flags(flags_now),
      .unit(unit_set),
      .t(x_t),
      .carry(x_carry),
      .rot(x_rot),
      .mask_s(x_mask_s),
      .mask_o(x_mask_o),
      .places(x_places),
      .res(x_res),
      .later(x_later),
      .other(x_other),
      .ptr(x_ptr),
      .cry1(x_cry1),
      .take(x_take),
      .fl_set(x_set),
      .fl_clr(x_clr)
  );
  logic x_changes, x_ends, x_gives;
  assign x_changes = x_u.c.skip || x_u.c.cond || x_u.c.jump;
  assign x_next = !(x_changes && x_take) ? x_pc1 : x_u.c.to_b ? x_b[17:0] : x_there;
  assign x_restart = x_u.valid && x_go && (x_ad.replay || x_changes) && !w_restart;
  // The pass leaves X and is not one of those that start again.
  assign x_ends = x_u.valid && x_go && !x_ad.replay && !w_restart;
  assign x_gives = x_ends && x_u.c.ld != LD_NONE;

  // What a later pass of the instruction uses.
  always_ff @(posedge clk) begin
    if (x_ends) begin
      x_carry <= x_cry1;
      if (x_u.c.to_t) x_t <= x_later;
    end
    if (x_gives && x_u.c.ld == LD_BLOCK) begin
      {src, dst} <= x_u.a;
      words <= x_ad.e - x_u.a[17:0];
      above <= x_u.a[17:0] > x_ad.e;
      fill <= x_u.a[35:18] + 18'd1 == x_u.a[17:0];
      near <= x_u.a[35:18] + 18'd2 == x_u.a[17:0];
    end else if (d_go && d_c.adr == AD_DST) begin
      src <= src + 18'd1;
      dst <= dst + 18'd1;
      words <= words - 18'd1;
    end
  end

  // The units beside the pipeline. One of them works at a time.
  logic long_ready, float_ready, unit_ready, floats, long_none, float_none;
  word_t long_hi, long_lo, float_hi, float_lo;
  flags_t long_set, float_set;
  always_ff @(posedge clk) if (x_gives && x_u.c.ld == LD_LONG) floats <= x_u.c.fp;
  logic x_takes;
  assign x_takes = x_u.valid && x_u.c.ld == LD_LONG;
  assign unit_ready = long_ready || float_ready;
  assign nodiv = floats ? float_none : long_none;
  assign unit_hi = floats ? float_hi : long_hi;
  assign unit_lo = floats ? float_lo : long_lo;
  assign unit_set = floats ? float_set : long_set;
  pdp10_float float_unit (
      .clk(clk),
      .rst(rst),
      .load(x_u.valid && x_u.c.first && x_u.c.fp),
      .take(x_takes && x_u.c.fp),
      .go(x_gives && x_u.c.ld == LD_LONG && x_u.c.fp),
      .op(float_e'(x_u.c.sub[2:0])),
      .round(x_u.c.sub[3]),
      .a(x_u.a),
      // The immediate mode has E in the left half.
      .b(x_u.c.rd_e ? x_b : {x_b[17:0], 18'd0}),
      .e(x_ad.e),
      .ready(float_ready),
      .hi(float_hi),
      .lo(float_lo),
      .set(float_set),
      .none(float_none)
  );
  pdp10_long long_unit (
      .clk(clk),
      .rst(rst),
      .load(x_u.valid && x_u.c.first && !x_u.c.fp),
      .take(x_takes && !x_u.c.fp),
      .go(x_gives && x_u.c.ld == LD_LONG && !x_u.c.fp),
      .op(long_e'(x_u.c.sub[2:0])),
      .a(x_u.a),
      .b(x_b),
      .e(x_ad.e),
      .ready(long_ready),
      .hi(long_hi),
      .lo(long_lo),
      .set(long_set),
      .nodiv(long_none)
  );

  // ------------------------------------------------------------------- W
  logic w_done, w_fetch, w_behind;
  logic stale;  // a pass before the last one changed a word of the fetch
  assign w_done = w_valid && !w_hold && !rst;
  always_ff @(posedge clk) begin
    w_second <= w_hold;
    if (x_go) begin
      w_valid <= x_ends;
      w <= '0;
      w.last <= x_u.c.last;
      w.pc <= x_u.pc;
      w.word <= x_u.word;
      w.next <= x_next;
      // With First Part Done, there is no write of the pointer.
      w.mem <= x_u.c.wr_e && !x_ad.e_ac && !(x_u.c.fn == FN_IBP && flags_now[FL_FPD]);
      w.e_ac <= x_u.c.wr_e && x_ad.e_ac;
      w.e <= x_ad.e;
      w.ac <= x_u.c.wr_ac;
      w.ac_n <= x_u.dst;
      w_res <= x_res;
      w_other <= x_other;
      w_v_other <= x_u.c.v != V_RES;
      w_sign_0 <= x_u.c.sign_0;
      w_sign_hi <= x_u.c.sign_hi;
      w_set <= x_set;
      w_clr <= x_clr;
    end
    if (rst) w_valid <= 1'b0;
  end
  assign w_flags = (flags & ~w_clr) | w_set;
  // The flags before the instruction in X.
  assign flags_now = w_valid ? w_flags : flags;
  logic hi_sign;  // bit 0 of the high result of a double word
  always_ff @(posedge clk) if (w_done) hi_sign <= w_res[35];

  always_comb begin
    rec = w;
    rec.flags = w_flags;
    rec.ac_val = w_res;
    if (w_sign_0) rec.ac_val[35] = 1'b0;
    if (w_sign_hi) rec.ac_val[35] = hi_sign;
    rec.e_val = w_v_other ? w_other : rec.ac_val;
  end
  assign rec_valid = w_done;
  assign wm_en = w_done && w.mem;
  assign wm_a = w.e;
  assign wm_d = rec.e_val;

  // A store to a word that the fetch has read already. If a pass before the
  // last one stores, the instruction continues, and the instructions after it
  // start again when its last pass is here.
  function automatic logic fetched(input uop_t u);
    return u.valid && u.pc == w.e;
  endfunction
  assign w_fetch = f_valid && f_pc == w.e;
  assign w_behind = ir_valid && ir_pc == w.e || fetched(a_u) || fetched(m_u) || fetched(x_u);
  assign w_restart = w_done && w.last && (stale || w.mem && (w_fetch || w_behind));
  always_ff @(posedge clk) begin
    if (w_done) stale <= !w.last && (stale || w.mem && (w_fetch || w_behind));
    if (rst) stale <= 1'b0;
  end

  always_ff @(posedge clk) begin
    if (w_done) begin
      if (w.last) pc <= w.next;
      flags <= w_flags;
    end
    if (stopped && st_we && st_a[4]) begin
      if (st_a[0]) flags <= st_d[35:23];
      else pc <= st_d[17:0];
    end
  end

  // The PC of W is the PC of the instruction in D at a stop.
  always_ff @(posedge clk) if (!rst && d_stop && !(ir_pc == pc)) $error("the PC at a stop");
  // After a pass that writes, no pass of the instruction starts again.
  logic wrote;
  always_ff @(posedge clk) begin
    if (w_done) wrote <= !w.last && (wrote || w.mem || w.ac || w.e_ac);
    if (rst || stopped) wrote <= 1'b0;
    if (!rst && x_u.valid && x_ad.replay && !(w_valid && w.last)
        && (wrote || w_done && (w.mem || w.ac || w.e_ac)))
      $error("a replay after a write: %o %o %o %o", x_u.pc, x_u.word, x_ad.e, w.e);
  end
endmodule
