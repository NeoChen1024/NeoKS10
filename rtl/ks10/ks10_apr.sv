/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The APR flags and enables, PI, INTERRUPT REQ, the 1 ms flag, NICOND, TRAP
// CYCLE and the console inputs ([manual] DPMB, DPEB, DPMC, CRA2, CSL4;
// docs/pl-core.md, "Parts of the core"). The reference is
// emu/ks10-core-uop, `Machine::spec`, `Machine::nicond`,
// `Machine::interrupt_request`, `Machine::pi_new`, `Machine::dbm_apr` and
// `Machine::pf_disp` (ks10_mem gives PF DISP).
//
// The master reset of the PS (decision 37 of docs/pl-core.md) clears RUN,
// CONTINUE, EXECUTE, 1 MSEC EN, CACHE EN, HALT LOOP and the APR flags, as
// `Machine::ctrl_master_reset`. TRAP EN, I/O DATA CYCLE, the APR enables
// and the latched bus requests keep their values.
//
// DPEB E167 has two parts (decision 44 of docs/pl-core.md); the latched
// bus requests are their OR. The APR part loads the line of APR INT REQ at
// each edge with the DPE/M clock. The device part loads BUS_REQ of the PS
// (the lines of the devices, `Io::requests`) at each such edge, at the
// answer of the PS to a read, WRU or vector cycle, and at a master reset
// that ends the wait for such an answer (`wait_load`): the model takes the
// requests at `bus_next`, after `io_command` of the word, and a vector
// cycle drops the request of its device. A write of BUS_REQ at a device
// stop reaches E167 at the next edge, as in the model, where
// `run_devices` comes after `bus_next`.
//
// The doorbell (decision 46): SPEC/APR FLAGS with DP 25 = 1 and APR flag
// 25 = 0, in a word with the DPE/M clock (`Machine::spec` returns before
// the special function in a page fail). The core gives the device stop
// after the edge (ks10_core). INT 10 (decision 45): DEV_REPLY with INT10
// sets APR flag 31 in its clock, after the loads of the edge, as
// `Machine::int_10` sets it after the inputs of E167.
//
// The 1 ms
// flag E1 takes 1 MSEC EN at a tick of the time base (ks10_time; decision
// 36 of docs/pl-core.md), at the end of the microcycle and after the copy
// E3 <- E1 and CLR 1 MSEC of the word. The DPE/M clock does not hold it:
// the timer clocks E1 [manual] (DPMC E1; docs/data-path.md, "1 ms timer";
// `Machine::time_event`). The command TICK of the PS also sets it while the
// core is stopped (`Machine::millisecond`).
//
// Words are [35:0], DEC bit k is bit 35-k.
//
// Sources. A comment that names a sheet and its chips reads that drawing of
// MP00540 [manual]: M8621-0-DPMB rev B, M8621-0-DPMC
// rev D, M8620-0-DPE9 rev A1, M8620-0-DPEB rev B, M8622-0-CRA2 rev A1 and
// M8616-0-CSL4 rev C.
module ks10_apr
  import ks10_core_pkg::*;
#(
    parameter logic P = 1'b0  // the fill is not 0: the state takes all ones
) (
    input  logic        clk,
    input  logic        ce,
    // The DPE/M clock runs in this microcycle: not a page fail, and not
    // MULTI SHIFT with FE SIGN 0 (decision 32 of docs/pl-core.md).
    input  logic        clock_en,
    input  logic [2:0]  spec_en,
    input  logic [2:0]  spec_low,
    input  logic [17:0] num,
    input  logic [35:0] dp,
    input  logic        nxm_err,
    input  logic        bad_data_err,
    // A nonexistent word in this microcycle: NXM ERR presets flag 27 in its
    // page fail (`Machine::nonexistent_memory`).
    input  logic        nxm,
    input  logic [3:0]  pf_disp,     // PF DISP 10, 04, 02, 01 (ks10_mem)
    input  logic        master_reset,
    input  logic        mem_wait,  // CLEAR MEM CYCLE clears NXM ERR and BAD DATA ERR first
    input  logic        trap1,
    input  logic        trap2,
    // The PS, while the core is stopped: the console register CSL
    // (spec/regmap.toml, the fields RUN to IO_DATA_CYCLE), and the command
    // TICK.
    input  logic        csl_we,
    input  logic [6:0]  csl_wdata,
    input  logic        ps_tick,
    // The time base (ks10_time): a tick at this `ce`, the MSEC counter after
    // this clock, and the write of the counters by the PS.
    input  logic        tick,
    input  logic [9:0]  msec_count_d,
    input  logic        time_we,
    // The device side of the PS (decision 44): BUS_REQ, and the load of the
    // device part of E167 at an answer or a master reset in a wait.
    input  logic [6:0]  bus_req,
    input  logic        wait_load,
    // The answer to a device stop with INT10 (decision 45).
    input  logic        int10,
    output logic [35:0] apr_enables = {36{P}},
    output logic [7:0]  apr_flags = {8{P}},
    output logic [35:0] pi = {36{P}},
    output logic        interrupt_req = P,
    output logic [6:0]  bus_requests,  // E167: the OR of its two parts
    output logic [6:0]  bus_requests_apr,  // the APR part of E167
    output logic        one_ms = P,
    output logic        one_ms_sync = P,
    output logic        trap_cycle = P,
    output logic [6:0]  csl,         // the fields of CSL
    output logic        halt_loop = 1'b0,
    output logic [2:0]  nicond,
    output logic [2:0]  pi_new,
    output logic [17:0] apr_right,   // DBM input 0, DEC bits 18-35
    output logic [9:0]  msec_count = '0,  // MSEC COUNT bits 11:2
    output logic        page_en,
    output logic        doorbell     // the doorbell of the 8080 in this word (decision 46)
);
  // The console inputs are 0 at power on (Csl::default).
  logic csl_run = 1'b0, csl_cont = 1'b0, csl_execute = 1'b0, csl_trap_en = 1'b0;
  logic csl_one_ms_en = 1'b0, csl_cache_en = 1'b0, csl_io_data = 1'b0;
  function automatic logic nb(input logic [17:0] n, input int k);
    return n[17-k];
  endfunction

  // APR INT REQ [manual] (DPMB E131, E140, E135, E97).
  logic apr_int_req;
  assign apr_int_req = |(apr_flags & apr_enables[11:4]) | apr_enables[3];
  // The BUS PI REQ lines [manual] (DPEB E173, E166): APR INT REQ on the level of APR
  // enables 33-35; level 0 drives no line. The lines of the devices are the
  // device part of E167.
  logic [2:0] level;
  logic [6:0] bus_lines;
  assign level = apr_enables[2:0];
  assign bus_lines = level != 3'd0 && apr_int_req ? 7'(7'h40 >> (level - 3'd1)) : 7'd0;

  // PI [manual] (DPEB): the registers hold the complement of DP.
  logic pi_on;
  logic [6:0] req_mask, in_progress;
  logic [2:0] req_level, cur_level;
  logic int_next;
  assign pi_on = ~pi[7];  // DEC 28
  assign in_progress = ~pi[14:8];  // DEC 21-27
  assign req_mask = ~pi[24:18] | (bus_requests & ~pi[6:0]);  // DEC 11-17, 29-35
  assign req_level = highest_level(req_mask);
  assign cur_level = highest_level(in_progress);
  assign int_next = pi_on && req_mask != 7'd0 && (in_progress == 7'd0 || req_level < cur_level);
  assign pi_new = pi[7] || req_mask == 7'd0 ? 3'd7 : req_level;

  // NICOND 09-11 [manual] (CRA2, DPE9 E125). EA1, EF1 and EK1 are inactive.
  logic trap_en;
  assign trap_en = csl_trap_en & apr_enables[35-22];
  always_comb begin
    if (trap_en && trap2 && trap1) nicond = 3'd1;
    else if (trap_en && trap2) nicond = 3'd2;
    else if (trap_en && trap1) nicond = 3'd3;
    else if (!csl_run) nicond = 3'd5;
    else nicond = 3'd7;
  end

  // DBM input 0, the right half [manual] (DPM1, DPM2, DPMB): PF DISP, TRAP EN,
  // PAGE EN, the flags, APR INT REQ, and 1 in bits 33-35 (open inputs; an [estimate] of the model,
  // docs/unknowns.md).
  assign apr_right = {pf_disp, apr_enables[35-22], apr_enables[35-23], apr_flags, apr_int_req,
                      3'b111};
  assign page_en = apr_enables[35-23];

  logic spec_apr_en, spec_apr_flags, spec_pi, spec_console, spec_nicond, spec_clr_clk;
  assign spec_apr_en = spec_en[1] && spec_low == 3'd5;
  assign spec_apr_flags = spec_en[1] && spec_low == 3'd3;
  assign spec_pi = spec_en[2] && spec_low == 3'd3;
  assign spec_console = spec_en[0] && spec_low == 3'd0;
  assign spec_nicond = spec_en[0] && spec_low == 3'd5;
  assign spec_clr_clk = spec_en[0] && spec_low == 3'd1;

  // SPEC/APR FLAGS: DP 24-31; NXM ERR and BAD DATA ERR preset flags 27 and
  // 28, with their values after the CLEAR MEM CYCLE of this word [manual]
  // (DPMB, DPM5).
  logic [7:0] flags_load;
  assign flags_load = dp[11:4] | {3'd0, nxm_err & ~mem_wait, bad_data_err & ~mem_wait, 3'd0};
  assign doorbell = clock_en & spec_apr_flags & dp[35-25] & ~apr_flags[31-25];

  // DPEB E167: the APR part and the device part (decision 44).
  logic [6:0] req_apr = {7{P}}, req_dev = {7{P}};
  assign bus_requests = req_apr | req_dev;
  assign bus_requests_apr = req_apr;

  always_ff @(posedge clk) begin
    if (ce) begin
      if (clock_en) begin
        if (spec_apr_en) apr_enables <= dp;
        if (spec_apr_flags) apr_flags <= flags_load;
        if (spec_pi) pi <= dp;
        if (spec_console) begin
          // [manual] CSL4 E171, E149, E135, E161: the clear of HALT LOOP comes last.
          if (nb(num, 12)) csl_cont <= 1'b0;
          if (nb(num, 13)) csl_execute <= 1'b0;
          if (nb(num, 14)) csl_run <= 1'b0;
          if (nb(num, 16)) halt_loop <= 1'b0;
          else if (nb(num, 15)) halt_loop <= 1'b1;
        end
        if (spec_nicond) begin
          // NICOND before the clock: the value that the dispatch of the
          // word uses (decision 32 of docs/pl-core.md).
          trap_cycle <= nicond < 3'd4;
        end
        // [manual] DPMC E1, E3: the copy follows E1 at each clock; CLR 1 MSEC clears
        // E1 after the clock.
        one_ms_sync <= one_ms;
        if (spec_clr_clk) one_ms <= 1'b0;
        // [manual] DPEB E167, from the registers before this clock.
        interrupt_req <= int_next;
        req_apr <= bus_lines;
        req_dev <= bus_req;
      end
      // NXM ERR presets APR flag 27 [manual] (M8621-0-DPMB rev B, E139).
      if (nxm) apr_flags[31-27] <= 1'b1;
      // A tick of the timer: E1 takes 1 MSEC EN [manual] (DPMC), after the
      // copy and CLR 1 MSEC, also in a word that holds the DPE/M clock
      // (decision 36 of docs/pl-core.md).
      if (tick) one_ms <= csl_one_ms_en;
      // DBM input 2 reads this copy of the MSEC counter: its value after
      // the event of this microcycle. In device time the counter keeps that
      // value until the next end of a microcycle, so the copy equals it. In
      // wall clock the counter changes in each clock; the copy changes only
      // at the end of a microcycle, so the paths from it have the clocks of
      // the state of the core (decision 13).
      msec_count <= msec_count_d;
    end else begin
      if (csl_we)
        {csl_io_data, csl_cache_en, csl_one_ms_en, csl_trap_en, csl_execute, csl_cont, csl_run}
            <= csl_wdata;
      // The command TICK: E1 takes 1 MSEC EN.
      if (ps_tick) one_ms <= csl_one_ms_en;
      if (time_we) msec_count <= msec_count_d;
      if (master_reset) begin
        {csl_cache_en, csl_one_ms_en, csl_execute, csl_cont, csl_run} <= 5'd0;
        halt_loop <= 1'b0;
        apr_flags <= 8'd0;
      end
      if (wait_load) req_dev <= bus_req;
      if (int10) apr_flags[31-31] <= 1'b1;
    end
  end

  assign csl = {csl_io_data, csl_cache_en, csl_one_ms_en, csl_trap_en, csl_execute, csl_cont,
                csl_run};
endmodule
