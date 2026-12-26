# Experiment: the memory path between the PL and the PS

State (2026-12-26): the experiment ended. Part B is measured (M1 to M3),
except the ECC variations of B8 and B9. Part A is measured for the ITS
boot (A1). Part C and the other workloads of Part A are not done: the
pipelined core runs ITS on the board with the cache that these results
gave. The test design and its program are in
[`archive/memprobe`](../archive/memprobe/README.md). The paths and the
commands of Part B are those of commit 9995495, the last one with both in
their place.

Parts A, B and C give the plan. Each number in the plan is a parameter
to measure or an **[estimate]**. "Inputs to decisions" names the design
decisions that use the results. "Record of results" has the results.

## Purpose

The processor is in the PL. The guest memory is in the PS DDR3. The PL
core keeps a cache and a write queue ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md),
decision 8). The experiment answers these questions:

1. How many reads and writes does the guest make, and where?
2. How much time does one read and one write through an HP port take?
3. How many writes for each second can the path accept continuously?
4. Does the path keep the order of a write and a later read of the same word?
5. How fast can the PS program use the same memory through a non-cached
   mapping?

The first core of this document is the archived microcode core
([`archive/ucode-core`](../archive/ucode-core/README.md)). The measurements
of the path also apply to the pipelined core.

The answers give the clock of the HP port, the cache size, the line size
and the refill order of the first core ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md),
decisions 1, 8 and 11). They also give the evidence for the non-cached
mapping on the PS ([`architecture.md`](architecture.md), "Parts"). The
depth of the write queue needs Part C, which is not done.

The experiment has three parts. Part A uses software only. Part B uses
the board, and it needs no PDP-10 logic. Part C combines the results of
Parts A and B.

## Conditions

- Part A needs a model that boots ITS, with a hook that writes a memory
  trace. The microcode-level model has it (`Machine::trace`,
  `emu/ks10-core-uop/examples/mem_trace.rs`). Its trace has the cycles on
  the bus: an AC reference is not in it. The model and the design have
  no cache of the KS10 ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 29), so the
  trace has each other read.
- Part B needs the PS/PL interface of the board repository: the reserved
  memory region, the UIO node and the PL clocks. See `docs/pl-interface.md`
  in <https://github.com/NeoChen1024/PYNQ-Z2>.
- The reserved region is larger than the guest memory. The tests use the
  first 4 MiB of it, the size of 512 Ki words at 8 bytes for each word.

## Part A: the demand of the guest

Record a trace of each guest memory access: address, read or write, and the
number of the instruction. Record these workloads:

| Workload | Reason |
|---|---|
| ITS boot to the prompt | Start of the system, much I/O |
| Idle system, 60 s | The background load |
| An assembly with MIDAS | Typical processor work |
| A part of the ITS build | Many processes and much paging |
| One DEC diagnostic | Unusual access patterns |

From each trace, calculate:

- Reads and writes for each instruction.
- The longest sequence of writes with no read between them.
- The number of different words and of different pages in windows of 10^3,
  10^5 and 10^7 instructions.
- The miss rate of a cache model for each combination of these parameters:

| Parameter | Values |
|---|---|
| Cache size | 4 Ki, 16 Ki, 64 Ki words |
| Line size | 1, 4, 8, 16 words |
| Associativity | Direct-mapped, 2-way |

The cache model is a small program. Keep it in `tb/` with a test of its own.
It is `tb/cachesim/cachesim.cpp`; `make mem-trace KS10_ITS_DISK=<rp0.dsk>`
records the trace of the ITS boot and runs the model.

A1 records the ITS boot. The other workloads are not recorded yet, so
their miss rates are not known. The pipelined core needs these miss
rates more than the first core does.

## Part B: the supply of the path

### Test design

The PL design is `rtl/memprobe/`, and a program on the PS controls it. The
register map is the block `memprobe` of `spec/regmap.toml` (`docs/regmap.md`).

Design decision of 2026-11-26: the test design is a probe. Its checks and
measurements use 100 MHz. Builds at 50 MHz and 150 MHz are optional, and
the design does not grow in complexity to meet timing at 150 MHz. A build
that does not meet timing is recorded, not fixed. Reasons:

- The design measures the path. It is not a part of the core, so more
  logic for a higher clock gives no new answer to the questions of
  "Purpose".
- The M1 results already give B7 at 50 MHz and 150 MHz.
- At 150 MHz the margin is small: a build of the M2b design met timing
  with a setup slack of 0.050 ns only **[measured]** (M2b, "Timing at
  150 MHz").

The first core also runs the HP port at 100 MHz
([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 1).

- The registers on M_AXI_GP0 use FCLK0 (100 MHz). They answer also when the
  MMCM is not locked.
- An MMCM makes `clk_m` from FCLK0 for the HP side. A bitstream has one
  frequency: 100 MHz, or 50 MHz or 150 MHz as an option (B7).
  `CAPS.CLK_MHZ` gives it.
- A traffic generator is an AXI3 master. Its reads use the HP port of
  `MODE.RD_PORT`, and its writes the port of `MODE.WR_PORT` (HP0 to HP3).
  Registers set the operation (read, write, mixed, order, fill, check), the
  address pattern
  (sequential, random, fixed), the burst length, the span, the gap between
  transactions, the share of reads, and the number of transactions in
  progress (up to 16, each with its own AXI ID).
- The R beats of different IDs can come in any order. The design looks up
  the ID of each R and B in a table: start time, address, next beat.
- In the cycle of an address handshake the design can set the next VALID,
  so that one address can go in each cycle.
- ORDER (B6): a write of a value, then a read of the same address GAP cycles
  after the WLAST handshake, without a wait for B. ORDER_REVERSE puts the
  read first; its reads must then give the old value, a check that the
  comparison works.
- `MODE.SIZE` selects 64-bit or 32-bit beats. 32-bit beats use the 32-bit
  mode of the AFI: the data is in bits 31:0, and WSTRB is 0x0F (UG585
  v1.7, section 5.3.6). The AFI has a `32BitEn` bit for each channel of
  each port. These bits are PS registers, so a new bitstream does not
  change them. Before a 32-bit run, the PS program sets the bits of the two
  channels of the run. It never sets them back to 0 (results of M2c), so a
  64-bit run after a 32-bit run needs a reset of the PS.
- `MODE.WRAP` makes the reads WRAP bursts (B3w). The address sequence gives
  the block of each burst, and the burst starts at the beat
  `MODE.WRAP_BEAT` of the block. The beats after the end of the block come
  from its start. The checker of VERIFY expects the beats in this order,
  and `RD_FIRST` is the latency to the beat of `WRAP_BEAT`. Only READ
  runs with 2, 4, 8 or 16 beats of 64 bits accept WRAP; the writes stay
  INCR bursts.
- The bus address is the base of the reserved region plus an offset of
  24 bits. Thus no configuration can make an access outside the region.
- Timers count `clk_m` cycles from the address handshake to the first R
  beat, to RLAST, and to B (note "Latency" of the register map).
- Three histograms of 1024 bins, with minimum, maximum and sum. Each
  histogram has four block RAM banks, so that it takes one sample in each
  cycle.
- A data checker with the pattern of the note "Data pattern". The writes
  write the same pattern, so that with VERIFY the reads of a mixed run are
  checked too (a check of the design itself with many transactions).
- Counters: transactions, stall cycles, response errors, data errors.

If the MMCM loses the lock during a run, the domain of `clk_m` goes into
reset, and the run ends without DONE. The HP port can then keep a
transaction that the design started. Thus the PS program loads the PL again
after a loss of the lock.

The versions of the design:

| Version | Commit milestone | Features |
|---|---|---|
| 1 | M1 | One transaction in progress, sequential addresses, 64-bit beats, HP0 |
| 2 | M2a | Up to 16 in progress, random and fixed addresses, mixed operations, VERIFY, HP0 |
| 2 | M2b | Also one address in each cycle, ORDER, HP0 to HP3 |
| 2 | M2c | Also 32-bit beats |
| 3 | M3 | Also WRAP read bursts |

`CAPS` shows the features of a bitstream. The PS program does not start a measurement that needs a feature
that `CAPS` does not have.

Verification of the test design (`tb/memprobe/`):

- `tb_core` simulates the design with a model of four HP ports and one
  memory, random latencies, injected errors and two clocks with different
  periods. The model answers in any order across IDs and interleaves R
  beats. It can make a write visible to reads some cycles late, so that an
  ORDER read sees the old value. It computes the expected
  histograms, counters and data errors from its own record of the
  handshakes, and checks the IDs, the order of the W beats, the limit of
  transactions in progress, the ports, the ORDER timing and the spread of
  RANDOM addresses. For WRAP reads, the model checks ARBURST, the length
  and the start beat, and gives the beats in the order of a WRAP burst
  (AXI3). For 32-bit beats, the model checks AxSIZE and WSTRB,
  writes only bits 31:0, and puts random values in bits 63:32 of RDATA. It
  also holds WREADY at 0 until the AW handshake of the burst, as the AFI
  can do in the 32-bit mode (UG585 v1.7, section 5.3.9).
- `tb_hist` tests one histogram: with 4 banks at one sample in each cycle,
  and with 1 bank and a full FIFO.
- `regs.sby` proves the AXI rules of the GP0 slave: each GP0 request gets
  its answer.
- `gen.sby` has the properties of the HP master. With version 2, two of its
  results are proofs: each address is in the reserved region (with the
  parameters of the design), and the assumptions allow the transactions
  (cover). The other properties (stable payload, span, alignment, unique
  IDs, OUTSTANDING limit, W order) reached the time limit of 600 s with 4
  IDs, as proofs and as a bounded check; this is not a pass. `tb_core`
  checks the same properties in simulation. Version 3 adds the rules of
  ARBURST and of WRAP bursts to these properties. The task `bmc_ar` checks
  the read addresses alone, with these rules, for 20 cycles: a bound, not a
  proof.
- `regs.sby` also proves that a run with WRAP has a configuration that
  the generator accepts.

### Measurements

| Number | Measurement | Variations |
|---|---|---|
| B1 | Latency of a 1-beat read | PS idle; PS with memory load; PS with SD card and network load |
| B2 | Latency of a 1-beat write | The same |
| B3 | Latency of a burst read to the first beat and to the last beat | 1, 2, 4, 8, 16 beats |
| B3w | Latency of a WRAP read burst to the first beat and to the last beat, with a check of the order of the beats | 2, 4, 8, 16 beats; start at beat 0 and at the last beat |
| B4 | Continuous write rate, random addresses in the 4 MiB | 1, 2, 4, 8 transactions in progress |
| B5 | Continuous rate of mixed reads and writes | Read share 50%, 80%, 95% |
| B6 | Order of a write and an immediate read of the same word, with no wait for the write response | Same port; read and write on two ports |
| B7 | B1 to B5 again | Data width 32 bits and 64 bits; PL clock 100 MHz, and 50 MHz and 150 MHz as an option |
| B8 | PS access to the region through the non-cached mapping: time for each word read, each word write, and the rate of `pread` from a file into the region | One core; both cores; with the ECC encoder of the PS side ([`memory-word.md`](memory-word.md)) |
| B9 | Consistency: the PS writes and the PL reads, then the PL writes and the PS reads | 10^9 words each direction, expected mismatches: 0; again with the ECC of [`memory-word.md`](memory-word.md) |

Notes:

- Give the latency as minimum, median, 99th percentile and maximum, in clock
  cycles and in nanoseconds.
- B6 shows if the path keeps the order of a write and a later read. If
  it does not, the cache must hold a read until the write to the same
  word has its response. The PL cache holds such a read in each case
  ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), "Memory").
- B3w decides the refill of the PL cache ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md),
  decision 11). The DDR controller takes INCR and WRAP bursts (UG585
  10.1.1); B3w shows if the AFI of an HP port passes them. If WRAP does
  not work, a refill starts at the start of the line, and the processor
  waits for the beats before its word.
- B3w uses 64-bit beats only. The PL cache uses them, and the 32-bit mode
  of the AFI changes the bursts (UG585 v1.7, Table 5-8).
- B8 limits the device models. Compare the `pread` rate with the read rate
  of the SD card that the board repository gives.
- B9 is the evidence for the map of the region without the CPU cache.
- If B1 or B8 is not sufficient, examine the ACP port as an alternative.
  That is a separate experiment.

### Procedure on the board

1. Build the bitstream from a commit with no changes: `make synth`. The
   `BUILD` register then identifies the design.
2. Build the program: `make cross`. The program is `emu/memprobe`.
3. Load the bitstream with `jtag/load.sh` of the board repository, and copy
   the program to the board.
4. As root, run `memprobe info`. It checks that the PL is configured and
   that FCLK0 runs before it reads a register. Then it checks the ID, the
   clocks and the reserved region.
5. Run `memprobe consistency --words 10000000` (a short B9). Continue only
   if it gives 0 mismatches.
6. Run all 64-bit measurements before the first 32-bit run (`--width 32`).
   After a 32-bit run, the program refuses 64-bit runs on its channels.
   Reset the PS before a 64-bit run or another design uses these ports
   (results of M2c).
7. Run `memprobe latency read` and `memprobe latency write` (B1, B2), and
   with `--beats 2`, 4, 8 and 16 (B3).
8. Run `memprobe latency read --beats N --wrap K` for 2, 4, 8 and 16 beats,
   with K = 0 and K = N - 1 (B3w). The program fills the span first, and
   the reads check each beat. A data error stops the command: the beats did
   not come in the order of a WRAP burst.
9. Put the output into `docs/data/` and the results section of this file.

`memprobe gp0` uses the same design for the time of a register access and
of the interrupt ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), "Stop cost").

## Part C: the two parts together

Run the traces of Part A through a model of the write queue. Use the write
latency and the write rate of Part B as the service time. Calculate for
queue depths of 4, 8, 16 and 32 entries:

- The share of processor cycles that the processor stops for a full queue.
- The share of cycles that it stops for a cache miss (from B3 and the miss
  rate of Part A).

Part C is not done. The write-through cache was chosen before it ("Inputs
to decisions"). Part C gives the depth of the write queue. It also gives
the stop time for a full queue and for a cache miss. The write-through
design needs a small stop time. I set the limit when the numbers exist.

## Inputs to decisions

Each item names the decision that used the results, and the results it
used.

- **Cache size, line size, associativity, refill order.** Decided:
  16 Ki words, lines of 8 words, 2 ways, and a WRAP refill from the word
  of the processor ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 11). Inputs:
  A1, B1 to B3, B3w (M3), and the block RAM that remains for the core
  (decision 11 gives the RAMB36 count).
- **Clock of the HP port.** Decided: 100 MHz, the clock of the core
  ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 1). Inputs: M1 to M3 at
  100 MHz; B7 at 50 MHz and 150 MHz.
- **Data width of the HP port.** Decided: 64-bit beats. A word is one
  64-bit value ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 8), and a line of
  8 words is one 8-beat burst (decision 11). Inputs: B7 at 32 bits
  (M2c): 1-beat 32-bit reads do not overlap, and a port keeps one data
  width from a reset of the PS.
- **One HP port, or one for reads and one for writes.** Decided: one
  port, HP0 ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 11 and "Parts of the
  core"). Inputs: B4, B5, B6 (M2a, M2b). The design does not rely on the
  order that B6 observed ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), "Memory").
- **Write-through cache, or a different design.** Decided before Part C:
  write-through ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), "Memory"). These results
  and facts support it:
  - With a write-through cache, the guest memory is current when the
    write queue is empty. The PS reads guest memory only in that state
    ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 8), so it needs no flush of
    the PL cache.
  - The writes use a small part of the port **[estimate]**. Basis: 0.19
    writes for each active instruction (A1), at 3.0 to 4.3 million
    instructions in each second ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), "Speed" in
    "Microcycle"),
    give less than 1 million writes in each second. One port accepted
    about 57 million 1-beat writes in each second (M2b).
- **Depth of the write queue.** Decided without Part C: 16 words. The
  performance model gives the clocks for 4 and for 16 words
  ([`core.md`](core.md), "Step P5").
- **Non-cached mapping on the PS, or the ACP port.** Decided: the
  non-cached mapping ([`architecture.md`](architecture.md), "Parts").
  Inputs: B8 (the B8 entry) and the full B9 (M1). The ACP port is not
  examined.

## Record of results

Each result has the mark **[measured]** with the date, the commit or
build of the test design, the kernel version and the method. Small
tables of data are in `docs/data/`. Raw traces stay outside the
repository.

### A1: the ITS boot on the microcode-level model

**[measured]** 2026-11-30, commit 14153bf (step R2a of
[`pl-core.md`](../archive/ucode-core/docs/pl-core.md): the model without the cache of the KS10),
x86-64 host. Method: `make mem-trace` (the boot of
`emu/ks10-core-uop/tests/its_boot.rs`: BT, `its` ESC G, a login,
`:listf sys;`, fill 0, `step_idle`, 1000 instructions for each
millisecond), then `tb/cachesim`. The trace starts after BT and ends at
the listing.

| Quantity | Value |
|---|---|
| Instructions | 137 370 648, of which 117 929 940 passes of the idle loop at once |
| Active instructions | 19 440 708 |
| Reads on the bus (data, fetch) | 7 945 315, 18 945 824: 1.38 for each active instruction |
| Writes of the processor | 3 684 021: 0.19 for each active instruction |
| Writes of devices (DMA, the 8080) | 1 438 533 |
| Longest run of writes without a read | 261 055 (a BLT that clears memory) |

The miss rate of the model, for each size, line size and
associativity, is in [`data/part-a-its-boot-miss.csv`](data/part-a-its-boot-miss.csv).
The model loads a line on a read miss, writes through without
allocation, invalidates a line at a write of a device, and replaces the
least recently used way. Some rows:

| Size (words) | Line (words) | Direct-mapped | 2-way | Misses, 2-way |
|---|---|---|---|---|
| 4 Ki | 1 | 7.5 % | 6.0 % | 1 616 088 |
| 4 Ki | 8 | 2.8 % | 1.8 % | 485 900 |
| 16 Ki | 4 | 1.4 % | 0.95 % | 255 284 |
| 16 Ki | 8 | 1.0 % | 0.56 % | 150 070 |
| 16 Ki | 16 | 1.0 % | 0.37 % | 98 884 |
| 64 Ki | 8 | 0.32 % | 0.27 % | 72 849 |

Limits:

- One workload. The idle system, an assembly with MIDAS, a part of the
  ITS build and a DEC diagnostic are not recorded yet.
- The passes of the idle loop at once are not in the trace. On the core
  each pass reads memory; most of these reads hit the cache, so the miss
  rate of the core is lower **[estimate]**.
- The windows of the program count all instructions, also the idle
  passes. Their numbers of different words and pages are thus not per
  active instruction; the output of `make mem-trace` has them.
- The first record of A1 (2026-11-29, commit 75b4f2f) had the cache of
  the KS10 in the model. Its trace had 5 488 039 data reads and
  7 520 767 fetches, 0.67 for each active instruction; the cache of the
  KS10 answered the other 13 882 333 reads. The misses of the PL cache
  model were about the same: 149 245 against 150 070 for 16 Ki words,
  lines of 8 words, 2-way (1.2 % then, 0.56 % now). The estimate of
  that record, about 0.6 %, holds. The writes, the device writes and
  the longest run of writes were equal.

### M1: first version of the test design, 100 MHz, PS idle

**[measured]** 2026-11-26. Design `rtl/memprobe` at commit 6fd9cc11 (the
`BUILD` register gave this value). Linux 6.18.64-pynq-z2. The bitstream was
loaded over JTAG. Conditions: `clk_m` 100 MHz (FCLK0 and `clk_m` measured
100.004 MHz against the monotonic clock of Linux), HP0, 64-bit beats, one
transaction in progress, sequential addresses in the first 4 MiB of the
reserved region, no other load on the PS.

**B9, short run.** Method: `memprobe consistency --words 10000000`. The PS
wrote 10485760 words and the PL checked them: 0 mismatches. The PL wrote
10485760 words and the PS checked them: 0 mismatches. The full B9 needs
10^9 words in each direction; it is not done yet.

**B1 to B3.** Method: `memprobe latency read|write --beats N --count 10000`,
GAP 0. The latency is in `clk_m` cycles (note "Latency" of the register
map); at 100 MHz, one cycle is 10 ns. All data is in
`docs/data/mem-path-m1-latency-100mhz.csv`, and the rates are in
`docs/data/mem-path-m1-rate-100mhz.csv`.

| Measure | Beats | Minimum | Median | 99th percentile | Maximum |
|---|---|---|---|---|---|
| Read, first beat (B1) | 1 | 19 | 19 | 38 | 75 |
| Read, first beat | 16 | 19 | 19 | 36 | 74 |
| Read, last beat (B3) | 16 | 34 | 34 | 51 | 89 |
| Write response (B2) | 1 | 12 | 12 | 12 | 13 |
| Write response (B3) | 16 | 31 | 31 | 31 | 32 |

- The first read beat comes after 19 cycles (190 ns) at the median, for all
  burst lengths. Then one beat comes in each cycle: the median of the last
  beat is 19 + (beats - 1) cycles.
- The write response comes after 12, 13, 16, 21 and 31 cycles at the median
  for 1, 2, 4, 8 and 16 beats: about 1.3 cycles for each more beat. The
  spread is 1 cycle or less.
- **[estimate]** The write response comes before the data is in the DDR
  memory. Basis: the writes have AxCACHE 0011 (bufferable), and the write
  latency does not vary as the read latency does. B6 must show if a read
  can pass such a write.
- With 16-beat writes, the rate was 369.9 MiB/s. This is equal to the
  write rate that the board repository gives for its test design, which
  also has one burst at a time (`docs/pl-interface.md` there, section "HP
  ports"). With 16-beat reads, the rate was 328.2 MiB/s.
- The stall counters count the cycles in which the next transaction waits
  for the one in progress. With one transaction in progress, this is
  nearly all cycles of a run.

### M1: full B9, loads on the PS, and B7

**[measured]** 2026-11-26, Linux 6.18.64-pynq-z2, the same conditions as
above except where a paragraph gives other conditions.

**B9, full run.** Design commit 6fd9cc11, 100 MHz. Method: `memprobe
consistency --words 1000000000`. The PS wrote 1000341504 words and the PL
checked them: 0 mismatches. The PL wrote 1000341504 words and the PS
checked them: 0 mismatches. This supports the decision to map the region
without the CPU cache (B9 in the table of measurements).

**B1 and B2 with loads on the PS.** Design commit 6fd9cc11, 100 MHz, 1-beat
transactions. Method: `memprobe latency read|write --count 100000`, with
the loads below. Data: `docs/data/mem-path-m1-load-100mhz.csv`.

- PS memory load: `--load-threads 2`. Two threads copied between buffers of
  16 MiB: 322 MiB/s during the read run, 245 MiB/s during the write run.
- SD card and network load: `dd` read the card at 22.6 MB/s. `iperf3
  --bidir` from a host on the LAN gave 260 Mbit/s to the board and
  341 Mbit/s from the board.

| Condition | Read median | Read p99 | Read maximum | Write median | Write p99 | Write maximum |
|---|---|---|---|---|---|---|
| PS idle | 19 | 37 | 89 | 12 | 12 | 12 |
| PS memory load | 24 | 64 | 100 | 12 | 12 | 13 |
| SD card and network | 19 | 56 | 102 | 12 | 12 | 32 |

The values are in cycles of 10 ns. The read latency increases with a load
on the PS; the maximum stays near 1 us. The write response does not change
at the median and p99. This agrees with the estimate above that the write
response does not wait for the DDR memory.

**B7, clock of the HP side.** Design commit 09728152 for 50 MHz and
150 MHz (the same `rtl/` as 6fd9cc11), 6fd9cc11 for 100 MHz. PS idle,
10000 transactions for each burst length. The short B9 (10485760 words in
each direction) gave 0 mismatches at each clock. Data:
`docs/data/mem-path-m1-latency-<clock>mhz.csv` and
`docs/data/mem-path-m1-rate-<clock>mhz.csv`.

| `clk_m` | Read, first beat, median | Read p99 (1 beat) | Write response, 1 beat | 16-beat reads | 16-beat writes |
|---|---|---|---|---|---|
| 50 MHz | 13 cycles, 260 ns | 25 cycles, 500 ns | 9 cycles, 180 ns | 199.4 MiB/s | 218.0 MiB/s |
| 100 MHz | 19 cycles, 190 ns | 38 cycles, 380 ns | 12 cycles, 120 ns | 328.2 MiB/s | 369.9 MiB/s |
| 150 MHz | 25 cycles, 167 ns | 53 cycles, 353 ns | 16 cycles, 107 ns | 417.8 MiB/s | 469.5 MiB/s |

- A higher clock gives a shorter latency in ns, but more cycles. The
  rates with one burst at a time increase with the clock.
- **[estimate]** A part of the latency is a number of `clk_m` cycles, and a
  part is a time in the PS. Basis: the read latency in ns changes less than
  the clock period does.
- The 150 MHz build met timing with a setup slack of 0.359 ns only. A
  change of the design can make it fail.
- The 32-bit width of B7 needs the next version of the design.

### B8: access of the PS to the region

**[measured]** 2026-11-26, Linux 6.18.64-pynq-z2. The region is mapped
through `/dev/mem` with `O_SYNC`; the PL was idle. Method: `memprobe
ps-access --threads N --passes 8`, and `memprobe pread --file /dev/mmcblk0
--chunk N --threads N`. Each thread has its own part of the first 4 MiB.
Data: `docs/data/mem-path-b8.csv`.

| Access | 1 thread | 2 threads |
|---|---|---|
| 32-bit read | 132.9 ns, 28.7 MiB/s | 135.6 ns, 56.3 MiB/s |
| 64-bit read | 132.6 ns, 57.5 MiB/s | 140.8 ns, 108.4 MiB/s |
| 32-bit write | 26.5 ns, 144.0 MiB/s | 26.5 ns, 287.6 MiB/s |
| 64-bit write | 28.3 ns, 269.5 MiB/s | 28.4 ns, 538.2 MiB/s |
| `pread` 1 KiB, page cache | 5.5 us, 176.6 MiB/s | 6.3 us, 312.0 MiB/s |
| `pread` 64 KiB, page cache | 146 us, 427.2 MiB/s | 232 us, 537.8 MiB/s |
| `pread` 1 KiB, SD card | 45 us, 21.7 MiB/s | not measured |
| `pread` 64 KiB, SD card | 2.9 ms, 21.7 MiB/s | not measured |

The times are for one access or one `pread` of one thread; the rates are
for all threads together.

- A read of one word takes about 133 ns, for 32 bits and for 64 bits. The
  time of a guest word read by the PS is thus that of one 64-bit read. Two
  threads nearly double the rate.
- A write takes about 27 ns: the CPU does not wait for the memory.
- A `pread` of data in the page cache gives 177 MiB/s with 1 KiB blocks
  (one PDP-10 disk sector of 128 words at 8 bytes) and 427 MiB/s with
  64 KiB blocks.
- From the SD card, `pread` gives 21.7 MiB/s for both block sizes. This is
  near the read rate of the card in `docs/sd-card.md` of the board
  repository: the card limits it, not the copy into the region.
- The data of a `pread` into the region was checked at four offsets of the
  partition table of the card, with `devmem2`: equal.

### M2a: many transactions in progress (B4, B5)

**[measured]** 2026-11-26. Design `rtl/memprobe` version 2 at commit
e58e1f62 (`BUILD` register), 100 MHz, HP0, 64-bit beats, the first 4 MiB,
GAP 0, PS idle, Linux 6.18.64-pynq-z2. Method: `memprobe rate`; all rows
are in `docs/data/mem-path-m2a-rate-100mhz.csv`.

**Regression against M1.** With one transaction in progress, version 2
gave the same results as version 1: read 19 cycles at the median (16
beats: last beat 34), write response 12 cycles (16 beats: 31), 16-beat
writes 369.9 MiB/s, 16-beat reads 327.4 MiB/s (M1: 328.2). The short B9
gave 0 mismatches.

**B4, random addresses.** Transactions in each second, in millions:

| In progress | 1-beat writes | 1-beat reads | 16-beat writes (MiB/s) | 16-beat reads (MiB/s) |
|---|---|---|---|---|
| 1 | 7.14 | 4.13 | 369.9 | 313.9 |
| 2 | 14.29 | 8.11 | 739.7 | 608.2 |
| 4 | 28.57 | 15.94 | 762.9 | 755.9 |
| 8 | 48.00 | 30.26 | 762.9 | 762.9 |
| 16 | 48.51 | 43.50 | not measured | not measured |

- 762.9 MiB/s is one 8-byte beat in each cycle at 100 MHz: the data
  width of the port at this clock is the limit of 16-beat bursts.
- With 8 or more 1-beat writes in progress, the rate is near 50 million in
  each second. This is a limit of the test design: it sets at most one
  ARVALID or AWVALID in two cycles. The port can accept more; a later
  version of the design must measure it.
- The median read latency is 22 cycles with random addresses, and 19 with
  sequential addresses (M1). It grows to 26 cycles with 16 reads in
  progress; the 99th percentile grows from 43 to 68 cycles.
- With 8 or 16 writes in progress, the write response median stays at 12
  cycles, and the 99th percentile grows to 31 and 53 cycles.

**B5, mixed reads and writes, random 1-beat, VERIFY.**

| Reads | In progress | Transactions in each second (millions) | Read median, p99 (cycles) | Write median, p99 (cycles) |
|---|---|---|---|---|
| 50 % | 1 | 5.21 | 22, 49 | 12, 12 |
| 50 % | 4 | 19.40 | 22, 58 | 12, 12 |
| 50 % | 8 | 33.64 | 26, 68 | 12, 12 |
| 80 % | 1 | 4.50 | 22, 48 | 12, 12 |
| 80 % | 4 | 17.22 | 22, 53 | 12, 12 |
| 80 % | 8 | 31.11 | 22, 58 | 12, 12 |
| 95 % | 1 | 4.21 | 22, 46 | 12, 12 |
| 95 % | 4 | 16.34 | 22, 52 | 12, 12 |
| 95 % | 8 | 30.78 | 22, 56 | 12, 12 |

- The actual shares of reads were 50.07 %, 80.07 % and 95.09 %.
- Each read of these runs was compared with the pattern: 0 data errors.
  Also 200000 random reads with 16 in progress gave 0 data errors.

### M2b: one address in each cycle (B4), order (B6)

**[measured]** 2026-11-26. Design `rtl/memprobe` at commit 4f237f1e
(`BUILD` register), 100 MHz, 64-bit beats, the first 4 MiB, Linux
6.18.64-pynq-z2. The design can set one ARVALID or AWVALID in each cycle.
Data: `docs/data/mem-path-m2b-rate-100mhz.csv` and
`docs/data/mem-path-m2b-order-100mhz.csv`.

**Regression against M1.** One transaction in progress: read 19 cycles
(16 beats: 34), write 12 cycles (16 beats: 31), 16-beat writes 369.9 MiB/s,
16-beat reads 326.2 MiB/s (M1: 328.2). The short B9 gave 0 mismatches.

**B4 again, random 1-beat, PS idle.** Transactions in each second, in
millions; in brackets the median and the 99th percentile of the latency in
cycles:

| In progress | Writes on HP0 | Reads on HP0 | Writes on HP2 |
|---|---|---|---|
| 1 | 7.14 (12, 12) | 4.13 (22, 43) | 7.14 (12, 12) |
| 2 | 14.29 (12, 12) | 8.12 (22, 53) | not measured |
| 4 | 28.57 (12, 12) | 15.99 (22, 52) | not measured |
| 8 | 53.08 (12, 35) | 30.66 (22, 56) | 53.97 (12, 32) |
| 16 | 56.84 (22, 71) | 46.25 (28, 66) | 56.18 (22, 71) |

- 1-beat writes reach about 57 million in each second (434 MiB/s). The
  design waits then for AWREADY in 25 % of the cycles: the port, not the
  design, limits the rate. In M2a the design limited it to 48.5 million.
- With 16 writes in progress, the median write latency grows from 12 to 22
  cycles.
- HP2 gave the same results as HP0 within 2 %.

**B6, a write and then a read of the same address.** Random 1-beat
addresses, 100000 iterations for each row; no wait for the write response.

| Write port | Read port | GAP (cycles) | Reads that did not give the written value |
|---|---|---|---|
| HP0 | HP0 | 0, 1, 4, 16 | 0 of 100000 for each GAP |
| HP0 | HP1 | 0, 1, 4, 16 | 0 of 100000 for each GAP |
| HP1 | HP0 | 0, 1, 4, 16 | 0 of 100000 for each GAP |
| HP0 | HP2 | 0, 1, 4, 16 | 0 of 100000 for each GAP |
| HP2 | HP0 | 0, 1, 4, 16 | 0 of 100000 for each GAP |
| HP0 | HP0 | 0, 16-beat bursts | 0 of 50000 |
| HP0 | HP2 | 0, 16-beat bursts | 0 of 50000 |
| HP0 | HP0 | 0, PS memory load (2 threads) | 0 of 100000 |
| HP0 | HP2 | 0, PS memory load (2 threads) | 0 of 100000 |

The check of the comparison (ORDER_REVERSE: the read goes before the
write, GAP 0):

| Write port | Read port | Reads that did not give the written value |
|---|---|---|
| HP0 | HP0 | 84316 of 100000 |
| HP0 | HP2 | 17190 of 100000 |

- In these conditions no read gave the value from before a write that
  preceded it. HP0 and HP1 share a port of the DDR controller, and HP0 and
  HP2 do not (UG585 v1.7, Table 5-11); the result is the same for both.
  This is an observation, not a guarantee of the order: AXI does not order
  a read and a write. The cache design must decide if it relies on it.
- The reverse runs show that the comparison finds a wrong value. They also
  show that a read that goes before a write often gives the new value: in
  16 % of the iterations on one port, and in 83 % on two ports. A later
  write can pass an earlier read.
- For one GAP, the latency results of the five pairs of ports were equal.
  The PS was idle, the seed was the same, and the system repeats its timing
  closely; the reverse runs and B4 show that the port setting works.

**Timing at 150 MHz.** **[measured]** 2026-11-26. Method: the Vivado
2025.2.1 timing report of a 150 MHz build of the M2b
design. The build was made from the working tree before commit 4f237f1,
so its `BUILD` register is 586a845e, the commit before. Its synthesis
log has the four HP ports of M2b, which 586a845e does not have. The
setup slack was 0.050 ns, and the hold slack 0.030 ns. This build did
not run on the board.

### M2c: 32-bit beats (B7)

**[measured]** 2026-11-26. Design `rtl/memprobe` at commit a4249ad7
(`BUILD` register), 100 MHz, the first 4 MiB, Linux 6.18.64-pynq-z2, PS
idle. 32-bit beats use the 32-bit mode of the AFI. The PS program was
the one of commit e3a4686; in the same boot, before these runs, a write of
devmem2 had set `32BitEn` of the HP0 write channel to 1 and back to 0
without traffic. Data:
`docs/data/mem-path-m2c-latency-100mhz.csv`,
`docs/data/mem-path-m2c-rate-100mhz.csv` and
`docs/data/mem-path-m2c-order-100mhz.csv`.

**The AFI cannot go back to 64-bit data.** In the first run on the board,
the program wrote 0 to `32BitEn` after each 32-bit run. The sequence:

1. `32BitEn` of AFI_WRCHAN_CTRL of HP0 is 1, and the design writes with
   32-bit beats. The writes complete.
2. The PS writes 0 to `32BitEn` while no transaction is in progress.
3. The design writes with 64-bit beats on HP0. After three or four
   writes, one write gets no response.

Then the whole PS stops: no network and no console output. JTAG reads
give `AFI_WRDEBUG.OutWrCmds` = 1 for HP0: one write command is between
the AFI and the DDR. Only a reset of the PS ends the state. The sequence
stopped the PS twice in two attempts.

64-bit reads after step 2 completed. A change of `32BitEn` from 0 to 1
and back to 0 without 32-bit traffic had no effect: three 64-bit B9
passes gave 0 mismatches after it. UG585 v1.7 does not say when
`32BitEn` can change **[manual]**. The cause is not known.

The program now sets `32BitEn` only from 0 to 1 (`plio::afi`). It
refuses a 64-bit run on a channel with `32BitEn` 1. In a second run
after a reset of the PS, all 64-bit runs came first, and the PS did not
stop.

- A design must use one data width on an HP port from a reset of the PS.
- A write that gets no response stops the whole PS, not only the design.
  The KS10 memory bridge must not depend on the PS to recover from it.

**B9 at 32 bits.** 1-beat, 2-beat and 16-beat bursts each gave 0
mismatches for 4194304 words in each direction. Thus the lanes of the
32-bit mode are as the register map gives them.

**B1 to B3 at 32 bits, one transaction in progress.** Latency in cycles,
the median; the minimum was the same:

| Beats | Read, first beat | Read, last beat | Write response | 64-bit: read last, write |
|---|---|---|---|---|
| 1 | 19 | 19 | 13 | 19, 12 |
| 2 | 19 | 20 | 14 | |
| 4 | 19 | 22 | 16 | |
| 8 | 19 | 26 | 21 | |
| 16 | 19 | 34 | 30 | 34, 31 |

**B4 at 32 bits, random addresses.** Transactions in each second, in
millions; in brackets the median of the latency in cycles:

| In progress | 1-beat writes | 1-beat reads | 2-beat writes | 2-beat reads | 64-bit 2-beat reads |
|---|---|---|---|---|---|
| 1 | 6.67 (13) | 4.12 (22) | 6.25 (14) | 3.99 (23) | 4.03 (22) |
| 2 | 13.33 (13) | 4.90 (38) | 12.50 (14) | 7.86 (23) | 7.99 (22) |
| 4 | 26.67 (13) | 4.90 (78) | 25.00 (14) | 15.47 (23) | 15.93 (22) |
| 8 | 50.38 (13) | 4.89 (135) | 48.40 (14) | 29.43 (23) | 29.30 (23) |
| 16 | 52.84 (24) | 4.90 (135) | 48.48 (29) | 44.29 (29) | 44.06 (29) |

- 1-beat reads do not go faster with more transactions in progress: about
  4.9 million in each second (18.7 MiB/s). Their latency grows with the
  queue. UG585 v1.7, Table 5-8, row 6, gives the cause: the AFI expands a
  1-beat 32-bit read and blocks it until all earlier reads are complete.
- 1-beat writes are also expanded, but they are not blocked (row 8).
- 2-beat bursts are upsized (rows 5 and 7). Their read rates are the
  rates of 64-bit 2-beat reads within 3 %, with half of the data. Their
  write rates are 6 % lower with 1 to 4 in progress (64-bit: 6.67, 13.33
  and 26.66 million), because the write latency is 14 cycles, not 13.
- 16-beat bursts: reads and writes stop at 381.5 MiB/s. This is one
  32-bit beat in each cycle at 100 MHz.

**B5 at 32 bits, with VERIFY.** Random addresses, 100000 transactions for
each row, 0 data errors in all rows. With 1-beat bursts, the rate was
4.2 to 9.3 million in each second. With 2-beat bursts and 8 in progress, it
was 29.6 to 32.2 million. VERIFY with 16 reads in progress gave 0 data
errors for 1, 2 and 16 beats.

**B6 at 32 bits.** Random 1-beat addresses, 100000 iterations for each
row, writes on HP0:

| Read port | GAP 0 | GAP 4 | ORDER_REVERSE |
|---|---|---|---|
| HP0 | 0 | 0 | 8923 |
| HP2 | 0 | 0 | 8923 |

- No read gave the value from before the write, as with 64-bit beats.
- The reverse runs: about 91 % of the reads that went before the write gave
  the new value. With 64-bit beats, it was 16 % on one port and 83 % on two
  ports.
- The rows of HP0 and HP2 are equal in each column. The reads used HP2:
  during a 32-bit read run with `--rd-port 2` and 16 in progress, devmem2
  read `AFI_RDDEBUG.OutRdCmds` 1 on HP2 and 0 on HP0. It also showed only
  one read command in flight, as the blocking of expanded reads gives.

### M3: WRAP read bursts (B3w)

**[measured]** 2026-11-29, design build b66893dd (version 3, 100 MHz,
setup slack 1.457 ns, hold slack 0.028 ns), Linux 6.18.65-pynq-z2, the
PS idle. Method: `memprobe consistency --words 10000000`, then `memprobe
latency read --beats N --count 10000` without and with `--wrap K`, then
`memprobe run read --beats 8 --wrap 5 --verify 1 --pattern random
--outstanding 8 --count 100000` after `run fill`. All data is in
[`data/mem-path-m3-wrap.csv`](data/mem-path-m3-wrap.csv).

- Consistency: 0 mismatches in each direction (10485760 words).
- Each WRAP run checked the data of each beat: 0 errors. The 100000
  random 8-beat WRAP reads with 8 in progress gave 0 data errors and 0
  error responses. So WRAP bursts pass the AFI of HP0 in the order of a
  WRAP burst.
- Latency, median in cycles of 10 ns (the minimum was the same):

| Beats | INCR first, last | WRAP from beat 0: first, last | WRAP from the last beat: first, last |
|---|---|---|---|
| 2 | 19, 20 | 19, 20 | 19, 20 |
| 4 | 19, 22 | 19, 22 | 19, 22 |
| 8 | 19, 26 | 19, 26 | 19, 26 (also from beat 5) |
| 16 | 19, 34 | 19, 34 | 19, 34 |

- The beat at the start of a WRAP burst comes after 19 cycles, as the
  first beat of an INCR burst. A refill of 8 words from the word of the
  processor thus gives that word after 190 ns, where an INCR burst from
  the start of the line gives the last word after 260 ns. This confirms
  the refill of [`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 11.

