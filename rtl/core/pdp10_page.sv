// The page table of the core, and its refill in the form of ITS
// (docs/core.md, "The page table"; the rules are those of pager.rs of
// ks10-core-soft).
//
// The table has 512 entries, one for each DEC page (512 words) of the virtual
// addresses, in two copies: one for the fetch and one for the address in A.
// An entry is valid if its number is the current one of its mode. The number
// 0 is never the current one.
//
// ITS clears the table often, but mostly the ITS page tables did not change. Then
// a refill would give the same entries. So a clear gives a mode a new number only
// if one of its two page tables changed after its last new number: another
// pointer, or a write to the table, also one of the PS.
//
// The core starts a refill only when all older instructions are complete. So
// each refill is that of an instruction that certainly runs, and the memory
// has all stores before it.
//
// The core needs a reset before the first instruction: it gives a number that
// is not 0.
module pdp10_page
  import pdp10_pkg::*;
(
    input logic clk,
    input logic rst,

    input logic        paging,
    input word_t       dbr[4],
    input logic [11:0] mem_pages,  // the DEC pages of the memory

    // The fetch.
    input  half_t f_va,
    input  logic  f_user,
    output phys_t f_pa,
    output logic  f_ok,

    // The address in A.
    input  half_t a_va,
    input  logic  a_user,
    input  logic  a_write,
    output phys_t a_pa,
    output logic  a_ok,

    // The refill: `want` stays until `done` or `fault`, each for one clock.
    // At `done`, `r_pa` is the physical address. At `fault`, there is no
    // access, or the memory does not have the word.
    input  logic  want,
    input  half_t r_va,
    input  logic  r_user,
    input  logic  r_write,
    output logic  done,
    output logic  fault,
    output phys_t r_pa,

    output logic  rd_en,
    output phys_t rd_a,
    input  logic  rd_hit,  // at the clock after `rd_en`
    input  logic  rd_way,
    input  word_t rd_d,
    // If the cache does not have the word: `miss` stays until `miss_done`.
    output logic  miss,
    input  logic  miss_done,
    input  logic  miss_bad,
    input  logic  miss_way,
    input  word_t miss_d,
    input  logic  wr_ok,
    output logic  wr_hit,
    output logic  wr_way,
    output logic  wr_en,  // the word of the ITS page table without the age bit
    output word_t wr_d,

    input logic       sweep,      // clear the table
    input logic       sweep_all,  // the same, also if no page table changed
    input logic [1:0] moved,      // new pointers for the executive (0) or the user (1)
    input logic        wrote,     // a write to the line `wrote_a`
    input logic        wrote_all, // to unknown lines
    input logic [16:0] wrote_a,
    input logic  clear,    // clear the entry of `clear_va`
    input half_t clear_va
);
  typedef struct packed {
    logic [5:0]  number;
    logic        user;
    logic        write;
    logic [10:0] page;
  } entry_t;
  (* ram_style = "distributed" *) entry_t table_f[512];
  (* ram_style = "distributed" *) entry_t table_a[512];
  logic [5:0] number[2];  // of the executive and of the user
  // After the last number, a counter clears each entry. Meanwhile no entry is
  // valid, and a refill only gives the address.
  logic [8:0] old;
  logic       clearing;

  initial begin
    for (int k = 0; k < 512; k++) begin
      table_f[k] = '0;
      table_a[k] = '0;
    end
  end

  entry_t fe, ae;
  assign fe = table_f[f_va[17:9]];
  assign ae = table_a[a_va[17:9]];
  assign f_ok = !paging || !clearing && fe.number == number[f_user] && fe.user == f_user;
  assign a_ok = !paging || !clearing && ae.number == number[a_user] && ae.user == a_user && (ae.write || !a_write);
  assign f_pa = paging ? {fe.page, f_va[8:0]} : {2'b0, f_va};
  assign a_pa = paging ? {ae.page, a_va[8:0]} : {2'b0, a_va};

  enum logic [2:0] {
    IDLE,
    READ,
    WAIT,
    MISS,
    CHECK,
    WRITE,   // the age bit was 1, which is rare
    SECOND,
    BAD
  } state;
  word_t word;
  half_t half;  // the entry of the ITS page
  logic allowed;
  assign half = r_va[10] ? word[17:0] : word[35:18];
  // The access: 0 none, 3 read and write, else read only.
  assign allowed = (r_write ? half[17:16] == 2'd3 : half[17:16] != 2'd0) && {1'b0, half[9:0], 1'b0} < mem_pages;
  assign rd_en = state == READ;
  assign r_pa = {half[9:0], r_va[9:0]};
  assign done = state == SECOND;
  assign fault = state == READ && {1'b0, rd_a[19:9]} >= mem_pages || state == CHECK && !allowed || state == BAD;
  assign miss = state == MISS;
  // The age bit is bit 4 of the half word.
  assign wr_en = state == WRITE && wr_ok && !rst;
  assign wr_d = r_va[10] ? word & ~(36'd1 << 13) : word & ~(36'd1 << 31);

  logic we;
  logic [8:0] wa;
  entry_t wd;
  always_comb begin
    wd = {number[r_user], r_user, half[17:16] == 2'd3, half[9:0], state == SECOND};
    wa = {r_va[17:10], state == SECOND};
    we = state == CHECK && allowed || state == SECOND;
    if (clear) {we, wa, wd} = {1'b1, clear_va[17:9], 19'd0};
    else if (clearing) {we, wa, wd} = {1'b1, old, 19'd0};
  end
  always_ff @(posedge clk)
    if (we) begin
      table_f[wa] <= wd;
      table_a[wa] <= wd;
    end

  // A page table has 64 words. A write counts for its complete line.
  logic        s_v, s_all;
  logic [16:0] s_a;
  logic [3:0]  near;
  logic [1:0]  touched, dirty, renew;
  always_comb begin
    for (int k = 0; k < 4; k++) near[k] = s_v && {s_a, 3'd7} - dbr[k][19:0] < 20'd71;
    touched = moved | {near[0] || near[1], near[2] || near[3]} | {2{s_all}};
    renew = {2{sweep_all || rst}} | {2{sweep}} & (dirty | touched);
  end
  always_ff @(posedge clk) begin
    {s_v, s_all, s_a} <= {wrote, wrote_all, wrote_a};
    dirty <= (dirty | touched) & ~renew;
  end

  always_ff @(posedge clk) begin
    unique case (state)
      IDLE:
      if (want) begin
        rd_a <= dbr[{!r_user, r_user ^ !r_va[17]}][19:0] + 20'(r_va[16:11]);
        state <= READ;
      end
      READ: state <= fault ? IDLE : WAIT;
      WAIT: begin
        word <= rd_d;
        {wr_hit, wr_way} <= {rd_hit, rd_way};
        state <= rd_hit ? CHECK : MISS;
      end
      MISS:
      if (miss_done) begin
        word <= miss_d;
        {wr_hit, wr_way} <= {1'b1, miss_way};
        state <= miss_bad ? BAD : CHECK;
      end
      CHECK: state <= !allowed ? IDLE : half[13] ? WRITE : SECOND;
      // The write waits for the end of the fill.
      WRITE: if (wr_ok) state <= SECOND;
      default: state <= IDLE;
    endcase
    if (clearing && !clear) begin
      old <= old - 9'd1;
      if (old == '0) clearing <= 1'b0;
    end
    for (int m = 0; m < 2; m++)
      if (renew[m] && !clearing) begin
        number[m] <= number[m] == '1 ? 6'd1 : number[m] + 6'd1;
        if (number[m] == '1) {clearing, old} <= {1'b1, 9'd511};
      end
    if (rst) begin
      state <= IDLE;
    end
  end
endmodule
