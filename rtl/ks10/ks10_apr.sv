/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The APR flags and enables, PI, INTERRUPT REQ, the 1 ms flag, NICOND, TRAP
// CYCLE and the console inputs ([manual] DPMB, DPEB, DPMC, CRA2, CSL4;
// docs/pl-core.md, "Parts of the core"). The reference is
// emu/ks10-core-uop, `Machine::spec`, `Machine::nicond`,
// `Machine::interrupt_request`, `Machine::pi_new`, `Machine::dbm_apr` and
// `Machine::pf_disp`.
//
// Step R1 has no I/O and no device time: the bus request lines of the
// devices are 0, and the 1 ms flag changes only by a tick of the PS.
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
    parameter logic P = 1'b0,  // the fill is not 0: the state takes all ones
    // Units of device time in one millisecond: INSTRUCTIONS_PER_MS of
    // ks10-machine (docs/emulator.md, "Time").
    parameter int PER_MS = 1000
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
    input  logic        mem_wait,  // CLEAR MEM CYCLE clears NXM ERR and BAD DATA ERR first
    input  logic        int_or_err,
    input  logic        trap1,
    input  logic        trap2,
    // The PS, while the core is stopped: the console register CSL
    // (spec/regmap.toml, the fields RUN to IO_DATA_CYCLE), and a tick of the
    // 1 ms timer.
    input  logic        csl_we,
    input  logic [6:0]  csl_wdata,
    input  logic        tick,
    output logic [35:0] apr_enables = {36{P}},
    output logic [7:0]  apr_flags = {8{P}},
    output logic [35:0] pi = {36{P}},
    output logic        interrupt_req = P,
    output logic [6:0]  bus_requests = {7{P}},
    output logic        one_ms = P,
    output logic        one_ms_sync = P,
    output logic        trap_cycle = P,
    output logic [6:0]  csl,         // the fields of CSL
    output logic        halt_loop = 1'b0,
    output logic [2:0]  nicond,
    output logic [2:0]  pi_new,
    output logic [17:0] apr_right,   // DBM input 0, DEC bits 18-35
    output logic [9:0]  msec_count,  // MSEC COUNT bits 11:2
    output logic        page_en,
    output logic        doorbell     // SPEC/APR FLAGS sets flag 25: the R1 scope
);
  // The console inputs are 0 at power on (Csl::default).
  logic csl_run = 1'b0, csl_cont = 1'b0, csl_execute = 1'b0, csl_trap_en = 1'b0;
  logic csl_one_ms_en = 1'b0, csl_cache_en = 1'b0, csl_io_data = 1'b0;
  // MSEC COUNT: the device time since the last tick (k), and (k * 2^12) /
  // PER_MS in parts.
  localparam int STEP_Q = 4096 / PER_MS;
  localparam int STEP_R = 4096 % PER_MS;
  logic [11:0] msec_k = '0, msec_r = '0, msec_q = '0;
  assign msec_count = msec_q[11:2];

  function automatic logic nb(input logic [17:0] n, input int k);
    return n[17-k];
  endfunction

  // APR INT REQ [manual] (DPMB E131, E140, E135, E97).
  logic apr_int_req;
  assign apr_int_req = |(apr_flags & apr_enables[11:4]) | apr_enables[3];
  // The BUS PI REQ lines [manual] (DPEB E173, E166): APR INT REQ on the level of APR
  // enables 33-35; level 0 drives no line. The devices give none in R1.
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
  // docs/unknowns.md). Without paging, PF DISP is NOT INT OR ERR, NXM ERR,
  // BAD DATA ERR, 1 (`Machine::pf_disp`).
  assign apr_right = {~int_or_err, nxm_err, bad_data_err, 1'b1, apr_enables[35-22],
                      apr_enables[35-23], apr_flags, apr_int_req, 3'b111};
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
  assign doorbell = spec_apr_flags & dp[35-25] & ~apr_flags[31-25];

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
          if (msec_k < 12'(PER_MS - 1)) begin
            msec_k <= msec_k + 12'd1;
            if (msec_r + 12'(STEP_R) >= 12'(PER_MS)) begin
              msec_r <= msec_r + 12'(STEP_R) - 12'(PER_MS);
              msec_q <= msec_q + 12'(STEP_Q) + 12'd1;
            end else begin
              msec_r <= msec_r + 12'(STEP_R);
              msec_q <= msec_q + 12'(STEP_Q);
            end
          end
        end
        // [manual] DPMC E1, E3: the copy follows E1 at each clock; CLR 1 MSEC clears
        // E1 after the clock.
        one_ms_sync <= one_ms;
        if (spec_clr_clk) one_ms <= 1'b0;
        // [manual] DPEB E167, from the registers before this clock.
        interrupt_req <= int_next;
        bus_requests <= bus_lines;
      end
    end else begin
      if (csl_we)
        {csl_io_data, csl_cache_en, csl_one_ms_en, csl_trap_en, csl_execute, csl_cont, csl_run}
            <= csl_wdata;
      // A tick of the timer: E1 takes 1 MSEC EN [manual] (DPMC).
      if (tick) one_ms <= csl_one_ms_en;
    end
  end

  assign csl = {csl_io_data, csl_cache_en, csl_one_ms_en, csl_trap_en, csl_execute, csl_cont,
                csl_run};
endmodule
