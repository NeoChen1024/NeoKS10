/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The clock enable of the core, the wait clocks and the counts
// (docs/pl-core.md, "Microcycle", decisions 2, 3 and 13). The core does not
// count the ticks (2 + T) (decision 38).
//
// A microcycle starts at `step` and takes CYCLE_CLOCKS clocks, plus the
// clocks of a wait for memory. `ce` is 1 in its last clock: the state of
// the core loads then. The state at the end of a microcycle does not depend
// on CYCLE_CLOCKS or on the wait clocks.
//
// A word of the long form (`long_word`, decision 26 of docs/pl-core.md)
// takes 2 * CYCLE_CLOCKS clocks: `early_load` is 1 in clock CYCLE_CLOCKS,
// and the register of DP before the clock (ks10_core) loads then. So each
// path from the state to that register, and from it to the state, has
// CYCLE_CLOCKS clocks. The counts do not change.
//
// Memory is a request/response port. A read of this word goes out at the
// start of the microcycle; MB takes the word at the response, and the
// microcycle then takes its CYCLE_CLOCKS clocks, so that the paths from MB
// have the same clocks as the others. A write goes out in the last clock,
// with DP of the word; `ce` waits for its response.
//
// The I/O cycles (step R2d; decision 34 of docs/pl-core.md). A word that
// completes an I/O read takes one clock, as a memory read with its answer
// at once: MB loads the answer of the PS (`mb_io`), and the microcycle then
// takes its CYCLE_CLOCKS clocks. A word that completes an I/O write waits
// in its last clock (`io_wait`), before its edge, until the PS answers
// (`io_reply`, docs/pl-core.md, "Stops inside a microcycle"). The answer
// loads `io_done`, and the edge comes in the next clock.
//
// The decisions of the word (read, write, long form, the page fail, a
// nonexistent word and the I/O cycles) depend only on the state, which
// does not change in a microcycle (MB loads only at the read, and they do
// not depend on MB; the page table loads only at the end). Registers take them in the clock of
// `step` (decision 27 of docs/pl-core.md; decision 33 for the page fail),
// so `ce`, the memory request, `early_load` and the page fail come from
// registers:
// the paths from the state of the core into the register block, the guest
// memory and the signature (through `ce` and the request) are short, and
// each has one clock without a timing exception (docs/pl-core.md, step
// R1c, "Timing").
//
// `settled` is 1 once CYCLE_CLOCKS - 1 clocks without a microcycle passed
// after the end of the last one: from then on, the state that loaded at
// that end has had CYCLE_CLOCKS clocks to reach each state element. The
// control RAM reloads the microinstruction register while the core is
// stopped only then (ks10_cra), and the register block starts a STEP or a
// RUN only then (docs/pl-core.md, decision 22). `nicond_q` is SPEC/NICOND
// of the last microcycle, for CTRL.STOP and the device stops.
//
// The device stops (step R2e2; decisions 41 to 43 of docs/pl-core.md).
// `stop_time` loads TIME at the step of each microcycle: the device time
// at the start of the word (`Machine::now` of the model in that
// microcycle), the same for each stop of the word. `due_q` loads the
// compare `stop_time >= deadline` (unsigned, 64 bits of whole ns) in each
// clock, so a DEADLINE that the PS writes at a read stop of the word
// counts in the clock after the answer. `dev_done` is 1 after the answer
// of the PS to a device stop (`dev_reply`): the word has had its device
// stop, and the run control does not test the doorbell, the deadline or
// the watch of that word again. The next step and the master reset clear
// it.
module ks10_seq #(
    parameter int CYCLE_CLOCKS = 3
) (
    input  logic        clk,
    input  logic        step,       // start one microcycle (CTRL.STEP)
    input  logic        mem_read,   // this word reads main memory
    input  logic        mem_write,  // this word writes main memory
    input  logic        mem_ack,    // the memory answers the request
    input  logic        io_read,    // this word completes an I/O read
    input  logic        io_write,   // this word completes an I/O write
    input  logic        io_reply,   // the PS answers the I/O write
    input  logic        nicond,     // SPEC/NICOND, not a page fail
    input  logic        long_word,  // the word has the long form
    input  logic        pf_d,       // the word page-fails
    input  logic        nxm_d,      // the word asks for a nonexistent word
    input  logic        master_reset,
    input  logic [63:0] time_ns,    // TIME of the time base (ks10_time)
    input  logic [63:0] deadline,   // DEADLINE of the PS
    input  logic        dev_reply,  // the PS answers a device stop
    output logic        ce,
    output logic        early_load,
    output logic        busy = 1'b0,  // a microcycle is in progress
    output logic        settled,
    output logic        nicond_q = 1'b0,
    output logic        mem_req,
    output logic        mem_we,
    output logic        mb_load,
    output logic        mb_io,      // MB takes the answer of the PS
    output logic        iq = 1'b0,  // the word completes an I/O read
    output logic        iwq = 1'b0, // the word completes an I/O write
    output logic        io_wait,    // the I/O write waits for the answer
    output logic        io_hold,    // a clock of an I/O cycle: the read or the wait
    // The page fail and the nonexistent word of the word in progress.
    output logic        page_fail = 1'b0,
    output logic        nxm = 1'b0,
    output logic [63:0] cycles = '0,
    output logic [63:0] instructions = '0,
    output logic [63:0] stop_time = '0,
    output logic        due_q = 1'b0,
    output logic        dev_done = 1'b0
);
  localparam int CW = $clog2(2 * CYCLE_CLOCKS);
  logic [CW-1:0] count = '0;
  localparam int IW = $clog2(CYCLE_CLOCKS) + 1;
  logic [IW-1:0] idle = IW'(CYCLE_CLOCKS - 1);
  assign settled = idle == IW'(CYCLE_CLOCKS - 1);

  always_ff @(posedge clk) begin
    if (ce || master_reset) idle <= '0;
    else if (!busy && !settled) idle <= idle + IW'(1);
  end
  logic read_done = 1'b0, rq = 1'b0, wq = 1'b0, lq = 1'b0, io_done = 1'b0;

  logic reading, last;
  assign reading = busy & (rq | iq) & ~read_done;
  assign last = busy & ~reading && count == (lq ? CW'(2 * CYCLE_CLOCKS - 1)
                                               : CW'(CYCLE_CLOCKS - 1));
  assign early_load = busy & ~reading & lq && count == CW'(CYCLE_CLOCKS - 1);
  assign mem_req = (reading & ~iq) | (last & wq);
  assign mem_we = last & wq;
  assign mb_load = reading & (mem_ack | iq);
  assign mb_io = iq;
  assign io_wait = last & iwq & ~io_done;
  assign io_hold = (reading & iq) | io_wait;
  assign ce = last & (~wq | mem_ack) & (~iwq | io_done);

  always_ff @(posedge clk) begin
    if (!busy) begin
      if (step) begin
        busy <= 1'b1;
        count <= '0;
        read_done <= 1'b0;
        rq <= mem_read;
        wq <= mem_write;
        iq <= io_read;
        iwq <= io_write;
        io_done <= 1'b0;
        lq <= long_word;
        page_fail <= pf_d;
        nxm <= nxm_d;
        stop_time <= time_ns;
        dev_done <= 1'b0;
      end
    end else if (reading) begin
      if (mem_ack || iq) read_done <= 1'b1;
    end else if (ce) begin
      busy <= 1'b0;
      cycles <= cycles + 64'd1;
      if (nicond) instructions <= instructions + 64'd1;
      nicond_q <= nicond;
    end else if (!last) begin
      count <= count + CW'(1);
    end
    if (io_reply && io_wait) io_done <= 1'b1;
    if (dev_reply) dev_done <= 1'b1;
    if (master_reset) dev_done <= 1'b0;
    due_q <= stop_time >= deadline;
  end
endmodule
