// The pipelined core (docs/core.md): F D A M X W, in order, with form 1 of
// "Waits and bypasses". No paging, traps or interrupts yet.
//
// - D waits until each AC that the instruction reads is in the AC file. The
//   fetch waits at each instruction that can change the PC.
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
    word_t      a;       // C(AC)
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
  record_t     w;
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
    else if (w_valid) begin
      ac_we = w.ac || w.e_ac;
      if (w.e_ac && !w_second) {ac_wa, ac_wd} = {w.e[3:0], w.e_val};
      else {ac_wa, ac_wd} = {w.ac_n, w.ac_val};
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
  word_t      ir;
  half_t      ir_pc;
  logic       ir_valid;
  ctl_t       d_c;
  logic [3:0] d_ac, d_xr;
  half_t      d_y;
  assign d_ac = ir[26:23];
  assign d_xr = ir[21:18];
  assign d_y  = ir[17:0];
  pdp10_decode decode (
      .op(ir[35:27]),
      .ac(d_ac),
      .c(d_c)
  );

  // An instruction before W will write AC k. In A, an indexed E is not
  // known yet: it can be each AC.
  logic  a_used;  // E has an index register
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
  logic d_can, d_wait, d_go, d_changes;
  assign d_can = d_c.known && !ir[22] && run;
  assign d_wait = d_xr != 0 && busy(d_xr)
      || d_c.rd_ac && busy(d_ac)
      || d_c.rd_e && d_xr == 0 && d_y[17:4] == 0 && busy(d_y[3:0])
      || d_c.serial && behind;
  assign d_go = ir_valid && d_can && !d_wait && a_go && !kill;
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
  assign f_go = f_valid && f_ok && (!ir_valid || d_go) && !kill && !d_changes;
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
    if (f_go) begin
      ir <= f_word;
      ir_pc <= f_pc;
      ir_valid <= 1'b1;
    end else if (d_go || kill || d_stop) ir_valid <= 1'b0;
    if (start) running <= 1'b1;
    else if (d_stop) running <= 1'b0;
    if (d_stop) stop_instr <= run;
    if (rst) begin
      f_valid <= 1'b0;
      ir_valid <= 1'b0;
      running <= 1'b0;
      stop_instr <= 1'b0;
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
      a_u.dst <= d_c.next_ac ? d_ac + 4'd1 : d_ac;
      a_u.pc <= ir_pc;
      a_u.word <= ir;
      a_u.a <= ac_a[d_ac];
      a_used <= d_xr != 0;
      a_xv <= ac_x[d_xr][17:0];
      a_y <= d_y;
    end
    if (rst || kill) a_u.valid <= 1'b0;
  end
  // A store to E that is not in the memory or in the AC file yet: the
  // instruction starts again. The store in W is in the memory for a read
  // that starts now.
  function automatic logic stores(input uop_t u, input addr_t ad, input half_t e);
    return u.valid && u.c.wr_e && !ad.e_ac && ad.e == e;
  endfunction
  always_comb begin
    a_ad.e = a_y + (a_used ? a_xv : 18'd0);
    a_ad.e_ac = a_ad.e[17:4] == 0;
    a_ad.replay = a_u.c.rd_e && (a_ad.e_ac
        ? later(m_u, m_ad, a_ad.e[3:0]) || later(x_u, x_ad, a_ad.e[3:0]) || w_writes(a_ad.e[3:0])
        : stores(m_u, m_ad, a_ad.e) || stores(x_u, x_ad, a_ad.e));
  end
  assign dm_en = a_go && a_u.valid && a_u.c.rd_e && !a_ad.e_ac && !kill;
  assign dm_a  = a_ad.e;

  // ------------------------------------------------------------------- M
  word_t m_b, x_b;
  logic [5:0] x_rot;
  logic [8:0] m_places, x_places;
  // The shift count of 9 bits, -256 to 255 (PRM 2.5).
  assign m_places = m_ad.e[17] ? 9'd256 - {1'b0, m_ad.e[7:0]} : {1'b0, m_ad.e[7:0]};
  always_ff @(posedge clk) begin
    if (a_go) begin
      m_u <= a_u;
      m_ad <= a_ad;
      m_b <= a_u.c.rd_e ? ac_e[a_ad.e[3:0]] : {18'd0, a_ad.e};
    end
    if (rst || kill) m_u.valid <= 1'b0;
  end

  // ------------------------------------------------------------------- X
  half_t x_there;  // the next PC if the condition is true
  always_ff @(posedge clk) begin
    if (x_go) begin
      x_u <= m_u;
      x_u.valid <= m_u.valid && !m_hold;
      x_ad <= m_ad;
      x_b <= m_u.c.rd_e && !m_ad.e_ac ? dm_d : m_b;
      // -256 is 32 modulo 36.
      x_rot <= 6'((m_ad.e[17] ? {1'b0, m_ad.e[7:0]} + 9'd32 : {1'b0, m_ad.e[7:0]}) % 9'd36);
      x_places <= m_places;
      x_pc1 <= m_u.pc + 18'd1;
      x_there <= m_u.c.skip ? m_u.pc + 18'd2 : m_u.c.past_e ? m_ad.e + 18'd1 : m_ad.e;
    end
    if (rst || kill) x_u.valid <= 1'b0;
  end
  word_t  x_res;
  flags_t x_set, x_clr;
  pdp10_alu alu (
      .c(x_u.c),
      .ac_n(x_u.ac),
      .a(x_u.a),
      .b(x_b),
      .e(x_ad.e),
      .pc1(x_pc1),
      .flags(flags),
      .rot(x_rot),
      .places(x_places),
      .res(x_res),
      .take(x_take),
      .fl_set(x_set),
      .fl_clr(x_clr)
  );
  logic x_changes;
  assign x_changes = x_u.c.skip || x_u.c.cond || x_u.c.jump;
  assign x_next = x_changes && x_take ? x_there : x_pc1;
  assign x_restart = x_u.valid && x_go && (x_ad.replay || x_changes) && !w_restart;

  // ------------------------------------------------------------------- W
  logic w_done;
  assign w_done = w_valid && !w_hold;
  always_ff @(posedge clk) begin
    w_second <= w_hold;
    if (x_go) begin
      w_valid <= x_u.valid && !x_ad.replay && !w_restart;
      w.pc <= x_u.pc;
      w.word <= x_u.word;
      w.next <= x_next;
      w.flags <= '0;  // `rec` has the flags
      w.mem <= x_u.c.wr_e && !x_ad.e_ac;
      w.e_ac <= x_u.c.wr_e && x_ad.e_ac;
      w.e <= x_ad.e;
      w.e_val <= x_u.c.ac_to_e ? x_u.a : x_res;
      w.ac <= x_u.c.wr_ac;
      w.ac_n <= x_u.dst;
      w.ac_val <= x_res;
      w_set <= x_set;
      w_clr <= x_clr;
    end
    if (rst) w_valid <= 1'b0;
  end
  assign w_flags = (flags & ~w_clr) | w_set;
  assign wm_en = w_done && w.mem;
  assign wm_a = w.e;
  assign wm_d = w.e_val;
  // A store to a word that the fetch has read already.
  function automatic logic fetched(input uop_t u);
    return u.valid && u.pc == w.e;
  endfunction
  assign w_restart = wm_en && (f_valid && f_pc == w.e || ir_valid && ir_pc == w.e
                               || fetched(a_u) || fetched(m_u) || fetched(x_u));

  always_ff @(posedge clk) begin
    if (w_done) begin
      pc <= w.next;
      flags <= w_flags;
    end
    if (stopped && st_we && st_a[4]) begin
      if (st_a[0]) flags <= st_d[35:23];
      else pc <= st_d[17:0];
    end
  end
  assign rec_valid = w_done;
  always_comb begin
    rec = w;
    rec.flags = w_flags;
  end

  // The PC of W is the PC of the instruction in D at a stop.
  always_ff @(posedge clk) if (!rst && d_stop && !(ir_pc == pc)) $error("the PC at a stop");
endmodule
