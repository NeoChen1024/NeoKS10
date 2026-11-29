# Global time

State (2026-11-29): a proposal, under discussion. Nothing here is a
design decision yet. The present design is in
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
  `tests/diag.rs` on the branch of the DEC microcode).
- The instruction count has no relation to the time of the KS10. The
  KS10 takes about 3.1 µs for each instruction of the ITS boot, not 1 µs
  **[estimate]** ([`pl-core.md`](pl-core.md), "Workload").
- The delays of the devices are counts of instructions
  ([`emulator.md`](emulator.md), "Time"). A device time in nanoseconds
  is the unit of the manuals: line speeds, seek and transfer times.

## Facts of the KS10

From EK-OKS10-TM-002, 5.2.1 and 5.2.2 (pages 5-8 to 5-12) **[manual]**:

- The T clock is 6.66 MHz, a period of 150 ns. A crystal of 26.666 MHz
  and a divider by 4 give it.
- A processor cycle is 2 + T T clocks: 300, 450, 600 or 750 ns for `T` 0
  to 3.
- A memory read or write stops the CPU clock until the data cycle (READ
  DELAY) or the bus grant (WRITE DELAY). The length of the stop depends
  on the memory controller and the bus.
- In a fast shift (`MULTI SHIFT` with FE SIGN 1), the CPU clock runs at
  the full T clock rate: one cycle is 150 ns, not 2 + T T clocks. The
  model counts 2 + T T clocks for each such cycle today
  (`Machine::step_word`, `ticks`).
- The MSEC counter of DPMC counts 4.1 MHz in 12 bits
  (`Machine::dbm_exp`, M8621-0-DPMC).

## Proposal

### One counter, two sources

The machine has one count `time_ns` (64 bits, nanoseconds since power
on). Two modes set how it advances:

| Mode | Source of `time_ns` | Repeatable |
|---|---|---|
| Device time (tests, record, replay, `--pace fast` and `realtime`) | Each processor cycle adds its length: (2 + T) × `tick_ns`, or `tick_ns` for a fast shift cycle, plus a fixed time for each memory cycle | Yes |
| Wall clock (`--pace normal`, `TICK_MODE` "wall clock" of the PL) | The host clock, or a counter of the PL clock (10 ns at 100 MHz) | No |

- In device time, `time_ns` is a function of the microcycles that ran.
  The model and the core in the PL count the same microcycles, so they
  get the same `time_ns` at each microcycle. A record of a run on the PL
  thus replays on the model, as today.
- `tick_ns` is a setting with the default 150 (the KS10). A smaller value
  makes a faster machine for the guest. This replaces `--mips`: the ITS
  build needs a machine that is faster than a KS10 ([`emulator.md`](emulator.md),
  "Time", the decision of 2026-11-28). With `tick_ns` 15, the guest sees
  a machine about 10 times as fast as a KS10.
- The time of a memory cycle in device time is a setting too
  (`mem_ns`), default 0. A source for the stop of the KS10 memory is
  open.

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
  is in nanoseconds. The core adds the length of each microcycle to
  `TIME`: one 64-bit adder at the clock enable.

### Constants that change their unit

- `INSTRUCTIONS_PER_MS`, `--mips`, `[machine] instructions_per_ms` and
  the field `rate` of the record: replaced by `tick_ns` (and `mem_ns`).
- The delays of `ks10-machine`: the output and input gaps of the CTY
  (`OUTPUT_DELAY`, `INPUT_GAP`), the timing of the RH11, the TM03, the
  DZ11, the CH11 and the IMP.
- `Machine::now`, `last_tick`, `per_ms` and `Io::deadline` of the model,
  and the times of the scripts and the records.
- In the PL: `PER_MS`, `LAST_TICK`, `TIME`, `DEADLINE` and `TICK_MODE` of
  the register block (`spec/regmap.toml`).

### The software processor

`ks10-core-soft` has no microcycles, so it cannot count device time as
the model does. [`unified-core.md`](unified-core.md) proposes to replace
it with a fast path in the model. Until then, `ks10-core-soft` keeps the
instruction count as its time, and the runs that compare it with the
model at each instruction use that time on both sides.

## Open questions

1. The time of a memory cycle of the KS10 (`mem_ns`): the MOS memory
   timing of EK-OKS10-TM-002, figures 5-27 and 5-28, can give it.
2. The time of an I/O cycle: the bus timing of the I/O cycles is in
   microcycles today ([`microcode-model.md`](microcode-model.md), "I/O
   cycles"). In device time, a cycle with I/O BUSY could add the time of
   the Unibus.
3. Whether a device event inside a long instruction is necessary. The
   KS10 does a DMA at any time; the model does it at boundaries. No test
   needs it now.
4. The form of the records: a record of today has the rate; a record of
   the new form has `tick_ns` and `mem_ns`. Old records then need a
   conversion or the old time base.
5. The rate of the wall clock mode with the PL: the core runs about 10
   times as fast as a KS10 ([`pl-core.md`](pl-core.md), "Speed"). The
   guest then sees a fast machine, as the ITS build needs.

## Work

The model and `ks10-machine` change together. The branch of the DEC
microcode changes `emu/ks10-core-uop/src/machine.rs` and the device
time of the idle passes, so this work follows its merge. The PL gets the
counter in step R2 ([`pl-core.md`](pl-core.md), "Plan").
