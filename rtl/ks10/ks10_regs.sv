/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The register block of the first core on M_AXI_GP0 (docs/pl-core.md, steps
// R1c, R2c, R2d, R2e and R2f): block ks10, version 7, of spec/regmap.toml.
// One clock (FCLK0).
//
// The AXI3 slave answers each request (docs/pl-interface.md of the board
// repository, rule 3). It takes one request at a time: in the idle state it
// accepts a read address, or a write address if no read address is valid.
// A burst increments the offset by 4 bytes for each beat. A read beat comes
// FETCH clocks after its address: the offset goes to the stores in the
// first clock, each store gives its word in a register one clock later (a
// block RAM by its synchronous read, a LUTRAM through a register here), a
// register takes the selected word in each clock, and the R channel takes
// that register. A write beat goes into a register; the next
// clock does its effect (`wv_q`). WSTRB selects the bytes of WDATA; the
// other bytes are 0. The write response of IO_REPLY_HI or DEV_REPLY waits
// until the clock after the answer reaches the run control (`reply_hold`),
// so that a read of STATUS after it shows RUNNING 1 or a later stop
// (decision 48).
//
// The run control (docs/pl-core.md, "Step R1c"):
//   - CTRL.STEP and CTRL.RUN start only while the core is stopped and no
//     microcycle is in progress. The first microcycle waits for `settled`,
//     so that the state that the PS wrote, and the state of the last
//     microcycle, have CYCLE_CLOCKS clocks before the microcycle uses it.
//   - In a run, the clock after each end of a microcycle (`ce_q`) checks
//     the stop conditions; without one, the next microcycle starts in that
//     clock. The conditions come from registers only.
//   - The port writes into the core (`*_we`, `tick`, `master_reset`) are
//     1-clock pulses, only while the core is stopped. A microcycle never
//     starts in the clock of a port write. CTRL.MASTER_RESET loads the
//     microcode address; the core then starts its settle time again, so
//     the next run waits for `settled`.
//   - The I/O cycles (step R2d; note "I/O cycles" of the block). A read,
//     WRU or vector cycle of the core sets `io_cmd` at the edge of its
//     microcycle: the clock after it (`ce_q`) stops the run with the cause
//     of the cycle, before the other stop conditions. A write sets
//     `io_wwait` in the last clock of its microcycle, before the edge: the
//     run stops in that clock, with the microcycle in progress. A write of
//     IO_REPLY_HI while the core waits loads the word and LATCH into
//     registers, and in the next clock gives `io_reply` for one clock, so
//     that the core takes the new values; the run then goes on. For a write,
//     the microcycle then ends. After a read, the next clock (`resume_q`)
//     checks the stop conditions of the microcycle as a `ce_q` does; the
//     next microcycle then waits for `settled`, as the first one of a run.
//     So the paths from the answer into the core have one clock and are
//     not in the multicycle set of the core (fpga/ks10/build.tcl).
//   - The device stops (step R2e; decisions 41, 42, 46, 47 and 48). After
//     the edge of a word, or after the answer to its read, WRU or vector
//     cycle, the core gives the conditions of a device stop from registers:
//     `dev_stop` = after & !io_cmd & !dev_done & (dev_doorbell | nicond &
//     (dev_due | dev_watch)). In that clock the run stops with CAUSE
//     DOORBELL, DEADLINE or CTY, in this order, and `dev_wait` sets. A
//     write of DEV_REPLY in the wait gives `dev_reply` in the next clock,
//     with `dev_reply_int10`; that clock clears `dev_wait`, and the next
//     clock (`resume_q`) checks the other stop conditions of the word. The
//     core sets `dev_done` at the reply, so the word has no second device
//     stop. A PL reset does not end the wait, as it does not end an I/O
//     wait (`io_cmd` is in the core).
//   - The writes in a wait (decision 48): the ports of the state, the
//     registers of the time base, CTRL.RUN, CTRL.STEP and CTRL.TICK need a
//     stopped core that does not wait (`acc_state`). GUEST needs a stopped
//     core with no microcycle in progress (`acc`): it is accepted in a read
//     and a device wait. BUS_REQ,
//     DEADLINE and CTY_WATCH need RUNNING 0, also in the wait of a write.
//     CTRL.MASTER_RESET needs `acc` and no device wait; in a read, WRU or
//     vector wait it ends the wait. The others are lost with BAD_WRITE.
//   - CTRL.STOP and CTRL.HALT_NOW from an accepted RUN or STEP to the end
//     of the run wait in `stop_req` and `halt_now_req` (`in_run`). An I/O
//     or device stop does not end the run: its wait for the answer is part
//     of the run. STOP waits in each clock of the run, except the clock in
//     which the run ends: there it has no effect. HALT_NOW waits in a
//     microcycle, in the clock of an I/O or device stop, and while the core
//     waits for the answer. In another clock of the run, HALT_NOW ends the
//     run at once. After the answer, the stop conditions of the microcycle
//     apply them. The master reset that ends a wait clears them.
//   - The time base (step R2f; decisions 62 to 65). TICK_MODE and the
//     increments are registers of this block, and the core (ks10_time)
//     takes them in each clock. A write of MSEC, MSEC_REM, TIME_REM or
//     TIME_LO goes to a staging register; the write of TIME_HI gives the
//     store `time_we` for one clock, with the staged values and the
//     written word. These writes, and those of TICK_MODE and of the
//     increments, follow the rule of the ports of the state (`acc_state`);
//     an increment is also lost in WALL. A PL reset changes none of them:
//     their loads are outside the branch of `rst`. A read of TIME_LO
//     latches TIME_HI; MSEC, MSEC_REM and TIME_REM have no latch.
//   - The signature and the trace (ks10_sig) take a microcycle after its
//     last wait (decision 49): `sample` is 1 in the clock that checks the
//     stop conditions if it finds no read, WRU, vector or device stop, and
//     in the clock of a master reset that ends a read, WRU or vector wait.
//
// The core has no reset (decision 14 of docs/pl-core.md). The PL reset
// `rst` clears the registers of the run control; it does not end a
// microcycle in progress. It does not clear the AXI state: the master of
// M_AXI_GP0 does not reset with the PL, so the slave must not lose a
// request. While `rst` is 1, ARREADY, AWREADY and WREADY are 0: a new
// request or a write beat waits for the end of the reset, and the R or B
// answer of a request in progress still comes.

// yosys reads a package import only at the level of the file.
/* verilator lint_off IMPORTSTAR */
import ks10_regmap_pkg::*;
/* verilator lint_on IMPORTSTAR */

module ks10_regs #(
    parameter logic [31:0] BUILD        = 32'h0,
    parameter logic [39:0] FILL         = 40'h0,
    parameter int          CYCLE_CLOCKS = 3,
    parameter int          CLK_MHZ      = 100,
    parameter int          FETCH        = 5
) (
    input  logic         clk,
    input  logic         rst,

    // AXI3 slave (M_AXI_GP0 of the PS). Only bits 19:0 of the address are used.
    input  logic [19:0]  awaddr,
    input  logic [11:0]  awid,
    input  logic [3:0]   awlen,
    input  logic         awvalid,
    output logic         awready,
    input  logic [31:0]  wdata,
    input  logic [3:0]   wstrb,
    input  logic         wlast,
    input  logic         wvalid,
    output logic         wready,
    output logic [11:0]  bid = '0,
    output logic [1:0]   bresp,
    output logic         bvalid,
    input  logic         bready,
    input  logic [19:0]  araddr,
    input  logic [11:0]  arid,
    input  logic [3:0]   arlen,
    input  logic         arvalid,
    output logic         arready,
    output logic [31:0]  rdata = '0,
    output logic [11:0]  rid = '0,
    output logic [1:0]   rresp,
    output logic         rlast,
    output logic         rvalid,
    input  logic         rready,

    output logic         irq,

    // The run control of the core.
    output logic         step,
    input  logic         busy,
    input  logic         ce,
    input  logic         settled,
    input  logic         nicond,
    // The state of the core after the last microcycle (ks10_core, o_*).
    input  logic [63:0]  cycles,
    input  logic [63:0]  instructions,
    input  logic [11:0]  upc,
    input  logic [3:0]   sp,
    input  logic [35:0]  dp,
    input  logic [9:0]   sc,
    input  logic [9:0]   fe,
    input  logic [12:0]  ir,
    input  logic [4:0]   xr,
    input  logic [5:0]   blocks,
    input  logic [35:0]  vma,
    input  logic [8:0]   vma_flags,
    input  logic [4:0]   cycle,
    input  logic [35:0]  mb,
    input  logic [17:0]  flags,
    input  logic [35:0]  apr_enables,
    input  logic [7:0]   apr_flags,
    input  logic [35:0]  pi,
    input  logic [3:0]   writes,
    input  logic [9:0]   ram_address,
    input  logic [21:0]  mem_address,
    input  logic [35:0]  ram_word,
    input  logic [7:0]   csl,
    input  logic [27:0]  latches,
    input  logic [4:0]   e603,
    // The I/O cycles of the core (ks10_core, ks10_bus): a read, WRU or
    // vector cycle waits for the answer, or a write waits before its edge;
    // the request, the data of a write and the bus state.
    input  logic         io_cmd,
    input  logic         io_wwait,
    input  logic [21:0]  req_address,
    input  logic         req_byte,
    input  logic         req_wru,
    input  logic         req_vector,
    input  logic [2:0]   req_level,
    input  logic [35:0]  io_data,
    input  logic [2:0]   bus,
    // The answer of the PS (IO_REPLY): a pulse, the word and LATCH.
    output logic         io_reply,
    output logic [35:0]  io_reply_word = '0,
    output logic         io_reply_latch = 1'b0,
    // The device stops (ks10_core, o_dev_*): the conditions after the edge
    // of a word, and the device time of the word (STOP_TIME). The registers
    // of the PS (DEADLINE, BUS_REQ, CTY_WATCH) and the answer (DEV_REPLY): a
    // pulse, and INT10.
    input  logic         dev_doorbell,
    input  logic         dev_due,
    input  logic         dev_watch,
    input  logic         dev_done,
    input  logic [63:0]  stop_time,
    output logic [63:0]  deadline = {DEADLINE_HI_RESET, DEADLINE_LO_RESET},
    output logic [6:0]   bus_req = 7'(BUS_REQ_RESET),
    output logic         watch_en = 1'b0,
    output logic [21:0]  watch_addr = '0,
    output logic         dev_reply,
    output logic         dev_reply_int10 = 1'b0,
    // The ports of the core.
    output logic         cram_we,
    output logic [10:0]  cram_addr,
    output logic [107:0] cram_wdata,
    input  logic [107:0] cram_rdata,
    output logic [8:0]   drom_addr,
    input  logic [35:0]  drom_rdata,
    output logic         ram_we,
    output logic [9:0]   ram_addr,
    output logic [35:0]  ram_wdata,
    input  logic [35:0]  ram_rdata,
    output logic         alu_we,
    output logic [4:0]   alu_index,
    output logic [39:0]  alu_wdata,
    input  logic [39:0]  alu_rdata,
    output logic [3:0]   stack_index,
    input  logic [11:0]  stack_rdata,
    output logic         flags_we,
    output logic [17:0]  flags_wdata,
    output logic         csl_we,
    output logic [6:0]   csl_wdata,
    output logic         tick,
    output logic         master_reset,
    // The page table (PAGE_TABLE): index 0 to 511.
    output logic         pt_we,
    output logic [8:0]   pt_addr,
    output logic [13:0]  pt_wdata,
    input  logic [13:0]  pt_rdata,
    // Port B of the guest memory and its wait clocks.
    output logic [15:0]  gmem_addr,
    output logic         gmem_we,
    output logic [35:0]  gmem_wdata,
    input  logic [35:0]  gmem_rdata,
    output logic [3:0]   mem_wait = '0,
    // The signature and the trace (ks10_sig): the strobe of a microcycle.
    output logic         sample,
    input  logic [31:0]  signature,
    output logic [11:0]  trace_addr,
    input  logic [31:0]  trace_rdata,
    // The time base of the core (ks10_time): the live counters, the event
    // (TICK_MODE), the increments of an event, and the store of the four
    // counters (decisions 36 and 62).
    input  logic [63:0]  time_ns,
    input  logic [15:0]  time_rem,
    input  logic [11:0]  msec,
    input  logic [29:0]  msec_rem,
    output logic [1:0]   tick_mode = 2'(TICK_MODE_RESET),
    output logic [19:0]  inc_q = 20'(INC_Q_RESET),
    output logic [15:0]  inc_r = 16'(INC_RD_RESET >> INC_RD_R_LSB),
    output logic [15:0]  inc_d = 16'(INC_RD_RESET >> INC_RD_D_LSB),
    output logic [11:0]  inc_a = 12'(INC_A_RESET),
    output logic [29:0]  inc_b = 30'(INC_B_RESET),
    output logic [29:0]  inc_m = 30'(INC_M_RESET),
    output logic         time_we,
    output logic [63:0]  time_wdata_ns,
    output logic [15:0]  time_wdata_ns_rem,
    output logic [11:0]  time_wdata_msec,
    output logic [29:0]  time_wdata_msec_rem,
    // Internal state for the formal proof (tb/ks10/ks10_regs_formal.sv):
    // {stop_req, resume_q, ce_q, halt_now_req, wv_q, irq_en.STOPPED,
    // dev_wait, the take of a reply (IO_REPLY_HI or DEV_REPLY), fresh,
    // bad_write, cause, step_mode, start_pending, running},
    // and {hold of MICROCYCLES_HI, rmux, wa, ra, rleft, rwait, AXI state,
    // CTRL.HALT_NOW of the write beat}, and {RUN_CLOCKS bits 63:32, the
    // hold registers of TIME_HI, STOP_TIME_HI, INSTRUCTIONS_HI and
    // RUN_CLOCKS_HI}. The system leaves them open.
    output logic [17:0]  dbg,
    output logic [114:0] dbg_axi,
    output logic [159:0] dbg_hold
);
    localparam logic [31:0] CAPS = (32'(CLK_MHZ)      << CAPS_CLK_MHZ_LSB)
                                 | (32'd10            << CAPS_TRACE_LOG2_LSB)
                                 | (32'(CYCLE_CLOCKS) << CAPS_CYCLE_CLOCKS_LSB)
                                 | (32'd1             << CAPS_MEM_BRAM_LSB);

    // ---- The AXI state: one request at a time ---------------------------------------
    localparam logic [2:0] S_IDLE = 3'd0, S_RFETCH = 3'd1, S_RDATA = 3'd2, S_WDATA = 3'd3,
                           S_WRESP = 3'd4;
    logic [2:0]  st = S_IDLE;
    logic [19:0] ra = '0, wa = '0;
    logic [3:0]  rleft = '0;
    logic [2:0]  rwait = '0;
    // The write beat of the last clock: offset and data.
    logic        wv_q = 1'b0;
    logic [19:0] wa_q = '0;
    logic [31:0] wd_q = '0;

    assign arready = !rst && st == S_IDLE;
    assign awready = !rst && st == S_IDLE && !arvalid;
    assign wready  = !rst && st == S_WDATA;
    logic reply_hold;
    assign bvalid  = st == S_WRESP && !reply_hold;
    assign rvalid  = st == S_RDATA;
    assign rlast   = rleft == 4'd0;
    assign rresp   = 2'b00;
    assign bresp   = 2'b00;

    wire [31:0] bmask = {{8{wstrb[3]}}, {8{wstrb[2]}}, {8{wstrb[1]}}, {8{wstrb[0]}}};

    // The 64-bit values: a read of _LO latches _HI.
    logic [31:0] hold_cycles = '0, hold_inst = '0, hold_clocks = '0, hold_stop = '0, hold_time = '0;
    logic [63:0] run_clocks = '0;
    logic [31:0] rmux = '0;
    logic        lo64;
    logic [63:0] v64;
    always_comb begin
        lo64 = 1'b1;
        case (32'(ra))
            MICROCYCLES_LO_OFFSET:  v64 = cycles;
            INSTRUCTIONS_LO_OFFSET: v64 = instructions;
            RUN_CLOCKS_LO_OFFSET:   v64 = run_clocks;
            STOP_TIME_LO_OFFSET:    v64 = stop_time;
            TIME_LO_OFFSET:         v64 = time_ns;
            default: begin
                v64 = '0;
                lo64 = 1'b0;
            end
        endcase
    end

    always_ff @(posedge clk) begin
        wv_q <= 1'b0;
        case (st)
            S_IDLE:
                if (arvalid && arready) begin
                    ra    <= {araddr[19:2], 2'b00};
                    rleft <= arlen;
                    rid   <= arid;
                    rwait <= 3'(FETCH - 1);
                    st    <= S_RFETCH;
                end else if (awvalid && awready) begin
                    wa  <= {awaddr[19:2], 2'b00};
                    bid <= awid;
                    st  <= S_WDATA;
                end
            S_RFETCH:
                if (rwait != 3'd0) rwait <= rwait - 3'd1;
                else begin
                    if (lo64) begin
                        rdata <= v64[31:0];
                        case (32'(ra))
                            MICROCYCLES_LO_OFFSET:  hold_cycles <= v64[63:32];
                            INSTRUCTIONS_LO_OFFSET: hold_inst <= v64[63:32];
                            RUN_CLOCKS_LO_OFFSET:   hold_clocks <= v64[63:32];
                            STOP_TIME_LO_OFFSET:    hold_stop <= v64[63:32];
                            TIME_LO_OFFSET:         hold_time <= v64[63:32];
                            default: ;
                        endcase
                    end else rdata <= rmux;
                    st <= S_RDATA;
                end
            S_RDATA:
                if (rready) begin
                    if (rleft == 4'd0) st <= S_IDLE;
                    else begin
                        rleft <= rleft - 4'd1;
                        ra    <= ra + 20'd4;
                        rwait <= 3'(FETCH - 1);
                        st    <= S_RFETCH;
                    end
                end
            S_WDATA:
                if (wvalid && wready) begin
                    wv_q <= 1'b1;
                    wa_q <= wa;
                    wd_q <= wdata & bmask;
                    wa   <= wa + 20'd4;
                    if (wlast) st <= S_WRESP;
                end
            S_WRESP: if (bvalid && bready) st <= S_IDLE;
            default: st <= S_IDLE;
        endcase
    end

    // The write burst ends at WLAST; the length is not needed.
    wire unused_ok = &{1'b0, awaddr[1:0], awlen, araddr[1:0]};

    // ---- The address of the stores: the write beat, else the read offset ------------
    logic [19:0] pa;
    assign pa = wv_q ? wa_q : ra;

    function automatic logic in_mem(input logic [19:0] a, input logic [31:0] off,
                                    input logic [31:0] depth);
        in_mem = (32'(a) & ~(4 * depth - 1)) == off;
    endfunction

    // The word index in a memory of the window.
    logic [12:0] k_cram;   // 4n + k
    logic [10:0] k_ram;    // 2n + k
    logic [9:0]  k_drom;
    logic [5:0]  k_alu;
    logic [8:0]  k_pt;
    logic [16:0] k_guest;
    assign k_cram  = pa[14:2];
    assign k_ram   = pa[12:2];
    assign k_drom  = pa[11:2];
    assign k_alu   = pa[7:2];
    assign k_pt    = pa[10:2];
    assign k_guest = pa[18:2];

    assign cram_addr   = k_cram[12:2];
    assign drom_addr   = k_drom[9:1];
    assign ram_addr    = k_ram[10:1];
    assign alu_index   = k_alu[5:1];
    assign stack_index = pa[5:2];
    assign pt_addr     = k_pt;
    assign gmem_addr   = k_guest[16:1];
    assign trace_addr  = pa[13:2];

    // ---- The read multiplexer: a register, in each clock ----------------------------
    /* verilator lint_off UNUSEDSIGNAL */
    function automatic logic [31:0] lo(input logic [35:0] w);
        lo = w[31:0];
    endfunction
    function automatic logic [31:0] hi(input logic [35:0] w);
        hi = {28'd0, w[35:32]};
    endfunction
    /* verilator lint_on UNUSEDSIGNAL */

    logic        running = 1'b0, fresh = 1'b1, bad_write = 1'b0;
    logic [4:0]  cause = '0;
    logic        dev_wait = 1'b0;
    logic [31:0] irq_en = '0, run_limit = '0;

    logic io_waiting;
    assign io_waiting = io_cmd || io_wwait;
    wire [31:0] status = (32'(running)    << STATUS_RUNNING_LSB)
                       | (32'(csl[7])     << STATUS_HALT_LOOP_LSB)
                       | (32'd1           << STATUS_QUEUE_EMPTY_LSB)
                       | (32'(bad_write)  << STATUS_BAD_WRITE_LSB)
                       | (32'(fresh)      << STATUS_FRESH_LSB)
                       | (32'(io_waiting) << STATUS_IO_WAIT_LSB)
                       | (32'(dev_wait)   << STATUS_DEV_WAIT_LSB)
                       | (32'(cause)      << STATUS_CAUSE_LSB);
    wire [31:0] io_request = (32'(req_address) << IO_REQUEST_ADDRESS_LSB)
                           | (32'(req_byte)    << IO_REQUEST_BYTE_LSB)
                           | (32'(req_level)   << IO_REQUEST_LEVEL_LSB)
                           | (32'(io_wwait)    << IO_REQUEST_WRITE_LSB)
                           | (32'(req_wru && !io_wwait)    << IO_REQUEST_WRU_LSB)
                           | (32'(req_vector && !io_wwait) << IO_REQUEST_VECTOR_LSB);

    logic [31:0] reg_read;
    always_comb begin
        case (32'(pa))
            ID_OFFSET:              reg_read = ID_VALUE;
            VERSION_OFFSET:         reg_read = VERSION_VALUE;
            BUILD_OFFSET:           reg_read = BUILD;
            CAPS_OFFSET:            reg_read = CAPS;
            IRQ_EN_OFFSET:          reg_read = irq_en;
            FILL_LO_OFFSET:         reg_read = FILL[31:0];
            FILL_HI_OFFSET:         reg_read = {24'd0, FILL[39:32]};
            RUN_LIMIT_OFFSET:       reg_read = run_limit;
            MEM_WAIT_OFFSET:        reg_read = {28'd0, mem_wait};
            FLAGS_OFFSET:           reg_read = {14'd0, flags};
            SIGNATURE_OFFSET:       reg_read = signature;
            STATUS_OFFSET:          reg_read = status;
            STOP_TIME_HI_OFFSET:    reg_read = hold_stop;
            INSTRUCTIONS_HI_OFFSET: reg_read = hold_inst;
            CSL_OFFSET:             reg_read = {25'd0, csl[6:0]};
            MICROCYCLES_HI_OFFSET:  reg_read = hold_cycles;
            RUN_CLOCKS_HI_OFFSET:   reg_read = hold_clocks;
            MEM_WORDS_OFFSET:       reg_read = MEM_WORDS_RESET;
            S_UPC_OFFSET:           reg_read = {12'd0, sp, 4'd0, upc};
            S_DP_LO_OFFSET:         reg_read = lo(dp);
            S_DP_HI_OFFSET:         reg_read = hi(dp);
            S_SC_FE_OFFSET:         reg_read = {6'd0, fe, 6'd0, sc};
            S_IR_XR_OFFSET:         reg_read = {2'd0, blocks, 3'd0, xr, 3'd0, ir};
            S_VMA_LO_OFFSET:        reg_read = lo(vma);
            S_VMA_HI_OFFSET:        reg_read = hi(vma);
            S_VMA_CYCLE_OFFSET:     reg_read = {11'd0, cycle, 7'd0, vma_flags};
            S_MB_LO_OFFSET:         reg_read = lo(mb);
            S_MB_HI_OFFSET:         reg_read = hi(mb);
            S_APR_EN_LO_OFFSET:     reg_read = lo(apr_enables);
            S_APR_EN_HI_OFFSET:     reg_read = hi(apr_enables);
            S_APR_OFFSET:           reg_read = {19'd0, e603, apr_flags};
            S_PI_LO_OFFSET:         reg_read = lo(pi);
            S_PI_HI_OFFSET:         reg_read = hi(pi);
            S_LOG_OFFSET:           reg_read = {6'd0, ram_address, 12'd0, writes};
            S_MEM_ADDRESS_OFFSET:   reg_read = {10'd0, mem_address};
            S_RAM_WORD_LO_OFFSET:   reg_read = lo(ram_word);
            S_RAM_WORD_HI_OFFSET:   reg_read = hi(ram_word);
            S_LATCHES_OFFSET:       reg_read = {4'd0, latches};
            S_BUS_OFFSET:           reg_read = {29'd0, bus};
            IO_REQUEST_OFFSET:      reg_read = io_request;
            IO_DATA_LO_OFFSET:      reg_read = lo(io_data);
            IO_DATA_HI_OFFSET:      reg_read = hi(io_data);
            BUS_REQ_OFFSET:         reg_read = {25'd0, bus_req};
            DEADLINE_LO_OFFSET:     reg_read = deadline[31:0];
            DEADLINE_HI_OFFSET:     reg_read = deadline[63:32];
            CTY_WATCH_OFFSET:       reg_read = (32'(watch_en)   << CTY_WATCH_ENABLE_LSB)
                                             | (32'(watch_addr) << CTY_WATCH_ADDRESS_LSB);
            TICK_MODE_OFFSET:       reg_read = {30'd0, tick_mode};
            MSEC_OFFSET:            reg_read = {20'd0, msec};
            MSEC_REM_OFFSET:        reg_read = {2'd0, msec_rem};
            TIME_REM_OFFSET:        reg_read = {16'd0, time_rem};
            TIME_HI_OFFSET:         reg_read = hold_time;
            INC_Q_OFFSET:           reg_read = {12'd0, inc_q};
            INC_RD_OFFSET:          reg_read = (32'(inc_d) << INC_RD_D_LSB) | (32'(inc_r) << INC_RD_R_LSB);
            INC_A_OFFSET:           reg_read = {20'd0, inc_a};
            INC_B_OFFSET:           reg_read = {2'd0, inc_b};
            INC_M_OFFSET:           reg_read = {2'd0, inc_m};
            default:                reg_read = 32'd0;
        endcase
    end

    // The reads without a clock (the RAM file, the 2901 registers, the
    // stack) take a register first, so that the path from the offset
    // through the LUTRAM and the multiplexer has two clocks of registers.
    logic [35:0] ram_rdata_q = '0;
    logic [39:0] alu_rdata_q = '0;
    logic [11:0] stack_rdata_q = '0;
    logic [13:0] pt_rdata_q = '0;
    always_ff @(posedge clk) begin
        ram_rdata_q <= ram_rdata;
        pt_rdata_q <= pt_rdata;
        alu_rdata_q <= alu_rdata;
        stack_rdata_q <= stack_rdata;
    end

    logic [31:0] mux;
    always_comb begin
        if (in_mem(pa, GUEST_OFFSET, GUEST_DEPTH))
            mux = k_guest[0] ? hi(gmem_rdata) : lo(gmem_rdata);
        else if (in_mem(pa, TRACE_OFFSET, TRACE_DEPTH))
            mux = trace_rdata;
        else if (in_mem(pa, CRAM_OFFSET, CRAM_DEPTH))
            case (k_cram[1:0])
                2'd0: mux = cram_rdata[31:0];
                2'd1: mux = cram_rdata[63:32];
                2'd2: mux = cram_rdata[95:64];
                default: mux = {20'd0, cram_rdata[107:96]};
            endcase
        else if (in_mem(pa, RAM_FILE_OFFSET, RAM_FILE_DEPTH))
            mux = k_ram[0] ? hi(ram_rdata_q) : lo(ram_rdata_q);
        else if (in_mem(pa, DROM_OFFSET, DROM_DEPTH))
            mux = k_drom[0] ? hi(drom_rdata) : lo(drom_rdata);
        else if (in_mem(pa, STACK_OFFSET, STACK_DEPTH))
            mux = {20'd0, stack_rdata_q};
        else if (in_mem(pa, PAGE_TABLE_OFFSET, PAGE_TABLE_DEPTH))
            mux = {18'd0, pt_rdata_q};
        else if (in_mem(pa, ALU_REGS_OFFSET, ALU_REGS_DEPTH))
            mux = k_alu[0] ? {24'd0, alu_rdata_q[39:32]} : alu_rdata_q[31:0];
        else mux = reg_read;
    end

    always_ff @(posedge clk) rmux <= mux;

    // ---- Writes ---------------------------------------------------------------------
    // A write of the state needs a stopped core that does not wait; GUEST
    // and the master reset need a stopped core with no microcycle in
    // progress; BUS_REQ, DEADLINE and CTY_WATCH need RUNNING 0. The clock
    // that finds a device stop counts as a clock of the wait (after a PL
    // reset in a microcycle, RUNNING can be 0 there).
    logic after, io_stop, dev_stop;
    logic acc, acc_state, dev_waiting;
    assign acc = !running && !busy;
    assign dev_waiting = dev_wait || dev_stop;
    assign acc_state = acc && !io_cmd && !dev_waiting;

    logic w_ctrl, w_state, w_state_reg, w_dev_reg, w_guest;
    assign w_ctrl = wv_q && 32'(wa_q) == CTRL_OFFSET;
    logic cmd_run, cmd_stop, cmd_step, cmd_tick, cmd_halt_now, cmd_master_reset;
    assign cmd_run      = w_ctrl && wd_q[CTRL_RUN_LSB];
    assign cmd_stop     = w_ctrl && wd_q[CTRL_STOP_LSB];
    assign cmd_step     = w_ctrl && wd_q[CTRL_STEP_LSB];
    assign cmd_tick     = w_ctrl && wd_q[CTRL_TICK_LSB];
    assign cmd_halt_now = w_ctrl && wd_q[CTRL_HALT_NOW_LSB];
    assign cmd_master_reset = w_ctrl && wd_q[CTRL_MASTER_RESET_LSB];

    logic in_alu, in_ram, in_cram, in_guest, in_pt;
    assign in_alu   = in_mem(wa_q, ALU_REGS_OFFSET, ALU_REGS_DEPTH);
    assign in_ram   = in_mem(wa_q, RAM_FILE_OFFSET, RAM_FILE_DEPTH);
    assign in_cram  = in_mem(wa_q, CRAM_OFFSET, CRAM_DEPTH);
    assign in_guest = in_mem(wa_q, GUEST_OFFSET, GUEST_DEPTH);
    assign in_pt    = in_mem(wa_q, PAGE_TABLE_OFFSET, PAGE_TABLE_DEPTH);
    assign w_guest = wv_q && in_guest;
    assign w_state_reg = wv_q && (32'(wa_q) == RUN_LIMIT_OFFSET || 32'(wa_q) == MEM_WAIT_OFFSET
                                  || 32'(wa_q) == FLAGS_OFFSET || 32'(wa_q) == CSL_OFFSET);
    assign w_state = (wv_q && (in_alu || in_ram || in_cram || in_pt)) || w_state_reg || cmd_run
                     || cmd_step || cmd_tick;
    assign w_dev_reg = wv_q && (32'(wa_q) == BUS_REQ_OFFSET || 32'(wa_q) == DEADLINE_LO_OFFSET
                                || 32'(wa_q) == DEADLINE_HI_OFFSET || 32'(wa_q) == CTY_WATCH_OFFSET);
    // The time base (decisions 62 and 63): TICK_MODE, the staging registers
    // of the counters, the store (TIME_HI) and the increments.
    logic w_tick_mode, w_tstage, w_time_hi, w_inc, w_time, wall;
    assign w_tick_mode = wv_q && 32'(wa_q) == TICK_MODE_OFFSET;
    assign w_tstage = wv_q && (32'(wa_q) == MSEC_OFFSET || 32'(wa_q) == MSEC_REM_OFFSET
                               || 32'(wa_q) == TIME_REM_OFFSET || 32'(wa_q) == TIME_LO_OFFSET);
    assign w_time_hi = wv_q && 32'(wa_q) == TIME_HI_OFFSET;
    assign w_inc = wv_q && (32'(wa_q) == INC_Q_OFFSET || 32'(wa_q) == INC_RD_OFFSET
                            || 32'(wa_q) == INC_A_OFFSET || 32'(wa_q) == INC_B_OFFSET
                            || 32'(wa_q) == INC_M_OFFSET);
    assign w_time = w_tick_mode || w_tstage || w_time_hi || w_inc;
    assign wall = tick_mode == TICK_MODE_MODE_WALL;

    // The accepted writes, and the lost ones. IO_REPLY_HI ends an I/O wait
    // and DEV_REPLY a device wait; at another time each is lost.
    logic st_ok, guest_ok, dev_ok, reset_ok, inc_ok, time_cfg_ok, w_lost;
    logic w_reply_hi, io_reply_take, io_reply_lost, w_dev_reply, dev_reply_take, dev_reply_lost;
    logic io_reply_pend = 1'b0, dev_reply_pend = 1'b0;
    assign st_ok    = wv_q && acc_state;
    assign guest_ok = wv_q && acc;
    assign dev_ok   = w_dev_reg && !running;
    assign inc_ok   = st_ok && w_inc && !wall;
    // The accepted writes of TICK_MODE and of the increments: they clear
    // FRESH, as the store does.
    assign time_cfg_ok = (st_ok && w_tick_mode) || inc_ok;
    assign reset_ok = cmd_master_reset && acc && !dev_waiting;
    assign w_reply_hi = wv_q && 32'(wa_q) == IO_REPLY_HI_OFFSET;
    assign io_reply_take = w_reply_hi && !running && io_waiting;
    assign io_reply_lost = w_reply_hi && !io_reply_take;
    assign io_reply = io_reply_pend;
    assign w_dev_reply = wv_q && 32'(wa_q) == DEV_REPLY_OFFSET;
    assign dev_reply_take = w_dev_reply && dev_wait;
    assign dev_reply_lost = w_dev_reply && !dev_reply_take;
    assign dev_reply = dev_reply_pend;
    assign w_lost = (w_state && !acc_state) || (w_guest && !acc) || (w_dev_reg && running)
                    || (cmd_master_reset && !reset_ok) || io_reply_lost || dev_reply_lost
                    || (w_time && !acc_state) || (w_inc && wall);
    // The write response of a reply waits for the clock after its pulse.
    assign reply_hold = io_reply_take || dev_reply_take || io_reply_pend || dev_reply_pend;

    logic [31:0] stage_lo = '0, reply_lo = '0, deadline_lo = '0;
    logic [31:0] cram_st0 = '0, cram_st1 = '0, cram_st2 = '0;
    // The staging registers of the store of the counters.
    logic [11:0] tstage_msec = '0;
    logic [29:0] tstage_msec_rem = '0;
    logic [15:0] tstage_rem = '0;
    logic [31:0] tstage_lo = '0;

    // In a memory, the even word goes to the staging register and the odd
    // word stores (the fourth word of a microword). ALU_REGS stores only
    // registers 0 to 16.
    assign cram_we  = st_ok && in_cram && k_cram[1:0] == 2'd3;
    assign ram_we   = st_ok && in_ram && k_ram[0];
    assign alu_we   = st_ok && in_alu && k_alu[0] && k_alu[5:1] <= 5'd16;
    assign gmem_we  = guest_ok && in_guest && k_guest[0];
    assign flags_we = st_ok && 32'(wa_q) == FLAGS_OFFSET;
    assign csl_we   = st_ok && 32'(wa_q) == CSL_OFFSET;
    assign tick     = st_ok && cmd_tick;
    assign master_reset = reset_ok;
    assign pt_we    = st_ok && in_pt;
    assign time_we  = st_ok && w_time_hi;

    assign cram_wdata  = {wd_q[11:0], cram_st2, cram_st1, cram_st0};
    assign ram_wdata   = {wd_q[3:0], stage_lo};
    assign alu_wdata   = {wd_q[7:0], stage_lo};
    assign gmem_wdata  = {wd_q[3:0], stage_lo};
    assign flags_wdata = wd_q[17:0];
    assign csl_wdata   = wd_q[6:0];
    assign pt_wdata    = wd_q[13:0];
    assign time_wdata_ns       = {wd_q, tstage_lo};
    assign time_wdata_ns_rem   = tstage_rem;
    assign time_wdata_msec     = tstage_msec;
    assign time_wdata_msec_rem = tstage_msec_rem;

    logic strobe;
    assign strobe = cram_we || ram_we || alu_we || gmem_we || flags_we || csl_we || tick
                    || master_reset || pt_we || time_we;

    // ---- The run control ------------------------------------------------------------
    logic start, step_mode = 1'b0, start_pending = 1'b0, stop_req = 1'b0, halt_now_req = 1'b0;
    logic ce_q = 1'b0, resume_q = 1'b0, hl_prev = 1'b0, limited = 1'b0;
    logic [31:0] limit_cnt = '0;
    // CTRL.STEP wins over CTRL.RUN if both are 1.
    assign start = (cmd_run || cmd_step) && acc_state;

    // The stop conditions after a microcycle (in the clock of ce_q, or of
    // resume_q after the answer to a read, WRU, vector or device stop). The
    // I/O cycle comes first, then the device stop: the core waits for the
    // answer of each.
    logic halt_stop, limit_stop, op_stop, stop_now, stop_here;
    logic io_write_stop;
    logic [4:0] cause_now;
    assign after      = ce_q || resume_q;
    assign io_stop    = io_cmd;
    assign dev_stop   = after && !io_cmd && !dev_done
                        && (dev_doorbell || (nicond && (dev_due || dev_watch)));
    assign halt_stop  = csl[7] && !hl_prev;
    assign limit_stop = !step_mode && limited && limit_cnt == 32'd0;
    assign op_stop    = halt_now_req || cmd_halt_now || (stop_req && (nicond || csl[7]));
    assign stop_now   = io_stop || dev_stop || halt_stop || limit_stop || op_stop;
    always_comb begin
        if (io_stop && req_wru) cause_now = STATUS_CAUSE_WRU;
        else if (io_stop && req_vector) cause_now = STATUS_CAUSE_VECTOR;
        else if (io_stop) cause_now = STATUS_CAUSE_IO_READ;
        else if (dev_stop && dev_doorbell) cause_now = STATUS_CAUSE_DOORBELL;
        else if (dev_stop && dev_due) cause_now = STATUS_CAUSE_DEADLINE;
        else if (dev_stop) cause_now = STATUS_CAUSE_CTY;
        else if (halt_stop) cause_now = STATUS_CAUSE_HALT;
        else if (limit_stop) cause_now = STATUS_CAUSE_LIMIT;
        else if (op_stop) cause_now = STATUS_CAUSE_OPERATOR;
        else cause_now = STATUS_CAUSE_STEP;
    end
    // The run ends in this clock: after a microcycle with a stop condition
    // or in step mode, or with HALT_NOW while no microcycle is in progress.
    // An I/O write stops it inside its microcycle.
    assign stop_here = running && !busy && (after ? step_mode || stop_now : cmd_halt_now);
    assign io_write_stop = running && busy && io_wwait;
    assign step = running && !busy && !cmd_halt_now
               && (start_pending ? settled : ce_q && !step_mode && !stop_now);
    // The run goes on after this clock: a STOP or HALT_NOW waits.
    logic in_run;
    assign in_run = io_waiting || dev_wait || (running && !stop_here) || dev_stop;
    // The signature takes the microcycle (decision 49).
    assign sample = (after && !io_stop && !dev_stop) || (master_reset && io_cmd);

    assign irq = irq_en[IRQ_EN_STOPPED_LSB] && !running;
    assign dbg_axi = {hold_cycles, rmux, wa, ra, rleft, rwait, st, cmd_halt_now};
    assign dbg_hold = {run_clocks[63:32], hold_time, hold_stop, hold_inst, hold_clocks};
    assign dbg = {stop_req, resume_q, ce_q, halt_now_req, wv_q, irq_en[IRQ_EN_STOPPED_LSB], dev_wait,
                  io_reply_take || dev_reply_take, fresh, bad_write, cause, step_mode, start_pending,
                  running};

    always_ff @(posedge clk) begin
        ce_q <= ce;
        // The clock after the answer to a read, WRU, vector or device stop
        // checks the stop conditions of the word, and gives its sample to
        // the signature. A PL reset does not lose it.
        resume_q <= (io_reply && io_cmd) || dev_reply;
        if (wv_q && 32'(wa_q) == IO_REPLY_LO_OFFSET) reply_lo <= wd_q;
        io_reply_pend <= io_reply_take;
        if (io_reply_take) begin
            if (io_cmd) io_reply_word <= {wd_q[3:0], reply_lo};
            io_reply_latch <= wd_q[IO_REPLY_HI_LATCH_LSB];
        end
        dev_reply_pend <= dev_reply_take;
        if (dev_reply_take) dev_reply_int10 <= wd_q[DEV_REPLY_INT10_LSB];
        // The device wait: from the clock that finds the stop to the pulse
        // of the reply. A PL reset does not end it.
        if (dev_stop) dev_wait <= 1'b1;
        if (dev_reply) dev_wait <= 1'b0;
        if (ce) begin
            hl_prev <= csl[7];
            if (limit_cnt != 32'd0) limit_cnt <= limit_cnt - 32'd1;
        end
        if (running) run_clocks <= run_clocks + 64'd1;
        if (step || strobe || time_cfg_ok) fresh <= 1'b0;
        if (w_lost) bad_write <= 1'b1;
        if (st_ok && in_cram && k_cram[1:0] == 2'd0) cram_st0 <= wd_q;
        if (st_ok && in_cram && k_cram[1:0] == 2'd1) cram_st1 <= wd_q;
        if (st_ok && in_cram && k_cram[1:0] == 2'd2) cram_st2 <= wd_q;
        if (((st_ok && (in_ram || in_alu)) || (guest_ok && in_guest)) && !wa_q[2]) stage_lo <= wd_q;
        if (dev_ok && 32'(wa_q) == DEADLINE_LO_OFFSET) deadline_lo <= wd_q;
        // The time base: a PL reset does not change it (decision 63).
        if (st_ok && w_tick_mode) tick_mode <= wd_q[1:0];
        if (st_ok && 32'(wa_q) == MSEC_OFFSET) tstage_msec <= wd_q[11:0];
        if (st_ok && 32'(wa_q) == MSEC_REM_OFFSET) tstage_msec_rem <= wd_q[29:0];
        if (st_ok && 32'(wa_q) == TIME_REM_OFFSET) tstage_rem <= wd_q[15:0];
        if (st_ok && 32'(wa_q) == TIME_LO_OFFSET) tstage_lo <= wd_q;
        if (inc_ok && 32'(wa_q) == INC_Q_OFFSET) inc_q <= wd_q[19:0];
        if (inc_ok && 32'(wa_q) == INC_RD_OFFSET) begin
            inc_r <= wd_q[15:0];
            inc_d <= wd_q[31:16];
        end
        if (inc_ok && 32'(wa_q) == INC_A_OFFSET) inc_a <= wd_q[11:0];
        if (inc_ok && 32'(wa_q) == INC_B_OFFSET) inc_b <= wd_q[29:0];
        if (inc_ok && 32'(wa_q) == INC_M_OFFSET) inc_m <= wd_q[29:0];
        if (step) start_pending <= 1'b0;
        if (rst) begin
            running       <= 1'b0;
            start_pending <= 1'b0;
            step_mode     <= 1'b0;
            stop_req      <= 1'b0;
            halt_now_req  <= 1'b0;
            irq_en        <= IRQ_EN_RESET;
            run_limit     <= RUN_LIMIT_RESET;
            mem_wait      <= 4'(MEM_WAIT_RESET);
            deadline      <= {DEADLINE_HI_RESET, DEADLINE_LO_RESET};
            bus_req       <= 7'(BUS_REQ_RESET);
            watch_en      <= 1'b0;
            watch_addr    <= '0;
        end else begin
            if (wv_q && 32'(wa_q) == IRQ_EN_OFFSET) irq_en <= wd_q & IRQ_EN_MASK;
            if (st_ok && 32'(wa_q) == RUN_LIMIT_OFFSET) run_limit <= wd_q;
            if (st_ok && 32'(wa_q) == MEM_WAIT_OFFSET) mem_wait <= wd_q[3:0];
            if (dev_ok && 32'(wa_q) == DEADLINE_HI_OFFSET) deadline <= {wd_q, deadline_lo};
            if (dev_ok && 32'(wa_q) == BUS_REQ_OFFSET) bus_req <= wd_q[6:0];
            if (dev_ok && 32'(wa_q) == CTY_WATCH_OFFSET) begin
                watch_en   <= wd_q[CTY_WATCH_ENABLE_LSB];
                watch_addr <= wd_q[21:0];
            end
            // The core loads E167 from BUS_REQ in the clock of a master
            // reset that ends a read wait; then BUS_REQ is 0 (decision 44).
            if (master_reset) bus_req <= '0;
            if (stop_here) begin
                running       <= 1'b0;
                start_pending <= 1'b0;
                cause         <= after ? cause_now : STATUS_CAUSE_OPERATOR;
                // The other stop conditions of the microcycle hold until
                // the I/O cycle or the device stop has its answer.
                if (!(after && (io_stop || dev_stop))) begin
                    stop_req     <= 1'b0;
                    halt_now_req <= 1'b0;
                end
            end
            if (io_write_stop) begin
                running <= 1'b0;
                cause   <= STATUS_CAUSE_IO_WRITE;
            end
            // The answer: the run goes on. After a read, WRU or vector
            // cycle the stop conditions of its microcycle come in the next
            // clock; a step ends there.
            if (io_reply) begin
                running  <= 1'b1;
                cause    <= STATUS_CAUSE_NONE;
            end
            // The answer to a device stop: the stop conditions of the word
            // come in the next clock, without a second device stop.
            if (dev_reply) begin
                running  <= 1'b1;
                cause    <= STATUS_CAUSE_NONE;
            end
            if (resume_q && !stop_here) start_pending <= 1'b1;
            if (in_run && cmd_halt_now) halt_now_req <= 1'b1;
            if (in_run && cmd_stop) stop_req <= 1'b1;
            // The master reset ends a wait for an answer (ks10_bus): the
            // stop requests of the run go with it.
            if (master_reset) begin
                stop_req     <= 1'b0;
                halt_now_req <= 1'b0;
            end
            if (start) begin
                running       <= 1'b1;
                step_mode     <= cmd_step;
                start_pending <= 1'b1;
                stop_req      <= 1'b0;
                halt_now_req  <= 1'b0;
                limit_cnt     <= run_limit;
                limited       <= run_limit != 32'd0;
                bad_write     <= 1'b0;
                cause         <= STATUS_CAUSE_NONE;
            end
        end
    end
endmodule
