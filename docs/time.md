# Global time

State (2026-11-29): a proposal, under discussion. The section "Points
decided" lists the design decisions of 2026-11-29; the rest is not
decided yet. The present design is in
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
  `tests/diag.rs`; [`microcode-model.md`](microcode-model.md), "DEC
  diagnostics on the DEC microcode").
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

From EK-OKS10-TM-002, 5.7.3 to 5.7.6 and figures 5-27 and 5-28 (pages
5-62 to 5-65) **[manual]**:

- A read: BUS DATA CYCLE comes 750 ns (5 T clocks) after the start of
  the command/address cycle. If the data needs a correction, it comes
  150 ns later.
- A write: the processor sends the data in the data cycle after the
  command/address. It waits for the bus grant, not for the memory. The
  memory keeps BUS MEM BUSY until about 600 to 750 ns after the
  command/address **[estimate]** (basis: a reading of figure 5-27), and
  the next bus cycle waits for it.
- A read-pause-write keeps BUS MEM BUSY from the read to the write.

## Proposal

### One counter, two sources

The machine has one count `time_ns` (64 bits, nanoseconds since power
on). Two modes set how it advances:

| Mode | Source of `time_ns` | Repeatable |
|---|---|---|
| Device time (tests, record, replay, `--pace fast` and `realtime`) | Each processor cycle adds its length: (2 + T) × `tick_ns`, or `tick_ns` for a fast shift cycle, and the stops for memory ("Memory in device time") | Yes |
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

### Memory in device time

The stops of the processor for memory are a function of the microcycles
too, so that device time stays repeatable. They use the typical times of
the figures above, in T clocks, so that they scale with `tick_ns`:

- The command/address cycle starts at the clock of the word that starts
  the memory cycle **[estimate]** (basis: DPM5 loads START CYCLE at that
  clock; [`microcode-model.md`](microcode-model.md), "The cycle in the
  registers").
- A read: the word that completes the read ends no earlier than 5 T
  clocks after the end of the word that started it, and 6 T clocks if
  the memory corrects the data. Example: a start word, then the word
  that completes the read with `T` 0: 2 + 5 T clocks in place of 2 + 2,
  so the read stops the processor for 3 T clocks (450 ns) **[estimate]**
  (basis: figure 5-28).
- A write: no stop of the processor. The next memory cycle of the
  processor starts no earlier than 5 T clocks after the end of the word
  that started the write **[estimate]** (basis: figure 5-27).
- A cycle that the cache of the KS10 answers, and an AC reference, have
  no bus cycle and no stop.
- The time of the bus arbitration is 0 **[estimate]** (basis: a single
  processor; the Unibus adapters are rare masters).

### The core in the PL

The clocks of a microcycle in the PL (`CYCLE_CLOCKS`, decision 13 of
[`pl-core.md`](pl-core.md)) and `tick_ns` do not depend on each other:

| Mode of the PL | `TIME` | The guest sees |
|---|---|---|
| Device time | Adds the length of each microcycle in device time, as the model does | A machine with `tick_ns`. The core runs ahead of this time; `--pace realtime` holds it with `DEADLINE` |
| Wall clock | Adds 10 ns at each clock | The speed of the core: about 10 times a KS10 ([`pl-core.md`](pl-core.md), "Speed") |
| Wall clock with a governor | Adds 10 ns at each clock | A machine with `tick_ns` in real time |

The governor holds the clock enable of a microcycle until real time
reaches the device time of the end of that microcycle. It keeps the
difference of the two times in an accumulator, so the rate stays exact
over a long run if `tick_ns` is not a multiple of 10 ns. If a
microcycle of `tick_ns` is shorter than the clocks of the core, the core
cannot follow, and runs at its own speed. A miss of the PL cache is
hidden while the real wait is shorter than the stop in device time.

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
  the field `rate` of the record: replaced by `tick_ns`.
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

1. The time of an I/O cycle: the bus timing of the I/O cycles is in
   microcycles today ([`microcode-model.md`](microcode-model.md), "I/O
   cycles"). In device time, a cycle with I/O BUSY could add the time of
   the Unibus.
2. Whether a device event inside a long instruction is necessary. The
   KS10 does a DMA at any time; the model does it at boundaries. No test
   needs it now.
3. The form of the records: a record of today has the rate; a record of
   the new form has `tick_ns`. Old records then need a
   conversion or the old time base.

## Points decided

Design decisions of 2026-11-29:

1. `tick_ns` is a whole number of nanoseconds. A value of 1 gives 150
   times the speed of a KS10, which is enough.
2. Device time includes the stops for memory, with the typical times of
   the KS10 memory ("Memory in device time").
3. The work on the model and `ks10-machine` follows the merge of the
   branch of the DEC microcode.
4. The PL runs daily use with the wall clock and no governor: the guest
   gets the full speed of the core, as the ITS build needs. The
   governor is an option.

## Work

The model and `ks10-machine` change together. The branch of the DEC
microcode changes `emu/ks10-core-uop/src/machine.rs` and the device
time of the idle passes, so this work follows its merge. The PL gets the
counter in step R2 ([`pl-core.md`](pl-core.md), "Plan").
