# Global time

State (2026-12-24): built. The microcode-level model, `ks10-machine`, the
checkpoint, `neoks10` and `ks10-csl` have the time base. The time of the
pipelined core is open: it has no microcycles
([`architecture.md`](architecture.md), step P2). "The core" in this
document is the archived microcode core
([`archive/ucode-core`](../archive/ucode-core/README.md)). It has the
counters and agrees with the model at each microcycle in the co-simulation
([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 36;
[`pl-core-results.md`](../archive/ucode-core/docs/pl-core-results.md), "Step R2b"). Register map
version 7 of the core (step R2f) gives the PS the registers of the time
base: `TICK_MODE`, the live counters with one store of the four, and the
increments ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decisions 62 to 65). After the
configuration of the PL they give device time at 40 ns. The PS changes
the increment with `PlCore::change_increment` of `ks10-pl`: it reads the
counters, scales the remainders as `TimeBase::set_increment` does, and
writes the increments and the counters (decision 64).
`ks10-pl lockstep --ucycle-ns` changes the core and the model in this
way (decision 68).
[`emulator.md`](emulator.md),
"Time", gives the settings. The section "Points decided" lists the
design decisions of 2026-11-30.

This document gives one time base for the whole machine: a 64-bit count
of nanoseconds, and the MSEC counter of the KS10 with its 1 ms tick. The
processor, the 8080 console and the devices read them.

## The problem

Before step R2b, the time base of the models was the instruction count.
It had these problems:

- The virtual time was the instruction count, at a rate
  (`INSTRUCTIONS_PER_MS`, `--mips`). The devices ran and the 1 ms clock
  ticked only at instruction boundaries.
- The DEC diagnostic DSKDA expects a tick of the 1 ms clock inside one
  BLT of 2001 (octal) words. The model gave none, so DSKDA needed the
  switch INHBLT **[measured]** (2026-11-29, `emu/ks10-core-uop`
  `tests/diag.rs`; [`verification.md`](verification.md), "DEC
  diagnostics on the DEC microcode").
- The delays of the devices were counts of instructions. A device time
  in nanoseconds is the unit of the manuals: line speeds, seek and
  transfer times.
- The models ticked once in each millisecond of their time base. The KS10
  ticks once in each 999.024 µs (below), so the time of the guest ran
  0.0976 % slow against that time base: about 84 s in each day.
  `ks10-core-soft` keeps this tick ("The software processor").

## Facts of the KS10

- The MSEC counter of DPMC counts 4.1 MHz in 12 bits **[manual]**
  (M8621-0-DPMC, E181, E189, E180; [`data-path.md`](data-path.md),
  "DBus and DBM", input 2).
- The time base increments at exactly 4.1 MHz, and the bits above the
  low 12 bits measure "(almost) milliseconds" **[its]** (`ksdefs.194`,
  `RDTIM`). A tick thus comes each 4096 counts: 4096 / 4.1 MHz =
  999.024 µs.
- At each tick, the microcode adds 2^12 to the time base in the
  workspace **[microcode]** (`inout.50`, `TOCK`). `RDTIME` adds the 12
  bits of the counter, without the two low bits (DBM input 2;
  [`data-path.md`](data-path.md), "DBus and DBM").

## Design

### Two counters, one event

The time advances at each event. In device time an event is a
microcycle; in wall clock it is a clock of the PL. Each event adds a
fixed increment to two counters:

| Counter | Width | Increment of each event |
|---|---|---|
| `time_ns` | 64 bits of nanoseconds, and a remainder of 16 bits | Q + R/D ns. Q has 20 bits, D has 16 bits, R < D |
| MSEC counter | 12 bits, and a remainder of 30 bits | A + B/M counts of 4.1 MHz. A has 12 bits, M = 10 000 × D, B < M |

- Each counter adds its integer part and its numerator. If the remainder
  is then at least the denominator, the counter takes a carry, and the
  remainder loses the denominator. The remainder thus keeps the
  fraction, and the counters do not drift: each stays within one unit of
  the exact value for all time.
- The two increments are the same time. One count of 4.1 MHz is
  10 000 / 41 ns, so A + B/M = 41 × (Q × D + R) / (10 000 × D). The
  setting gives Q, R and D; the program computes A, B and M from them.
- A carry out of the 12 bits of the MSEC counter is the 1 ms tick. The
  tick and the count are thus in phase, and `RDTIME` never goes back.
- One event gives at most one tick: A + 1 ≤ 4096. Thus Q + R/D is at
  most 999 024 ns.
- 2^64 ns is about 584 years.

Examples:

| Mode | Each event adds to `time_ns` | Each event adds to the MSEC counter |
|---|---|---|
| Device time, `ucycle_ns` = 40 | 40 | 1640/10 000 |
| Device time, `ucycle_ns` = 250 | 250 | 1 + 250/10 000 |
| Device time, `ucycle_ns` = 10/3 | 3 + 1/3 | 410/30 000 |
| Wall clock, 100 MHz | 10 | 410/10 000 |
| Wall clock, 150 MHz | 6 + 2/3 | 820/30 000 |

### Device time and the wall clock

| Mode | Event | Repeatable |
|---|---|---|
| Device time (tests, record, replay, `--pace fast` and `realtime`) | Each microcycle. The `T` field and the waits for memory do not count | Yes |
| Wall clock (`--pace normal`, `TICK_MODE` "wall clock" of the PL) | Each clock of the PL; the host clock in the model | No |

- In device time, the two counters are a function of the microcycles
  that ran. The model and the core in the PL count the same
  microcycles with the same integer arithmetic, so they get the same
  values at each microcycle. A record of a run on the PL thus replays on
  the model.
- `ucycle_ns` is a setting: a fraction Q + R/D of nanoseconds with D of
  at most 65 535, from 1/65 535 ns to 999 024 ns. The default is 40. In
  the fast pass of the 415 single-instruction cases on the board, the
  build of step R1c took 4.26 clocks of 10 ns for each microcycle
  **[measured]** (2026-11-30, `ks10-pl cases`, the bitstream with 3
  clocks and fill 0: 55 827 microcycles in 237 831 clocks;
  [`pl-core-results.md`](../archive/ucode-core/docs/pl-core-results.md), "Step R1c"). So 40 ns is
  near the real time of a microcycle of the core. A smaller value makes
  a faster machine for the guest.
- In the PL, the clocks of a microcycle (`CYCLE_CLOCKS`, decision 13 of
  [`pl-core.md`](../archive/ucode-core/docs/pl-core.md)) and `ucycle_ns` do not depend on each
  other. In device time, `--pace realtime` holds the core at this time
  with `DEADLINE` (step R2e3). In wall clock, the guest sees the speed of
  the core.

### Who reads the counters

- **The 1 ms clock** of the APR ticks in the microcycle in which the
  MSEC counter carries. The tick sets DPMC E1 at the end of that
  microcycle, after the copy E3 ← E1 and after `CLR 1 MSEC`
  ([`data-path.md`](data-path.md), "1 ms timer"). A tick in a word with
  `SPEC/CLRCLK` thus stays pending. The tick does not wait for an
  instruction boundary, so a tick can come inside a BLT.
- **DBM input 2** reads bits 24–33 of the MSEC counter. In the core it
  reads a copy of these bits that loads at the end of each microcycle.
  In device time the copy equals the counter. In wall clock it does not
  change inside a microcycle, so the paths from it keep the clocks of a
  microcycle ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decisions 13 and 36).
- **The devices and the 8080** keep their place in the program: they run
  at the instruction boundary (`SPEC/NICOND`). Each device event has a
  time in nanoseconds, and runs at the first boundary at or after that
  time. So a DMA or an interrupt of a device does not come inside an
  instruction.
- **The deadline** of the PL (`DEADLINE`) is in nanoseconds of
  `time_ns`.

### DSKDA

DSKDA waits for a tick of the 1 ms clock, enables its interrupt, and
expects the next tick inside a BLT of 2001 (octal) words
([`verification.md`](verification.md), "DEC diagnostics on the DEC
microcode"). The BLT takes 6166 microcycles **[measured]** 2026-12-01:
DSKDA on V117 with all switches 0 at 40 ns, the `BLT` at 034273, from
its start to the next instruction (a program outside the repository
that counts the microcycles of each instruction). The next tick comes
inside the BLT only if the BLT ends more than 999 024 ns after the
first tick. So the test passes only above a limit of `ucycle_ns`.

**[measured]** 2026-11-30, DSKDA on V117 with all switches 0, one run
for each value (`emu/ks10-core-uop/tests/diag.rs`,
`dskda_limit_of_ucycle_ns`):

| `ucycle_ns` | Result |
|---|---|
| 40, 150, 155 and 159 ns | Fails: "INTERRUPT DID NOT OCCUR DURING BLT" |
| 160, 161, 162, 163, 165 and 170 ns | Passes: `END PASS 1.` after 122 407 366 to 122 622 078 instructions |
| 250 ns | Passes: `END PASS 1.` after 124 576 503 instructions |

- The limit is between 159 ns and 160 ns. If the BLT alone had to last
  one tick, the limit would be 999 024 ns / 6166 = 162.0 ns. The
  measured limit is lower, so the instructions between the first tick
  and the BLT also count **[estimate]** (basis: the two numbers).
- The default of 40 ns is below the limit. So the default runs of DSKDA
  keep the switch INHBLT, and the run at 250 ns is a regression test
  (`dskda_all_switches_0_at_250_ns`). The model with the time base in
  instructions fails it **[measured]** 2026-11-30.
- That run is a test of the time base in microcycles, not of the tick
  inside an instruction. A changed copy of the model that counts
  microcycles but holds each tick until the `NICOND` word also passes
  it (`END PASS 1.` after 124 287 341 instructions) **[measured]**
  2026-11-30. Why that copy passes is not examined.
- The tick inside an instruction has its own tests, and they fail with
  that copy **[measured]** 2026-11-30: the unit tests
  `the_carry_of_the_msec_counter_is_the_tick` and
  `a_tick_in_a_clrclk_word_stays_pending` of `ks10-core-uop`, and the
  tests of the tick in the record of the C interface. In the core, the
  directed cases of `tb_ks10` test it
  ([`pl-core-results.md`](../archive/ucode-core/docs/pl-core-results.md), "Step R2b").

DSKEC also meets the new tick: at 40 ns it reaches the path of the tick
in a page fail (`SKIP/-1 MS`, `PFTICK`, `CLRCLK`, `TOCK`) **[measured]**
2026-11-30 (`dskec_takes_the_tick_in_a_page_fail`: 3, 3 and 2
microcycles at `PFTICK` on V117, V123 and V130).

### Units of the constants

- The microcode-level model takes `ucycle_ns` (`run --ucycle-ns`,
  `[machine] ucycle_ns`, the input `ucycle_ns` of the record).
  `ks10-core-soft` keeps its rate: `INSTRUCTIONS_PER_MS`, `--mips`,
  `[machine] instructions_per_ms` and the input `rate` of the record
  ("The software processor").
- The delays of `ks10-machine` are in nanoseconds: the output and input
  gaps of the CTY (`OUTPUT_DELAY`, `INPUT_GAP`), the timing of the RH11,
  the TM03, the DZ11, the CH11 and the IMP. Their values are the
  estimates of the time base in instructions, at 1000 ns for each
  instruction ([`unknowns.md`](unknowns.md)).
- `Machine::now` of the model and the deadlines of the devices are
  nanoseconds of `time_ns`. The model has no rate and no register of the
  last tick.
- A device time plus a delay wraps at 2^64 ns, as `time_ns` does
  ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 53). `Io::shift_time` and
  `Console::shift_time` clamp: they move a checkpoint to another time
  base.
- The core in the PL has the counters in `ks10_time.sv`, with the
  increments Q, R, D, A, B and M as inputs, and `TICK_MODE` 1 (device
  time), 2 (wall clock), and 0 or 3 (off) ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md),
  decision 36). Step R2e3 adds `STOP_TIME`, the device time at the
  start of the word of a stop, and `DEADLINE` to the register block
  (`spec/regmap.toml`). Version 7 of step R2f adds `TICK_MODE`, the live
  `TIME`, the MSEC counter, their remainders, the store of the four
  counters and the increments ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decisions 62
  to 65).

### Records and checkpoints

- A record of the model has the input `UcycleNs` at its start. The
  model refuses a record without it, with a message. No record of the
  model is kept in `tests/`.
- The stamps of the inputs of a record are instruction counts, for both
  processors. The waits of the scripts, `ITS_BUILD_WAIT` and `QUIET` are
  in instructions too.
- A checkpoint has the instruction count, `time_ns` and the MSEC
  counter with their remainders, and the increments. `per_ms` stays for
  `ks10-core-soft`. The checkpoint format gets a new number. A
  checkpoint of `ks10-core-soft` at a rate that does not divide
  1 000 000 ns loads on the model with a rounded time.
- A checkpoint of the model also has its page table and the copy of the
  1 ms flag, so that a run from it repeats the run that saved it
  ([`checkpoint.md`](checkpoint.md), decision 4).

### The software processor

`ks10-core-soft` has no microcycles, so it cannot count device time as
the model does. It keeps the instruction count and its rate as its time
([`emulator.md`](emulator.md), "Design decisions", decision 29). For the
delays of `ks10-machine`, each of its instructions is 1000 ns, so its
runs do not change. It keeps a tick in each millisecond of its time
base, 0.0976 % slow against the KS10.

## Open questions

1. Whether a device event inside a long instruction is necessary. The
   KS10 does a DMA at any time; the model does it at boundaries. No test
   needs it now.

## Points decided

Design decisions of 2026-11-30:

1. In the modes of device time, each microcycle adds a fixed
   `ucycle_ns` to `time_ns`: a fraction of nanoseconds, with the default
   40. The `T` field and the waits for memory do not count. For the
   microcode-level model and the core in the PL, `ucycle_ns` replaces
   `--mips`; `ks10-core-soft` keeps `--mips` as its rate ("The software
   processor"). Reasons:
   - The design goal is the fastest KS10, not the timing of a KS10
     ([`architecture.md`](architecture.md), decision 2).
   - The `T` field does not set the length of a microcycle of the core
     in the PL. A wait for memory adds clocks, not microcycles
     (decisions 2 and 3 of [`pl-core.md`](../archive/ucode-core/docs/pl-core.md)). A count of
     microcycles is the same in the model and in the core.
   - The default is near the time of a microcycle on the board. A
     deterministic run on the board then behaves like a run with the
     wall clock.
   - A fraction gives a core with a faster clock its time for each
     microcycle, for example 10/3 ns.
2. The PL runs daily use with the wall clock, and nothing limits the
   speed of the core. Reason: the guest gets the full speed of the
   core, as the ITS build needs.
3. The time is two counters with a fractional remainder: `time_ns` and
   the MSEC counter of 4.1 MHz ("Two counters, one event"). The 1 ms
   tick is the carry out of the 12 bits of the MSEC counter, and DBM
   input 2 reads the counter. Reasons:
   - The KS10 ticks each 4096 counts of 4.1 MHz, not each millisecond
     ("Facts of the KS10"). A tick each 1 000 000 ns makes the time of
     the guest slow by 0.0976 %.
   - A count that is not in phase with the tick lets `RDTIME` go back by
     about 976 ns before each tick **[measured]** 2026-11-30 (a
     simulation of a count of `time_ns` × 4.1 MHz with a tick at each
     multiple of 1 000 000 ns).
   - Integer arithmetic with a remainder does not drift, also for a
     clock of the PL or a `ucycle_ns` that is not a whole number of
     nanoseconds, for example 150 MHz. A binary fraction of a fixed width
     drifts for such values: 8 bits give about 195 ppm at 150 MHz.
   - The core needs no divider for the count and no register for the
     last tick.
4. The delays of `ks10-machine` are in nanoseconds. The model counts
   them in nanoseconds, and `ks10-core-soft` counts 1000 ns for each
   instruction. Reason: the runs of `ks10-core-soft` stay the same, as
   decision 29 of [`emulator.md`](emulator.md) needs.
5. The default runs of DSKDA keep INHBLT, and a run with all switches 0
   at 250 ns is its regression test ("DSKDA"). Reason: the default of
   40 ns is a faster machine than DSKDA expects.
