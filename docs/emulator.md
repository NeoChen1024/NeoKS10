# Emulator design

State (2026-12-26): `neoks10` boots ITS on `ks10-core-soft`, on
`ks10-core-uop` and on the core in the PL, and builds ITS from source on
`ks10-core-soft`. The CH11 has a connection to other hosts ("Chaosnet"), and the IMP
interface has TCP/IP ("TCP/IP").
`ks10-core-soft` is the reference of the pipelined core
([`architecture.md`](architecture.md), "Design decisions", decision 6).

This document is the design of the emulator program in `emu/`. It covers
step 1 of the plan in [`architecture.md`](architecture.md) (the software
processor boots ITS on a host computer), step 2 (the same program on the
PS of the board) and the parts of step 5 that the program supplies (the
devices for the core in the PL).
[`machine.md`](machine.md) gives the machine that the program emulates:
the configuration, the devices, the 8080 console and the image formats.
[`verification.md`](verification.md) gives the tests, the differential
runs and the DEC diagnostics.

The document has three parts:

- The design of the program. The sections refer to the decisions by
  number.
- Design decisions: one numbered list, each item with its date and its
  reason.
- Open items: the design questions and the planned work.

## Design

### Program structure

The crates of `emu/`:

| Crate | Contents |
|---|---|
| `pdp10` | `Word`, octal text, instruction decode generated from `spec/instructions.*`, the cases of `spec/impldef.toml` |
| `ks10-machine` | The machine around the processor ([`machine.md`](machine.md)): the memory with the ECC of the KS10 memory controller, the stop conditions of the operator ("Debug stops"), the processor state of a checkpoint (`spec/state.toml`), the Unibus adapters and the devices, the device registers from `spec/devices.*`, the 8080 console words, the 8080 boot commands, the SAV loader, the size of the memory |
| `ks10-core-soft` | `Machine`: the software processor (interpreter), paging, APR, PI, timers. It is the reference of the pipelined core |
| `ks10-core-uop` | The microcode-level model ([`microcode-model.md`](microcode-model.md)) |
| `ks10-csl` | For tests only: the CSL board with the DEC 8080 console program, on `ks10-core-uop` ([`csl-model.md`](csl-model.md)) |
| `neoks10` (the binary `neoks10`) | Command line, configuration, operator console, control socket, scripts, image tools, the host layer (record and replay) |
| `ks10-panel`, `neoks10-panel` | The front panel: its lamps and picture, and the program that shows it ([`front-panel.md`](front-panel.md)) |
| `plio` | Access to the PL: the register map, the register window, the memory region |
| `ks10-cosim` | The comparison of the pipelined core with `ks10-core-soft` ([`core.md`](core.md), "The comparison") |
| `ks10-perf` | The performance model of the pipelined core ([`perf-model.md`](perf-model.md)) |

The work rules for the Rust code are in [`AGENTS.md`](../AGENTS.md). The
program has these properties:

- All guest input goes through checked paths. A device error is a device
  status or a console message. The emulator has no `unwrap` on guest
  data.
- Virtual time is the count of completed instructions ([Time](#time)).
  Each input from the host (console, DZ11 line, network, wall clock)
  goes through the host layer. The layer stamps it with the instruction
  count at which the guest sees it. `--record` writes the stamped
  inputs, and `--replay` feeds them at the same counts.
- `Machine` holds the processor, the memory, the 8080 console state, the
  two adapters and their devices as fields. Devices get a context
  (memory, interrupt lines, time) for each call. They keep no
  references.
- The type `Word` of the crate `pdp10` holds 36 bits in a `u64`, with
  the octal text and the field helpers.
- The `unsafe` code is in `plio::mmio` (the memory region of step 5 and
  the registers of the PL). All other code is safe.
- Generators write the decoders and the constants from `spec/`: the
  instructions, the device registers, the register map, the cases of
  `spec/impldef.toml`, the processor state and the ECC.
- A disk transfer reads or writes the image file directly into the guest
  memory with `pread` and `pwrite`, if the adapter map gives contiguous
  memory.
- The disk image keeps 8 bytes for each word, and the tape image is the
  SIMH format with core dump words ([`machine.md`](machine.md), "Image
  formats"). The images of step 0 work without a conversion.

The dependencies outside the workspace:

| Crate | Used by | Decision |
|---|---|---|
| `toml`, `serde` | `neoks10` (the configuration file); `ks10-machine` (`serde`, the state of the processor and the devices in a checkpoint) | 2 |
| `libc` | `plio` (`mmap`, `munmap` and `pread` in `plio::mmio`) | 5 |
| `reedline`, `crossterm` | `neoks10` | 6 |
| `serde_json` | `neoks10`; the tests of `ks10-machine` and `ks10-core-uop` | 10 |
| `sha2` | `neoks10`; the tests of `ks10-core-uop` | 12 |
| `x80-core` | `ks10-csl` | [`csl-model.md`](csl-model.md), decision 2 |

Memory has two kinds, behind one interface:

- Host memory (`Vec<u64>`), for step 1 and step 2. On the board, an
  uncached read of the reserved region takes about 133 ns
  (`mem-path-experiment.md`, B8). The software processor thus uses cached
  memory.
- The reserved region of the board, for step 5. The core in the PL reads
  it through the HP port. The devices on the PS use `pread` and `pwrite`
  into it.

Device register tables: `spec/devices.toml` holds the register offsets
and the bit fields of the devices and of the adapter registers, with
their sources. A generator writes the Rust constants and
[`devices.md`](devices.md).

Processor back ends (`run --cpu`, `[machine] cpu`):

- `soft` is the interpreter, and the default.
- `uop` is the microcode-level model (`emu/ks10-core-uop`), with the
  same devices (`emu/neoks10/src/cpu.rs`).
- `pl` is the pipelined core in the PL (`emu/ks10-core-pl`; [`core.md`](core.md)),
  with the same devices. `--pl-model PROGRAM` takes the Verilator model of the logic
  in place of the board. At each instruction count, it does the same as `soft`.

With `uop`, the operator commands of the processor are 8080 commands
**[its]** (`cmds.m80`). `cpu halt` is HA (HACMD), `cpu continue` is CO
(COCMD), `cpu step` in the halt loop is SI (SICMD), and `cpu start` is
HA and ST. A new model gets the reset of the 8080 at power up
(hcore.m80, `PWRUP`: `MRINT`) **[its]**, because its control RAM has the
microcode from the start: the microcode is in the halt loop, and the
1 ms clock, the cache and the traps are on. The model is halted when the
microcode is in the halt loop and CONTINUE is 0. Its examine and deposit take physical addresses
only: the model has no lookup of the page table for the operator.

A record starts with the processor (`cpu`), so a replay uses the
processor of its run. A run with `pl` records its inputs with the
instruction count of the core. A replay of that record on `uop` then
repeats the run in software, microcycle by microcycle.

**[measured]** 2026-11-30, x86-64 host, release build: `neoks10 run
--cpu uop` with `tests/its-boot/boot.script` listed SYS; in 17.9 s of
wall time. 19731039 instructions ran one by one, at 1.10 MIPS, and
500866436 were idle passes at once. The replay of its record gave the
same CTY output and the same number of instructions, 520597475.

### Time

[`time.md`](time.md) gives the time base in nanoseconds (step R2b of
[`pl-core.md`](../archive/ucode-core/docs/pl-core.md)). The microcode-level model, `ks10-machine`,
`neoks10` and `ks10-csl` have it.
`ks10-core-soft` keeps the instruction count as its time (decision 29).

- The device time of `ks10-core-soft` is its instruction count, 1000 ns
  for each instruction. The device time of `ks10-core-uop` is `time_ns`:
  each microcycle adds `ucycle_ns` ([`time.md`](time.md)).
- Both processors count instructions. The stamps of a record and the
  waits of a script are instruction counts.
  - In `ks10-core-soft`, the count goes up by 1 at each step
    (`Machine::step`): an instruction with its `XCT` chain, the
    instruction of a trap cycle, an interrupt, a one-proceed trap, or a
    page fail at the fetch.
  - In `ks10-core-uop`, the count goes up by 1 at each microword with
    `SPEC/NICOND` (`instruction_boundary`).
  - Thus the two counts can differ at an interrupt, a trap and a page
    fail. Each pass of a loop that `step_idle` does at once counts as one
    instruction in both.
- Each processor has its own time setting. Each setting is an input of
  the record, so a replay uses the setting of its run.
  - `ks10-core-soft`: by default, virtual time advances by 1 µs for each
    instruction (`ks10_machine::INSTRUCTIONS_PER_MS`). This is a round
    default rate, not a property of the KS10. The instruction times of
    the KS10 have no source yet ([`unknowns.md`](unknowns.md)). `run
    --mips N` sets N instructions for each µs, with at most 3 decimals
    (0.001 to 1000). `[machine] instructions_per_ms` sets the same rate
    in the configuration file. The rate sets the length of a millisecond
    for `RDTIME`, for the interval timer and for `--pace`. The record
    has it as the input `rate`, in instructions for each millisecond.
  - The microcode-level model: each microcycle adds `ucycle_ns` to
    `time_ns` ([`time.md`](time.md)). `run --ucycle-ns T` and
    `[machine] ucycle_ns` set it: a whole number of ns or a fraction
    N/D, for example `40`, `250` or `10/3`. The default is 40 ns. The
    record of the model has the input `ucycle_ns` after the processor;
    a replay refuses a record of the model without it.
  - The setting of the other processor is an error: `--mips` and
    `instructions_per_ms` with `--cpu uop`, `--ucycle-ns` and `ucycle_ns`
    with `--cpu soft`.
- The programs keep the rate of `ks10-core-soft` in one unit,
  instructions for each millisecond (decision 27). The command line
  keeps MIPS.
- The rate is a setting (decision 20). Guest programs measure their CPU
  time with the clock, and the ITS build expects a fast machine.
  **[measured]** 2026-11-28: with `--pace fast` at 1 µs
  for each instruction, the compile times that the guest printed were
  about 30 times those of `--pace normal`, and the build stopped in
  MUDDLE. The cause is an **[estimate]**: a compiler job reached its
  limit of CPU time ("You have about 8 cpu minutes").
- Device delays (seek, tape motion, line speed of the DZ11) are in ns of
  device time. In `ks10-core-soft` they are thus counts of instructions,
  and at a higher rate they are shorter in its virtual time. They do not
  change the results of the guest program, only its timing.
- `--pace` selects how the run follows the wall clock. In `fast` and
  `realtime`, the wait does not change the result of a run, only its
  speed. While the machine thread waits, a command from the terminal or
  the socket comes in at once.
- `normal` is the mode for daily use. The ticks of the 1 ms clock
  (`Machine::tick`) come from the wall clock, as in SIMH. The guest works
  at full speed; while ITS is idle, the host sleeps to the next tick. On
  `ks10-core-soft`, the idle passes count at the rate of `--mips`. On the
  model, the time base takes the events of the host time
  ([`time.md`](time.md), "Device time and the wall clock"), and the idle
  passes take no time. The run depends on the host and
  cannot be repeated, so `normal` refuses `--record` and `--replay`.
- If the host stops (a sleep of the host, a stop of the process), the
  ticks of the lost time come back. They come one interval of the timer
  at a time, so that ITS gets each interval interrupt. **[measured]**
  2026-11-27: after a `SIGSTOP` of 10 s during the boot, the time base
  was back at the wall clock within 1 s (11028 ms after 11.00 s).

| `--pace` | Wait | Guest clock | Host CPU | Repeatable |
|---|---|---|---|---|
| `normal` | To the next tick, while ITS is idle | The wall clock | Low while ITS is idle | No |
| `fast` | None | Far ahead of the wall clock, most of all while ITS is idle | One core | Yes |
| `realtime` | Until the wall clock reaches the virtual time | At wall speed; work is limited to the rate of `--mips`, or to one microcycle in each `ucycle_ns` on the model | Low | Yes |

- `run` with a terminal, a control socket or `[dz11]` uses `normal`, if
  it has no `--script` and no `--replay`. Such a run with `--record` needs
  `--pace fast` or `--pace realtime`: a record must be repeatable. Other
  runs use `fast`.
- SIMH sleeps while the guest is idle and runs at full speed while it
  works **[emulator]**. Its clock comes from the wall clock (`kx10_cpu.c`:
  `sim_activate_after`, `sim_rtcn_calb`). `normal` does the same.
- The wall clock (for the date of ITS) is a host input of the host layer.

#### The idle loop

If no job can run, ITS runs the null job **[its]** (its.1652, NULJOB).
The null job puts `AOJA 0,17` into AC 17 and jumps there in user mode. The loop adds 1 to AC 0 and jumps to itself until an
interrupt comes. The `DB` configuration of the `pdp10-ks` build does not
set `KLH10P`, so its null job has no `IOWRI` to the KLH10 HOST device
**[its]** (build/pdp10-ks/config.202, `DB` and the defaults).

`neoks10` detects this loop, as SIMH does (decision 13).
`Machine::step_idle` does one step. If that step was a pass of the loop,
it also does the next passes at once, up to the first instruction count
at which the timer, the 8080 or a device can do something. A pass only
adds 1 to the AC and to the count, so the state after the passes is the
same as after the same number of steps. It is not a guess about the
guest, and the virtual time does not change.

- A pass that sets a flag (the AC at 377777,,777777 or 777777,,777777)
  is a step.
- After a step that printed on the CTY, no passes follow. Thus a script
  and `expect` see the text at the same count as with steps.
- `Machine::step` does no passes at once. It stays the reference of the
  pipelined core.
- `--no-idle` or `[machine] idle = false` does steps only. It is for a
  comparison.

The microcode-level model also does the passes of any short loop at
once, if a pass leaves the state as it is: for example the wait of
TOPS-10 for an answer of the operator
([`microcode-model.md`](microcode-model.md), "Loops at once"). It needs
no setting for the system that runs.

#### Device work between events

The same instruction count bounds the work of the timer, the 8080 and
the devices in each step. `Machine::step`
runs them only at that count (`next_event`), and keeps the interrupt
requests of the devices from that run. Before it they do nothing, unless
the processor or the host changes their state:

- an I/O instruction (`io_read`, `io_write`) or an interrupt acknowledge;
- the doorbell to the 8080;
- the 8080 boot commands (`Processor::bus`) and a reset;
- each input and command of `neoks10` (`Engine::apply`, `Engine::command`).

Each of them calls `Machine::wake`, and the next step runs the devices.
While the CTY input has characters, the 8080 looks at word 32 at times that do not
depend on the memory (`INPUT_LOOK`), because a core in the PL writes the memory
without the PS. A caller can add input without `Machine::wake`, so `step` also
tests the input.
`devices_each_step` runs them before each step, for a comparison:
`emu/ks10-core-soft/tests/next_event.rs` boots ITS, logs in and assembles
STINK both ways and compares the state every 1000000 steps. In the dev
profile, a step that does not run the devices checks that none is due.
**[measured]** 2026-11-28, `make mips`: 26.29 to 27.25 MIPS before,
30.21 to 30.71 MIPS after, with the same instructions and CTY output.

Other emulators **[emulator]**: SIMH (`pdp10-ks`, commit 9556eca0,
`kx10_cpu.c`) takes an `AOJ` in the ACs as idle and waits for the next
clock tick of the host. KLH10 (commit 6d733f2a, `dvhost.c`) has a HOST
device: an ITS with `KLH10P` writes to it in the null job, and the
emulator waits. Both take the wall clock into the virtual time;
`neoks10` does not.

**[measured]** 2026-11-27, x86-64 host, release build:

- `cpu halt` and `cpu show` on an idle ITS after the login: PC 17 in user
  mode, AC 17 `344000,,000017` (`AOJA 0,17`), AC 0 `254200,,031500`, and
  `254200,,000000` (`JRST 4,`) in ACs 1 to 16.
- The ITS test `idle_skip_boots_its_the_same` (`emu/ks10-core-soft/tests/idle.rs`)
  boots ITS twice and lists `SYS;`. 118406612 of 138001000 instructions
  were idle passes. The state of the two machines was the same at each
  check, and the two disk images were the same at the end.
- The boot script of [Scripts](#scripts), with `--pace fast`: 6.13 s wall
  time with `--no-idle`, 1.01 s with the idle loop. The record files of
  the two runs and of the run before this change were the same, and so
  was the CTY output.
- The same script without `quit`, with 30 s of idle ITS after the
  listing, with `--pace realtime`: 167.5 s wall time in both runs (the virtual
  time). The CPU time in user mode was 8.52 s with `--no-idle` and 1.50 s
  with the idle loop, 5.1 % and 0.9 % of one core. Method: GNU `time`.
- The script with 1000 s of idle ITS after the listing, `--pace fast`:
  2.57 s wall time and 2.52 s CPU time for 1137.5 s of virtual time.
  The 1000 s of idle time took about 1.6 s: the guest clock ran about
  600 times faster than the wall clock, on one full core.
- `--pace normal` through the control socket (`ctl expect`, `ctl send`):
  `IN OPERATION` after 1.9 s, the `DELRNM` prompt after 123.7 s. Then 20.03
  s of wall time with an idle ITS: the time base advanced 20036 ms, the
  instruction count 19.45 million, and the CPU time in user mode was
  0.16 s (0.8 % of one core). Method: `cpu show` (`clock_ms`) and
  `/proc/PID/stat`.
- Most of the boot time of ITS is a wait: the system job tries to get
  the time from the network (`NETIME`), and no host answers. The wait is
  idle time. With `--pace normal` or `realtime`, the boot thus
  takes about 2 minutes of wall time.

### Command line

The program `neoks10` has subcommands.

```
neoks10 run [CONFIG] [--control PATH | --no-control] [--record FILE]
            [--replay FILE] [--script FILE]
            [--pace normal|fast|realtime]
            [--no-idle] [--cpu soft|uop|pl] [--mips N] [--ucycle-ns T]
            [--stats] [--checkpoint FILE] [--microcode FILE]
            [--pl-model PROGRAM]
neoks10 console [--control PATH]
neoks10 ctl [--control PATH] [--json] COMMAND...
neoks10 help [--markdown]
neoks10 image create rp06|tape FILE
```

Planned, not built: `run --trace FILE`,
`image info FILE`, `image convert --from klh10 IN OUT`, `tape list FILE`
and `trace diff A B`. `docs/console.md` lists the operator commands that
exist.

- `run` starts the machine. Its terminal is the console terminal (CTY) of
  the KS10 and the operator console. `CONFIG` names the configuration file.
- `console` opens the operator console from another terminal, through the
  control socket of a running `run`.
- `ctl` sends one command to the control socket and prints the reply. It
  is for scripts and other programs.
- On the board, only one `neoks10` at a time can use the core in the PL. The
  program takes a lock (`flock` on `/dev/mem`), and a second one stops with
  an error.
- `--cpu` selects the processor. `--mips` is the rate of virtual time of
  `ks10-core-soft`, and `--ucycle-ns` the time of a microcycle of the
  model (see [Time](#time)). They override `[machine]` of the
  configuration file. With `--replay`, they are errors: the record has
  them. Only `--cpu soft` and `--cpu pl` are possible with `--replay`: they run
  the record of one of these two on the other one.
- `--microcode` loads the control RAM of `--cpu uop` before the first
  instruction, as `microcode load` does. It overrides `[machine]
  microcode`. With `--replay` it is an error: the record has the file
  and its SHA-256.
- `--trace` (planned) writes one record for each completed instruction,
  in the format that the co-simulation compares.
- `--stats` writes one line to stderr at the end of the run: the
  instructions that the processor did one by one, the time of the
  machine thread, and the rate in MIPS. Idle passes that the run did at
  once are counted apart and not in the rate.
- `--script` reads operator commands from a file (see [Scripts](#scripts)).
- `help --markdown` writes `docs/console.md`; `make gen` runs it.
- `image create` makes a new empty image. The file must not exist, so
  that an image is never written over. An RP06 image is a sparse file of
  the full size (`ks10_machine::rh11::IMAGE_BYTES`) and reads as zero
  words. A tape image is empty: a tape at its load point with no data.
  The flag `--create` of `disk attach` and `tape mount` does the same
  before the attach. The record keeps the flag and no SHA-256, so a
  replay on a fresh directory makes the image again.
- `image convert` (planned) is for KLH10 images. The step 0 images need
  no conversion.
- `run` ends with `quit`. With `--no-control` and no terminal on stdin,
  it also ends when the processor stops.

### Operator console

**The machine runs while the operator works.** Commands do not stop the
guest unless the operator gives `halt`. On a multi-user system, a tape
change thus does not stop the other users. A command that needs a
stopped processor (`deposit`, `step`, the registers of the processor)
tells the operator to give `halt` first.

**Two modes on the terminal of `run`:**

- CTY mode: the terminal is in raw mode. Each key goes to the CTY, and
  the CTY output goes to the terminal.
- Command mode: the escape character Ctrl-] (035) opens the prompt.
  Ctrl-\ (034) opens it too (decision 3). The
  guest goes on. CTY output waits in a buffer and appears when the prompt
  closes. An empty line or `cty` returns to CTY mode.

The line editor is `reedline` (decision 6). Its terminal
layer `crossterm` also sets the raw mode of CTY mode, so `neoks10` has
no `unsafe` code.

**Syntax: a noun, a unit, a verb, then arguments.**

```
tape 0 mount minsys.tape --ro      tape 0 rewind      tape 0 unmount
disk 0 attach rp0.dsk              boot disk 0        boot tape 2
dz line 7 listen 127.0.0.1:10011   mem examine 1000..1017
mem examine exec:774000            mem deposit 1000 254000,,1000
cpu show      cpu halt      cpu continue      cpu step 10
show devices  record mark TEXT     quit
```

There are no SIMH names and no abbreviations; completion replaces them.
Numbers for guest addresses and words are octal
([`AGENTS.md`](../AGENTS.md), "Conventions").

**One command table.** A table in Rust gives each command, the type of
each argument, a one-line help text and the source of the completion. The
parser, the completion, `help` and `docs/console.md` come from this
table. `docs/console.md` is generated and in git, like the files of
`make gen`.

**Completion and hints.** Because the arguments have types, the
completion knows the candidates at the cursor:

- Nouns and verbs, each with its help text in the completion menu.
- The units that exist, for example the tape transports of the
  configuration, with the attached image.
- File paths, filtered by the type of the argument (`.tape`, `.dsk`).
- Enumerated values, for example `disk` and `tape` after `boot`.
- Addresses: octal numbers, and the address spaces `exec:`, `user:` and
  `phys:`.

A hint after the cursor shows the rest of the most recent matching line
of the history. An unknown word gives the nearest known word: `unknown
noun "tpe"; did you mean "tape"?`.

#### The control socket

`run` listens on a Unix domain socket, by default `neoks10.sock` in the
directory of the configuration file
(`--control PATH` changes it). The socket file has mode 0600. There is no
TCP control port. The protocol has one command for each line, in the
syntax above. Each reply is one line of JSON:
`{"ok":true,"result":...,"text":"..."}` or `{"ok":false,"error":"..."}`.
`result` is for programs, `text` is for a person. `serde_json` writes
and reads the lines (decision 10). Some commands exist for
clients that do not own the terminal:

| Command | Function |
|---|---|
| `cty send TEXT`, `send TEXT` | Type TEXT on the CTY (escapes `\r`, `\e`, `\xHH`) |
| `cty send TEXT --when-quiet` | Type TEXT by the rule of a script `send`: when the CTY output is quiet and the guest took the text before it |
| `cty send TEXT --quiet N` | The same, when the CTY output was quiet for N instructions |
| `cty read [--from N]` | The CTY output from byte N, and the next N |
| `expect TEXT [--steps N]` | Wait until TEXT is in the CTY output, at most N instructions |
| `panel` | Send the lamps of the front panel from now on ([`front-panel.md`](front-panel.md), "The frames") |

A `cty send` without these flags types at once, unless texts of
`--when-quiet` or `--quiet` wait: then it comes after them, at once
after the text before it. Thus the texts keep their order.
**[measured]** 2026-11-28: without this rule, the ITS build sent ESC
with `--quiet` and G at once. G came first, MTBOOT did not start
DSKDMP, and the build stopped.

`neoks10 console` and `neoks10 ctl` use the socket. Several clients can
connect at the same time. Each connection has its own position in the
CTY output: an `expect` looks at the output after the last match of that
connection. `ctl --json` prints the reply line as it comes.

A Unix socket path has at most about 107 bytes. `neoks10` uses the path
relative to the current directory if that is shorter.

#### Threads and determinism

One thread owns `Machine` and runs the instructions. The terminal thread and the socket threads send commands
to it through `std::sync::mpsc` channels and get the replies the same
way. The machine thread does a command between two instructions. A
command that changes the guest (a key, a tape mount) is an input of the
host layer: it gets the instruction count, and `--record` writes it. A
replay thus gives the same run without the terminal or the socket.

- The record file has one line of JSON for each input. Image paths are
  relative to the directory of the record file, so that the record has
  no host directory and works at another place. The last line is the
  `quit`, where a replay ends.
- A replay needs the images in the state at the start of the recorded
  run, so it must run on fresh copies. The record has the SHA-256 of
  each image at its `attach`. If the image of a replay has another
  SHA-256, the replay ends with exit status 1.
- `--record` and `--replay` read each image once to get its SHA-256,
  in the machine thread. A `disk attach` during a recorded run thus
  stops the machine for that time. **[measured]** 2026-11-27, x86-64
  host: the boot script with `--record` took 1.26 s, without it 1.01 s
  (317 MB image). The SHA-256 agreed with `sha256sum`.
- An input from the terminal or the socket gets the count at which the
  machine thread takes it. A second run of the same client can thus give
  other counts; only the replay of its record repeats the run.

**[measured]** 2026-11-27: two runs of a script that boots ITS, logs in
and lists `SYS;` gave identical record files (7 inputs, `quit` at
instruction 137519396) and identical CTY output. A replay of the record
on a fresh copy of the disk gave the same CTY output.

### The control RAM

With `--cpu uop`, the control RAM is state of the machine, as the
memory is. It has the ITS microcode at the start
([`microcode-model.md`](microcode-model.md)). The operator replaces it
as the 8080 does:

- `boot disk` loads the microcode file of the front-end file system
  (8080 `BT`), and `boot tape` the first file of the tape (8080 `MT`).
  With `--keep-microcode`, they keep the control RAM (8080 `LB` and
  `MB`). `boot disk --diag` reads the diagnostic pre-boot (8080 `BT 1`).
- `microcode load FILE` and `run --microcode FILE` load a file of the
  host: a MICRO listing (its U lines), a MICRO load file (`KS10.ULD`),
  or a RAM file of 14000 (octal)
  words in 8 bytes, in 5 bytes of 7 bits (the files of `t10backup`), or
  in 5 bytes of the core dump format. A RAM file must have good parity
  bits in all entries.
- `microcode verify FILE` compares the control RAM with a file, and
  `microcode show` gives its source and the SHA-256 of its RAM file.

A boot or a load is an input of the record: a replay loads the same
file, or boots from the same image. With a control RAM that is not the
ITS microcode, `checkpoint save` gives an error, and the ITS idle loop
of `step_idle` is off. Other short loops still go at once
([`microcode-model.md`](microcode-model.md), "Loops at once"). The
software processor has no control RAM: it skips the microcode file of a
boot, and `microcode load` is an error.

### Debug stops

The operator has three stop conditions, one of each
(`ks10_machine::debug`). The processors in software have them, with the
commands below (decision 25). A core in the PL gets
the same function through its watch registers
([`memory-word.md`](memory-word.md), "Watch registers").

| Command | The processor stops |
|---|---|
| `break set exec:ADDR`, `break set user:ADDR` | Before the instruction at the PC ADDR, in that mode |
| `break set ADDR` (`phys:`) | Before the instruction that it fetches from the physical address ADDR |
| `watch set ADDR [--read] [--write]` | After an instruction that reads or writes the physical address ADDR; with `--write`, also after a device write that changes the word. Without a flag, both kinds |
| `cpu stop-at N` | Before the instruction with the count N (N instructions are done) |

`break clear` and `watch clear` remove a condition. A stop count stops
once and is then removed. `cpu show` lists the conditions.

- **The guest sees nothing.** A stop changes no guest state, and the
  instruction count does not move while the processor is stopped. The
  conditions and the stops are not inputs of the record. After a stop,
  `cpu continue` continues and `cpu step N` sets a stop count N
  instructions later; neither is an input of the record. So a run with
  stops has the record of the same run without them.
- **A replay takes the stop commands.** The commands that change the
  guest are refused in a replay; the stop commands, `cpu continue` and
  `cpu step` after a stop, `mem examine` and `cpu show` work. With the
  control socket, `neoks10 console` from a second terminal debugs a
  replay at any instruction count.
- **A breakpoint stops once.** After a stop at a breakpoint, the
  instruction runs when the processor continues.
- **The references that a watch address sees** are those of the
  program: data reads and writes. The fetch, an accumulator (0 to 17), and the
  references of the processor or of the microcode to the page tables,
  the interrupt vectors and the process tables (VMA PHYSICAL) do not
  match. A device write matches if it changes the word: the processor
  compares the word before and after each instruction. A device write
  of the same value does not stop it.
- **The microcode-level model** compares the PC with a breakpoint on
  the PC at each instruction boundary. A breakpoint on a physical
  address matches at the memory cycle of the fetch, which ends in the
  first microinstruction of the instruction: the model stops there,
  before the instruction does more. The software processor compares the
  physical address of the fetch before the instruction.
- **The passes of the idle loop at once** do not pass a stop. With a
  breakpoint or a watch address, the passes run one by one; a stop count
  limits the passes at once.

**[measured]** 2026-11-29, x86-64 host, `make mips`: 27.65 to 27.93
MIPS before the stop conditions (commit bd870e6), 26.38 to 28.62 MIPS
after, with no condition set, and the same count of instructions.

### Checkpoints

A checkpoint is the state of the machine at an instruction boundary
([`checkpoint.md`](checkpoint.md) gives the design and its uses). Both
processors make and load them. A checkpoint of one processor loads into
the other one: the file has only the state of `spec/state.toml`, which
both have.

- The microcode-level model makes a checkpoint at an instruction
  boundary or in the halt loop. A stop at a breakpoint on a physical
  address is in the middle of an instruction, so a save there stops with
  an error.
- A load into the model starts it as
  [`microcode-model.md`](microcode-model.md), "Start at an instruction
  boundary", gives. If the processor did not run, the model stays in the
  halt loop, and `cpu continue` continues at PC.
- The two processors take a 1 ms tick at different instructions
  ([`microcode-model.md`](microcode-model.md), "Time and the boot of
  ITS"). A run that loads the checkpoint of the other processor thus
  goes on with the same guest program, but its state is not that of a
  run on the processor that saved it.
- The devices of a checkpoint do not have the period of the DZ11
  receive poll, a setting of the tests (`Dz11::set_poll_period`;
  [`machine.md`](machine.md), "Device model"). A loaded DZ11 polls each
  `CHAR_TIME`.

| Command | Effect |
|---|---|
| `checkpoint save FILE` | Writes FILE and a copy of each image. The guest goes on |
| `neoks10 run --checkpoint FILE` | Starts the run from FILE |

**The file** has three parts:

1. the line `neoks10 checkpoint`;
2. one line of JSON: the format version, the SHA-256 of
   `spec/state.toml`, the processor that made it, whether the processor
   runs, the state hash, the processor state of
   [`state.md`](state.md), the state of the console and of each device,
   and the list of the images;
3. the memory, each word as 8 bytes, least significant first (as in a
   disk image).

The memory of 512 Ki words thus takes 4 MiB. The file has no
compression (decision 26). The commit of the
emulator is not in the header, because the build has no such value. The
format version and the SHA-256 of `spec/state.toml` identify the form.

**Images.** `checkpoint save` copies each attached image to
`FILE.disk0`, `FILE.tape2` and so on, and puts the SHA-256 of each copy
into the header (a copy at each save, decision 3 of
[`checkpoint.md`](checkpoint.md)). The devices write the
images directly, so the image on the host is that of the boundary. A
save writes no file over: if FILE or a copy exists, the save stops
before it writes.

**A load** reads FILE and checks it:

- If the format version or the SHA-256 of `spec/state.toml` differs, the
  load stops. The checkpoint must then be made again from its recipe.
- If the state hash of the file or the SHA-256 of a copy differs, the
  load stops.
- A read-only image runs on its copy. A writable image runs on a new
  working copy `FILE.disk0.run`, made again at each load. Thus a run
  never changes the checkpoint, and each load starts from the same
  state.
- A checkpoint of the model has its page table and the copy of the 1 ms
  flag. The model takes them, so its run repeats the run that saved the
  checkpoint (decision 4 of [`checkpoint.md`](checkpoint.md)). In other
  cases the page table of the pager is cleared, and the run fills it
  again.
- The CTY output of the checkpoint goes to the terminal or to stdout
  first, as for a terminal that comes late.
- `run --stats` counts the instructions from the point of the checkpoint.

`run --checkpoint` takes the images, the boot and the time setting from
the checkpoint. If the configuration or the options give one of them,
`run` stops with an error. A checkpoint of the other processor has no
time setting for the processor that loads it ([`time.md`](time.md),
"Records and checkpoints"):

- The model keeps its default `ucycle_ns`. It takes `time_ns` of the
  checkpoint (1000 ns for each instruction of `ks10-core-soft`) and its
  MSEC counter, which `ks10-core-soft` rounds down to a count of
  4.1 MHz.
- `ks10-core-soft` keeps its default rate. It takes the instruction of
  its last tick from the MSEC counter, rounded to an instruction. If the
  model had a tick that is due (the 1 ms flag), `ks10-core-soft` takes
  that tick before its first instruction.

The DZ11 lines and the control socket of the configuration work as in
other runs. The connections of the host are not
in a checkpoint: after the load, no DZ11 line has a connection, and the
state of each line in the guest is that of the checkpoint.

**Record and replay.** The load is the first input of a record after
the processor (`--cpu`) and, for the model, its `ucycle_ns`, with the path of FILE relative to the record and its
SHA-256. A replay loads FILE again. If FILE differs or the load fails,
the replay stops with exit status 1. `checkpoint save` is not an input:
it is possible in a replay, so a replay can make checkpoints of a
recorded run at any instruction count.

**Not in a checkpoint**: the stop conditions of the operator ("Debug
stops"), the record, a script, and the connections of the host.

`make its-checkpoint` (part of `make its-boot`,
`tests/its-boot/checkpoint.sh`) boots ITS on each processor and saves a
checkpoint when ITS is up. Each checkpoint loads into each processor,
the run does the same steps, and a replay repeats that run. Each run
must list `SYS;`. If the processor is the same, the CTY output, the
state hash and the disk image at the end must be those of the first
run.

The two processors have different device times ([`time.md`](time.md),
"The software processor"). ITS prints a value of time after the login
("Fair share"). The first runs printed 77 % on `ks10-core-soft` and
90 % on the model. The pair `soft-uop` printed 78 %, and the pair
`uop-soft` 88 % **[measured]** 2026-12-01 (`make its-checkpoint`, the
output files of each run).

**[measured]** 2026-12-01, `make its-checkpoint`: the four pairs list
`SYS;`, and the pairs of one processor give the CTY output, the state
hash and the disk of the first runs. The runs end at these instructions:

| Run | Last instruction |
|---|---|
| First run, `ks10-core-soft` | 137369699 |
| First run, model | 520597475 |
| `soft-soft` | 137369699 |
| `uop-uop` | 520597475 |
| `soft-uop` | 141536649 |
| `uop-soft` | 519216086 |

The model runs about 3.8 times more instructions, because ITS waits for
times. At 40 ns for each microcycle, an instruction of the model is
about 246 ns of device time, against 1000 ns in `ks10-core-soft`
([`time.md`](time.md)): the boot of `tests/its_boot.rs` takes
3 202 967 443 microcycles for 520 610 247 instructions **[measured]**
2026-12-01.

### Scripts

A script file has operator commands, one for each line. A line that
starts with `#` is a comment. Two commands are for scripts:

- `expect TEXT [--steps N]`: wait for TEXT in the CTY output. N is a
  number of instructions, not a wall-clock time (default 1000000000).
  If the text does not come, the script stops with an error.
- `send TEXT`: type TEXT on the CTY.

A script starts with `run --script FILE`, or with `script run FILE` at
the prompt or on the socket while the machine runs. `script show` gives
its step, and `script stop` ends it. One script runs at a time. A script
that starts later looks only at the CTY output after its start.

The machine thread runs the script, so its timing depends only on the
guest:

- While an `expect` waits, the thread looks at the CTY output after each
  instruction that prints. The match has the count of that instruction.
- A `send` comes after the previous step of the script, when the CTY
  output is quiet ("Input without loss"). If the output does not stop
  within 1000000000 instructions of the previous step, the script stops
  with an error.
- Other commands run at once, at the count of the previous step.
- If a step of a `run --script` script fails, `run` ends with exit
  status 1 and names the file and the line. If a step of a `script run`
  script fails, only the script stops, with a message: the other users
  of the system go on.
- `cpu halt` ends the `expect` commands that wait: the instruction count
  does not move while the processor is stopped.

#### Input without loss

Decision 21 gives the design of this section.

- **The queue.** Host input to the CTY goes into a queue. The next
  character goes to the guest only when the guest took the previous one.
  The queue exists: `console.rs`, `poll`, with a gap of `INPUT_GAP`
  instructions.
- **The rule for "taken".** The guest writes 0 into word 32 (`8CTYIN`). If the word
  is not 0 when the next character is due, the 8080 looks again 0.1 ms later
  (`INPUT_LOOK`).
  All readers do this **[its]**: ITS (`its.1652`, `CLKBKS`), DSKDMP
  (`dskdmp.217`), NSALV (`nsalv.261`) and MTBOOT (`mtboot.177`). So does
  the DEC diagnostic monitor (KLAD sources, `SUBSMM.MAC`, `$CYTYI`)
  **[manual]**. The 8080 itself does not wait: it overwrites word 32
  (`hcore.m80`, `TENCHR`) **[its]**. The queue is a host policy.
- **ITS.** With the queue, a `send` to ITS needs no fixed delay.
- **The DEC diagnostic monitor still needs one.** Before each output
  character, `$TOUTB` reads word 32, clears it, and drops a character that
  is not a control character (`SUBSMM.MAC`, `$TOUTB`, `$CYTYI`, `$TOUB2`)
  **[manual]**. A character that arrives while the monitor prints is
  taken and lost, so the queue alone does not keep it. An answer must
  come after the monitor ends its output and waits for input (`$HEAR`).
  The scripts match the start of a prompt, so the wait must also cover
  the rest of the line.
- **The wait.** An answer waits until the CTY output is quiet: no
  service of the 8080 is due, and no character came for
  `ks10_machine::console::QUIET` instructions (`Console::quiet_at`). A
  `send` of a script and `Script::answer` of the tests use it.
- **The number.** **[measured]** 2026-11-28, `make diag-soft` with other
  values of `QUIET`: with 53 or less, the monitor loses the answer of
  DSKAI and prints the prompt again; with 56 or more, all programs pass.
  So the monitor reaches `$HEAR` about 55 instructions after the last
  character of a prompt. Between two characters of a line, the service
  of the 8080 is due, so the output is not quiet there. `QUIET` is 10000
  instructions (10 times `OUTPUT_DELAY`), a margin over the measured
  value **[estimate]**.

The ITS build of `its/` and `make its-boot` use scripts. The waits count
instructions, so a script gives the same result on a slow host.

#### The ITS build

The ITS build drives the emulator with these operations
(`build/pdp10-ks/build.tcl` and `build/ks10/include.tcl` of the ITS tree):
start the machine, attach a tape image to a unit, make a new tape, boot
from a tape unit, boot from the disk, and quit. `its/build/neoks10/`
holds the part of the build for `neoks10`, as `build/neoks10/` of the ITS
tree ([`AGENTS.md`](../AGENTS.md), "Layout"):

- `neoks10.toml` is the machine: the disk `out/neoks10/rp0.dsk`.
- `build.tcl` has the procedures of `build/pdp10-ks/build.tcl`. The
  terminal of `neoks10 run` is the CTY. The operator commands go to the
  control socket with `neoks10 ctl`, so the build needs no escape
  character. The tape units are those of the SIMH build: 0 for the
  tapes to read and to write, 1 for `salv.tape`, 2 for `dskdmp.tape`.
- The procedure `type` of `build/build.tcl` waits 0.1 s before each
  text and 0.03 s after each character, in host time. Then it waits for
  the echo of the character. `build.tcl` replaces it. It keeps a wait
  before the text, sends each character with `cty send`, and waits for
  its echo, but not 0.03 s more. `NEOKS10_TYPIST=no` keeps the original.
- The echo of a character shows that the guest read it, so the next
  character can follow. For the first character of a text there is no
  such signal: a program can be at work without output, or about to
  discard the input. Decision 22 keeps the length of the wait of the
  original there, but in virtual time. The first character
  goes with `cty send --quiet 3400000`: 3400000 instructions are 0.1 s
  of SIMH at 34 MIPS (`make mips`). With `--pace normal`,
  `NEOKS10_WAIT=host` keeps the 0.1 s of host time.
  **[measured]** 2026-11-28, shorter waits that failed:
  - One `cty send` for the whole text: a command to EMACS ran, but its
    echo line was not in the output. The echo wait of `type` then took
    characters of the output after it, `:EJ` too, and the next `respond
    ":EJ"` timed out. The cause is an **[estimate]**: EMACS does not
    show its echo while input waits.
  - Quiet CTY output for 10000 instructions before the first character:
    the guest took `:vk` after `:login db`, but it did not echo. With
    100000 instructions, the same happened after ADVENT took ^Z and
    stopped with an I/O channel error. The cause is an **[estimate]**:
    the text came while the guest worked without output, and DDT
    discarded it when it printed the error. While the guest works, the
    0.1 s of the original are millions of instructions.
  - The idle loop of ITS as the signal: MTBOOT, DSKDMP and the Salvager
    have no idle loop. They read word 32 in a loop.

`make its-build KS10_ITS_DISK=PATH` runs the build in
`build/its-build/`. It needs the input tapes of the ITS build in the
directory of `KS10_ITS_DISK`. The work directory has a copy of `build/`
of `3rdparty/its` with `its/build/neoks10/`. The build runs with
`--cpu soft --pace fast --mips 30`. `ITS_BUILD_CPU`, `ITS_BUILD_PACE`,
`ITS_BUILD_MIPS`, `ITS_BUILD_WAIT` and `ITS_BUILD_TYPIST` change the
processor, the pace, the rate, the wait before a text and the typing.
With `ITS_BUILD_CPU=uop`, `ITS_BUILD_UCYCLE_NS` (default 40) gives
`--ucycle-ns` in place of `--mips`. At `--mips 1`, the build stops in
MUDDLE ([Time](#time)).

`make its-build` is a test of the full system
([`AGENTS.md`](../AGENTS.md), "Build and verification"). It passes if
the build prints `MAIN BUILD SCRIPT DONE`. It is not a measurement of
speed: `make mips` measures the speed. **[measured]** 2026-11-28, one
run each:

| Settings | Wall time |
|---|---|
| `--pace fast --mips 30`, a wait of 3400000 instructions | 1063 s |
| `--pace normal`, a wait of 0.1 s of host time | 4135 s |

The build also passes on the board, with ITS on the core in the PL and `build.tcl` on the
PS. **[measured]** 2026-12-26, one run each, `--pace fast`, the rate 30 and a wait of 3400000
instructions:

| Processor | Wall time |
|---|---|
| `--cpu pl` on the board, commit 097cc0c | 1998 s |
| The same, before the change of "The time of the PS" in [`core.md`](core.md) | 2979 s |
| `--cpu soft` on an x86-64 computer, with `make its-build` | 1293 s |

The output tape of 1998 s and that of `--cpu soft` have the same 5936 files and 399 links.
921 files other than directories have other contents. Each of them also differs between the
build with `--cpu soft` and the SIMH build of step 0. In the files that were examined, the
differences are dates, run times, the numbers of generated names, and bit 35 of words of
text.

**[measured]** 2026-11-28, one more run with `--pace fast --mips 30`
and `run --stats` (1029 s of wall time): the two runs of `neoks10` did
31921602889 instructions one by one and 936886541693 passes of the idle
loop at once. Thus, with `--pace fast`, the soft core works for most of
the wall time.

### DZ11 lines

Each of the 8 lines of the DZ11 has its own TCP listener. A user who
connects to the same port again thus gets the same ITS terminal.

- `[dz11] listen = "HOST:PORT"` in the configuration gives the address
  of line 0. Line k listens on PORT + k. Without `[dz11]`, no line
  listens.
- `dz line N listen HOST:PORT` gives one line a listener while the
  machine runs; `dz line N close` stops it. `dz line N disconnect` ends
  the connection. `dz show` lists the lines.
- A line takes one connection at a time. A second client gets
  "line N is busy" and the connection closes.
- The protocol is Telnet (RFC 854) in character mode. At the start,
  `neoks10` sends WILL ECHO, WILL SUPPRESS-GO-AHEAD and DO
  SUPPRESS-GO-AHEAD; ITS echoes. Received commands are removed. CR LF
  and CR NUL become CR. A data byte 255 goes out as IAC IAC.
- `neoks10` holds at most about 64 KiB of output for a client that does
  not read (`HOLD_HIGH`; the socket buffer of the host comes on top).
  Above it, the line holds its output: the transmit scanner passes over
  the line, as if its transmitter were busy, and ITS waits. At 32 KiB
  (`HOLD_LOW`) the line goes on. No output is lost. The hold and its end
  are inputs of the host layer (`dz_hold` in a record).
- In `--pace normal`, a line sends about 1 character for each 1000
  instructions (`CHAR_TIME`), at the full speed of the guest: about
  20000 characters a second on the x86-64 host, not 960 as at 9600 baud
  (see [Open items](#open-items)). **[estimate]** Basis: the ITS boot with
  `--no-idle` did 138 million instructions in 6.1 s.
- A connection sets the carrier of the line, and its end clears it.
  ITS does not read the modem status of the DZ11 **[its]** (its.1652
  and ts3tty.402 have no reference to `%DZRMS`). For ITS the lines are
  thus hardwired terminals: after a disconnection, the job of the line
  stays, and the next connection gets it.
- The machine thread decides about each connection. A connection, its
  input and its end are inputs of the host layer, so `--record` writes
  them and a replay repeats them. A replay takes no connections.
- A run that takes requests (a terminal, the control socket or
  `[dz11]`) ends only with `quit`.
- The default addresses are on the loopback interface (decision 4). A
  listener on another interface needs an explicit address in the
  configuration file or in a console command.

**[measured]** 2026-11-27, with `[dz11] listen = "127.0.0.1:10004"`:

- A client on line 0 typed Ctrl-Z, `:login` and `:listf sys;`, and got
  the listing. ITS sent 7-bit characters. After a new connection to the
  same port, a CR gave `Flushed` and the DDT prompt of the same job.
- The `telnet` program of the host, in a pseudo terminal: each typed
  character came back once, and Enter gave one new line. The user
  logged in and copied a file (`:copy`).
- That run with `--pace fast --record`, and its replay on a fresh copy
  of the disk: the same CTY output and the same disk image.

### Chaosnet

The CH11 reaches other hosts through UDP, in the format CHUDP. KLH10, SIMH and
the bridge programs of the Chaosnet use the same format.

- `[chaosnet] listen = "HOST:PORT"` gives the UDP socket. Without it, the cable has no
  other hosts. Without `[chaosnet]`, the interface has no cable: it sends into nothing.
- `[chaosnet.hosts]` has a line for each host on the cable: its Chaosnet
  address in octal, and the HOST:PORT of its UDP socket. A bridge to other
  subnets is one of these hosts. A message with the destination 0 goes to
  all of them.
- `[chaosnet] address` is the address of the interface. ITS reads it from the
  interface at its start **[its]** (`its.1652`, `XCTRI [IORDI A,CAIMYN]`). So the
  same disk image works at each address. Without `address`, it is that of `DB`,
  177002 **[its]** (`config.202`, `MYCHAD`).
- For a connection to a host that runs in real time, use `--pace normal`. With `--pace
  fast`, the guest clock is much faster, and a connection attempt of ITS ends too early.
- `neoks10` refuses a datagram that does not come from one of the hosts.
  `chaos show` gives the addresses and the counts of the messages.
- A message has the header 1, 1, 0, 0, then the words of the packet with the
  high byte first, then the destination, the source and the Internet checksum.
  The checksum takes the place of the CRC of the CH11.
- **The time server.** ITS asks 6 hosts of the Chaosnet for the time at its start, and wants
  3 answers that agree **[its]** (`netime.128`). `neoks10` answers each TIME request to a host
  that is not in `[chaosnet.hosts]`, with the time of the host computer. So `[chaosnet]`
  alone is sufficient for the date of ITS. `[chaosnet] time = false` turns this off.
- A message waits on the cable until the receiver is free. Above 64 messages,
  the interface counts a lost message, as the CH11 does.
- A message is an input of the host layer (`chaos` in a record). So a replay
  repeats it, and opens no socket.
- A run with `[chaosnet]` ends only with `quit`.

The ITS tree of this project (`3rdparty/its`) has 3 changes for the networks:

- `config.202`, `NM%CHA`: the network mask of the Chaosnet interface is 255.255.0.0. The macro
  `IPMASK` gave 0, so ITS sent the traffic for each network outside that of the IMP to the
  Chaosnet. The configuration for KLH10 has the same correction.
- `config.202`, `TZONE`: the time zone is 5 hours, US Eastern time. Without `TZONE`, NETIME uses
  the offset of the zone in seconds as hours, and the date is 750 days too early.
- `netime.128`, `days`: NETIME does not set the time if the last logout is more than this
  number of days ago. The number is 36500, not 3.

The host table of the ITS build has two names on this subnet: `DB` is 177002, and
`BRIDGE` is 177001 **[its]** (`build/chaos-hosts`). With a second ITS at 177001,
`:CHTN BRIDGE` gives a terminal on it. `make its-chaosnet` does this with two copies
of `neoks10`.

**[measured]** 2026-12-26, with ITS on the KS10 of SIMH (sims 9556eca0, `ks10_ch11.c`) at
177001 and ITS on `neoks10` at 177002:

- `:CHTN DB` on the SIMH side: the login on `neoks10`, and the listing of `SYS;`
  through the connection.
- SIMH found no wrong checksum in the messages of `neoks10`.
- SIMH takes messages only if the socket of the other side is open before it
  attaches its interface.

### TCP/IP

The IMP of `neoks10` is the `SSIMP` of the `DB` configuration: it moves IP datagrams.
A NAT (`emu/neoks10/src/nat.rs`) connects them to the sockets of the host, as the
user-mode network of QEMU does. It needs no privilege and no device of the host.

- `[imp]` in the configuration connects the IMP. Without it, the interface reports
  "IMP not ready".
- `[imp] address = "A.B.C.D/N"` is the address of ITS. ITS takes it from the IMP at its
  start **[its]** (`imp.369`, `IMPIN`). The default is 192.168.1.100/24, which is
  `DB-ITS` in the host table of the ITS build.
- ITS can connect to each address that the host can reach. The host 2 of the network
  (192.168.1.2) is the host itself: its loopback interface.
- The host dials before ITS gets the answer to its SYN. So ITS sees a refused
  connection as refused.
- `[imp.forward]` has the listeners for connections to ITS: `10023 = 23` connects port
  10023 of the host to port 23 of ITS. The listener is on the loopback interface. For another
  interface, the key is `"HOST:PORT"`.
- UDP works for flows that ITS starts. A flow ends after 60 s without an answer.
- The gateway answers an ICMP echo request. A request to another host gets no
  answer.
- `imp show` gives the addresses, the listeners and the counts.
- A datagram for ITS is an input of the host layer (`ip` in a record). So a replay
  repeats it, and opens no socket.
- As for the Chaosnet, use `--pace normal`. A run with `[imp]` ends only with `quit`.

The ITS side **[measured]** 2026-12-26, `make its-tcp` and by hand:

- **FTP and mail need the date.** The server (`ftps.336`) ends at once if ITS does not know the
  date. The time server of `neoks10` gives it ("Chaosnet"), or `:PDSET` sets it.
- FTP has no PASV: the server opens the data connection. This works for a client on
  the host, which gives 127.0.0.1 as its address. The FTP client of ITS does not work
  with a server outside.
- ITS takes about 3 KB in each second. Its window has 2680 bytes, and it acknowledges a
  full window only at its clock, after up to 1 s.
- The port of `:TELNET` is octal and comes before the host: `:TELNET 17141,192.168.1.2`.

### Configuration file

The configuration file names the machine and the attachments. An example
in TOML:

```toml
[machine]
memory_kwords = 512
cpu = "soft"
instructions_per_ms = 1000 # cpu = "soft" only
# ucycle_ns = "10/3"       # cpu = "uop" only; a number or "N/D"
# microcode = "ks10.ram"   # cpu = "uop" only
# idle = false             # as run --no-idle

[disk.0]
type = "rp06"
image = "rp0.dsk"

[tape.0]
image = "minsys.tape"
read_only = true

[dz11]
listen = "127.0.0.1:10004"

[chaosnet]
address = 0o177002
listen = "127.0.0.1:42042"

# time = false             # no answers to TIME requests

[chaosnet.hosts]
177001 = "127.0.0.1:42043"

[imp]
address = "192.168.1.100/24"

[imp.forward]
10023 = 23

[control]
socket = "neoks10.sock"
```

`[control] socket` is the path of the control socket.

`[boot]` names the device of a boot at the start: `device = "disk"` or
`"tape"`, `unit`, and the flags `diag` and `keep_microcode` of `boot disk`
and `boot tape`.

The defaults keep all network listeners on the loopback address. A
listener on a LAN needs an explicit address.

The keys of `[machine]` describe the machine, so they take effect at the
start of the run only. The configuration file has no separate class of
start-only keys (decision 28). `run` reads the file once, before the
first instruction, so each key of the file is a
start-time setting. An operator command changes the running machine. A
key that the command line also sets (`cpu`, `instructions_per_ms`,
`ucycle_ns`) has the command line value. A replay takes the processor
and its time setting from its record, not from the file.

### Processor model

The software processor in `emu/ks10-core-soft` follows the contract of
[`conformance.md`](conformance.md): levels A and B. These parts
are modelled as hardware state, not as microcode steps:

- The page table of the pager (512 entries, one for each DEC page). The
  microcode refills an entry from the ITS page tables and clears the age
  bit (`itspag.98`). Sweeps and `CLRPT` clear entries.
- AREAD: before an instruction runs, the reference to E is checked as
  the DROM fields READ, TEST and WRITE give. So a page failure comes
  before a change of the flags.
- The trap cycle, the one-proceed trap, the page fail trap, the halt
  status block, the 1 ms clock, and the PC sample table.
- The I/O instructions reach the I/O address space. With no devices, each
  reference is a page failure with "no IO register".

`emu/ks10-core-soft` does not copy the microcode-level model (decision
23). Each difference from the model is a case of
[`impldef.md`](impldef.md) or an item of level C of
[`conformance.md`](conformance.md). The cases have their sources and
measurements in [`impldef.md`](impldef.md).

- Level C: EXTEND runs to the end in one step. After a page failure
  inside it, the ACs go back to their values at the start. The microcode
  keeps the work done (`extend.4`, "PAGE FAIL CLEANUP"). The second try
  gives the same result, because the strings must not overlap (PRM 2.12).
- Level C: the halt status block has 0 in the words of microcode
  temporaries ([`conformance.md`](conformance.md)).
- The program flags follow the PRM in three cases of level B (decision
  24): [`trap-flags-clear`](impldef.md#trap-flags-clear),
  [`dmovn-carry`](impldef.md#dmovn-carry) and
  [`dmul-carry`](impldef.md#dmul-carry).
- The case [`pfw-address-high`](impldef.md#pfw-address-high):
  bits 16 and 17 of the page fail word of a memory reference are 0. The
  microcode keeps VMA 16 and 17 there **[microcode]** (`itspag.98`,
  `PFMAP`, `ADDRESS HIGH/MEMORY`). The hardware loads VMA 14 to 17 from
  DP 14 to 17 at each VMA load **[manual]** (M8621-0-DPM4 rev B, E183).
  So the bits come from the left half of the word that gave the address.
  An example is the stack pointer of PUSH **[microcode]** (`simple.42`,
  `PUSH1`: `[ARX]_AC+1000001, LOAD VMA`).
  **[measured]** 2026-11-28, a boot of ITS on `emu/ks10-core-uop` in
  step with this processor, past IN OPERATION: the first difference is
  at instruction 11 437 018. The page fail word in AC 16 is
  410001,,000637 in the model and 410000,,000637 here. The last VMA load
  before it was `PUSH1` (CRAM 2565), with VMA 777015,,000637.

## Design decisions

1. 2026-11-26: the binary name is `neoks10`. Reason: the program has
   the name of the project.
2. 2026-11-26: the configuration file is TOML, and the crates `toml` and
   `serde` read it. Reason: TOML has comments and a table for each
   device, and these two crates are the usual way to read it in Rust.
3. 2026-11-28: the escape character is Ctrl-] (035). Ctrl-\ (034) is the
   key of the console mode of the 8080 program **[its]** (`hcore.m80`,
   `USER`). If the 8080 program is the console, Ctrl-\ goes to it. The
   high-level console has no console mode, so Ctrl-\ opens the operator
   prompt there too. A script of the ITS build for `neoks10` sets
   `emulator_escape` to 035. Reason: the key of the console mode stays
   free for the 8080 program.
4. 2026-11-26: the DZ11 listeners are on the loopback address by
   default. Reason: a listener on a LAN then needs an explicit address,
   so it is always a choice of the user.
5. 2026-11-26: `plio` uses the crate `libc` for `mmap`, `munmap` and
   `pread` in `plio::mmio`. Reason: these calls of the host give the
   access to the memory region and the registers of the PL, and `libc`
   is the usual binding of them in Rust.
6. 2026-11-27: the operator console uses the crate `reedline`. `neoks10`
   also uses its terminal layer `crossterm` directly, at the version that
   `reedline` uses, so the build has no other crate. Reason: it gives
   the completion and the history, and it works on the board. A test
   (2026-11-27) built a small program with `reedline` 0.53.0 for
   armv7-unknown-linux-musleabihf: 43 crates, no asynchronous runtime, a
   static binary of 1.4 MiB. In a pseudo terminal under `qemu-arm`, Tab
   completed `ta` to `tape`, as on the host **[measured]**.
7. 2026-11-27: the machine runs while the operator console is open.
   Reason: on a multi-user system, a tape change then does not stop the
   other users ("Operator console").
8. 2026-11-27: the console has no SIMH command names. Reason: the
   completion of the typed arguments replaces the short names
   ("Operator console").
9. 2026-11-27: the control socket is in the first version. Reason:
   scripts, the ITS build and a second terminal drive a running machine
   through it.
10. 2026-11-27: the control socket uses the crate `serde_json`. Reason: a
    well-known crate is better than a new implementation of JSON.
11. 2026-11-27: the interactive console can start a script (`script run
    FILE`). Reason: the operator can run a script on a running system,
    and a failed step stops only the script ("Scripts").
12. 2026-11-27: the crate `sha2` checks the images of a replay. With
    `default-features = false` it brings `digest`, `block-buffer`,
    `crypto-common`, `hybrid-array`, `typenum` and `cpufeatures`.
    Reason: a replay repeats the run only on images with the same
    content.
13. 2026-11-27: the emulator detects the idle loop of ITS, as SIMH does
    ("The idle loop"). Reason: ITS is idle for most of its run, and the
    passes at once give the same state as the steps.
14. 2026-11-27: `--pace normal` is the mode for daily use and the default
    of a run with a terminal, a control socket or DZ11 listeners. Its
    clock comes from the wall clock, as in SIMH. Reason: in daily use,
    the guest clock follows the wall clock, and the host sleeps while
    ITS is idle ([Time](#time)).
15. 2026-11-27: the DZ11 lines use Telnet, with one listener port for
    each line. Reason: a user who connects to the same port again gets
    the same ITS terminal ("DZ11 lines").
16. 2026-11-27: a microcode-level model of the KS10: a model
    of the data path runs the microcode that the ITS build assembles
    (`KSHACK; MCR 262`, copied to `RAM RAM`). Reason: it is the
    executable form of the microcode, and it decides questions between
    the sources ([`microcode-model.md`](microcode-model.md)).
17. 2026-11-27: KLH10 is a second reference emulator, next to SIMH.
    Reason: a second emulator finds more cases in the differential runs
    ([`verification.md`](verification.md)).
18. 2026-11-27: KS10FPGA is a reference for the data path, as the
    submodule `3rdparty/KS10FPGA`. Reason: it implements the data path
    of the DEC schematics.
19. 2026-11-28: the console in daily use is a high-level model of the
    8080 console, on the PS. It does not run the 8080 program, and it
    has no time base of its own: its delays count the instructions of
    the processor. A model of the 8080 that runs the real program is for
    tests only, with the microcode-level model. Reason: an operating
    system is not likely to rely on the exact behaviour of the 8080
    program ([`console-interface.md`](console-interface.md) gives the
    decision and the effects).
20. 2026-11-28: the rate of virtual time is a setting (`--mips`,
    `[machine] instructions_per_ms`). Reason: guest programs measure
    their CPU time with the clock, and at 1 µs for each instruction the
    ITS build stops ([Time](#time)). Since 2026-11-30 it is the setting
    of `ks10-core-soft`; the model takes `ucycle_ns`
    ([`time.md`](time.md), "Points decided", 1).
21. 2026-11-28: host input to the CTY goes through a queue, and an
    answer waits until the CTY output is quiet ("Input without loss").
    Reason: the 8080 overwrites word 32, and the DEC diagnostic monitor
    drops a character that comes while it prints.
22. 2026-11-28: in the ITS build, the first character of a text waits as
    long as in the original build, but in virtual time: 3400000
    instructions ("The ITS build"). Reason: the guest gives no signal
    for the first character, and shorter waits failed.
23. 2026-11-28: `ks10-core-soft` does not copy the microcode-level model.
    Its sources are the manuals, the DEC diagnostics and the needs of
    ITS. Reason: this processor does not run the microcode, and the
    microcode can have behaviour that is not intended.
24. 2026-11-28: in the cases `trap-flags-clear`, `dmovn-carry` and
    `dmul-carry` of level B, the program flags of `ks10-core-soft`
    follow the PRM, not the microcode. Reason: level B lets each core
    choose. The PRM **[manual]** (PRM 1982, p. 2-16 and p. 2-78), SIMH
    and KLH10 **[emulator]** (sims 9556eca0, `kx10_cpu.c`; KLH10
    6d733f2, `kn10ops.c` and `inmove.c`) agree there.
    [`discrepancies.md`](discrepancies.md) gives the source of each case.
25. 2026-11-29: the processors in software have the stop conditions of
    the operator ("Debug stops"). A core in the PL gets the same
    function through its watch registers. Reason: a stop at an address
    or at a count shows the instruction of a fault in the guest, with
    the same commands on each processor.
26. 2026-11-29: the checkpoint file has no compression ("Checkpoints").
    Reason: the file then needs no new crate.
27. 2026-11-29: the programs keep the rate in one unit, instructions for
    each millisecond. The command line keeps MIPS. Since 2026-11-30 the
    rate is the setting of `ks10-core-soft` only (decision 20). Reason: the 1 ms
    clock, the MSEC count of `RDTIME` and the time of the 8080 board
    count in milliseconds. A whole number for each µs cannot give a
    rate below 1 instruction for each µs. People think in MIPS, so the
    command line keeps it.
28. 2026-11-29: the configuration file has no separate class of
    start-only keys ("Configuration file"). Reason: `run` reads the file
    once, before the first instruction, so each key is a start-time
    setting.
29. 2026-12-24: `ks10-core-soft` gets the functions that the pipelined
    core needs from its reference, and that the PS needs to run an
    instruction for the core ([`architecture.md`](architecture.md),
    "Design decisions", decisions 5 and 6). It keeps the instruction
    count as its time (2026-11-29). Step P2 decides the time of the
    pipelined core.
30. 2026-12-26: the CH11 uses CHUDP, with a table of the hosts ("Chaosnet").
    Reason: the other emulators and the bridges use it, and it needs no
    privilege on the host.
31. 2026-12-26: the IMP is the `SSIMP` of the `DB` configuration. Reason: the ITS of
    the build then runs without a change. A NAT in `neoks10` connects it to
    the sockets of the host, with the crate `smoltcp` for the TCP side of ITS.
    Reason: it needs no TUN device, no privilege and no second program. ITS
    can connect to each host, and the listeners for connections to ITS are on the
    loopback address by default.
32. 2026-12-26: `neoks10` answers the TIME requests of ITS on the Chaosnet ("Chaosnet").
    Reason: ITS then sets its date at the start without `:PDSET`, and needs no other
    host. The answer is an input of the host
    layer, so a replay gives the same date.

## Open items

- The timing of the devices in `--pace normal`. The seek and transfer
  times of the RH11/RP06, the tape motion of the TM03 and the character
  time of the DZ11 are in instructions. Because the guest works at full
  speed in `normal`, they are shorter in wall time than on a KS10. A
  model in wall time can replace them in `normal`. The modes for tests
  keep the times in instructions. [`time.md`](time.md) gives device
  times in nanoseconds from step R2b.
- The time of the SHA-256 of a disk image on the board (`--record`,
  `--replay`). On the x86-64 host, a 317 MB image takes about 0.25 s
  ("Threads and determinism"); the Cortex-A9 has no SHA instructions.
- The recorded effects of the 8080 model and their comparison with the
  high-level console, by the plan of
  [`console-interface.md`](console-interface.md), "Comparison".
- A continue after a halt. The microcode turns off the PI system at a
  halt (`inout.50`, WRTHSB: "TURN OFF PI SYSTEM"), and the 8080 CO does
  not turn it on (`cmds.m80`, `COCMD`) **[its]**. `emu/ks10-core-soft`
  does not model a continue after a halt.
- The flags of MOVNM with a page fail at E. The microcode changes the
  flags in the word `MOVN` and takes the page fail of the write test later,
  at `STMEM` **[microcode]** (simple.42, `MOVN`, `STMEM`). So the PC word
  of the page fail has the new flags. `ks10-core-soft` keeps the old flags,
  as [`conformance.md`](conformance.md), "Level A", tells for each page
  fail at E. **[measured]** 2026-12-25, `tests/ecc.rs` of
  `emu/ks10-core-uop`, MOVNM of 0: 300000 against 0 in the left half. The
  pipelined core does as `ks10-core-soft` ([`core.md`](core.md), "Points
  decided", 4).
- The disk of `make its-build` has no microcode. **[measured]**
  2026-11-29: `KSFEDR` printed "File too small. Nothing was written." for
  `.;RAM RAM`, and the log of the build has no run of MICRO. Thus the
  microcode file of the front-end file system has only zero words, and
  `boot disk` on `--cpu uop` stops with an error. On the same disk,
  `boot disk --keep-microcode` on `--cpu uop` and `boot disk` on
  `--cpu soft` stop with halt code 1 at PC 777721. The disk of the SIMH
  build has both. The fix belongs to the build scripts of
  `its/build/neoks10/`, or to the fork in `3rdparty/its`. Which one is
  not known yet.
