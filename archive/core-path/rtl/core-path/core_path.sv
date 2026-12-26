// The timing experiment of the pipelined core (docs/core.md, "The timing
// experiment"): the paths that decide the number of stages, alone.
//
// The stages are those of docs/perf-model.md: F, D, A, T, M, X, W. STAGES
// selects the shape:
//
//   7  F D A T M X W   the address adder and the page table have a stage each
//   6  F D A M X W     the page table is in A, after the adder
//   5  F D M X W       both are in D, after the read of the index register
//
// The paths:
//   - F: the cache word and its tag, the way, the instruction register;
//   - D: the word of the address (the instruction, or an indirect word), the
//     decode, the ACs, the rules for the wait, the target of a direct jump, the page table, the address of the next fetch;
//   - A, T: the bypass, the adder, the page table, the address of the cache;
//   - M: the cache word and its tag, the way, the operand;
//   - X: the bypass, the function, the condition, the address of the next
//     fetch.
//
// This is not the core. The widths and the structure are those that the core
// needs, so that the synthesis sees paths of the same length. Nothing checks
// the function. The cache misses, the traps, the I/O and the instructions
// with more than one clock are not here: their inputs come from `ext_in`.
// The registers of the pipeline stay registers: a shift register of LUTs is
// slower at its output.
(* shreg_extract = "no" *)
module core_path #(
    parameter int STAGES = 6,
    // A load gives its word to an address adder before X.
    parameter bit EARLY  = 1'b1
) (
    input  logic        clk,
    input  logic [63:0] ext_in,
    output logic [63:0] probe
);
  localparam int PA = 20;  // a physical word address: 11 bits of the page, 9 of the word
  localparam int SET = 13;  // 8 Ki words in each way: 1024 sets of 8 words
  localparam int TAG = PA - SET;

  logic [63:0] ext;
  always_ff @(posedge clk) ext <= ext_in;

  // ------------------------------------------------------------ the decode
  typedef enum logic [2:0] {
    F_ADD,
    F_SUB,
    F_LOGIC,
    F_HALF,
    F_SHIFT,
    F_TEST,
    F_MOVE
  } fn_e;
  typedef struct packed {
    fn_e        fn;
    logic [3:0] sub;       // the function of F_LOGIC, F_HALF, F_TEST
    logic       load;      // E is a memory operand
    logic       store;     // the result goes to E
    logic       wr_ac;     // the result goes to the AC
    logic       rd_ac;
    logic       imm;       // the operand is 0,,E
    logic       jump;      // the next PC is E, always
    logic       cond;      // the condition changes the PC: a jump to E
    logic       skip;      // the condition changes the PC: PC+2
    logic       one;       // the second operand is 1 or -1 (AOJ, SOS)
    logic [2:0] when_;     // the condition: L, E, LE, A, GE, N, G
  } ctl_t;

  // The opcode groups of the PRM, chapter 2.
  function automatic ctl_t decode(input logic [8:0] op, input logic [3:0] ac);
    ctl_t c;
    c = '0;
    c.fn = F_MOVE;
    c.when_ = op[2:0];
    unique casez (op)
      9'b010_00?_???: begin  // MOVE and the forms of it: 200 to 217
        c.sub = {2'b0, op[3:2]};
        c.fn = op[3] ? F_SUB : F_HALF;
        c.load = op[1:0] != 2'd1 && op[1:0] != 2'd2;
        c.imm = op[1:0] == 2'd1;
        c.store = op[1];
        c.wr_ac = !op[1] || op[0] && ac != 0;
        c.rd_ac = op[1:0] == 2'd2;
      end
      9'b010_100_???: begin  // ASH, ROT, LSH: 240 to 247
        c.fn = F_SHIFT;
        c.sub = op[3:0];
        c.imm = 1'b1;
        c.wr_ac = 1'b1;
        c.rd_ac = 1'b1;
      end
      9'b010_101_100: c.jump = 1'b1;  // JRST
      9'b010_110_???: begin  // PUSHJ, PUSH, POP, POPJ, JSR, JSP, JSA, JRA
        c.fn = F_ADD;
        c.one = 1'b1;
        c.load = op[0];
        c.store = !op[2];
        c.wr_ac = 1'b1;
        c.rd_ac = 1'b1;
        c.jump = op[2] || op[1:0] == 2'd0;
      end
      9'b010_111_???: begin  // ADD, SUB
        c.fn = op[2] ? F_SUB : F_ADD;
        c.load = op[1:0] != 2'd1;
        c.imm = op[1:0] == 2'd1;
        c.store = op[1];
        c.wr_ac = op[1:0] != 2'd2;
        c.rd_ac = 1'b1;
      end
      9'b011_00?_???: begin  // CAI, CAM
        c.fn = F_SUB;
        c.load = op[3];
        c.imm = !op[3];
        c.rd_ac = 1'b1;
        c.skip = 1'b1;
      end
      9'b011_01?_???: begin  // JUMP, SKIP
        c.load = op[3];
        c.wr_ac = op[3] && ac != 0;
        c.rd_ac = !op[3];
        c.skip = op[3];
        c.cond = !op[3];
      end
      9'b011_1??_???: begin  // AOJ, AOS, SOJ, SOS
        c.fn = op[4] ? F_SUB : F_ADD;
        c.one = 1'b1;
        c.load = op[3];
        c.store = op[3];
        c.wr_ac = !op[3] || ac != 0;
        c.rd_ac = !op[3];
        c.skip = op[3];
        c.cond = !op[3];
      end
      9'b100_???_???: begin  // the Boolean functions
        c.fn = F_LOGIC;
        c.sub = op[5:2];
        c.load = op[1:0] != 2'd1;
        c.imm = op[1:0] == 2'd1;
        c.store = op[1];
        c.wr_ac = op[1:0] != 2'd2;
        c.rd_ac = 1'b1;
      end
      9'b101_???_???: begin  // the halfwords
        c.fn = F_HALF;
        c.sub = op[5:2];
        c.load = op[1:0] != 2'd1;
        c.imm = op[1:0] == 2'd1;
        c.store = op[1];
        c.wr_ac = !op[1] || op[0] && ac != 0;
        c.rd_ac = 1'b1;
      end
      9'b110_???_???: begin  // the tests
        c.fn = F_TEST;
        c.sub = {op[0], op[5:4], 1'b0};
        c.load = op[3];
        c.imm = !op[3];
        c.wr_ac = op[5:4] != 0;
        c.rd_ac = 1'b1;
        c.skip = op[2:1] != 0;
      end
      default: ;
    endcase
    return c;
  endfunction

  // -------------------------------------------------------- the pipeline
  // `go`: no miss stops the pipeline. The miss is known at the end of M; it
  // stops the stages in the next clock.
  logic go, miss_q;
  assign go = !miss_q || ext[0];

  // An instruction after D.
  typedef struct packed {
    logic        valid;
    ctl_t        c;
    logic [3:0]  ac;
    logic [3:0]  ea;       // E as an AC
    logic        e_is_ac;
    logic        early;    // the word of the memory is the result
    logic [35:0] acv;      // the AC operand
    logic [35:0] imm;
    logic [17:0] pc;
    logic        user;
    logic [PA-1:0] next2;  // the physical address of PC+2
  } uop_t;

  uop_t d_u, a_u, t_u, m_u, x_u;

  // The result of X, in W.
  logic        w_valid, w_store;
  logic [3:0]  w_ac;
  logic [35:0] w_res;
  logic [PA-1:0] w_pa;
  logic [1:0]  w_way;
  logic        w_store_ac;
  logic [3:0]  w_ea;

  // ------------------------------------------------------------- the cache
  // Two copies: one for the fetch and one for the data. A write goes to
  // both and does not use a read port.
  logic [PA-1:0] f_next, m_next;  // the read addresses of the next clock
  logic          f_en, m_en;
  logic [35:0]   f_way[2], m_way[2];
  logic [TAG:0]  f_tag[2], m_tag[2];
  logic          fill, wr_tag;
  logic [PA-1:0] wr_a;
  logic [35:0]   wr_d;
  logic [1:0]    wr_way;
  // A fill has the port of the writes before a store (the store waits in
  // the write queue, which is not here).
  always_ff @(posedge clk) begin
    fill   <= ext[1];
    wr_tag <= ext[1] & ext[2];
    wr_a   <= ext[1] ? {ext[22:3]} : w_pa;
    wr_d   <= ext[1] ? ext[58:23] : w_res;
    wr_way <= ext[1] ? {ext[3], !ext[3]} : (w_store ? w_way : 2'b00);
  end
  for (genvar w = 0; w < 2; w++) begin : g_way
    (* ram_style = "block" *) logic [35:0] fd[1<<SET];
    (* ram_style = "block" *) logic [35:0] md[1<<SET];
    (* ram_style = "block" *) logic [TAG:0] ft[1<<(SET-3)];
    (* ram_style = "block" *) logic [TAG:0] mt[1<<(SET-3)];
    always_ff @(posedge clk) begin
      if (wr_way[w]) begin
        fd[wr_a[SET-1:0]] <= wr_d;
        md[wr_a[SET-1:0]] <= wr_d;
      end
      if (wr_way[w] && wr_tag) begin
        ft[wr_a[SET-1:3]] <= {1'b1, wr_a[PA-1:SET]};
        mt[wr_a[SET-1:3]] <= {1'b1, wr_a[PA-1:SET]};
      end
      if (f_en) begin
        f_way[w] <= fd[f_next[SET-1:0]];
        f_tag[w] <= ft[f_next[SET-1:3]];
      end
      if (m_en) begin
        m_way[w] <= md[m_next[SET-1:0]];
        m_tag[w] <= mt[m_next[SET-1:3]];
      end
    end
  end

  // The page table: 512 entries, one copy for the jumps in D and one for the
  // address of the data. An entry: valid, user, writeable, the page.
  localparam int PTE = 14;
  (* ram_style = "distributed" *) logic [PTE-1:0] pt_f[512];
  (* ram_style = "distributed" *) logic [PTE-1:0] pt_d[512];
  logic           pt_we;
  logic [8:0]     pt_a;
  logic [PTE-1:0] pt_w;
  always_ff @(posedge clk) begin
    pt_we <= ext[3];
    pt_a  <= ext[12:4];
    pt_w  <= ext[26:13];
    if (pt_we) begin
      pt_f[pt_a] <= pt_w;
      pt_d[pt_a] <= pt_w;
    end
  end

  // --------------------------------------------------------------------- F
  logic [PA-1:0] f_pa;
  logic [17:0]   f_pc;
  logic          f_valid;
  logic          f_ac;  // the fetch is from an AC
  logic [1:0]    f_hit;
  logic [35:0]   f_word, ir;
  logic          ir_valid;
  logic [17:0]   ir_pc;
  logic [PA-1:0] ir_pa;
  logic          user;
  logic          d_wait;    // the instruction in D must wait
  logic          x_change;  // X changes the PC
  logic          d_change;  // D changes the PC
  always_comb begin
    for (int w = 0; w < 2; w++) f_hit[w] = f_tag[w] == {1'b1, f_pa[PA-1:SET]};
    f_word = f_hit[1] ? f_way[1] : f_way[0];
  end

  logic d_go;  // the instruction in D leaves it
  assign d_go = go && !d_wait;
  always_ff @(posedge clk) begin
    if (d_go || !ir_valid) begin
      ir <= f_ac ? w_res : f_word;
      ir_pc <= f_pc;
      ir_pa <= f_pa;
    end
    if (d_go || !ir_valid || x_change) begin
      ir_valid <= f_valid && |f_hit && !x_change && !d_change;
    end
  end

  // --------------------------------------------------------------------- D
  ctl_t       d_c;
  logic [3:0] d_ac, d_xr;
  logic [17:0] d_y;
  logic d_ind, d_user;
  // The second pass of an indirect address or a byte pointer takes I, X and
  // Y from the word that the first pass read: it is the operand of X then.
  logic        d_second;
  logic [22:0] d_from;
  always_ff @(posedge clk) if (go) d_second <= ir_valid && d_ind && !d_second && ext[5];
  assign d_from = d_second ? x_mem[22:0] : ir[22:0];
  assign d_ac  = ir[26:23];
  assign d_xr  = d_from[21:18];
  assign d_y   = d_from[17:0];
  assign d_ind = d_from[22];
  assign d_c   = decode(ir[35:27], d_ac);
  assign d_user = user;

  // The ACs: 8 blocks of 16, three read ports.
  (* ram_style = "distributed" *) logic [35:0] ac_x[128];
  (* ram_style = "distributed" *) logic [35:0] ac_a[128];
  (* ram_style = "distributed" *) logic [35:0] ac_e[128];
  logic [2:0] block;
  logic       ac_we;
  logic [6:0] ac_wa;
  assign ac_we = w_valid && go;
  assign ac_wa = {block, w_ac};
  always_ff @(posedge clk) begin
    if (ac_we) begin
      ac_x[ac_wa] <= w_res;
      ac_a[ac_wa] <= w_res;
      ac_e[ac_wa] <= w_res;
    end
    if (ext[60]) block <= ext[63:61];
    if (ext[59]) user <= ext[58];
  end
  logic [35:0] d_xv, d_av;
  assign d_xv = (w_valid && w_ac == d_xr) ? w_res : ac_x[{block, d_xr}];
  assign d_av = (w_valid && w_ac == d_ac) ? w_res : ac_a[{block, d_ac}];

  // The writer of the index register in the stages after D. In the clock
  // after this one, the adder of A can take the word that is now in M (a
  // load) or in X. With 5 stages, the adder is in D and takes the word of
  // the stage after that.
  function automatic logic writes(input uop_t u, input logic [3:0] k);
    return u.valid && u.c.wr_ac && u.ac == k;
  endfunction
  // PUSHJ, PUSH, POP and POPJ: the address is the right half of the AC, or
  // that plus 1.
  logic d_stack;
  logic [17:0] d_base, d_plus;
  assign d_stack = ir[35:29] == 7'b0101100 && !ext[6];
  assign d_base = d_stack ? d_av[17:0] : d_xv[17:0];
  assign d_plus = d_stack ? {17'd0, !ir[28]} : d_y;
  logic [3:0] d_need;  // the AC that the address needs
  assign d_need = d_stack ? d_ac : d_xr;
  logic d_uses_x, d_late;
  logic near_a, near_t, near_m, near_x;
  assign d_uses_x = d_stack || d_xr != 0;
  assign near_a = STAGES >= 6 && writes(a_u, d_need);
  assign near_t = STAGES >= 7 && writes(t_u, d_need);
  assign near_m = writes(m_u, d_need);
  assign near_x = writes(x_u, d_need);
  if (STAGES == 5) begin : g_late
    assign d_late = near_m || near_x && !(EARLY && x_u.early);
  end else begin : g_late
    assign d_late = near_a || near_t || near_m && !(EARLY && m_u.early);
  end
  assign d_wait = ir_valid && (d_uses_x && d_late || d_ind && !ext[4]);

  // A direct jump: E is Y. The page table gives the address of the fetch.
  logic [PTE-1:0] d_pte;
  assign d_pte = pt_f[ir[17:9]];
  assign d_change = ir_valid && d_c.jump && ir[22:18] == 0;

  always_comb begin
    d_u = '0;
    d_u.valid = ir_valid && !d_wait && !x_change;
    d_u.c = d_c;
    d_u.ac = d_ac;
    d_u.early = ir[35:27] == 9'o200;  // MOVE
    d_u.acv = d_av;
    d_u.pc = ir_pc;
    d_u.user = d_user;
    d_u.next2 = ir_pa + PA'(2);
  end

  // --------------------------------------------------------- the address
  logic [17:0] ad_x, ad_y, ad_e;
  logic        ad_use, ad_user;
  uop_t        ad_u;
  if (STAGES == 5) begin : g_addr
    assign ad_use = d_uses_x;
    assign ad_x = (EARLY && near_x) ? x_mem[17:0] : d_base;
    assign ad_y = d_plus;
    assign ad_u = d_u;
  end else begin : g_addr
    logic [17:0] xv, y;
    logic use_x, from_x, from_w;
    always_ff @(posedge clk)
      if (go) begin
        xv <= d_base;
        y <= d_plus;
        use_x <= d_uses_x;
        from_x <= EARLY && near_m;
        from_w <= near_x;
      end
    // The word that was in M is now the operand of X; the result that was in
    // X is now in W.
    assign ad_x = from_x ? x_mem[17:0] : from_w ? w_res[17:0] : xv;
    assign ad_y = y;
    assign ad_use = use_x;
    assign ad_u = a_u;
  end
  assign ad_user = ad_u.user;
  assign ad_e = ad_y + (ad_use ? ad_x : 18'd0);

  // ------------------------------------------------------- the page table
  logic [17:0]    tr_e;
  uop_t           tr_u, tr_out;
  logic [PTE-1:0] tr_pte;
  logic [PA-1:0]  tr_pa;
  logic           tr_ok;
  if (STAGES == 7) begin : g_table
    logic [17:0] e;
    always_ff @(posedge clk) if (go) e <= ad_e;
    assign tr_e = e;
    assign tr_u = t_u;
  end else begin : g_table
    assign tr_e = ad_e;
    assign tr_u = ad_u;
  end
  assign tr_pte = pt_d[tr_e[17:9]];
  assign tr_pa = {tr_pte[10:0], tr_e[8:0]};
  assign tr_ok = tr_pte[13] && tr_pte[12] == ad_user && (tr_pte[11] || !tr_u.c.store);

  // The AC at E.
  logic [35:0] tr_ev;
  assign tr_ev = ac_e[{block, tr_e[3:0]}];
  always_comb begin
    tr_out = tr_u;
    tr_out.valid = tr_u.valid && !x_change;
    tr_out.e_is_ac = tr_e[17:4] == 0;
    tr_out.ea = tr_e[3:0];
    tr_out.imm = tr_u.c.imm ? {18'd0, tr_e} : tr_ev;
  end
  assign m_next = tr_pa;
  assign m_en = go;

  // --------------------------------------------------------------------- M
  logic [PA-1:0] m_pa;
  logic          m_ok;
  logic [1:0]    m_hit;
  logic [35:0]   m_word, m_val, x_mem;
  logic          m_fwd;
  always_ff @(posedge clk)
    if (go) begin
      m_u  <= tr_out;
      m_pa <= tr_pa;
      m_ok <= tr_ok;
    end
  if (STAGES >= 6) begin : g_a
    always_ff @(posedge clk)
      if (go) begin
        a_u <= d_u;
        a_u.valid <= d_u.valid && d_go;
      end
  end else begin : g_a
    assign a_u = '0;
  end
  if (STAGES >= 7) begin : g_t
    always_ff @(posedge clk)
      if (go) begin
        t_u <= a_u;
        t_u.valid <= a_u.valid && !x_change;
      end
  end else begin : g_t
    assign t_u = '0;
  end
  always_comb begin
    for (int w = 0; w < 2; w++) m_hit[w] = m_tag[w] == {1'b1, m_pa[PA-1:SET]};
    m_word = m_hit[1] ? m_way[1] : m_way[0];
    m_val = (m_u.c.load && !m_u.e_is_ac) ? m_word : m_u.imm;
    // The store before it, in X, to the same word.
    m_fwd = x_u.valid && x_u.c.store && (m_u.e_is_ac ? x_u.e_is_ac && x_u.ea == m_u.ea
                                         : !x_u.e_is_ac && x_pa == m_pa);
  end

  // --------------------------------------------------------------------- X
  logic [PA-1:0] x_pa;
  logic [1:0]    x_way;
  logic          x_fwd_a, x_fwd_b, x_fault;
  logic [35:0]   x_a, x_b, x_res;
  always_ff @(posedge clk) begin
    if (go) begin
      x_u <= m_u;
      x_u.valid <= m_u.valid && !x_change;
      x_mem <= m_val;
      x_pa <= m_pa;
      x_way <= m_hit;
      x_fwd_a <= writes(x_u, m_u.ac);
      x_fwd_b <= m_fwd || m_u.e_is_ac && writes(x_u, m_u.ea);
      x_fault <= m_u.valid && (m_u.c.load || m_u.c.store) && !m_ok && !m_u.e_is_ac;
    end
    miss_q <= go && m_u.valid && m_u.c.load && !m_u.e_is_ac && m_hit == 0 && !x_change;
  end
  assign x_a = x_fwd_a ? w_res : x_u.acv;
  assign x_b = x_fwd_b ? w_res : x_mem;

  // The function.
  logic [35:0] sum, op1, op2, logic_r, half_r, test_m, test_r, shift_r, move_r;
  logic        sub, zero, less, equal, take;
  ctl_t        xc;
  assign xc = x_u.c;
  assign sub = xc.fn == F_SUB;
  assign op1 = xc.one ? (xc.rd_ac ? x_a : x_b) : xc.rd_ac ? x_a : 36'd0;
  assign op2 = xc.one ? {17'd0, xc.jump, 18'd1} : x_b;
  assign sum = op1 + (sub ? ~op2 : op2) + 36'(sub);
  always_comb begin
    for (int k = 0; k < 36; k++) begin
      // The truth table of the Boolean functions, by the bits of the opcode.
      unique case ({x_a[k], x_b[k]})
        2'b11: logic_r[k] = xc.sub[0];
        2'b10: logic_r[k] = xc.sub[2];
        2'b01: logic_r[k] = xc.sub[1];
        2'b00: logic_r[k] = xc.sub[3];
      endcase
    end
  end
  logic [17:0] half, other;
  always_comb begin
    half = (xc.sub[3] ^ xc.sub[0]) ? x_b[17:0] : x_b[35:18];
    unique case (xc.sub[2:1])
      2'd0: other = xc.sub[3] ? x_a[35:18] : x_a[17:0];
      2'd1: other = 18'd0;
      2'd2: other = '1;
      2'd3: other = {18{half[17]}};
    endcase
    half_r = xc.sub[3] ? {other, half} : {half, other};
    move_r = x_b;
    test_m = xc.sub[3] ? {x_b[17:0], x_b[35:18]} : x_b;
    unique case (xc.sub[2:1])
      2'd0: test_r = x_a;
      2'd1: test_r = x_a & ~test_m;
      2'd2: test_r = x_a ^ test_m;
      2'd3: test_r = x_a | test_m;
    endcase
  end
  // One rotation with a mask: LSH, ROT, ASH.
  logic [5:0]  count;
  logic [35:0] rot, mask;
  logic [71:0] twice;
  always_comb begin
    count = x_b[17] ? 6'(6'd36 + x_b[5:0]) : x_b[5:0];
    twice = {x_a, x_a} << count;
    rot = twice[71:36];
    mask = 36'hF_FFFF_FFFF << count;
    shift_r = xc.sub[0] ? rot : x_b[17] ? (rot & ~mask) : (rot & mask);
    if (xc.sub[1:0] == 2'd0) shift_r[35] = x_a[35];
  end
  always_comb begin
    unique case (xc.fn)
      F_ADD, F_SUB: x_res = sum;
      F_LOGIC: x_res = logic_r;
      F_HALF: x_res = half_r;
      F_SHIFT: x_res = shift_r;
      F_TEST: x_res = test_r;
      default: x_res = move_r;
    endcase
  end

  // The condition. AOJ and SOJ compare the sum with 0 before the adder:
  // the operand is -1 or 1.
  logic [35:0] cmp;
  always_comb begin
    cmp = xc.one ? (sub ? 36'd1 : '1) : (xc.fn == F_SUB ? x_b : 36'd0);
    equal = op1_cond == cmp;
    less = xc.fn == F_SUB && !xc.one ? $signed(x_a) < $signed(x_b) : sum_sign;
    zero = (x_a & test_m) == 0;
    if (xc.fn == F_TEST) take = xc.when_[2] || (xc.when_[1] && zero) ? !(xc.when_[2] && xc.when_[1] && zero) : 1'b0;
    else begin
      unique case (xc.when_[1:0])
        2'd0: take = 1'b0;
        2'd1: take = less;
        2'd2: take = equal;
        2'd3: take = less || equal;
      endcase
      take = take ^ xc.when_[2];
    end
  end
  logic [35:0] op1_cond;
  logic        sum_sign;
  assign op1_cond = xc.fn == F_MOVE ? (xc.skip ? x_b : x_a) : op1;
  assign sum_sign = xc.fn == F_MOVE ? op1_cond[35] : sum[35];

  // The address of the next fetch. A jump took its physical address from
  // the page table of the data; an indexed jump is known in X here.
  logic [PA-1:0] x_target;
  assign x_target = xc.skip ? x_u.next2 : x_pa;
  assign x_change = x_u.valid && (take && (xc.cond || xc.skip) || xc.jump && x_u.early || x_fault);

  always_ff @(posedge clk) begin
    if (go) begin
      w_valid <= x_u.valid && xc.wr_ac;
      w_store <= x_u.valid && xc.store && !x_u.e_is_ac;
      w_store_ac <= x_u.valid && xc.store && x_u.e_is_ac;
      w_ac <= x_u.ac;
      w_ea <= x_u.ea;
      w_res <= x_res;
      w_pa <= x_pa;
      w_way <= x_way;
    end
  end

  // --------------------------------------------------- the next fetch
  // The address of the next word of the page needs no page table.
  always_comb begin
    f_next = f_pa + PA'(1);
    if (d_change) f_next = {d_pte[10:0], ir[8:0]};
    if (x_change) f_next = x_target;
  end
  assign f_en = go && (!d_wait || !ir_valid || x_change);
  always_ff @(posedge clk) begin
    if (f_en) begin
      f_pa <= f_next;
      f_valid <= 1'b1;
      f_pc <= x_change ? x_u.pc : d_change ? ir[17:0] : f_pc + 18'd1;
      f_ac <= d_change && ir[17:4] == 0;
    end
    if (ext[63:58] == 6'h3F) f_valid <= 1'b0;
  end

  // The state that nothing else reads.
  always_ff @(posedge clk)
    probe <= {w_res ^ {w_pa, w_ea, w_way, w_store_ac, w_store, fill, 7'd0}, f_pc[9:0], x_u.pc};
endmodule
