// The pipelined core (docs/core.md): F D A M X W, in order, with form 2 of
// "Waits and bypasses". No paging, traps or interrupts yet.
//
// - A result goes from the end of X, or from W, to each instruction after it
//   that reads the AC or the word of memory (docs/core.md, "The bypass"). An
//   AC of an address must be there before A: D waits for it.
// - The fetch goes on with PC+1. A jump to Y of the word changes it in D, and
//   each other jump or skip in X.
// - An instruction can have more than one pass (docs/core.md, "The passes").
//   It stays in D until the last pass leaves.
// - Only W changes the state. If a store changed an instruction after it,
//   that instruction starts again from the fetch.
// - At an instruction that the logic does not have, at `run` 0, and after
//   `limit` instructions, the core stops before the instruction with an empty
//   pipeline. The PS then reads and writes the state through `st_*`.
// - An I/O instruction waits in X until the PS gives its word.
//
// The memory ports: `*_en` starts an access at the clock edge. `*_ok` is 1
// when the word of the last access is on `*_d`; both stay until the next
// access. A read that starts at the same edge as a write of the word gives
// the new word.
//
// The parameters give form 1, for a comparison: without BYPASS, D waits until
// each AC that it knows is in the AC file. Without AHEAD, the fetch waits at
// each instruction that can change the PC.
module pdp10_core
  import pdp10_pkg::*;
#(
    parameter bit BYPASS = 1'b1,
    parameter bit AHEAD  = 1'b1,
    parameter bit TARGETS = 1'b1  // the table of targets; it needs AHEAD
) (
    input logic clk,
    input logic rst,

    input  logic start,       // start at the PC; only while `stopped`
    input  logic run,
    output logic stopped,
    output logic stop_instr,  // the stop is for the instruction at the PC
    // The core stops when `done` is `limit`. `limit` changes only while the core
    // is stopped or waits for the PS, and is not below `done`.
    input  logic [31:0] limit,
    output logic [31:0] done,   // the instructions since the start
    // What the core wrote since the start: each AC block, the executive state.
    output logic [ 8:0] dirty,
    output logic [30:0] pc_word,  // the flags and the PC

    // The state, while `stopped`: ST_* of pdp10_pkg.
    input  logic       st_we,
    input  logic [7:0] st_a,
    input  word_t      st_d,
    output word_t      st_q,

    // The memory bridge (pdp10_mem.sv).
    output logic  im_en,
    output phys_t im_a,
    input  logic  im_hit,
    // While the core is stopped: the PS changed this line, or all of them.
    input  logic  drops,
    input  logic  drops_all,
    input  logic [16:0] drops_a,
    input  word_t im_d,
    output logic  dm_en,
    output phys_t dm_a,
    input  logic  dm_hit,
    input  logic  dm_way,
    input  word_t dm_d,
    output logic  i_req,
    output logic  i_first,
    output phys_t i_a,
    input  logic  i_done,
    input  logic  i_bad,
    input  word_t i_word,
    output logic  d_req,
    output logic  d_store,
    output phys_t d_a,
    input  logic  d_done,
    input  logic  d_bad,
    input  word_t d_word,
    input  logic  d_way,
    input  logic  filling,
    output logic  wm_en,
    output phys_t wm_a,
    output word_t wm_d,
    output logic  wm_hit,
    output logic  wm_way,
    input  logic  wm_ok,
    input  logic [11:0] mem_pages,  // the size of the memory, in pages of 512 words

    // An I/O instruction. The request stays until `io_done`. The PS can write
    // ST_BUS and `limit` before it. `io_bad`: no device answers.
    input  logic        idle,      // the bridge has no work
    output logic        io_req,
    output logic        io_write,
    output logic        io_byte,
    output logic [21:0] io_a,
    output word_t       io_d,
    input  logic        io_done,
    input  logic        io_bad,
    input  word_t       io_word,

    output logic    rec_valid,
    output record_t rec,
    output view_t   view
);
  // What the table of targets said about an instruction. It is only a guess: X
  // compares it with the next PC of each instruction for which the fetch used it.
  typedef struct packed {
    logic       hit;     // the table has the instruction
    logic       jumps;   // the fetch went to `to`, in the page of the instruction
    logic [1:0] n;       // 2 or 3: it jumped the last times
    logic [8:0] to;
    logic       back;    // the fetch went to a return address, `x_back`
  } guess_t;
  // An instruction after D.
  typedef struct packed {
    logic       valid;
    ctl_t       c;
    logic [3:0] ac;
    logic [3:0] dst;     // the AC of the result
    half_t      pc;
    word_t      word;
    logic [3:0] a_n;     // the AC of `a`
    word_t      a;       // C(AC), C(AC+1) or C(X)
    logic       ev;      // of an interrupt or a trap: the next PC is `pc`, not `pc`+1
    logic       trap;    // of a trap
    logic       user;    // the mode of its reference
    logic       prev;    // an AC at E is one of the previous block
    logic       other;   // the reference is not in the context of the program
    logic [10:0] page;   // the physical page of the PC, if it is not in the ACs
    guess_t      guess;
  } uop_t;
  typedef struct packed {
    half_t e;
    phys_t pa;           // the address in the memory
    logic  e_ac;         // the operand at E is an AC
    logic  prev;         // of the previous block
    logic  ok;           // the page table has the page
  } addr_t;

  half_t  pc;
  flags_t flags;
  logic   running;

  uop_t        a_u, m_u, x_u;
  addr_t       a_ad, m_ad, x_ad;
  logic        w_valid;
  record_t     w;         // without the values and the flags
  half_t       w_e;
  word_t       w_ac_val, w_e_val;  // what it writes to the AC and to E
  sys_e        w_sys;
  logic        w_sys_wr, w_serial;
  logic [1:0]  w_sys_n;
  word_t       w_res, w_other;
  word_t       w_b;       // the operand, for the front panel
  logic        w_rd_e;
  logic        w_v_other, w_sign_0, w_sign_hi;
  flags_t      w_set, w_clr, w_flags;
  logic        w_second;  // the second clock of a W that writes two ACs
  logic        w_hit, w_way;

  // The stages move if no stage after them must hold.
  logic w_hold, m_hold, x_go, a_go;
  assign w_hold = w_valid && (w.e_ac && w.ac && !w_second || w.mem && !wm_ok);
  logic m_late;  // the instruction in X has the operand of M in W, not in X
  logic m_miss;  // the page table does not have the page of E
  // A store must know if the cache has its line. The answer is old if there was
  // a fill at the look or after it. No fill starts while a store comes into M.
  logic m_stores, m_old, m_again;
  assign m_stores = m_u.valid && m_u.c.wr_e && !m_ad.e_ac;
  assign m_again = m_stores && !m_miss && m_old;
  assign m_hold = m_u.valid && (m_miss || m_late) || m_stores && m_old;
  // The cache did not have the operand. The hit comes at the end of M, too late
  // to hold the stages, so the instruction waits in X.
  logic x_wait, x_hit, x_way;
  logic x_io;  // it waits for the PS
  assign x_go = !w_hold && !x_wait;
  assign a_go = x_go && !m_hold;

  logic w_restart;
  // X has a skip that skips, and M has the only pass of the next instruction:
  // this pass goes away, and the instructions after it are the right ones.
  logic x_void;

  // Names that a stage before their own part uses. A declaration must come before
  // the first use: if a port connection comes first, Vivado makes another net of
  // the same name, without a driver (fpga/core/build.sh).
  half_t ir_pc;
  logic  d_stack, f_go, unit_ready, near;
  logic  x_gives, w_done, w_quit;
  word_t x_b, x_ptr, m_b_now;
  logic  m_loads, m_gives, x_next_y, x_ptr_next;
  guess_t f_guess, ir_guess;
  logic  w_again, w_there_ok;
  logic  d_return, x_single;
  half_t d_back, a_back, m_back_pc, x_back;
  phys_t w_there_pa;

  // ------------------------------------------------- the executive state
  logic [2:0] block, prev_block, irq_n, ev_n;
  logic split;  // the previous AC block is not the current one
  assign split = prev_block != block;
  logic irq, irq_ps, paging, sweep;
  logic [1:0] moved;
  word_t dbr[4];
  phys_t ept, upt;
  word_t a_sys, st_sys, x_t, x_t_1;
  word_t sys_apr, sys_pi;
  assign view.apr_flags = sys_apr[11:4];
  assign view.pi_requested = sys_pi[24:18];
  assign {view.pi_progress, view.pi_on, view.pi_active} = sys_pi[14:0];
  assign view.block = block;
  assign view.paging = paging;
  pdp10_sys sys (
      .clk(clk),
      .rd(a_u.c.sys),
      .rd_n(a_u.ac[1:0]),
      .q(a_sys),
      .we(w_done && w_sys_wr && !w_quit),
      .wr(w_sys),
      .wr_n(w_sys_n),
      .e(w_e),
      .word(w_res),
      .word_1(x_t),
      .word_0(x_t_1),
      .level(ev_n),
      .st_we((stopped || io_req) && st_we && st_a[7]),
      .st_a(st_a[3:0]),
      .st_d(st_d),
      .st_q(st_sys),
      .block(block),
      .prev_block(prev_block),
      .paging(paging),
      .dbr(dbr),
      .sweep(sweep),
      .moved(moved),
      .ept(ept),
      .upt(upt),
      .apr_word(sys_apr),
      .pi_word(sys_pi),
      .bus(view.bus),
      .irq(irq),
      .irq_ps(irq_ps),
      .irq_n(irq_n)
  );

  // ------------------------------------------------------- the page table
  half_t f_va, r_va;
  phys_t f_page_pa, a_page_pa, r_pa, r_rd_a;
  logic f_page_ok, a_page_ok, r_done, r_fault, r_rd_en, r_wr_en;
  logic m_want, d_want;  // M or D waits for a refill
  logic r_miss, r_hit, r_way;
  word_t r_wr_d;
  assign m_want = m_u.valid && m_miss && !x_u.valid && !w_valid;
  assign r_va = m_want ? m_ad.e : ir_pc;
  pdp10_page page (
      .clk(clk),
      .rst(rst),
      .paging(paging),
      .dbr(dbr),
      .mem_pages(mem_pages),
      .f_va(f_va),
      .f_user(flags[FL_USER]),
      .f_pa(f_page_pa),
      .f_ok(f_page_ok),
      .a_va(a_ad.e),
      .a_user(a_u.user),
      .a_write(a_u.c.wr_e || a_u.c.may_wr),
      .a_pa(a_page_pa),
      .a_ok(a_page_ok),
      .want(m_want || d_want),
      .r_va(r_va),
      .r_user(m_want ? m_u.user : flags[FL_USER]),
      .r_write(m_want && (m_u.c.wr_e || m_u.c.may_wr)),
      .done(r_done),
      .fault(r_fault),
      .r_pa(r_pa),
      .rd_en(r_rd_en),
      .rd_a(r_rd_a),
      .rd_hit(dm_hit),
      .rd_way(dm_way),
      .rd_d(dm_d),
      .miss(r_miss),
      .miss_done(d_done),
      .miss_bad(d_bad),
      .miss_way(d_way),
      .miss_d(d_word),
      .wr_ok(wm_ok && !filling),
      .wr_hit(r_hit),
      .wr_way(r_way),
      .wr_en(r_wr_en),
      .wr_d(r_wr_d),
      .sweep(sweep),
      .sweep_all(stopped && st_we && st_a == {4'b1000, ST_SWEEP}),
      .moved(moved),
      .wrote(w_done && w.mem || drops),
      .wrote_all(drops && drops_all),
      .wrote_a(drops ? drops_a : w.e[19:3]),
      .clear(w_done && w_sys_wr && w_sys == SYS_CLRPT),
      .clear_va(w_e)
  );

  // ------------------------------------------------------------- the ACs
  // The 8 blocks. The current block changes only in W of an instruction after
  // which the fetch starts again.
  (* ram_style = "distributed" *) word_t ac_x[128];
  (* ram_style = "distributed" *) word_t ac_a[128];
  (* ram_style = "distributed" *) word_t ac_e[128];
  (* ram_style = "distributed" *) word_t ac_f[128];
  (* ram_style = "distributed" *) logic [3:0] ac_s[128];  // the low bits, for `returns`
  logic       ac_we, ac_wp;
  logic [2:0] ac_wb;
  logic [3:0] ac_wa;
  word_t      ac_wd;
  always_comb begin
    ac_we = 1'b0;
    {ac_wb, ac_wa} = st_a[6:0];
    ac_wd = st_d;
    ac_wp = w.e_ac && !w_second && w.prev;
    if (stopped) ac_we = st_we && !st_a[7];
    else if (w_valid && !rst) begin
      ac_we = w.ac || w.e_ac;
      ac_wb = ac_wp ? prev_block : block;
      if (w.e_ac && !w_second) {ac_wa, ac_wd} = {w.e[3:0], w_e_val};
      else {ac_wa, ac_wd} = {w.ac_n, w_ac_val};
    end
  end
  always_ff @(posedge clk)
    if (ac_we) begin
      ac_x[{ac_wb, ac_wa}] <= ac_wd;
      ac_s[{ac_wb, ac_wa}] <= ac_wd[3:0];
      ac_a[{ac_wb, ac_wa}] <= ac_wd;
      ac_e[{ac_wb, ac_wa}] <= ac_wd;
      ac_f[{ac_wb, ac_wa}] <= ac_wd;
    end

  // ------------------------------------------------------------------- D
  word_t      ir;       // the instruction, then with the last indirect word
  word_t      ir_word;  // the word at the PC
  logic [10:0] ir_page;
  logic       ir_valid;
  logic       ir_bad;   // no word: the page table does not have the page
  logic       ir_miss;  // no word: the cache did not have it
  logic [1:0] step;     // the number of the pass
  logic       hold;     // D waits for a pass that gives it something
  logic       kept;     // the word of the last load of `ir` is still the operand
  logic       ps_next;  // the instruction gave up in X: the PS does it
  // An interrupt or a trap: D has an XCT with an address in a process table,
  // and then the instruction from there, in place of the one at the PC.
  enum logic [1:0] {
    EV_NONE,
    EV_READ,
    EV_RUN
  } ev;
  logic       ev_trap;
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
      .indirect(ir[22]),
      .kept(kept),
      .user(flags[FL_USER]),
      .io_legal(!flags[FL_USER] || flags[FL_USERIO]),
      .c(d_op)
  );
  logic [12:0] uuo_op;      // the operation and the AC field of an UUO
  half_t distance;          // BLT: the destination minus the source
  half_t src, dst, words;  // BLT: the addresses, and E minus the destination
  logic  above;            // the destination was above E at the start
  logic  fill;             // the source is the word before the destination, in the same context
  logic  nodiv;            // a unit has no result
  always_comb begin
    d_c = d_op;
    if (ir[22]) begin  // a level of an indirect address
      d_c = '0;
      d_c.known = d_op.known;
      d_c.rd_e = 1'b1;
      d_c.ld = LD_EA;
    end else begin
      if (ev == EV_READ) d_c.phys = 1'b1;
      // The next instruction must see the new flags.
      if (ev == EV_RUN) d_c.serial = 1'b1;
      if (ev == EV_RUN && !ev_trap) begin
        d_c.clr_all = 1'b1;
        d_c.sys = SYS_INTERRUPT;
        d_c.sys_wr = 1'b1;
      end
      if (d_op.adr == AD_DST) d_c.last = words == 0 || above;
      if (d_op.result && nodiv) begin
        d_c.last = 1'b1;
        d_c.wr_ac = 1'b0;
        d_c.wr_e = 1'b0;
      end
    end
  end

  // An instruction before W will write AC k. In A, an E with an index
  // register or with a number to add is not known yet: it can be each AC.
  logic  a_used;  // E has an index register or a stack pointer
  logic [1:0] a_plus;
  half_t a_y, a_xv;
  phys_t a_pa;    // the address in a process table
  // An AC of the previous block with the same number only makes the reader wait
  // too long.
  function automatic logic by_e(input uop_t u, input addr_t ad, input logic [3:0] k);
    return u.c.wr_e && ad.e_ac && ad.e[3:0] == k;
  endfunction
  function automatic logic by_result(input uop_t u, input logic [3:0] k);
    return u.c.wr_ac && u.dst == k;
  endfunction
  // The result is not complete at the end of X.
  function automatic logic late(input uop_t u);
    return u.c.sign_0 || u.c.sign_hi;
  endfunction
  // It does so in A or M, or in X without a bypass at its end.
  function automatic logic soon(input logic [3:0] k);
    return a_u.valid && (by_result(a_u, k)
                         || a_u.c.wr_e && (a_used || a_plus != 0 || a_y[17:4] == 0 && a_y[3:0] == k))
        || m_u.valid && (by_result(m_u, k) || by_e(m_u, m_ad, k))
        || x_u.valid && (by_result(x_u, k) && late(x_u) || by_e(x_u, x_ad, k));
  endfunction
  // An instruction that counts an AC up or down gives the address adder its
  // right half before X: from its own `a_xv`, which has the AC if E needs no other
  // one. If a skip before it can remove only this instruction (`x_void`), nothing
  // takes the number.
  logic  a_counts, m_counts;
  logic  m_single;  // the pass in M is the last one and is not a jump
  half_t a_count, m_count;
  assign a_count = a_xv + (a_u.c.down ? '1 : 18'd1);
  logic a_single, a_gives, m_count_ok;
  assign a_single = a_u.c.last && !a_u.c.jump && !a_u.guess.jumps;
  assign a_gives = a_counts && !(m_u.valid && m_u.c.skip && !m_u.guess.jumps && a_single);
  assign m_count_ok = m_counts && !x_single;
  // A store in A whose E needs the adder can go to each AC, but nearly always goes to
  // the memory. So the next instruction does not wait. If the AC of its address
  // changes, it starts again after the store (`m_redo`). That is also right for a
  // later pass: it is `free`, or it comes when the E of the store is known.
  logic  a_takes, m_redo, x_redo, w_redo;
  logic [3:0] a_xn;
  assign m_redo = m_u.valid && m_u.c.wr_e && m_ad.e_ac && a_u.valid && a_takes && a_xn == m_ad.e[3:0];
  // The address adder in A cannot have AC k at the next clock.
  function automatic logic unknown(input logic [3:0] k);
    return a_u.valid && a_u.c.wr_e && !a_used && a_plus == 0 && a_y[17:4] == 0 && a_y[3:0] == k
        || m_u.valid && by_e(m_u, m_ad, k)
        || x_u.valid && by_e(x_u, x_ad, k)
        || (a_u.valid && by_result(a_u, k) ? !a_gives : m_u.valid && by_result(m_u, k) && !m_count_ok);
  endfunction
  // It is not in the AC file at the next clock.
  function automatic logic busy(input logic [3:0] k);
    return soon(k) || x_u.valid && by_result(x_u, k);
  endfunction
  // The words of the process tables (the form of ITS).
  phys_t d_pa;
  always_comb begin
    if (ev == EV_READ && ev_trap) d_pa = (flags[FL_USER] ? upt : ept) + 20'o420 + 20'({flags[FL_TRAP2], flags[FL_TRAP1]});
    else if (ev == EV_READ) d_pa = ept + 20'o40 + 20'({ev_n, 1'b0});
    else if (step != 2'd3) d_pa = upt + 20'o424 + 20'(step);
    else d_pa = upt + 20'o430 + 20'({flags[FL_USER], 1'b0, (flags & TRAPS) != 0});
  end
  logic behind;  // an instruction is after D
  assign behind = a_u.valid || m_u.valid || x_u.valid || w_valid;
  // After the first pass, the instruction ends in the logic: a stop would
  // divide it.
  logic d_can, d_wait, d_strict, d_go, d_ends, d_stops, d_turn;
  // The context of each reference: that of the program, or for an instruction
  // of XCTR the previous one if its bit is 1 (the AC field of XCTR: 10 the
  // address, 4 its operand, 2 the address of a byte pointer, 1 the byte, the
  // stack and the source of a BLT). An AC of an operand is always one of the
  // current block. All older instructions are complete when XCTR gives its
  // instruction. So a word from the previous block can only come from the AC
  // file, or from W.
  logic [3:0] pxct;
  logic pointer;  // the address is that of a byte pointer, if `pxct` is not 0
  logic d_ap, d_xp, d_other;
  assign d_ap = pointer ? pxct[1] : pxct[3];
  assign d_xp = d_ap && split;
  always_comb begin
    if (d_c.ld == LD_EA) d_other = d_ap;
    else if (d_c.second || d_stack) d_other = pxct[0];
    else d_other = pxct[2] || d_c.umove;
  end
  // Near the limit, an instruction or an event starts only if all instructions
  // before it are complete and `done` has them.
  logic near_end, at_end, begun, still, d_slow, d_run;
  logic [1:0] empty;
  always_ff @(posedge clk) begin
    if (start || rst) done <= '0;
    else if (w_done && w.last) done <= done + 32'd1;
    near_end <= limit - done < 32'd8;
    at_end <= limit == done;
    empty <= start || behind ? '0 : {empty[0], 1'b1};
    // A pass of the instruction in D, or of its event, has left D.
    if (w_restart || start || f_go) begun <= 1'b0;
    else if (d_go) begun <= 1'b1;
  end
  assign still = empty == '1 && !behind;
  assign d_slow = near_end && !begun && !still;
  // A refill or a miss for D goes on to its end: the request to stop waits.
  logic run_q;
  always_ff @(posedge clk) run_q <= run || run_q && (d_want || i_req);
  assign d_run = run_q && !(at_end && !begun);
  logic d_irq;  // an interrupt takes the place of the instruction
  logic d_trap; // a trap does
  logic turned;  // the fetch is at the target of the jump in D
  logic d_index;
  logic [3:0] d_xn, d_an;  // the ACs of the address and of the operand
  logic d_np;              // the first is one of the previous block
  assign d_index = (d_c.adr == AD_E || d_c.adr == AD_E1 || d_c.adr == AD_E2) && d_xr != 0;
  assign d_stack = d_c.adr == AD_SP || d_c.adr == AD_SP1;
  assign d_xn = d_index ? d_xr : d_ac;
  assign d_np = d_index && d_xp;
  assign d_an = d_c.rd_x ? d_xr : d_c.rd_next ? d_next : d_ac;
  assign d_irq = irq && ev == EV_NONE && step == 0;
  assign d_trap = paging && (flags & TRAPS) != 0 && ev == EV_NONE && step == 0;
  assign d_can = d_c.known && (d_run || step != 0) && !d_irq && !d_trap && !ir_bad && !ir_miss && !ps_next;
  // The refill for the fetch. Then the fetch starts again.
  logic d_need;
  assign d_need = ir_valid && d_run && !d_slow && !d_irq && !d_trap && !ps_next;
  assign d_want = d_need && ir_bad && !behind;
  // The word of the instruction after a miss.
  assign i_req = d_need && ir_miss;
  assign i_first = !behind;
  assign i_a = {ir_page, ir_pc[8:0]};
  // Later passes with `free` read the ACs again, and must not see what the
  // first pass wrote: the first pass waits for the AC file.
  assign d_strict = !BYPASS || d_c.both;
  // The compares do not wait for the decoder.
  logic unknown_x, unknown_ac, busy_x, busy_ac, busy_next;
  assign unknown_x = unknown(d_xr);
  assign unknown_ac = unknown(d_ac);
  assign busy_x = busy(d_xr);
  assign busy_ac = busy(d_ac);
  assign busy_next = busy(d_next);
  assign d_wait = d_slow || d_c.alone && behind || !d_c.free
      && (d_index && (unknown_x || d_strict && busy_x) || d_stack && (unknown_ac || d_strict && busy_ac)
          || d_strict && (d_c.rd_ac && (d_c.rd_x ? busy_x : d_c.rd_next ? busy_next : busy_ac)
                          || d_c.both && (busy_ac || busy_next)));
  // `w_restart` is late. So the signals of D and F do not have it, and only the
  // `valid` bits and the address of the fetch do.
  assign d_go = ir_valid && !hold && d_can && !d_wait && a_go;
  assign d_ends = d_go && d_c.last;
  // A jump to Y of the word changes the fetch at once. At another jump, the
  // fetch waits for X.
  assign d_turn = AHEAD && ir_valid && !hold && d_can && (d_c.direct || d_return) && !turned && !ir_guess.jumps;
  assign d_stops = d_go && (AHEAD ? d_c.jump && !d_c.direct && !d_return && !ir_guess.jumps : d_c.skip || d_c.cond || d_c.jump);

  // ------------------------------------------------------------------- F
  logic  f_valid, f_ac, f_ok, d_stop, d_take;
  half_t f_pc;
  phys_t f_pa;
  logic  f_known;  // `f_pa` is the address of the PC, and the memory reads it
  logic  f_look;   // the page table gives the address now
  logic  f_bad;    // it did not have the page
  word_t f_word;
  logic  x_take, x_changes, x_may_jump, x_wrong_if;
  half_t x_next, x_pc1;
  assign f_ac = f_pc[17:4] == 0;
  assign f_look = f_valid && !f_known && !f_ac && !f_bad;
  assign f_va = f_look ? f_pc : d_y;
  assign f_ok = f_ac || f_bad || f_known;
  // The memory read the word at the clock of a store to it: the word is old.
  logic  last_valid;
  phys_t last_e;
  word_t last_d;
  logic f_last, f_old;
  assign f_last = last_valid && last_e == f_pa;
  always_ff @(posedge clk) begin
    last_valid <= wm_en;
    last_e <= wm_a;
    last_d <= wm_d;
    f_old <= !im_en && (f_old || f_last);
  end
  word_t f_acv;
  assign f_acv = ac_f[stopped ? st_a[6:0] : {block, f_pc[3:0]}];
  assign f_word = f_ac ? f_acv : im_d;
  assign f_go = f_valid && f_ok && (!ir_valid || d_ends) && !d_stops && !d_turn;
  // The interrupt or the trap starts, or the core stops before the
  // instruction.
  assign d_take = ir_valid && !hold && (d_irq ? !irq_ps : d_trap);
  assign d_stop = ir_valid && !d_can && !behind && !d_slow && !d_take && !d_want && !i_req;

  // The next address of the fetch, with its physical address if it is known:
  // the next word of the page, a target that A or D found in the page table.
  // Else the fetch finds it in the next clock.
  logic [8:0] f_low;  // of the next address in the page
  assign f_low = f_guess.jumps ? f_guess.to : f_pa[8:0] + 9'd1;
  logic  f_new, f_next_known, f_again;
  half_t f_next;
  phys_t f_next_pa;
  assign f_again = start || r_done && d_want;
  always_comb begin
    f_new = f_again || w_restart || f_go || d_turn;
    f_next_known = 1'b0;
    f_next_pa = f_page_pa;
    if (w_restart) begin
      f_next = w.next;
      f_next_pa = w_there_pa;
      f_next_known = w_again && w_there_ok;
    end else if (f_again) f_next = pc;
    else if (d_turn) begin
      f_next = d_return ? d_back : d_y;
      f_next_pa = f_page_pa;
      f_next_known = !f_look && f_page_ok && !d_return;
    end else begin
      f_next = f_guess.jumps ? {f_pc[17:9], f_guess.to} : f_pc + 18'd1;
      f_next_pa = {f_pa[19:9], f_low};
      f_next_known = f_known && f_pc[8:0] != '1;
    end
  end
  // The memory can also read at an address that is not the right one; nothing
  // uses the word. So only registers select the address after a wrong fetch.
  assign im_en = f_again || w_restart || f_go || d_turn || f_look;
  assign im_a = w_again ? w_there_pa : d_turn || f_look ? f_page_pa : {f_pa[19:9], f_low};

  always_ff @(posedge clk) begin
    if (f_new) {f_pc, f_pa, f_known} <= {f_next, f_next_pa, f_next_known};
    else if (f_look) {f_pa, f_known, f_bad} <= {f_page_pa, f_page_ok, !f_page_ok};
    if (f_new) f_bad <= 1'b0;
    if (f_new) f_valid <= 1'b1;
    else if (d_stops || d_stop) f_valid <= 1'b0;
    turned <= (d_turn || turned) && !d_ends && !d_stop && !w_restart && !rst;
    if (x_gives) begin
      unique case (x_u.c.ld)
        LD_EA: ir[22:0] <= x_b[22:0];
        LD_XCT: ir <= x_b;
        LD_PTR: {pointer, ir[22:0]} <= {1'b1, x_ptr[22:0]};
        default: ;
      endcase
      if (x_u.c.xctr) pxct <= x_u.ac;
      if (x_u.c.ld == LD_XCT) pointer <= 1'b0;
      kept <= 1'b1;
    end
    // The word is there at the end of M. If the cache did not have it, D still
    // waits, and X gives it again.
    if (m_loads) begin
      ir[22:0] <= m_b_now[22:0];
      if (m_u.c.ld == LD_XCT) ir[35:23] <= m_b_now[35:23];
      pointer <= m_u.c.ld == LD_PTR || m_u.c.ld == LD_EA && pointer;
      kept <= 1'b1;
    end
    if (f_go) begin
      ir <= f_word;
      ir_word <= f_word;
      ir_pc <= f_pc;
      ir_page <= f_pa[19:9];
      ir_bad <= f_bad;
      ir_guess <= f_guess;
      ir_miss <= !f_ac && !f_bad && (!im_hit || f_last || f_old);
      ir_valid <= 1'b1;
      {kept, pxct} <= '0;
    end else if (d_ends || d_stop) ir_valid <= 1'b0;
    if (d_go) begin
      hold <= d_c.ld != LD_NONE;
      if (d_c.last || d_c.ld == LD_XCT) step <= '0;
      else if (d_c.adr == AD_DST) step <= fill ? 2'd3 : 2'd2;
      else if (d_c.ld != LD_EA) step <= step + 2'd1;
    end else if (x_gives && x_u.c.ld != LD_LONG || unit_ready || m_gives) hold <= 1'b0;
    if (d_take) begin
      {ev, ev_trap, ev_n} <= {EV_READ, !d_irq, irq_n};
      ir <= {9'o256, 27'd0};
      {ir_bad, ir_miss, pxct} <= '0;
    end else if (x_gives && x_u.ev && x_u.c.ld == LD_XCT && ev == EV_READ) begin
      // An interrupt with another instruction than JSR is for the PS.
      ev <= EV_RUN;
      ps_next <= !ev_trap && x_b[35:27] != 9'o264;
    end
    if (i_done && i_req) begin
      ir <= i_word;
      ir_word <= i_word;
      ir_miss <= 1'b0;
      ps_next <= i_bad;
    end
    if (r_done && d_want) ir_valid <= 1'b0;
    if (r_fault && d_want) ps_next <= 1'b1;
    if (d_go) uuo_op <= ir[35:23];
    if (w_restart) begin
      ir_valid <= 1'b0;
      hold <= 1'b0;
      step <= '0;
      ps_next <= w_done && w_quit;
    end
    if (w_restart || d_stop) ev <= EV_NONE;
    if (d_stop) ps_next <= 1'b0;
    if (start) running <= 1'b1;
    else if (d_stop) running <= 1'b0;
    if (d_stop) stop_instr <= d_run || ps_next;
    if (rst) begin
      f_valid <= 1'b0;
      ir_valid <= 1'b0;
      running <= 1'b0;
      stop_instr <= 1'b0;
      hold <= 1'b0;
      step <= '0;
      ev <= EV_NONE;
      ps_next <= 1'b0;
    end
  end
  assign stopped = !running;
  assign pc_word = {flags, pc};
  always_comb begin
    if (!st_a[7]) st_q = f_acv;
    else if (st_a[3:0] == ST_PC) st_q = {18'd0, pc};
    else if (st_a[3:0] == ST_FLAGS) st_q = {flags, 23'd0};
    else st_q = st_sys;
  end

  // ------------------------------------------------------------ the bypass
  // The AC file gets a word at this clock: an instruction in A or M that read
  // the AC before takes it too.
  function automatic word_t newest(input logic p, input logic [3:0] k, input word_t old);
    return ac_we && ac_wp == p && ac_wa == k ? ac_wd : old;
  endfunction
  word_t x_res;

  // The return address of POPJ, from the last PUSHJ or AOS that stored to a stack
  // address with these low bits. As the table of targets, it is only a guess.
  (* ram_style = "distributed" *) half_t returns[16];
  initial for (int k = 0; k < 16; k++) returns[k] = '0;
  half_t back;
  assign d_return = TARGETS && AHEAD && d_c.to_b && d_c.adr == AD_SP;
  // The AC of the word, not of the decoder: this is a long path to the fetch.
  assign d_back = turned ? back : returns[ac_s[{block, ir[26:23]}]];
  always_ff @(posedge clk) begin
    back <= d_back;
    if (w_done && w.mem && (w.word[35:27] == 9'o260 || w.word[35:27] == 9'o350)) returns[w_e[3:0]] <= w_e_val[17:0];
  end

  // ------------------------------------------------------------------- A
  word_t a_now;
  assign a_now = a_u.c.free ? a_u.a : newest(1'b0, a_u.a_n, a_u.a);
  always_ff @(posedge clk) begin
    a_u.a <= a_now;
    if (a_go) begin
      a_u.valid <= d_go;
      a_u.c <= d_c;
      a_u.ac <= d_ac;
      a_u.dst <= d_c.next_ac ? d_next : d_ac;
      a_u.pc <= ir_pc;
      a_u.word <= ir_word;
      a_u.ev <= ev != EV_NONE;
      a_u.trap <= ev != EV_NONE && ev_trap;
      // The instruction of an interrupt runs in executive mode.
      a_u.user <= d_other ? flags[FL_USERIO] : flags[FL_USER] && (ev == EV_NONE || ev_trap);
      a_u.prev <= d_other && split;
      a_u.other <= d_other;
      a_u.page <= ir_page;
      a_u.guess <= ir_guess;
      a_u.guess.back <= d_return && !ir_guess.jumps;
      a_back <= d_back;
      a_u.a_n <= d_an;
      a_u.a <= newest(d_c.rd_x && d_xp, d_an, ac_a[{d_c.rd_x && d_xp ? prev_block : block, d_an}]);
      a_used <= d_index || d_stack;
      // `ir` has the byte pointer of M, and X finds now that it goes to the next word.
      a_plus <= {d_c.adr == AD_E2, d_c.adr == AD_E1 || d_c.adr == AD_SP1 || x_next_y};
      a_pa <= d_pa;
      a_counts <= BYPASS && d_c.count && !d_index && !unknown_ac;
      a_takes <= d_index || d_stack || d_c.count;
      a_xn <= d_xn;
      m_counts <= a_counts;
      m_count <= a_count;
      // A later pass keeps the number of the first one. The AC file can have an older
      // one, or what the instruction wrote.
      if (!d_c.free) begin
        if (a_u.valid && by_result(a_u, d_xn)) a_xv <= a_count;
        else if (m_u.valid && by_result(m_u, d_xn)) a_xv <= m_count;
        else if (x_u.valid && by_result(x_u, d_xn)) a_xv <= x_res[17:0];
        else a_xv <= 18'(newest(d_np, d_xn, ac_x[{d_np ? prev_block : block, d_xn}]));
      end
      unique case (d_c.adr)
        AD_SP, AD_SP1: a_y <= '0;
        AD_SRC: a_y <= src;
        AD_DST: a_y <= dst;
        AD_40: a_y <= 18'o40;
        AD_41: a_y <= 18'o41;
        default: a_y <= d_y;
      endcase
    end
    if (rst || w_restart) a_u.valid <= 1'b0;
  end
  // E for a jump that another pass makes.
  half_t held_e, m_held_e;
  phys_t held_pa, m_held_pa;
  logic  held_ok, m_held_ok;
  always_ff @(posedge clk) begin
    if (a_go && a_u.valid && a_u.c.hold_e) {held_e, held_pa, held_ok} <= {a_ad.e, a_ad.pa, a_ad.ok};
    else if (d_go && d_c.to_held && step == 0) held_e <= d_y;
    // The next instruction can be one clock after the last pass.
    if (a_go) {m_held_e, m_held_pa, m_held_ok} <= {held_e, held_pa, held_ok};
  end
  always_comb begin
    a_ad.e = a_y + (a_used ? a_xv : 18'd0) + 18'(a_plus);
    a_ad.e_ac = a_ad.e[17:4] == 0 && !a_u.c.phys;
    a_ad.pa = a_u.c.phys ? a_pa : a_page_pa;
    a_ad.prev = a_u.prev;
    // The fetch at E is in the context of the program.
    a_ad.ok = a_page_ok && !a_u.other;
  end
  // The refill reads while A waits for M. At its end, M reads its operand.
  assign dm_en = a_go && a_u.valid && (a_u.c.rd_e || a_u.c.wr_e) && !a_ad.e_ac || r_rd_en || r_done || m_again;
  assign dm_a  = r_rd_en ? r_rd_a : r_done ? r_pa : m_again ? m_ad.pa : a_ad.pa;

  // ------------------------------------------------------------------- M
  // The instruction in M needs what the one in X, before it, writes:
  // its result, at the end of X, or its word for E, in W (`m_late`).
  logic m_from_a, m_from_b;
  logic a_after, m_store;
  word_t m_b, m_a_now;
  logic m_have;  // `m_b` has the word of a store, which the read did not see
  assign a_after = m_u.valid && a_u.valid;
  assign m_a_now = m_u.c.free ? m_u.a : newest(1'b0, m_u.a_n, m_u.a);
  // A store in W to the word that M read. Before a refill, `m_ad.pa` is not the
  // address, and M reads after all stores.
  logic m_last;  // the same for the store before, at the clock of the read
  assign m_store = w_valid && w.mem && m_u.c.rd_e && !m_miss && w.e == m_ad.pa;
  assign m_last  = last_valid && m_u.c.rd_e && !m_miss && last_e == m_ad.pa;
  always_comb begin
    if (!m_u.c.rd_e) m_b_now = m_b;
    else if (m_ad.e_ac) m_b_now = newest(m_ad.prev, m_ad.e[3:0], m_b);
    else m_b_now = m_store ? w_e_val : m_have ? m_b : m_last ? last_d : dm_d;
  end
  always_ff @(posedge clk) begin
    m_u.a <= m_a_now;
    if (m_ad.e_ac || m_store || m_last) m_b <= m_b_now;
    if (m_store || m_last) m_have <= 1'b1;
    m_old <= filling;  // M looks again in each clock until the end of the fill
    if (x_go) {m_late, m_from_a, m_from_b} <= '0;
    if (a_go) begin
      m_u <= a_u;
      m_u.a <= a_now;
      m_ad <= a_ad;
      m_back_pc <= a_back;
      m_single <= a_single;
      m_miss <= (a_u.c.rd_e || a_u.c.wr_e || a_u.c.may_wr) && !a_ad.e_ac && !a_u.c.phys && !a_page_ok;
      m_b <= a_u.c.rd_e ? newest(a_ad.prev, a_ad.e[3:0], ac_e[{a_ad.prev ? prev_block : block, a_ad.e[3:0]}])
          : a_u.c.sys != SYS_NONE ? a_sys : {18'd0, a_ad.e};
      m_have <= 1'b0;
      m_from_a <= a_after && !a_u.c.free && by_result(m_u, a_u.a_n);
      m_from_b <= a_after && a_u.c.rd_e && a_ad.e_ac && !a_ad.prev && by_result(m_u, a_ad.e[3:0]);
      m_late <= a_after && (a_u.c.rd_e && m_u.c.wr_e && near
                            || a_u.c.rd_e && a_ad.e_ac && by_result(m_u, a_ad.e[3:0]) && late(m_u)
                            || a_u.c.rd_ac && !a_u.c.free && (by_e(m_u, m_ad, a_u.a_n) || by_result(m_u, a_u.a_n) && late(m_u)));
    end
    if (r_done && m_want) begin
      m_miss <= 1'b0;
      m_ad.pa <= r_pa;
      m_ad.ok <= !m_u.other;
    end
    // A page fail: the pass only gives up. A BLT continues at the word that
    // failed: its AC gets the two addresses.
    if (r_fault && m_want) begin
      m_miss <= 1'b0;
      m_u.c <= '0;
      m_u.c.quit <= 1'b1;
      m_u.c.wr_ac <= m_u.c.block;
      m_b <= m_u.c.adr == AD_SRC ? {m_ad.e, m_ad.e + distance} : {m_ad.e - distance, m_ad.e};
    end
    if (rst || w_restart || x_void && !a_go) m_u.valid <= 1'b0;
  end
  // The older store can be to the same word. The page is not known yet.
  assign near = a_ad.e_ac == m_ad.e_ac && a_ad.pa[8:0] == m_ad.pa[8:0];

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
  // The address in the memory of the PC after a wrong fetch, if `x_there_ok`.
  phys_t x_there_pa;
  logic  x_there_ok, x_right, x_far;
  half_t m_skip, m_past;
  assign m_skip = m_u.pc + (m_u.ev ? 18'd1 : 18'd2);
  assign m_past = m_ad.e + 18'd1;
  // The next PC of a jump. With a guess, the fetch is there already if the guess
  // has the right target. Then it only starts again if there is no jump, at PC+1.
  half_t m_there;
  logic  m_right, m_back;
  assign m_there = m_u.c.to_held ? m_held_e : m_u.c.skip ? m_skip : m_u.c.past_e ? m_past : m_ad.e;
  assign m_right = m_there == {m_u.pc[17:9], m_u.guess.to} && (m_u.c.skip || m_u.c.cond || m_u.c.jump) && !m_u.c.to_b;
  assign m_back = m_u.guess.jumps && (m_right || !(m_u.c.skip || m_u.c.cond || m_u.c.jump));
  word_t unit_hi, unit_lo;
  logic  x_carry, x_common;
  logic  m_missed;
  assign m_missed = m_u.c.rd_e && !m_ad.e_ac && m_u.c.b == B_E && !(dm_hit || m_store || m_have || m_last);
  // X would only pass the word on: D can have it now. An older result for the
  // AC at E, XCTR, and the words of a process table go through X.
  assign m_loads = m_u.valid && (m_u.c.ld == LD_EA || m_u.c.ld == LD_XCT || m_u.c.ld == LD_PTR)
      && !m_u.c.phys && !m_u.c.xctr && !m_from_b;
  assign m_gives = m_loads && !m_hold && x_go && !m_missed;
  assign x_next_y = x_u.valid && x_u.c.ld == LD_PTR && x_ptr_next;
  always_ff @(posedge clk) begin
    if (x_go) begin
      x_u <= m_u;
      x_redo <= m_redo;
      // X is empty if a skip removed the instruction with the result.
      x_u.a <= m_from_a && x_u.valid ? x_res : m_a_now;
      x_u.valid <= m_u.valid && !m_hold && !x_void;
      x_ad <= m_ad;
      x_hit <= dm_hit;
      x_way <= dm_way;
      x_wait <= m_u.valid && !m_hold && !x_void && (m_missed || m_u.c.io);
      x_io <= m_u.c.io && !m_missed;
      // An interrupt saves the PC of the instruction that waits, and this
      // instruction is the next one after a trap.
      x_pc1 <= m_u.pc + 18'(!m_u.ev);
      x_there <= m_there;
      x_right <= m_right;
      x_back <= m_back_pc;
      if (m_back) begin
        x_there_pa <= {m_u.page, m_u.pc[8:0] + 9'd1};
        x_there_ok <= m_u.pc[17:4] != 0 && m_u.pc[8:0] != '1;
      end else begin
        x_there_pa <= m_u.c.to_held ? m_held_pa : m_u.c.skip ? {m_u.page, m_skip[8:0]} : {m_ad.pa[19:9], m_u.c.past_e ? m_past[8:0] : m_ad.e[8:0]};
        x_there_ok <= m_u.c.to_held ? m_held_ok : m_u.c.skip ? m_u.pc[17:4] != 0 && m_u.pc[8:1] != '1 : m_ad.ok && !(m_u.c.past_e && m_ad.e[8:0] == '1);
      end
      x_places <= places;
      x_rot <= m_u.c.sub == SH_LDB || m_u.c.sub == SH_DPB ? byte_rot : turn;
      x_mask_s <= mask_s;
      x_mask_o <= mask_o;
      x_common <= (m_b[17:0] & (m_u.c.sys == SYS_APR ? 18'o7770 : '1) & m_ad.e) != 0;
      if (m_u.valid && !m_hold) begin
        unique case (m_u.c.b)
          B_KEEP: ;
          B_T: x_b <= x_t;
          B_HI: x_b <= unit_hi;
          B_LO: x_b <= unit_lo;
          B_BLT: x_b <= {src + words + 18'd1, dst + words + 18'd1};
          default: x_b <= m_from_b && x_u.valid ? x_res : m_b_now;
        endcase
      end
    end
    if (io_req && io_done) begin
      x_wait <= 1'b0;
      x_b <= io_word;
      if (io_bad) begin
        x_u.c <= '0;
        x_u.c.quit <= 1'b1;
      end
    end
    if (x_wait && !x_io && d_done) begin
      if (x_u.c.io && !d_bad) x_io <= 1'b1;
      else x_wait <= 1'b0;
      x_b <= d_word;
      if (x_u.c.wr_e) {x_hit, x_way} <= {1'b1, d_way};
      if (d_bad) begin
        // As a page fail in M.
        x_u.c <= '0;
        x_u.c.quit <= 1'b1;
        x_u.c.wr_ac <= x_u.c.block;
        x_b <= {x_ad.e, x_ad.e + distance};
      end
    end
    if (rst || w_restart) {x_u.valid, x_wait} <= '0;
  end
  word_t  x_later, x_other;
  flags_t x_set, x_clr, unit_set, flags_now;
  logic   x_cry1;
  pdp10_alu alu (
      .c(x_u.c),
      .ac_n(x_u.ac),
      .a(x_u.a),
      .b(x_b),
      .e(x_ad.e),
      .common(x_common),
      .uuo({uuo_op, 5'd0, x_u.c.to_held ? held_e : x_ad.e}),
      .pc1(x_pc1),
      // The instruction of a trap finds the trap flags clear.
      .flags(x_u.trap ? flags_now & ~TRAPS : flags_now),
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
      .ptr_next(x_ptr_next),
      .cry1(x_cry1),
      .take(x_take),
      .fl_set(x_set),
      .fl_clr(x_clr)
  );
  logic x_ends;
  half_t x_target;
  assign x_changes = x_u.c.skip || x_u.c.cond || x_u.c.jump;
  assign x_target = x_u.c.to_b ? x_b[17:0] : x_there;
  assign x_next = x_changes && x_take ? x_target : x_pc1;
  // The fetch went another way: it starts again from W.
  assign x_may_jump = x_u.valid && (x_changes && !(AHEAD && x_u.c.direct) || x_u.guess.jumps && x_u.c.last);
  assign x_single = AHEAD && x_u.c.skip && m_u.valid && m_single && !x_u.guess.jumps;
  assign x_wrong_if = x_u.guess.back ? x_b[17:0] != x_back : x_u.guess.jumps ? !x_right : !x_single;  // the fetch is wrong if it jumps
  logic x_wrong;
  assign x_wrong = x_may_jump && (!AHEAD || (x_take ? x_wrong_if : x_u.guess.jumps));
  assign x_void = x_single && x_ends && x_take;
  // The guess had another target: the address is not known before the condition.
  assign x_far = x_u.guess.jumps && x_changes && !x_right;
  assign x_ends = x_u.valid && x_go && !w_restart;

  // The instruction gives up: it changed nothing, and it has a form that is
  // for the PS (docs/core.md, "The stop for the PS"). W starts it again, and
  // D stops before it.
  // - WRAPR that interrupts the 8080.
  // - WRPI with a bit that must be 0.
  // - JRSTF and JEN with the one-proceed bit.
  // - A trap whose instruction has more than one pass: a flag that it sets
  //   would need more logic. That of ITS is a CAI.
  // - A process table that is not in the memory.
  // - A page fail (`quit`).
  logic x_rare;
  always_comb begin
    x_rare = x_u.c.quit || x_u.c.phys && {1'b0, x_ad.pa[19:9]} >= mem_pages
        || x_u.trap && !x_u.c.last && !x_u.c.phys;
    if (x_u.c.sys_wr && x_u.c.sys == SYS_APR) x_rare = x_ad.e[12] && x_ad.e[10];
    if (x_u.c.sys_wr && x_u.c.sys == SYS_PI) x_rare = x_ad.e[17:14] != 0;
    if (x_u.c.fn == FN_FLAGS && x_u.c.sub == LF_A) x_rare = x_u.a[18+FL_ONEPROC];
    if (x_u.c.fn == FN_FLAGS && x_u.c.sub == LF_B) x_rare = x_b[18+FL_ONEPROC];
  end
  assign x_gives = x_ends && x_u.c.ld != LD_NONE && !x_rare;

  // One of them waits for the memory.
  assign d_req   = x_wait && !x_io || r_miss;
  assign d_store = x_wait && x_u.c.wr_e;
  assign d_a     = x_wait ? x_ad.pa : r_rd_a;

  // The I/O instruction is alone. The bridge has no work, so the PS can read the
  // memory.
  assign io_req   = x_wait && x_io && idle;
  assign io_write = !x_u.c.wr_ac;
  assign io_byte  = x_u.c.io_byte;
  assign io_a     = x_u.c.rd_e ? x_b[21:0] : {2'd0, !x_u.c.when_[0], 1'b1, x_b[17:0]};
  assign io_d     = x_u.a;

  // What a later pass of the instruction uses.
  always_ff @(posedge clk) begin
    if (x_ends) begin
      x_carry <= x_cry1;
      if (x_u.c.to_t) {x_t_1, x_t} <= {x_t, x_later};
    end
    if (x_gives && x_u.c.ld == LD_BLOCK) begin
      {src, dst} <= x_u.a;
      words <= x_ad.e - x_u.a[17:0];
      above <= x_u.a[17:0] > x_ad.e;
      distance <= x_u.a[17:0] - x_u.a[35:18];
      fill <= x_u.a[35:18] + 18'd1 == x_u.a[17:0] && pxct[2] == pxct[0];
    end else if (d_go && d_c.adr == AD_DST) begin
      src <= src + 18'd1;
      dst <= dst + 18'd1;
      words <= words - 18'd1;
    end
  end

  // The units beside the pipeline. One of them works at a time.
  logic long_ready, float_ready, floats, long_none, float_none;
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

  // ------------------------------------------------- the table of targets
  // 1024 instructions that changed the PC, with a target in their own page. The
  // memory of the fetch and the table have the same address. The address is that in
  // the memory, so the table does not depend on the page table or on the mode.
  typedef struct packed {
    logic [1:0] n;
    logic [9:0] tag;
    logic [8:0] to;
  } target_t;
  if (TARGETS && AHEAD) begin : g_targets
    target_t q, t_d, unused;
    logic t_we, x_same, jumped;
    logic [9:0] t_a;
    pdp10_ram #(.BITS(10), .WIDTH(21)) targets (
        .clk(clk), .a_en(im_en), .a(im_a[9:0]), .a_q(q),
        .b_en(t_we), .b_we(t_we), .b(t_a), .b_d(t_d), .b_q(unused));
    always_comb begin
      f_guess.hit = !f_ac && q.tag == f_pa[19:10];
      f_guess.jumps = f_guess.hit && q.n[1];
      f_guess.n = q.n;
      f_guess.to = q.to;
      f_guess.back = 1'b0;
    end
    assign jumped = x_changes && x_take;
    always_ff @(posedge clk) begin
      if (x_go) x_same <= m_there[17:9] == m_u.pc[17:9] && !m_u.c.to_b;
      t_we <= x_ends && x_u.c.last && !x_u.ev && x_u.pc[17:4] != 0 && (jumped && x_same || x_u.guess.hit);
      t_a <= {x_u.page[0], x_u.pc[8:0]};
      t_d.tag <= x_u.page[10:1];
      t_d.to <= jumped && x_same ? x_there[8:0] : x_u.guess.to;
      if (!jumped) t_d.n <= x_u.guess.n == 0 ? 2'd0 : x_u.guess.n - 2'd1;
      else if (!x_same) t_d.n <= 2'd0;
      else t_d.n <= x_u.guess.hit && x_u.guess.n[1] && x_there[8:0] == x_u.guess.to ? 2'd3 : 2'd2;
    end
  end else begin : g_no_targets
    assign f_guess = '0;
  end

  // ------------------------------------------------------------------- W
  logic w_fetch;
  logic stale;  // a pass before the last one changed a word of the fetch
  assign w_done = w_valid && !w_hold && !rst;
  always_ff @(posedge clk) begin
    w_second <= w_hold;
    if (!w_hold) begin
      w_valid <= x_ends;
      w <= '0;
      w.last <= x_u.c.last && !x_rare;
      w.ev <= x_u.ev;
      w.pc <= x_u.pc;
      w.word <= x_u.word;
      w.next <= x_rare ? x_u.pc : x_next;
      w_quit <= x_rare;
      w_again <= x_ends && x_wrong;
      w_there_pa <= x_there_pa;
      w_there_ok <= AHEAD && x_there_ok && !x_u.c.to_b && !x_far && !x_u.c.serial;
      // With First Part Done, there is no write of the pointer.
      w.mem <= x_u.c.wr_e && !x_rare && !x_ad.e_ac && !(x_u.c.fn == FN_IBP && flags_now[FL_FPD]);
      w.e_ac <= x_u.c.wr_e && !x_rare && x_ad.e_ac;
      w.prev <= x_ad.prev;
      w.e <= x_ad.pa;
      w_e <= x_ad.e;
      w_hit <= x_hit;
      w_way <= x_way;
      w_sys <= x_u.c.sys;
      w_sys_wr <= x_u.c.sys_wr;
      w_sys_n <= x_u.ac[1:0];
      w_serial <= x_u.c.serial;
      w_redo <= x_redo;
      // Of the passes that give up, only that of a BLT writes an AC.
      w.ac <= x_u.c.wr_ac;
      w.ac_n <= x_u.dst;
      w_res <= x_res;
      w_other <= x_other;
      w_b <= x_b;
      w_rd_e <= x_u.c.rd_e;
      w_v_other <= x_u.c.v != V_RES;
      w_sign_0 <= x_u.c.sign_0;
      w_sign_hi <= x_u.c.sign_hi;
      w_set <= x_set;
      // Only at the end: if the instruction gives up, the PS must find them.
      w_clr <= x_u.trap && x_u.c.last ? x_clr | TRAPS : x_clr;
    end
    if (rst) w_valid <= 1'b0;
  end
  assign w_flags = (flags & ~w_clr) | w_set;
  // The flags before the instruction in X.
  assign flags_now = w_valid ? w_flags : flags;
  // For the front panel. An instruction that waits in X, or that comes there more
  // than one time, shows for all its time.
  always_ff @(posedge clk) begin
    if (x_u.valid && !x_u.ev) begin
      view.word <= x_u.word;
      view.e <= x_ad.e;
    end
    if (w_done && w.last && !w.ev) begin
      if (w.mem || w.e_ac) view.data <= w_e_val;
      else if (w_rd_e) view.data <= w_b;
    end
  end
  logic hi_sign;  // bit 0 of the high result of a double word
  always_ff @(posedge clk) if (w_done) hi_sign <= w_res[35];

  // A trap waits after the instruction: the fetch starts again for it.
  logic w_traps;
  assign w_traps = paging && (w_flags & TRAPS) != 0;
  always_comb begin
    w_ac_val = w_res;
    if (w_sign_0) w_ac_val[35] = 1'b0;
    if (w_sign_hi) w_ac_val[35] = hi_sign;
    w_e_val = w_v_other ? w_other : w_ac_val;
  end
  always_comb begin
    rec = w;
    rec.flags = w_flags;
    rec.ac_val = w_ac_val;
    rec.e_val = w_e_val;
    if (r_wr_en) begin  // W is empty
      rec = '0;
      rec.flags = flags;
      rec.mem = 1'b1;
      rec.e = r_rd_a;
      rec.e_val = r_wr_d;
    end
  end
  // A page fail of a BLT writes its AC.
  assign rec_valid = w_done && (!w_quit || w.ac) || r_wr_en;
  assign wm_en = w_done && w.mem || r_wr_en;
  assign wm_hit = r_wr_en ? r_hit : w_hit;
  assign wm_way = r_wr_en ? r_way : w_way;
  assign wm_a = r_wr_en ? r_rd_a : w.e;
  assign wm_d = r_wr_en ? r_wr_d : w_e_val;

  // A write to a word, or to an AC, that the fetch has read already. If a
  // pass before the last one does it, the instruction continues, and the
  // instructions after it start again when its last pass is here.
  function automatic logic changed(input half_t a, input logic [10:0] p);
    return w.mem && a[17:4] != 0 && {p, a[8:0]} == w.e
        || a[17:4] == 0 && (w.e_ac && a[3:0] == w.e[3:0] || w.ac && a[3:0] == w.ac_n);
  endfunction
  assign w_fetch = w_redo || f_valid && changed(f_pc, f_pa[19:9]) || ir_valid && changed(ir_pc, ir_page)
      || a_u.valid && changed(a_u.pc, a_u.page) || m_u.valid && changed(m_u.pc, m_u.page)
      || x_u.valid && changed(x_u.pc, x_u.page);
  assign w_restart = w_done && (w_quit || w_again || w.last && (stale || w_fetch || w_serial || w_traps));
  always_ff @(posedge clk) begin
    // The refill can change a word of the program too.
    if (w_done) stale <= !w.last && !w_quit && (stale || w_fetch);
    else if (r_wr_en) stale <= 1'b1;
    if (rst) stale <= 1'b0;
  end

  always_ff @(posedge clk) begin
    if (w_done) begin
      if (w.last) pc <= w.next;  // not after `w_quit`
      if (!w_quit) flags <= w_flags;
    end
    if (stopped && st_we && st_a[7]) begin
      if (st_a[3:0] == ST_FLAGS) flags <= st_d[35:23];
      if (st_a[3:0] == ST_PC) pc <= st_d[17:0];
    end
  end

  always_ff @(posedge clk) begin
    if (start || rst) dirty <= '0;
    else if (!stopped) begin
      if (ac_we) dirty[{1'b0, ac_wb}] <= 1'b1;
      if (w_done && w_sys_wr && !w_quit) dirty[8] <= 1'b1;
    end
  end

  // The PC of W is the PC of the instruction in D at a stop.
  always_ff @(posedge clk) if (!rst && d_stop && !(ir_pc == pc)) $error("the PC at a stop");
endmodule
