# Global time

State (2026-11-30): a proposal, partly decided. The section "Points
decided" lists the design decisions of 2026-11-30: the length of a
microcycle in device time (`ucycle_ns`) and the daily use of the PL.
The other parts are a proposal. The present design is in
[`emulator.md`](emulator.md), "Time", and in decision 7 of
[`pl-core.md`](pl-core.md).

This document proposes one time base for the whole machine: a 64-bit
count of nanoseconds. The processor, the 1 ms clock of the APR, the
8080 console and the devices read the same count.

## The problem

- Today the virtual time is the instruction count, at a rate
  (`INSTRUCTIONS_PER_MS`, `--mips`). The devices run and the 1 ms clock
  ticks only at instruction boundaries.
- The DEC diagnostic DSKDA expects a tick of the 1 ms clock inside one
  BLT of 2001 (octal) words. The model gives none, so DSKDA needs the
  switch INHBLT **[measured]** (2026-11-29, `emu/ks10-core-uop`
  `tests/diag.rs`; [`verification.md`](verification.md), "DEC
  diagnostics on the DEC microcode").
- The delays of the devices are counts of instructions
  ([`emulator.md`](emulator.md), "Time"). A device time in nanoseconds
  is the unit of the manuals: line speeds, seek and transfer times.

## Facts of the KS10

- The MSEC counter of DPMC counts 4.1 MHz in 12 bits **[manual]**
  (`Machine::dbm_exp`, M8621-0-DPMC).

## Proposal

### One counter, two sources

The machine has one count `time_ns` (64 bits, nanoseconds since power
on). Two modes set how it advances:

| Mode | Source of `time_ns` | Repeatable |
|---|---|---|
| Device time (tests, record, replay, `--pace fast` and `realtime`) | Each microcycle adds `ucycle_ns`. The `T` field and the waits for memory do not count | Yes |
| Wall clock (`--pace normal`, `TICK_MODE` "wall clock" of the PL) | The host clock, or a counter of the PL clock (10 ns at 100 MHz) | No |

- In device time, `time_ns` is a function of the microcycles that ran.
  The model and the core in the PL count the same microcycles, so they
  get the same `time_ns` at each microcycle. A record of a run on the PL
  thus replays on the model, as today.
- `ucycle_ns` is a setting: a whole number of nanoseconds, with the
  default 40. In the fast pass of the 415 single-instruction cases on
  the board, the build of step R1c took 4.26 clocks of 10 ns for each
  microcycle **[measured]** (2026-11-30, `ks10-pl cases`, the bitstream
  with 3 clocks and fill 0: 55 827 microcycles in 237 831 clocks;
  [`pl-core-results.md`](pl-core-results.md), "Step R1c"). So 40 ns is
  near the real time of a microcycle of the core. A smaller value makes
  a faster machine for the guest.

### The core in the PL

The clocks of a microcycle in the PL (`CYCLE_CLOCKS`, decision 13 of
[`pl-core.md`](pl-core.md)) and `ucycle_ns` do not depend on each other:

| Mode of the PL | `TIME` | The guest sees |
|---|---|---|
| Device time | Adds `ucycle_ns` at each microcycle, as the model does | A machine with `ucycle_ns` for each microcycle. `--pace realtime` holds the core at this time with `DEADLINE` |
| Wall clock | Adds 10 ns at each clock | The speed of the core ([`pl-core.md`](pl-core.md), "Speed" in "Microcycle") |

With the default `ucycle_ns`, the time of a microcycle in device time is
near its time on the board. A deterministic run on the board then
behaves like a run with the wall clock.

### Who reads the counter

- **The 1 ms clock** of the APR ticks when `time_ns` passes a multiple of
  1 000 000, in the microcycle in which it passes. It does not wait for
  an instruction boundary: the flag of DPMC is a flip-flop of the
  processor. DSKDA then gets its tick inside the BLT.
- **The MSEC count** of DBM input 2 is `time_ns` × 4.1 MHz, modulo 2^12,
  in place of a fraction of the instruction count.
- **The devices and the 8080** keep their place in the program: they run
  at the instruction boundary (`SPEC/NICOND`). Each device event has a
  time in nanoseconds, and runs at the first boundary at or after that
  time. So a DMA or an interrupt of a device does not come inside an
  instruction, as today.
- **The deadline** of the PL (`DEADLINE`, `TIME` of the register block)
  is in nanoseconds. The core adds `ucycle_ns` to `TIME` at each
  microcycle: one 64-bit adder at the clock enable.

### Constants that change their unit

- `INSTRUCTIONS_PER_MS`, `--mips`, `[machine] instructions_per_ms` and
  the field `rate` of the record: replaced by `ucycle_ns` for the
  microcode-level model and the core in the PL. `ks10-core-soft` keeps
  `--mips` and `instructions_per_ms` as its rate ("The software
  processor").
- The delays of `ks10-machine`: the output and input gaps of the CTY
  (`OUTPUT_DELAY`, `INPUT_GAP`), the timing of the RH11, the TM03, the
  DZ11, the CH11 and the IMP.
- `Machine::now`, `last_tick`, `per_ms` and `Io::deadline` of the model,
  and the times of the scripts and the records.
- In the PL: `PER_MS`, `LAST_TICK`, `TIME`, `DEADLINE` and `TICK_MODE` of
  the register block (`spec/regmap.toml`). A new register `UCYCLE_NS`
  holds `ucycle_ns`.

### The software processor

`ks10-core-soft` has no microcycles, so it cannot count device time as
the model does. It keeps the instruction count and its rate as its time
([`emulator.md`](emulator.md), "Design decisions", decision 29).

## Open questions

1. The time of an I/O cycle: the bus timing of the I/O cycles is in
   microcycles ([`microcode-model.md`](microcode-model.md), "I/O
   cycles"), and each of them adds `ucycle_ns`. The numbers of these
   microcycles are estimates; [`pl-core.md`](pl-core.md), "Open items",
   lists them as a candidate of simplification.
2. Whether a device event inside a long instruction is necessary. The
   KS10 does a DMA at any time; the model does it at boundaries. No test
   needs it now.
3. The form of the records: a record of today has the rate; a record of
   the new form has `ucycle_ns`. Old records then need a conversion or
   the old time base.

## Points decided

Design decisions of 2026-11-30:

1. In the modes of device time, each microcycle adds a fixed
   `ucycle_ns` to `time_ns`: a whole number of nanoseconds, with the
   default 40. The `T` field and the waits for memory do not count.
   For the microcode-level model and the core in the PL, `ucycle_ns`
   replaces `--mips`; `ks10-core-soft` keeps `--mips` as its rate ("The
   software processor"). Reasons:
   - The design goal is the fastest KS10, not the timing of a KS10
     ([`architecture.md`](architecture.md), decision 2).
   - The `T` field does not set the length of a microcycle of the core
     in the PL. A wait for memory adds clocks, not microcycles
     (decisions 2 and 3 of [`pl-core.md`](pl-core.md)). A count of
     microcycles is the same in the model and in the core.
   - The default is near the time of a microcycle on the board. A
     deterministic run on the board then behaves like a run with the
     wall clock.
2. The PL runs daily use with the wall clock, and nothing limits the
   speed of the core. Reason: the guest gets the full speed of the
   core, as the ITS build needs.

## Work

The model and `ks10-machine` change together. The PL gets the counter
in step R2 ([`pl-core.md`](pl-core.md), "Plan").
