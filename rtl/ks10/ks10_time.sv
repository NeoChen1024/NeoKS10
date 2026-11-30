/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The time base of the core (decision 36 of docs/pl-core.md; docs/time.md,
// "Two counters, one event"): TIME, 64 bits of nanoseconds and a remainder
// of 16 bits, and the MSEC counter of DPMC (E181, E189, E180 [manual]),
// 12 bits of 4.1 MHz and a remainder of 30 bits. Each event adds Q + R/D ns
// to TIME and A + B/M counts to the MSEC counter. The PS computes A, B and
// M from Q, R and D. The reference is `TimeBase::event` of
// emu/ks10-machine (time.rs), which the model runs at the end of each
// microcycle (`Machine::time_event`).
//
// The event (`mode`, the values TICK_* of ks10_core_pkg):
//   - device time: the clock enable of the microcycle that ends (`ce`). The
//     counters then change only at `ce`, as the microcycles of the model.
//   - wall clock: each clock, also while the core is stopped.
//   - off: none.
// A carry out of the 12 bits of the MSEC counter is the 1 ms tick. `tick`
// is 1 in a clock with `ce` if the counter carried in this clock, or in a
// clock after the last `ce` (`pending`). E1 (ks10_apr) then takes 1 MSEC
// EN at the end of the microcycle, after the copy E3 <- E1 and after CLR 1
// MSEC. So in wall clock, a tick in any clock of a microcycle or of a stop
// sets E1 once, at the end of the next microcycle. Several ticks before
// one end are one tick, as for the host clock of the model
// (`Machine::host_events`). In device time `pending` stays 0.
//
// The port of the PS writes the four counters while the core is stopped
// (`we`, no `ce` in that clock). The write takes the place of the event
// of that clock and clears a pending tick.
//
// The cells of this module load in each clock in wall clock. So they are
// not in the set STATE of the timing exceptions (fpga/ks10/build.tcl), and
// each path from them has one clock. DBM input 2 reads a copy of the MSEC
// counter in ks10_apr, which loads only at `ce` and at a write of the PS
// (`msec_count_d`).
module ks10_time
  import ks10_core_pkg::*;
(
    input  logic        clk,
    input  logic        ce,
    input  logic [1:0]  mode,
    // The increments of each event: Q + R/D ns, and A + B/M counts of
    // 4.1 MHz with M = 10000 D. R < D, B < M.
    input  logic [19:0] inc_q,
    input  logic [15:0] inc_r,
    input  logic [15:0] inc_d,
    input  logic [11:0] inc_a,
    input  logic [29:0] inc_b,
    input  logic [29:0] inc_m,
    input  logic        we,
    input  logic [63:0] wdata_ns,
    input  logic [15:0] wdata_ns_rem,
    input  logic [11:0] wdata_msec,
    input  logic [29:0] wdata_msec_rem,
    output logic [63:0] time_ns,
    output logic [15:0] time_rem,
    output logic [11:0] msec = '0,
    output logic [29:0] msec_rem = '0,
    output logic [9:0]  msec_count_d,  // bits 24-33 of the MSEC counter after this clock
    output logic        tick     // with `ce`: E1 takes 1 MSEC EN at this edge
);
  // Step R2b: no register of the PS reads TIME yet (step R2f of
  // docs/pl-core.md). DONT_TOUCH keeps its counter in the synthesis.
  (* dont_touch = "true" *) logic [63:0] ns_q = '0;
  (* dont_touch = "true" *) logic [15:0] ns_rem_q = '0;
  assign time_ns = ns_q;
  assign time_rem = ns_rem_q;

  logic event_now;
  assign event_now = mode == TICK_DEVICE ? ce : mode == TICK_WALL;

  // TIME: the remainder takes R; at D or more it loses D and TIME takes a
  // carry.
  logic [16:0] ns_sum;
  logic ns_carry;
  logic [15:0] ns_rem_next;
  logic [63:0] ns_next;
  assign ns_sum = {1'b0, ns_rem_q} + {1'b0, inc_r};
  assign ns_carry = ns_sum >= {1'b0, inc_d};
  assign ns_rem_next = ns_carry ? 16'(ns_sum - {1'b0, inc_d}) : ns_sum[15:0];
  assign ns_next = ns_q + 64'(inc_q) + 64'(ns_carry);

  // The MSEC counter, in the same way; bit 12 of the sum is the tick.
  logic [30:0] ms_sum;
  logic ms_carry;
  logic [29:0] ms_rem_next;
  logic [12:0] ms_next;
  assign ms_sum = {1'b0, msec_rem} + {1'b0, inc_b};
  assign ms_carry = ms_sum >= {1'b0, inc_m};
  assign ms_rem_next = ms_carry ? 30'(ms_sum - {1'b0, inc_m}) : ms_sum[29:0];
  assign ms_next = {1'b0, msec} + {1'b0, inc_a} + 13'(ms_carry);

  logic carry, pending = 1'b0;
  assign carry = event_now & ~we & ms_next[12];
  assign tick = ce & (carry | pending);
  assign msec_count_d = we ? wdata_msec[11:2] : event_now ? ms_next[11:2] : msec[11:2];

  always_ff @(posedge clk) begin
    if (we) begin
      ns_q <= wdata_ns;
      ns_rem_q <= wdata_ns_rem;
      msec <= wdata_msec;
      msec_rem <= wdata_msec_rem;
    end else if (event_now) begin
      ns_q <= ns_next;
      ns_rem_q <= ns_rem_next;
      msec <= ms_next[11:0];
      msec_rem <= ms_rem_next;
    end
    pending <= mode == TICK_WALL && !ce && !we && (pending || carry);
  end
endmodule
