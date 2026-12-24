// Formal properties of ks10_regs (rtl/ks10/ks10_regs.sv): the AXI3 slave on
// M_AXI_GP0, the port writes into the core and the run control (steps R1c,
// R2c, R2d, R2e and R2f of docs/pl-core.md). tb/ks10/ks10_regs.sby runs it.
//
// The board interface requires that the design answers each request in the
// register window; a request without an answer stops the PS. These
// properties show it for any address, length, ID and ready pattern of the
// master, and for a PL reset at any clock: the master of M_AXI_GP0 does not
// reset with the PL, so the model of the requests below keeps a request
// through a reset. The outputs of the core, the guest memory and the
// signature are free, with these assumptions on the core (ks10_seq):
//   - busy rises exactly in the clock after `step`, and only then;
//   - ce comes only while busy, after any number of clocks;
//   - busy falls in the clock after ce;
//   - settled is the idle count of ks10_seq: 0 for CYCLE_CLOCKS - 1 clocks
//     without a microcycle after ce, then 1;
//   - nicond and the doorbell (o_dev_doorbell) change only in the clock
//     after ce; the pending hit of the watch (o_dev_watch) only in the
//     clock after ce, the reply to a device stop or the master reset, and
//     the master reset clears it; the deadline compare (o_dev_due) is free;
//   - the flag of a served device stop (o_dev_done of ks10_seq) is 0 at
//     power on, sets in the clock after dev_reply, clears in the clock
//     after step or the master reset, and holds otherwise;
//   - an I/O write waits (io_wwait) only in a microcycle and without ce; it
//     holds until the clock after the answer (io_reply), then falls;
//   - a read, WRU or vector cycle waits (io_cmd) from the clock after a ce,
//     between microcycles; it holds until the clock after the answer or
//     the master reset, then falls.
// Properties:
//   - AXI: AWREADY and ARREADY when no request is in progress and no PL
//     reset; no handshake of AR, AW or W during a PL reset; one request at a
//     time; each R beat within FETCH + 1 clocks; RID is ARID; RLAST on beat
//     ARLEN only; BVALID 1 clock after WLAST, BID is AWID; R and B do not
//     change before READY; OKAY responses. These hold also during and
//     after a PL reset.
//   - P1: a port write into the core (the page table, CTRL.MASTER_RESET and
//     the store of the counters included) only while RUNNING is 0 and no
//     microcycle is in progress.
//   - P2: step only without a microcycle in progress, never in the clock of
//     a port write, never while a read, WRU or vector cycle waits; the
//     first step of a run only with settled.
//   - P3: a run of CTRL.STEP that ends without HALT_NOW and without a PL
//     reset had exactly one step; its I/O and device stops do not end it.
//   - P4: after a write of HALT_NOW in a run, RUNNING falls in the clock
//     after the end of the microcycle in progress, or 2 clocks after the
//     beat if no microcycle is in progress; at an I/O stop, after the
//     answer: (a) in the clock after the beat, the run ends at once if no
//     microcycle is in progress (in the clock of a read, WRU or vector
//     stop with the cause of the I/O cycle, and HALT_NOW waits as in (d)),
//     else HALT_NOW waits;
//     (b) a waiting HALT_NOW ends the run in the clock after the end of the
//     microcycle (ce_q), or after the answer to an I/O cycle (resume_q);
//     (c) a request of HALT_NOW or STOP waits only while the run goes on:
//     RUNNING is 1 or an I/O cycle waits; (d) a HALT_NOW or STOP written
//     while an I/O cycle waits, also in the clock of a read, WRU or vector
//     stop, waits; it holds until the answer, and the answer continues the
//     run with it, so (b) or (e) applies it; a request rises only in a
//     run; the master reset clears both; (e) a waiting STOP ends the run
//     after a microcycle with NICOND or HALT LOOP (spec/regmap.toml,
//     CTRL.STOP and CTRL.HALT_NOW). The proof has no bound on the length
//     of a microcycle.
//   - P5: CAUSE does not change while RUNNING stays 0, except by an
//     accepted start.
//   - P6: BAD_WRITE rises only in the clock after a write beat.
//   - P7: the interrupt is IRQ_EN.STOPPED and not RUNNING.
//   - P8: a read of X_HI after a read of X_LO gives bits 63:32 of the
//     value at that read of X_LO, for MICROCYCLES, INSTRUCTIONS,
//     RUN_CLOCKS, STOP_TIME and TIME (step R2f: each value has its own hold
//     register, so reads of the other _LO registers between them do not
//     change it).
//   - P9: FRESH never rises; it falls only at a step, a port write (the
//     store of the counters included), or an accepted write of TICK_MODE or
//     of an increment, and it falls at each of these.
//   - P10 (step R2d): the answer to the core (io_reply) comes only in the
//     clock after a write beat, while the core was stopped and an I/O
//     cycle waited; an I/O write in a run stops the run, and so does a
//     read, WRU or vector cycle at the end of its microcycle.
//   - P11 (step R2e, decision 48): the device stops.
//     (a) DEV_WAIT rises only in the clock after a check of the stop
//     conditions (ce_q or resume_q) with no read, WRU or vector cycle, no
//     served device stop of the word, and a doorbell, or NICOND with the
//     deadline or the watch; a run then stops with CAUSE DOORBELL,
//     DEADLINE or CTY in that order. DEV_WAIT falls only after the reply.
//     While DEV_WAIT is 1, RUNNING is 0 and no microcycle or I/O cycle is
//     in progress.
//     (b) The reply (dev_reply) comes only in the clock after a write beat
//     of DEV_REPLY in DEV_WAIT, with its INT10; the run then goes on, and
//     the next clock checks the stop conditions (resume_q).
//     (c) P4c and P4d with DEV_WAIT: a HALT_NOW or STOP in the clock that
//     decides a device stop, in each clock of DEV_WAIT (the clock of the
//     write of DEV_REPLY and its pulse clock included) waits, and the reply
//     continues the run with it.
//     (d) CTRL.RUN, CTRL.STEP and CTRL.MASTER_RESET are lost in DEV_WAIT
//     and set BAD_WRITE; the ports of the state are lost in each wait; a
//     run starts only from a stopped core that does not wait.
//     (e) A master reset in a read, WRU or vector wait gives the sample of
//     the signature, and BUS_REQ is 0 after each master reset. The load of
//     E167 at that master reset is in ks10_apr, outside this proof: the
//     selftest of tb_ks10_sys checks it.
//     (f) The write response of a reply (IO_REPLY_HI or DEV_REPLY) comes
//     only after its pulse; in the clock after the pulse, RUNNING is 1.
//   - P12 (decision 49): the signature takes each microcycle once: a
//     sample comes only for a microcycle that ended and has no sample yet,
//     and no microcycle starts or ends before the sample of the previous.
//   - P13 (step R2f, decisions 62 and 63): the time base registers. A beat
//     is accepted with `acc_state` of the block: RUNNING 0, no microcycle,
//     no read, WRU or vector wait, no DEV_WAIT and no device stop in that
//     clock; an increment also needs TICK_MODE not WALL.
//     (a) TICK_MODE and the increments take the value of each accepted
//     beat of their offset in the clock after it, masked to their fields,
//     also in the clock of a PL reset; at any other time they keep their
//     values (a PL reset alone does not change them).
//     (b) The same for the four staging registers of the store.
//     (c) The store (time_we) is 1 exactly in the clock after an accepted
//     beat of TIME_HI; its data are the staging registers and that beat.
//     P1, P2, P9 and P11d count it as a port write.
//     (d) A beat of one of the 11 registers that is not accepted sets
//     BAD_WRITE.
//     (e) P8 for TIME, STOP_TIME, INSTRUCTIONS and RUN_CLOCKS.
//     (f) A read of MSEC, MSEC_REM or TIME_REM gives, in its field, the
//     input in the clock in which the read multiplexer (rmux) takes it; a
//     read of TIME_LO gives bits 31:0 of the input in the clock in which
//     RDATA and the hold register load; a read of TICK_MODE or of an
//     increment gives its value.
//     The counters of the core are free inputs, as `cycles` is.
module ks10_regs_formal (
    input logic        clk,
    input logic        rst,
    input logic [19:0] awaddr, araddr,
    input logic [11:0] awid, arid,
    input logic [3:0]  awlen, arlen, wstrb,
    input logic        awvalid, wlast, wvalid, bready, arvalid, rready,
    input logic [31:0] wdata,
    // The core, the memory and the signature: free.
    input logic        busy, ce, settled, nicond,
    input logic [63:0] cycles, instructions,
    input logic [11:0] upc,
    input logic [3:0]  sp,
    input logic [35:0] dp, vma, mb, apr_enables, pi, ram_word,
    input logic [9:0]  sc, fe, ram_address,
    input logic [12:0] ir,
    input logic [4:0]  xr, cycle, e603,
    input logic [5:0]  blocks,
    input logic [8:0]  vma_flags,
    input logic [17:0] flags,
    input logic [7:0]  apr_flags, csl,
    input logic [3:0]  writes,
    input logic [21:0] mem_address,
    input logic [27:0] latches,
    input logic [107:0] cram_rdata,
    input logic [35:0] drom_rdata, ram_rdata, gmem_rdata,
    input logic [39:0] alu_rdata,
    input logic [11:0] stack_rdata,
    input logic [13:0] pt_rdata,
    input logic [31:0] signature, trace_rdata,
    // The I/O cycles of the core: free, with the assumptions above.
    input logic        io_cmd, io_wwait, req_byte, req_wru, req_vector,
    input logic [21:0] req_address,
    input logic [2:0]  req_level, bus,
    input logic [35:0] io_data,
    // The device stops of the core: free, with the assumptions above.
    input logic        dev_doorbell, dev_due, dev_watch, dev_done,
    input logic [63:0] stop_time,
    // The time base of the core: free.
    input logic [63:0] time_ns,
    input logic [15:0] time_rem,
    input logic [11:0] msec,
    input logic [29:0] msec_rem
);
    localparam int FETCH = 5;
    localparam int CC = 3;

    logic init = 1'b1, init2 = 1'b1;
    always_ff @(posedge clk) begin
        init <= 1'b0;
        init2 <= init;
    end
    always_comb if (init) assume(rst);

    logic        awready, wready, bvalid, arready, rvalid, rlast, irq, step;
    logic [11:0] bid, rid;
    logic [1:0]  bresp, rresp;
    logic [31:0] rdata;
    logic        cram_we, ram_we, alu_we, flags_we, csl_we, tick, gmem_we, master_reset, pt_we;
    logic [8:0]  pt_addr;
    logic [13:0] pt_wdata;
    logic [10:0] cram_addr;
    logic [107:0] cram_wdata;
    logic [8:0]  drom_addr;
    logic [9:0]  ram_addr;
    logic [35:0] ram_wdata, gmem_wdata;
    logic [4:0]  alu_index;
    logic [39:0] alu_wdata;
    logic [3:0]  stack_index, mem_wait;
    logic [17:0] flags_wdata;
    logic [6:0]  csl_wdata;
    logic [15:0] gmem_addr;
    logic [11:0] trace_addr;
    logic [17:0] dbg;
    logic [114:0] dbg_axi;
    logic        io_reply, io_reply_latch;
    logic [35:0] io_reply_word;
    logic [63:0] deadline;
    logic [6:0]  bus_req;
    logic        watch_en, dev_reply, dev_reply_int10, sample;
    logic [21:0] watch_addr;
    logic [1:0]  tick_mode;
    logic [19:0] inc_q;
    logic [15:0] inc_r, inc_d;
    logic [11:0] inc_a;
    logic [29:0] inc_b, inc_m;
    logic        time_we;
    logic [63:0] time_wdata_ns;
    logic [15:0] time_wdata_ns_rem;
    logic [11:0] time_wdata_msec;
    logic [29:0] time_wdata_msec_rem;
    logic [159:0] dbg_hold;

    ks10_regs #(.FETCH(FETCH), .CYCLE_CLOCKS(CC)) dut (
        .clk(clk), .rst(rst),
        .awaddr(awaddr), .awid(awid), .awlen(awlen), .awvalid(awvalid), .awready(awready),
        .wdata(wdata), .wstrb(wstrb), .wlast(wlast), .wvalid(wvalid), .wready(wready),
        .bid(bid), .bresp(bresp), .bvalid(bvalid), .bready(bready),
        .araddr(araddr), .arid(arid), .arlen(arlen), .arvalid(arvalid), .arready(arready),
        .rdata(rdata), .rid(rid), .rresp(rresp), .rlast(rlast), .rvalid(rvalid), .rready(rready),
        .irq(irq), .step(step), .busy(busy), .ce(ce), .settled(settled), .nicond(nicond),
        .cycles(cycles), .instructions(instructions), .upc(upc), .sp(sp), .dp(dp),
        .sc(sc), .fe(fe), .ir(ir), .xr(xr), .blocks(blocks), .vma(vma), .vma_flags(vma_flags),
        .cycle(cycle), .mb(mb), .flags(flags), .apr_enables(apr_enables), .apr_flags(apr_flags),
        .pi(pi), .writes(writes), .ram_address(ram_address), .mem_address(mem_address),
        .ram_word(ram_word), .csl(csl), .latches(latches), .e603(e603),
        .io_cmd(io_cmd), .io_wwait(io_wwait), .req_address(req_address), .req_byte(req_byte),
        .req_wru(req_wru), .req_vector(req_vector), .req_level(req_level), .io_data(io_data),
        .bus(bus), .io_reply(io_reply), .io_reply_word(io_reply_word),
        .io_reply_latch(io_reply_latch),
        .dev_doorbell(dev_doorbell), .dev_due(dev_due), .dev_watch(dev_watch), .dev_done(dev_done),
        .stop_time(stop_time), .deadline(deadline), .bus_req(bus_req), .watch_en(watch_en),
        .watch_addr(watch_addr), .dev_reply(dev_reply), .dev_reply_int10(dev_reply_int10),
        .sample(sample),
        .cram_we(cram_we), .cram_addr(cram_addr), .cram_wdata(cram_wdata), .cram_rdata(cram_rdata),
        .drom_addr(drom_addr), .drom_rdata(drom_rdata), .ram_we(ram_we), .ram_addr(ram_addr),
        .ram_wdata(ram_wdata), .ram_rdata(ram_rdata), .alu_we(alu_we), .alu_index(alu_index),
        .alu_wdata(alu_wdata), .alu_rdata(alu_rdata), .stack_index(stack_index),
        .stack_rdata(stack_rdata), .flags_we(flags_we), .flags_wdata(flags_wdata),
        .csl_we(csl_we), .csl_wdata(csl_wdata), .tick(tick), .master_reset(master_reset),
        .pt_we(pt_we), .pt_addr(pt_addr), .pt_wdata(pt_wdata), .pt_rdata(pt_rdata),
        .gmem_addr(gmem_addr),
        .gmem_we(gmem_we), .gmem_wdata(gmem_wdata), .gmem_rdata(gmem_rdata), .mem_wait(mem_wait),
        .signature(signature),
        .trace_addr(trace_addr), .trace_rdata(trace_rdata),
        .time_ns(time_ns), .time_rem(time_rem), .msec(msec), .msec_rem(msec_rem),
        .tick_mode(tick_mode), .inc_q(inc_q), .inc_r(inc_r), .inc_d(inc_d), .inc_a(inc_a),
        .inc_b(inc_b), .inc_m(inc_m), .time_we(time_we), .time_wdata_ns(time_wdata_ns),
        .time_wdata_ns_rem(time_wdata_ns_rem), .time_wdata_msec(time_wdata_msec),
        .time_wdata_msec_rem(time_wdata_msec_rem),
        .dbg(dbg), .dbg_axi(dbg_axi), .dbg_hold(dbg_hold)
    );

    logic running, first, step_mode, bad_write, fresh, irq_en0, wv_q;
    logic halt_now_req, stop_req, ce_q, resume_q, dev_wait, rtake;
    logic [4:0] cause;
    assign {stop_req, resume_q, ce_q, halt_now_req, wv_q, irq_en0, dev_wait, rtake, fresh, bad_write, cause,
            step_mode, first, running} = dbg;
    logic io_waits;
    assign io_waits = io_cmd || io_wwait;
    // The AXI state of the block, for the invariants that tie it to the
    // model of the requests below.
    logic [31:0] hold_cycles, rmux;
    logic [19:0] d_wa, d_ra;
    logic [3:0] d_rleft;
    logic [2:0] d_rwait, d_st;
    logic cmd_halt_now;
    assign {hold_cycles, rmux, d_wa, d_ra, d_rleft, d_rwait, d_st, cmd_halt_now} = dbg_axi;
    localparam logic [2:0] S_IDLE = 3'd0, S_RFETCH = 3'd1, S_RDATA = 3'd2, S_WDATA = 3'd3,
                           S_WRESP = 3'd4;
    logic strobe;
    assign strobe = cram_we || ram_we || alu_we || flags_we || csl_we || tick || gmem_we
                    || master_reset || pt_we || time_we;
    logic [31:0] run_clocks_hi, hold_time, hold_stop, hold_inst, hold_clocks;
    assign {run_clocks_hi, hold_time, hold_stop, hold_inst, hold_clocks} = dbg_hold;

    // ---- The core (ks10_seq) ------------------------------------------------------------
    logic [2:0] idle = 3'(CC - 1);
    always_ff @(posedge clk) begin
        if (ce) idle <= '0;
        else if (!busy && idle != 3'(CC - 1)) idle <= idle + 3'd1;
    end
    always_comb begin
        if (init) assume(!busy);
        assume(!ce || busy);
        assume(settled == (idle == 3'(CC - 1)));
    end
    always_ff @(posedge clk)
        if (!init) assume(busy == ($past(busy) ? !$past(ce) : $past(step)));
    // The I/O cycles and the device stops of the core.
    always_comb begin
        if (init) assume(!io_cmd && !io_wwait && !dev_done);
        if (io_wwait) assume(busy && !ce);
        if (io_cmd) assume(!busy);
    end
    always_ff @(posedge clk)
        if (!init) begin
            if (!$past(ce)) assume(dev_doorbell == $past(dev_doorbell) && nicond == $past(nicond));
            if ($past(master_reset)) assume(!dev_watch);
            else if (!$past(ce) && !$past(dev_reply)) assume(dev_watch == $past(dev_watch));
            if ($past(master_reset)) assume(!dev_done);
            else if ($past(dev_reply)) assume(dev_done);
            else if ($past(step)) assume(!dev_done);
            else assume(dev_done == $past(dev_done));
            if ($past(io_wwait) && !$past(io_reply)) assume(io_wwait);
            if ($past(io_reply)) assume(!io_wwait);
            if (io_cmd && !$past(io_cmd)) assume($past(ce));
            if ($past(io_cmd) && !$past(io_reply) && !$past(master_reset)) assume(io_cmd);
            if ($past(io_reply) || $past(master_reset)) assume(!io_cmd);
        end

    // ---- The master ---------------------------------------------------------------------
    // The master holds a request until its handshake, also during a PL reset.
    always_ff @(posedge clk)
        if (!init) begin
            if ($past(arvalid && !arready))
                assume(arvalid && araddr == $past(araddr) && arid == $past(arid) && arlen == $past(arlen));
            if ($past(awvalid && !awready))
                assume(awvalid && awaddr == $past(awaddr) && awid == $past(awid) && awlen == $past(awlen));
            if ($past(wvalid && !wready))
                assume(wvalid && wdata == $past(wdata) && wstrb == $past(wstrb) && wlast == $past(wlast));
        end

    // Model of the requests in progress.
    logic        rd_act = 1'b0, wr_act = 1'b0, w_end = 1'b0;
    logic [3:0]  r_len = '0, r_beat = '0, w_len = '0, w_beat = '0;
    logic [11:0] r_id = '0, w_id = '0;
    logic [3:0]  r_wait = '0;
    logic [2:0]  b_wait = '0;
    logic [19:0] r_addr = '0, w_addr = '0;
    // A PL reset does not end a request.
    always_ff @(posedge clk)
        begin
            if (arvalid && arready) begin
                rd_act <= 1'b1; r_len <= arlen; r_beat <= '0; r_id <= arid; r_wait <= '0;
                r_addr <= {araddr[19:2], 2'b00};
            end else if (rd_act) begin
                if (rvalid && rready) begin
                    r_beat <= r_beat + 1'b1;
                    r_addr <= r_addr + 20'd4;
                    r_wait <= '0;
                    if (rlast) rd_act <= 1'b0;
                end else if (!rvalid && r_wait != '1) r_wait <= r_wait + 1'b1;
            end
            if (awvalid && awready) begin
                wr_act <= 1'b1; w_len <= awlen; w_id <= awid; w_end <= 1'b0; b_wait <= '0;
                w_addr <= {awaddr[19:2], 2'b00};
            end
            if (wvalid && wready) begin
                w_beat <= w_beat + 1'b1;
                w_addr <= w_addr + 20'd4;
                if (wlast) begin w_end <= 1'b1; w_beat <= '0; end
            end
            if (wr_act && w_end && !bvalid && b_wait != '1) b_wait <= b_wait + 1'b1;
            if (bvalid && bready) begin wr_act <= 1'b0; w_end <= 1'b0; end
        end
    always_comb
        if (wvalid && wr_act) assume(wlast == (w_beat == w_len));

    // The write beats of the last clock that the properties of the waits
    // name: DEV_REPLY (and its INT10), CTRL.RUN or CTRL.STEP,
    // CTRL.MASTER_RESET, and CSL (a port of the state, for the covers of
    // P11d). Their effect comes in the clock after the beat (wv_q of the
    // block).
    logic dr_beat_q = 1'b0, dr_int10_q = 1'b0, run_beat_q = 1'b0, mr_beat_q = 1'b0;
    logic sp_beat_q = 1'b0;
    logic beat_ctrl;
    assign beat_ctrl = wvalid && wready && 32'(w_addr) == ks10_regmap_pkg::CTRL_OFFSET && wstrb[0];
    always_ff @(posedge clk) begin
        dr_beat_q  <= wvalid && wready && 32'(w_addr) == ks10_regmap_pkg::DEV_REPLY_OFFSET;
        dr_int10_q <= wdata[ks10_regmap_pkg::DEV_REPLY_INT10_LSB] && wstrb[0];
        run_beat_q <= beat_ctrl && (wdata[ks10_regmap_pkg::CTRL_RUN_LSB]
                                    || wdata[ks10_regmap_pkg::CTRL_STEP_LSB]);
        mr_beat_q  <= beat_ctrl && wdata[ks10_regmap_pkg::CTRL_MASTER_RESET_LSB];
        sp_beat_q  <= wvalid && wready && 32'(w_addr) == ks10_regmap_pkg::CSL_OFFSET;
    end

    // ---- The run control ----------------------------------------------------------------
    // A write beat of HALT_NOW to CTRL; the steps of a run.
    logic hn_beat;
    assign hn_beat = wvalid && wready && 32'(w_addr) == ks10_regmap_pkg::CTRL_OFFSET && wstrb[0]
                     && wdata[ks10_regmap_pkg::CTRL_HALT_NOW_LSB];
    // CTRL.STOP of the write beat of the last clock.
    logic st_beat, cmd_stop = 1'b0;
    assign st_beat = wvalid && wready && 32'(w_addr) == ks10_regmap_pkg::CTRL_OFFSET && wstrb[0]
                     && wdata[ks10_regmap_pkg::CTRL_STOP_LSB];
    always_ff @(posedge clk) cmd_stop <= st_beat && !rst;
    logic hn_seen = 1'b0, rst_seen = 1'b0;
    logic [1:0] steps = '0;
    // A run goes on through its I/O and device stops.
    always_ff @(posedge clk) begin
        if (!running && !io_waits && !dev_wait) begin
            hn_seen <= 1'b0;
            rst_seen <= 1'b0;
            steps <= '0;
        end else begin
            if (hn_beat) hn_seen <= 1'b1;
            if (rst) rst_seen <= 1'b1;
            if (step && steps != 2'd3) steps <= steps + 2'd1;
        end
    end

    // The device stop of the block (decision 48), from its inputs.
    logic dev_stop_f;
    assign dev_stop_f = (ce_q || resume_q) && !io_cmd && !dev_done
                        && (dev_doorbell || (nicond && (dev_due || dev_watch)));
    logic [4:0] dev_cause;
    assign dev_cause = dev_doorbell ? ks10_regmap_pkg::STATUS_CAUSE_DOORBELL
                     : dev_due ? ks10_regmap_pkg::STATUS_CAUSE_DEADLINE
                     : ks10_regmap_pkg::STATUS_CAUSE_CTY;
    // The take of a reply one and two clocks ago (P11f).
    logic rtake_1 = 1'b0, rtake_2 = 1'b0;
    always_ff @(posedge clk) begin
        rtake_1 <= rtake;
        rtake_2 <= rtake_1;
    end
    // P12: a microcycle ended, and the signature has not taken it yet.
    logic owed = 1'b0;
    always_ff @(posedge clk)
        if (ce) owed <= 1'b1;
        else if (sample) owed <= 1'b0;

    // P8: the latched high half of each 64-bit value with a hold register:
    // MICROCYCLES, and (P13e) INSTRUCTIONS, RUN_CLOCKS, STOP_TIME and TIME.
    logic [31:0] exp_hi = '0, exp_hi_inst = '0, exp_hi_clocks = '0, exp_hi_stop = '0,
                 exp_hi_time = '0;
    logic exp_ok = 1'b0, exp_ok_inst = 1'b0, exp_ok_clocks = 1'b0, exp_ok_stop = 1'b0,
          exp_ok_time = 1'b0;
    // The read register takes the word of a beat at the end of the clock
    // with AXI state RFETCH and rwait 0.
    logic cap;
    assign cap = d_st == S_RFETCH && d_rwait == 3'd0;
    always_ff @(posedge clk) begin
        if (rst) begin
            exp_ok <= 1'b0;
            exp_ok_inst <= 1'b0;
            exp_ok_clocks <= 1'b0;
            exp_ok_stop <= 1'b0;
            exp_ok_time <= 1'b0;
        end else if (cap) begin
            if (32'(d_ra) == ks10_regmap_pkg::MICROCYCLES_LO_OFFSET) begin
                exp_hi <= cycles[63:32];
                exp_ok <= 1'b1;
            end
            if (32'(d_ra) == ks10_regmap_pkg::INSTRUCTIONS_LO_OFFSET) begin
                exp_hi_inst <= instructions[63:32];
                exp_ok_inst <= 1'b1;
            end
            if (32'(d_ra) == ks10_regmap_pkg::RUN_CLOCKS_LO_OFFSET) begin
                exp_hi_clocks <= run_clocks_hi;
                exp_ok_clocks <= 1'b1;
            end
            if (32'(d_ra) == ks10_regmap_pkg::STOP_TIME_LO_OFFSET) begin
                exp_hi_stop <= stop_time[63:32];
                exp_ok_stop <= 1'b1;
            end
            if (32'(d_ra) == ks10_regmap_pkg::TIME_LO_OFFSET) begin
                exp_hi_time <= time_ns[63:32];
                exp_ok_time <= 1'b1;
            end
        end
    end

    // ---- P13: the time base registers ----------------------------------------------------
    // The write beat of the last clock, as the block sees it in `wv_q`: its
    // offset and its data with WSTRB.
    logic        b_v = 1'b0;
    logic [19:0] b_off = '0;
    logic [31:0] b_data = '0;
    always_ff @(posedge clk) begin
        b_v    <= wvalid && wready;
        b_off  <= w_addr;
        b_data <= wdata & {{8{wstrb[3]}}, {8{wstrb[2]}}, {8{wstrb[1]}}, {8{wstrb[0]}}};
    end
    function automatic logic at(input logic [19:0] a, input logic [31:0] off);
        at = 32'(a) == off;
    endfunction
    logic b_tm, b_inc, b_stage, b_hi, b_time, acc_h, wall, b_inc_ok, b_cfg_ok;
    assign b_tm    = b_v && at(b_off, ks10_regmap_pkg::TICK_MODE_OFFSET);
    assign b_inc   = b_v && (at(b_off, ks10_regmap_pkg::INC_Q_OFFSET) || at(b_off, ks10_regmap_pkg::INC_RD_OFFSET)
                             || at(b_off, ks10_regmap_pkg::INC_A_OFFSET) || at(b_off, ks10_regmap_pkg::INC_B_OFFSET)
                             || at(b_off, ks10_regmap_pkg::INC_M_OFFSET));
    assign b_stage = b_v && (at(b_off, ks10_regmap_pkg::MSEC_OFFSET) || at(b_off, ks10_regmap_pkg::MSEC_REM_OFFSET)
                             || at(b_off, ks10_regmap_pkg::TIME_REM_OFFSET)
                             || at(b_off, ks10_regmap_pkg::TIME_LO_OFFSET));
    assign b_hi    = b_v && at(b_off, ks10_regmap_pkg::TIME_HI_OFFSET);
    assign b_time  = b_tm || b_inc || b_stage || b_hi;
    // The rule of the ports of the state (acc_state of the block).
    assign acc_h   = !running && !busy && !io_cmd && !dev_wait && !dev_stop_f;
    assign wall    = tick_mode == ks10_regmap_pkg::TICK_MODE_MODE_WALL;
    assign b_inc_ok = b_inc && acc_h && !wall;
    assign b_cfg_ok = (b_tm && acc_h) || b_inc_ok;
    // P13f: the live counters in the field of their register, for the
    // offset of the read; and the word of TICK_MODE or of an increment.
    function automatic logic live(input logic [19:0] a);
        live = at(a, ks10_regmap_pkg::MSEC_OFFSET) || at(a, ks10_regmap_pkg::MSEC_REM_OFFSET)
               || at(a, ks10_regmap_pkg::TIME_REM_OFFSET);
    endfunction
    logic [31:0] live_w, cfg_w;
    always_comb begin
        if (at(d_ra, ks10_regmap_pkg::MSEC_OFFSET)) live_w = {20'd0, msec};
        else if (at(d_ra, ks10_regmap_pkg::MSEC_REM_OFFSET)) live_w = {2'd0, msec_rem};
        else live_w = {16'd0, time_rem};
        if (at(d_ra, ks10_regmap_pkg::TICK_MODE_OFFSET)) cfg_w = {30'd0, tick_mode};
        else if (at(d_ra, ks10_regmap_pkg::INC_Q_OFFSET)) cfg_w = {12'd0, inc_q};
        else if (at(d_ra, ks10_regmap_pkg::INC_RD_OFFSET)) cfg_w = {inc_d, inc_r};
        else if (at(d_ra, ks10_regmap_pkg::INC_A_OFFSET)) cfg_w = {20'd0, inc_a};
        else if (at(d_ra, ks10_regmap_pkg::INC_B_OFFSET)) cfg_w = {2'd0, inc_b};
        else cfg_w = {2'd0, inc_m};
    end
    function automatic logic cfg(input logic [19:0] a);
        cfg = at(a, ks10_regmap_pkg::TICK_MODE_OFFSET) || at(a, ks10_regmap_pkg::INC_Q_OFFSET)
              || at(a, ks10_regmap_pkg::INC_RD_OFFSET) || at(a, ks10_regmap_pkg::INC_A_OFFSET)
              || at(a, ks10_regmap_pkg::INC_B_OFFSET) || at(a, ks10_regmap_pkg::INC_M_OFFSET);
    endfunction
    // The live word of the clock before, and its copy at the capture.
    logic [31:0] live_q = '0, live_cap = '0, tlo_cap = '0;
    always_ff @(posedge clk) begin
        live_q <= live_w;
        if (cap) begin
            live_cap <= live_q;
            tlo_cap <= time_ns[31:0];
        end
    end
    // The covers of the reads of TIME_HI after reads of TIME_LO and
    // STOP_TIME_LO, in each order (P13e), and of a write after a PL reset.
    logic [1:0] seq_ts = '0, seq_st = '0;
    logic rst_seen_ever = 1'b0;
    always_ff @(posedge clk) begin
        if (rst) rst_seen_ever <= 1'b1;
        if (cap && at(d_ra, ks10_regmap_pkg::TIME_LO_OFFSET)) seq_ts <= 2'd1;
        else if (cap && at(d_ra, ks10_regmap_pkg::STOP_TIME_LO_OFFSET) && seq_ts == 2'd1) seq_ts <= 2'd2;
        if (cap && at(d_ra, ks10_regmap_pkg::STOP_TIME_LO_OFFSET)) seq_st <= 2'd1;
        else if (cap && at(d_ra, ks10_regmap_pkg::TIME_LO_OFFSET) && seq_st == 2'd1) seq_st <= 2'd2;
    end

    // ---- Properties ---------------------------------------------------------------------
    always_comb
        if (!init) begin
            // AXI, also during a PL reset.
            if (rst) assert(!arready && !awready && !wready);
            if (!rd_act && !wr_act && !rst) assert(arready);
            if (!rd_act && !wr_act && !arvalid && !rst) assert(awready);
            if (!rd_act) assert(!rvalid);
            if (!wr_act) assert(!wready && !bvalid);
            if (wr_act && !w_end && !rst) assert(wready);
            if (wr_act && !w_end) assert(!bvalid);
            if (rd_act || wr_act) assert(!arready && !awready);
            assert(!(rd_act && wr_act));
            assert(r_wait <= 4'(FETCH));
            assert(b_wait <= 3'd2);
            if (rvalid) assert(rid == r_id && rlast == (r_beat == r_len) && rresp == 2'b00);
            if (bvalid) assert(bid == w_id && bresp == 2'b00 && w_end);
            // P8
            if (rvalid && 32'(r_addr) == ks10_regmap_pkg::MICROCYCLES_HI_OFFSET && exp_ok) assert(rdata == exp_hi);
            // Invariants that tie the AXI state of the block to the model of
            // the requests (they make the properties inductive).
            assert(rd_act == (d_st == S_RFETCH || d_st == S_RDATA));
            assert((wr_act && !w_end) == (d_st == S_WDATA));
            assert((wr_act && w_end) == (d_st == S_WRESP));
            if (rd_act) assert(d_ra == r_addr && d_rleft == r_len - r_beat && rid == r_id);
            if (wr_act) assert(bid == w_id);
            if (wr_act && !w_end) assert(d_wa == w_addr);
            if (d_st == S_RFETCH) assert(32'(r_wait) + 32'(d_rwait) == FETCH - 1 && !wv_q);
            if (d_st == S_RDATA) assert(r_wait == 4'(FETCH));
            assert(d_st <= S_WRESP);
            if (exp_ok) assert(hold_cycles == exp_hi);
            if (d_st == S_RFETCH && d_rwait <= 3'(FETCH - 2)
                && 32'(d_ra) == ks10_regmap_pkg::MICROCYCLES_HI_OFFSET)
                assert(rmux == hold_cycles);
            if (d_st == S_RDATA && 32'(d_ra) == ks10_regmap_pkg::MICROCYCLES_HI_OFFSET)
                assert(rdata == hold_cycles);
            // P13e: P8 for INSTRUCTIONS, RUN_CLOCKS, STOP_TIME and TIME.
            if (rvalid && at(r_addr, ks10_regmap_pkg::INSTRUCTIONS_HI_OFFSET) && exp_ok_inst)
                assert(rdata == exp_hi_inst);
            if (rvalid && at(r_addr, ks10_regmap_pkg::RUN_CLOCKS_HI_OFFSET) && exp_ok_clocks)
                assert(rdata == exp_hi_clocks);
            if (rvalid && at(r_addr, ks10_regmap_pkg::STOP_TIME_HI_OFFSET) && exp_ok_stop)
                assert(rdata == exp_hi_stop);
            if (rvalid && at(r_addr, ks10_regmap_pkg::TIME_HI_OFFSET) && exp_ok_time)
                assert(rdata == exp_hi_time);
            if (exp_ok_inst) assert(hold_inst == exp_hi_inst);
            if (exp_ok_clocks) assert(hold_clocks == exp_hi_clocks);
            if (exp_ok_stop) assert(hold_stop == exp_hi_stop);
            if (exp_ok_time) assert(hold_time == exp_hi_time);
            if (d_st == S_RFETCH && d_rwait <= 3'(FETCH - 2)) begin
                if (at(d_ra, ks10_regmap_pkg::INSTRUCTIONS_HI_OFFSET)) assert(rmux == hold_inst);
                if (at(d_ra, ks10_regmap_pkg::RUN_CLOCKS_HI_OFFSET)) assert(rmux == hold_clocks);
                if (at(d_ra, ks10_regmap_pkg::STOP_TIME_HI_OFFSET)) assert(rmux == hold_stop);
                if (at(d_ra, ks10_regmap_pkg::TIME_HI_OFFSET)) assert(rmux == hold_time);
            end
            if (d_st == S_RDATA) begin
                if (at(d_ra, ks10_regmap_pkg::INSTRUCTIONS_HI_OFFSET)) assert(rdata == hold_inst);
                if (at(d_ra, ks10_regmap_pkg::RUN_CLOCKS_HI_OFFSET)) assert(rdata == hold_clocks);
                if (at(d_ra, ks10_regmap_pkg::STOP_TIME_HI_OFFSET)) assert(rdata == hold_stop);
                if (at(d_ra, ks10_regmap_pkg::TIME_HI_OFFSET)) assert(rdata == hold_time);
            end
            // P13f: the live counters, TIME_LO, TICK_MODE and the increments.
            if (d_st == S_RFETCH && d_rwait <= 3'(FETCH - 2) && live(d_ra)) assert(rmux == live_q);
            if (d_st == S_RDATA && live(d_ra)) assert(rdata == live_cap);
            if (d_st == S_RDATA && at(d_ra, ks10_regmap_pkg::TIME_LO_OFFSET)) assert(rdata == tlo_cap);
            if (d_st == S_RFETCH && d_rwait <= 3'(FETCH - 2) && cfg(d_ra)) assert(rmux == cfg_w);
            if (d_st == S_RDATA && cfg(d_ra)) assert(rdata == cfg_w);
            // P13c: the store, exactly in the clock after an accepted beat of
            // TIME_HI, with that beat as bits 63:32 of TIME.
            assert(time_we == (b_hi && acc_h));
            if (time_we) assert(time_wdata_ns[63:32] == b_data);
        end
    always_comb
        if (!init && !rst) begin
            // P1
            if (strobe) assert(!running && !busy);
            // P2
            if (step) assert(!busy && !strobe && !io_cmd && !dev_wait);
            if (step && first) assert(settled);
            // P7
            assert(irq == (irq_en0 && !running));
            // P4c: a HALT_NOW waits only for the end of a microcycle, or for
            // the answer to an I/O cycle.
            if (halt_now_req && running && !busy) assert(ce_q || resume_q);
            if (halt_now_req || stop_req) assert(running || io_waits || dev_wait);
            // P11a: no run, microcycle or I/O cycle in DEV_WAIT.
            if (dev_wait) assert(!running && !busy && !io_waits);
            // P11d: the ports of the state are lost in each wait; the
            // master reset in the wait of a write and in DEV_WAIT.
            if (dev_wait || io_waits)
                assert(!(cram_we || ram_we || alu_we || flags_we || csl_we || tick || pt_we || time_we));
            if (dev_wait || io_wwait) assert(!master_reset);
            // P11e: the signature takes the microcycle of a read, WRU or
            // vector wait that a master reset ends.
            if (master_reset && io_cmd) assert(sample);
            // P11f: the write response of a reply waits for its pulse.
            if (rtake || rtake_1) assert(!bvalid);
            // P12
            if (sample) assert(owed);
            if (ce) assert(!owed);
            if (step) assert(!owed || sample);
        end

    // R and B hold until READY, also through a PL reset.
    always_ff @(posedge clk)
        if (!init) begin
            if ($past(rvalid && !rready))
                assert(rvalid && rdata == $past(rdata) && rlast == $past(rlast) && rid == $past(rid));
            if ($past(bvalid && !bready)) assert(bvalid && bid == $past(bid));
        end
    always_ff @(posedge clk)
        if (!init && !$past(rst) && !rst) begin
            // P3
            if ($past(running) && !running && $past(step_mode) && !$past(hn_seen)
                && !$past(rst_seen))
                assert($past(steps) == 2'd1);
            if (running && step_mode) assert(steps <= 2'd1);
            // P4a: the beat of HALT_NOW is CTRL.HALT_NOW in the next clock;
            // then the run ends at once, or at the end of the microcycle in
            // progress.
            assert(cmd_halt_now == ($past(hn_beat) && !$past(rst)));
            if ($past(cmd_halt_now && running && !busy)) assert(!running);
            if ($past(cmd_halt_now && running && busy)) assert(halt_now_req);
            // P4b: HALT_NOW at the end of a microcycle, or after the answer
            // to an I/O cycle, stops the run.
            if ($past(halt_now_req && running && !busy && (ce_q || resume_q))) assert(!running);
            // P4d: a HALT_NOW or STOP in an I/O wait, also in the clock of
            // a read, WRU or vector stop, waits until the answer; the
            // answer continues the run with it. A request rises only in a
            // run. The master reset clears both.
            if ($past(cmd_halt_now && io_waits && !master_reset)) assert(halt_now_req);
            if ($past(cmd_stop && io_waits && !master_reset)) assert(stop_req);
            if ($past(cmd_stop && running && busy)) assert(stop_req);
            if ($past(halt_now_req && io_waits && !io_reply && !master_reset)) assert(halt_now_req);
            if ($past(stop_req && io_waits && !io_reply && !master_reset)) assert(stop_req);
            if ($past(halt_now_req && io_reply)) assert(halt_now_req && running);
            if ($past(stop_req && io_reply)) assert(stop_req && running);
            if ($past(io_reply && io_cmd)) assert(resume_q && !busy);
            if (halt_now_req && !$past(halt_now_req)) assert($past(running || io_waits || dev_wait || dev_stop_f));
            if (stop_req && !$past(stop_req)) assert($past(running || io_waits || dev_wait || dev_stop_f));
            if ($past(master_reset)) assert(!halt_now_req && !stop_req);
            // P4e: a waiting STOP ends the run after a microcycle with
            // NICOND or HALT LOOP.
            if ($past(stop_req && running && !busy && (ce_q || resume_q) && (nicond || csl[7])))
                assert(!running);
            // P5
            if (!$past(running) && !running) assert(cause == $past(cause));
            // P6
            if (bad_write && !$past(bad_write)) assert($past(wv_q));
            // P10
            if (io_reply) assert($past(wv_q) && !$past(running) && $past(io_waits));
            if ($past(running && io_wwait)) assert(!running);
            if ($past(running && ce_q && io_cmd)) assert(!running);
            // P11a: DEV_WAIT comes only after a word with a device
            // condition, with the cause in the order of decision 48; it
            // ends only with the reply.
            if (dev_wait && !$past(dev_wait)) assert($past(dev_stop_f));
            if (dev_wait && !$past(dev_wait) && $past(running))
                assert(!running && cause == $past(dev_cause));
            if (!dev_wait && $past(dev_wait)) assert($past(dev_reply));
            // P11b: the reply to a device stop.
            if (dev_reply)
                assert($past(wv_q) && $past(dr_beat_q) && $past(dev_wait) && !$past(running)
                       && dev_reply_int10 == $past(dr_int10_q));
            if ($past(dev_reply)) assert(running && resume_q && !dev_wait);
            // P11c: HALT_NOW and STOP wait in the clock that decides a
            // device stop and in each clock of DEV_WAIT; the reply continues
            // the run with them.
            if ($past(cmd_halt_now && (dev_wait || dev_stop_f) && !master_reset)) assert(halt_now_req);
            if ($past(cmd_stop && (dev_wait || dev_stop_f) && !master_reset)) assert(stop_req);
            if ($past(halt_now_req && dev_stop_f && !master_reset)) assert(halt_now_req);
            if ($past(stop_req && dev_stop_f && !master_reset)) assert(stop_req);
            if ($past(halt_now_req && dev_wait)) assert(halt_now_req);
            if ($past(stop_req && dev_wait)) assert(stop_req);
            if ($past(halt_now_req && dev_reply)) assert(halt_now_req && running);
            if ($past(stop_req && dev_reply)) assert(stop_req && running);
            // P11d: RUN, STEP and MASTER_RESET in DEV_WAIT, and RUN and STEP
            // in an I/O wait, are lost with BAD_WRITE; a run rises only by
            // a start of a stopped core that does not wait, or by a reply.
            if ($past(run_beat_q && wv_q && (dev_wait || io_waits))) assert(bad_write);
            if ($past(mr_beat_q && wv_q && dev_wait)) assert(bad_write);
            if (running && !$past(running))
                assert($past(io_reply) || $past(dev_reply)
                       || ($past(run_beat_q && wv_q) && !$past(busy || io_cmd || dev_wait)));
            // P11e
            if ($past(master_reset)) assert(bus_req == 7'd0);
            // P11f: RUNNING in the clock after the pulse of a reply.
            if (rtake_2 && !$past(rst)) assert(running);
            // P9 (with P13c): FRESH falls only at a step, a port write or an
            // accepted write of TICK_MODE or of an increment, and it falls
            // at each of them.
            assert(!(fresh && !$past(fresh)));
            if (!fresh && $past(fresh)) assert($past(step) || $past(strobe) || $past(b_cfg_ok));
            if ($past(step || strobe || b_cfg_ok)) assert(!fresh);
        end

    // P13a, b, d: also through a PL reset.
    always_ff @(posedge clk)
        if (!init) begin
            // (a) TICK_MODE and the increments.
            if ($past(b_tm && acc_h)) assert(tick_mode == $past(b_data[1:0]));
            else assert(tick_mode == $past(tick_mode));
            if ($past(b_inc_ok && at(b_off, ks10_regmap_pkg::INC_Q_OFFSET))) assert(inc_q == $past(b_data[19:0]));
            else assert(inc_q == $past(inc_q));
            if ($past(b_inc_ok && at(b_off, ks10_regmap_pkg::INC_RD_OFFSET)))
                assert(inc_r == $past(b_data[15:0]) && inc_d == $past(b_data[31:16]));
            else assert(inc_r == $past(inc_r) && inc_d == $past(inc_d));
            if ($past(b_inc_ok && at(b_off, ks10_regmap_pkg::INC_A_OFFSET))) assert(inc_a == $past(b_data[11:0]));
            else assert(inc_a == $past(inc_a));
            if ($past(b_inc_ok && at(b_off, ks10_regmap_pkg::INC_B_OFFSET))) assert(inc_b == $past(b_data[29:0]));
            else assert(inc_b == $past(inc_b));
            if ($past(b_inc_ok && at(b_off, ks10_regmap_pkg::INC_M_OFFSET))) assert(inc_m == $past(b_data[29:0]));
            else assert(inc_m == $past(inc_m));
            // (b) The staging registers, which the data of the store show.
            if ($past(b_stage && acc_h && at(b_off, ks10_regmap_pkg::MSEC_OFFSET)))
                assert(time_wdata_msec == $past(b_data[11:0]));
            else assert(time_wdata_msec == $past(time_wdata_msec));
            if ($past(b_stage && acc_h && at(b_off, ks10_regmap_pkg::MSEC_REM_OFFSET)))
                assert(time_wdata_msec_rem == $past(b_data[29:0]));
            else assert(time_wdata_msec_rem == $past(time_wdata_msec_rem));
            if ($past(b_stage && acc_h && at(b_off, ks10_regmap_pkg::TIME_REM_OFFSET)))
                assert(time_wdata_ns_rem == $past(b_data[15:0]));
            else assert(time_wdata_ns_rem == $past(time_wdata_ns_rem));
            if ($past(b_stage && acc_h && at(b_off, ks10_regmap_pkg::TIME_LO_OFFSET)))
                assert(time_wdata_ns[31:0] == $past(b_data));
            else assert(time_wdata_ns[31:0] == $past(time_wdata_ns[31:0]));
            // (d) A beat of a time base register that is not accepted sets
            // BAD_WRITE; an accepted beat leaves BAD_WRITE 0.
            if ($past(b_time && !acc_h) || $past(b_inc && wall)) assert(bad_write);
            if ($past(b_time && acc_h && !(b_inc && wall) && !bad_write)) assert(!bad_write);
        end

    // Reachability (ks10_regs.sby, task cover).
    always_comb
        if (!init && !rst) begin
            cover(rvalid && rready && rlast && r_len == 4'd2);
            cover(bvalid && bready && w_len == 4'd1);
            cover(running && step_mode && step);
            cover(!running && cause == ks10_regmap_pkg::STATUS_CAUSE_HALT);
            cover(cram_we);
            cover(master_reset);
            cover(pt_we);
            cover(!running && cause == ks10_regmap_pkg::STATUS_CAUSE_IO_READ);
            cover(!running && cause == ks10_regmap_pkg::STATUS_CAUSE_IO_WRITE);
            cover(!running && cause == ks10_regmap_pkg::STATUS_CAUSE_WRU);
            cover(!running && cause == ks10_regmap_pkg::STATUS_CAUSE_VECTOR);
            cover(io_reply && io_cmd);
            cover(io_reply && io_wwait);
            cover(resume_q && running && step_mode);
            // The HALT_NOW and STOP of P4d: in the clock of a read stop, in
            // each wait, and at the answer.
            cover(cmd_halt_now && running && ce_q && io_cmd);
            cover(cmd_halt_now && !running && io_cmd);
            cover(cmd_halt_now && !running && io_wwait);
            cover(cmd_stop && !running && io_cmd);
            cover(cmd_stop && !running && io_wwait);
            cover(halt_now_req && io_reply && io_cmd);
            cover(stop_req && io_reply && io_wwait);
            cover(master_reset && stop_req);
            // The device stops: each cause, the reply with and without
            // INT10, HALT_NOW and STOP in the wait and at the reply, the
            // response of a reply, the lost master reset, the sample at a
            // master reset in a read wait and after a reply.
            cover(dev_wait && !running && cause == ks10_regmap_pkg::STATUS_CAUSE_DOORBELL);
            cover(dev_wait && !running && cause == ks10_regmap_pkg::STATUS_CAUSE_DEADLINE);
            cover(dev_wait && !running && cause == ks10_regmap_pkg::STATUS_CAUSE_CTY);
            cover(dev_reply && dev_reply_int10);
            cover(dev_reply && !dev_reply_int10 && step_mode);
            cover(cmd_halt_now && dev_wait);
            cover(cmd_stop && dev_wait);
            cover(cmd_halt_now && running && dev_stop_f);
            cover(halt_now_req && dev_reply);
            cover(stop_req && dev_reply);
            cover(bvalid && rtake_2);
            cover(mr_beat_q && wv_q && dev_wait);
            cover(master_reset && io_cmd && sample);
            cover(resume_q && sample && dev_done && !io_cmd);
            // The antecedents of P11c and P11d: STOP and HALT_NOW that
            // wait in the clock that decides a device stop; CTRL.RUN or
            // CTRL.STEP in DEV_WAIT and in an I/O wait; a write of a port
            // of the state in DEV_WAIT, in a read wait and in a write wait.
            cover(cmd_stop && dev_stop_f);
            cover(halt_now_req && dev_stop_f);
            cover(stop_req && dev_stop_f);
            cover(run_beat_q && wv_q && dev_wait);
            cover(run_beat_q && wv_q && io_waits);
            cover(sp_beat_q && wv_q && dev_wait);
            cover(sp_beat_q && wv_q && io_cmd);
            cover(sp_beat_q && wv_q && io_wwait);
            // P13: a store; an accepted write of TICK_MODE (to WALL) and of
            // each increment; a write after a PL reset and in the clock of
            // one; each lost write; the reads of P8 and of P13f.
            cover(time_we);
            cover(time_we && fresh);
            cover(b_tm && acc_h && b_data[1:0] == ks10_regmap_pkg::TICK_MODE_MODE_WALL);
            cover(b_inc_ok && at(b_off, ks10_regmap_pkg::INC_RD_OFFSET));
            cover(b_inc_ok && rst_seen_ever);
            cover(b_stage && acc_h && at(b_off, ks10_regmap_pkg::MSEC_REM_OFFSET));
            cover(b_hi && !acc_h && running);
            cover(b_stage && io_cmd);
            cover(b_tm && io_wwait);
            cover(b_inc && dev_wait);
            cover(b_inc && acc_h && wall);
            cover(b_time && acc_h && !(b_inc && wall) && !bad_write);
            cover(b_stage && dev_stop_f);
            cover(rvalid && at(r_addr, ks10_regmap_pkg::TIME_HI_OFFSET) && seq_ts == 2'd2);
            cover(rvalid && at(r_addr, ks10_regmap_pkg::TIME_HI_OFFSET) && seq_st == 2'd2);
            cover(rvalid && at(r_addr, ks10_regmap_pkg::STOP_TIME_HI_OFFSET) && exp_ok_stop && exp_ok_time);
            cover(rvalid && at(r_addr, ks10_regmap_pkg::INSTRUCTIONS_HI_OFFSET) && exp_ok_inst);
            cover(rvalid && at(r_addr, ks10_regmap_pkg::RUN_CLOCKS_HI_OFFSET) && exp_ok_clocks);
            cover(rvalid && at(r_addr, ks10_regmap_pkg::MSEC_REM_OFFSET));
            cover(rvalid && at(r_addr, ks10_regmap_pkg::TIME_LO_OFFSET));
            cover(rvalid && at(r_addr, ks10_regmap_pkg::INC_RD_OFFSET));
        end
    // An accepted write in the clock of a PL reset.
    always_comb
        if (!init) begin
            cover(rst && b_inc_ok);
            cover(rst && time_we);
        end
endmodule
