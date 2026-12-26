// The registers of the pipelined core on M_AXI_GP0 (spec/regmap.toml, block
// core; docs/core.md, "Step P6").
//
// The slave answers each request. It takes one read and one write at a time, and
// a burst adds 4 to the address for each beat. Only a write of CLEAR waits: for
// the end of the CLEAR before it, which is at most 2048 clocks.

// Yosys reads an import only at the level of the file.
/* verilator lint_off IMPORTSTAR */
import core_regmap_pkg::*;
/* verilator lint_on IMPORTSTAR */

module pdp10_regs #(
    parameter logic [31:0] BUILD      = 32'h0,
    parameter int          CLK_MHZ    = 100,
    parameter int          CACHE_LOG2 = 14
) (
    input logic clk,
    input logic rst,

    input  logic [19:0] s_awaddr,
    input  logic [11:0] s_awid,
    input  logic        s_awvalid,
    output logic        s_awready,
    input  logic [31:0] s_wdata,
    input  logic        s_wlast,
    input  logic        s_wvalid,
    output logic        s_wready,
    output logic [11:0] s_bid,
    output logic        s_bvalid,
    input  logic        s_bready,
    input  logic [19:0] s_araddr,
    input  logic [11:0] s_arid,
    input  logic [ 3:0] s_arlen,
    input  logic        s_arvalid,
    output logic        s_arready,
    output logic [31:0] s_rdata,
    output logic [11:0] s_rid,
    output logic        s_rlast,
    output logic        s_rvalid,
    input  logic        s_rready,

    output logic irq,
    input  logic bus_error,

    // The core with its bridge (pdp10_cpu.sv).
    output logic        rst_core,
    output logic        run,
    output logic        start,
    input  logic        stopped,
    input  logic        stop_instr,
    output logic [31:0] limit,
    input  logic [31:0] done,
    input  logic [ 8:0] dirty,
    output logic        st_we,
    output logic [ 7:0] st_a,
    output pdp10_pkg::word_t       st_d,
    input  pdp10_pkg::word_t       st_q,
    input  logic [30:0] pc_word,
    output logic [31:0] base,
    output logic [11:0] mem_pages,
    output logic        clr,
    output pdp10_pkg::phys_t       clr_a,
    output logic [10:0] clr_n,
    input  logic        io_req,
    input  logic        io_write,
    input  logic        io_byte,
    input  logic [21:0] io_a,
    input  pdp10_pkg::word_t       io_d,
    output logic        io_done,
    output logic        io_bad,
    output pdp10_pkg::word_t       io_word,
    input  logic        rec_valid,
    input  pdp10_pkg::record_t     rec,

    // The front panel: the lamps of the PS, and the brightness of lamp
    // `lamp_a`, one clock later.
    output logic [31:0] panel,
    output logic [ 7:0] lamp_a,
    input  logic [ 7:0] lamp_q
`ifdef FORMAL
    ,
    // For the invariants of tb/core/pdp10_regs_formal.sv.
    output logic [1:0] f_state,
    output logic f_clears,
    output logic [19:0] f_wa,
    output logic [19:0] f_ra,
    output logic [3:0] f_left
`endif
);
  localparam int TRACE_LOG2 = $clog2(TRACE_DEPTH);

  // ------------------------------------------------- the state of the core
  enum logic [1:0] {
    HALTED,
    STARTS,  // after RUN: the bridge can have work
    RUNS
  } state;
  logic do_run, halted, waits, clears;
  assign halted = state == HALTED;
  assign waits = state == RUNS && io_req && !io_done;
  assign start = state == STARTS && stopped;
  always_ff @(posedge clk) begin
    if (do_run) state <= STARTS;
    else if (start) state <= RUNS;
    else if (state == RUNS && stopped) state <= HALTED;
    if (rst) state <= HALTED;
  end
  logic [1:0] code;
  always_comb begin
    if (halted) code = stop_instr ? STATUS_STATE_PS : STATUS_STATE_BOUNDARY;
    else code = waits ? STATUS_STATE_IO : STATUS_STATE_RUNS;
  end

  // ----------------------------------------------------------------- writes
  enum logic [1:0] {
    W_ADDR,
    W_DATA,
    W_RESP
  } ws;
  logic [19:0] wa;
  logic we, irq_en;
  logic [3:0] hi;
  pdp10_pkg::word_t word;
  assign s_awready = ws == W_ADDR;
  assign s_wready = ws == W_DATA && !clears;
  assign s_bvalid = ws == W_RESP && !clears;
  assign we = s_wready && s_wvalid;
  assign word = {hi, s_wdata};
  logic w_state;  // the low part of a word of the state
  assign w_state = we && 32'(wa) >= STATE_OFFSET && 32'(wa) < STATE_OFFSET + 4 * STATE_DEPTH && !wa[2];
  assign do_run = we && 32'(wa) == CTRL_OFFSET && s_wdata[CTRL_RUN_LSB] && halted;
  always_ff @(posedge clk) begin
    io_done <= 1'b0;
    st_we <= 1'b0;
    rst_core <= rst;
    // CLEAR waits until the bridge has no work, and the answer to its write waits
    // for it. So a start comes after it.
    clr <= clears && stopped;
    if (stopped) clears <= 1'b0;
    unique case (ws)
      W_ADDR:
      if (s_awvalid) begin
        wa <= {s_awaddr[19:2], 2'b00};
        s_bid <= s_awid;
        ws <= W_DATA;
      end
      W_DATA:
      if (we) begin
        wa <= wa + 20'd4;
        if (s_wlast) ws <= W_RESP;
      end
      default: if (s_bvalid && s_bready) ws <= W_ADDR;
    endcase
    if (we) begin
      case (32'(wa))
        CTRL_OFFSET: begin
          if (s_wdata[CTRL_RUN_LSB]) run <= 1'b1;
          if (s_wdata[CTRL_STOP_LSB]) run <= 1'b0;
          if (s_wdata[CTRL_RESET_LSB]) rst_core <= 1'b1;
          if (s_wdata[CTRL_NO_DEVICE_LSB]) {io_done, io_bad} <= {waits, 1'b1};
        end
        LIMIT_OFFSET: if (halted || waits) limit <= s_wdata;
        WORD_HI_OFFSET: hi <= s_wdata[3:0];
        IO_REPLY_OFFSET: {io_done, io_bad, io_word, hi} <= {waits, 1'b0, word, 4'd0};
        CLEAR_OFFSET: begin
          clears <= halted;
          clr_a <= {s_wdata[CLEAR_LINE_LSB+:17], 3'd0};
          clr_n <= s_wdata[CLEAR_LINES_LSB+:11];
        end
        GUEST_BASE_OFFSET: if (halted) base <= s_wdata;
        GUEST_PAGES_OFFSET: if (halted) mem_pages <= s_wdata[11:0];
        IRQ_EN_OFFSET: irq_en <= s_wdata[0];
        PANEL_OFFSET: panel <= s_wdata & PANEL_MASK;
        default: ;
      endcase
      if (w_state) begin
        st_we <= 1'b1;
        {st_d, hi} <= {word, 4'd0};
      end
    end
    irq <= irq_en && code != STATUS_STATE_RUNS;
    if (rst) begin
      ws <= W_ADDR;
      {io_done, clears, clr, irq_en, run, irq} <= '0;
      {limit, base, mem_pages, hi, panel} <= '0;
    end
  end

  // ------------------------------------------------- the counters, the trace
  logic [63:0] clocks, io_clocks;
  logic [31:0] clocks_hi, io_clocks_hi;
  logic [TRACE_LOG2-1:0] pos;
  logic last_valid;
  logic [31:0] last;
  (* ram_style = "block" *) logic [31:0] trace[1<<TRACE_LOG2];
  logic [31:0] trace_q;
  logic [19:0] ra;  // of a read
  always_ff @(posedge clk) begin
    if (state == RUNS) clocks <= clocks + 64'd1;
    if (waits) io_clocks <= io_clocks + 64'd1;
    last_valid <= rec_valid && rec.last;
    last <= {rec.ev, rec.flags, rec.next};
    if (last_valid) begin
      trace[pos] <= last;
      pos <= pos + 1'b1;
    end
    trace_q <= trace[ra[2+:TRACE_LOG2]];
    if (rst) {clocks, io_clocks, pos, last_valid} <= '0;
  end

  // ------------------------------------------------------------------ reads
  enum logic [1:0] {
    R_ADDR,
    R_FETCH,  // one register before the word
    R_WAIT,
    R_DATA
  } rs;
  logic [ 3:0] left;
  logic [31:0] own;
  logic r_state, r_trace, r_lamps;
  assign r_state = 32'(ra) >= STATE_OFFSET && 32'(ra) < STATE_OFFSET + 4 * STATE_DEPTH;
  assign r_trace = 32'(ra) >= TRACE_OFFSET && 32'(ra) < TRACE_OFFSET + 4 * TRACE_DEPTH;
  assign r_lamps = 32'(ra) >= PANEL_LAMPS_OFFSET && 32'(ra) < PANEL_LAMPS_OFFSET + 4 * PANEL_LAMPS_DEPTH;
  assign lamp_a = ra[9:2];
  assign s_arready = rs == R_ADDR;
  assign s_rvalid = rs == R_DATA;
  assign s_rlast = left == 0;
  // A write of the state takes the port for one clock.
  logic [7:0] st_wa;
  always_ff @(posedge clk) if (w_state) st_wa <= wa[10:3];
  assign st_a = st_we ? st_wa : ra[10:3];
  always_comb begin
    case (32'(ra))
      ID_OFFSET: own = ID_VALUE;
      VERSION_OFFSET: own = VERSION_VALUE;
      BUILD_OFFSET: own = BUILD;
      CAPS_OFFSET: own = 32'(CLK_MHZ) << CAPS_CLK_MHZ_LSB | 32'(CACHE_LOG2) << CAPS_CACHE_LOG2_LSB | 32'(TRACE_LOG2) << CAPS_TRACE_LOG2_LSB;
      STATUS_OFFSET: own = {1'b0, bus_error, code, io_d[35:32], io_byte, io_write, io_a};
      DONE_OFFSET: own = done;
      LIMIT_OFFSET: own = limit;
      IO_DATA_OFFSET: own = io_d[31:0];
      PC_FLAGS_OFFSET: own = {1'b0, pc_word};
      DIRTY_OFFSET: own = 32'(dirty);
      GUEST_BASE_OFFSET: own = base;
      GUEST_PAGES_OFFSET: own = 32'(mem_pages);
      IRQ_EN_OFFSET: own = 32'(irq_en);
      TRACE_POS_OFFSET: own = 32'(pos);
      CLOCKS_LO_OFFSET: own = clocks[31:0];
      CLOCKS_HI_OFFSET: own = clocks_hi;
      IO_CLOCKS_LO_OFFSET: own = io_clocks[31:0];
      IO_CLOCKS_HI_OFFSET: own = io_clocks_hi;
      PANEL_OFFSET: own = panel;
      default: own = '0;
    endcase
  end
  always_ff @(posedge clk) begin
    unique case (rs)
      R_ADDR:
      if (s_arvalid) begin
        ra <= {s_araddr[19:2], 2'b00};
        left <= s_arlen;
        s_rid <= s_arid;
        rs <= R_FETCH;
      end
      R_FETCH: begin
        s_rdata <= own;
        if (32'(ra) == CLOCKS_LO_OFFSET) clocks_hi <= clocks[63:32];
        if (32'(ra) == IO_CLOCKS_LO_OFFSET) io_clocks_hi <= io_clocks[63:32];
        rs <= r_state || r_trace || r_lamps ? R_WAIT : R_DATA;
      end
      R_WAIT:
      if (!st_we) begin
        s_rdata <= r_trace ? trace_q : r_lamps ? 32'(lamp_q) : ra[2] ? 32'(st_q[35:32]) : st_q[31:0];
        rs <= R_DATA;
      end
      default:
      if (s_rready) begin
        left <= left - 4'd1;
        ra <= ra + 20'd4;
        rs <= s_rlast ? R_ADDR : R_FETCH;
      end
    endcase
    if (rst) rs <= R_ADDR;
  end
`ifdef FORMAL
  assign f_state = state;
  assign f_clears = clears;
  assign f_wa = wa;
  assign f_ra = ra;
  assign f_left = left;
`endif
endmodule
