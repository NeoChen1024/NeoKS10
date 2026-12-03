# Rules for work in this repository

This file is a workflow guide. It is not a specification. Do not copy
instruction semantics, bit layouts or other numbers from this file into code.
Get them from the sources below.

`README.md` gives the goal and the state of the project.
`docs/architecture.md` gives the parts, the verification levels and the
plan. Read both first.

## Status

The emulator, the microcode-level model and the first steps of the core in
the PL exist. `docs/architecture.md`, "Plan", gives the state of each step.
For the parts that do not exist yet, the layout and the commands in this
file are a plan. When you create a directory or a command, use the name
that is given here. If a different name is necessary, change this file in
the same commit.

## Sources of truth

Use the sources in this order. A lower source cannot overrule a higher
source.

1. The ITS KS10 microcode sources: `src/kshack/` in
   <https://github.com/PDP-10/its>. The files of the assembly are `its`,
   `ks10`, `simple`, `flt`, `extend`, `inout`, `itspag` and `pagef`.
   For the devices and the console, the same rank has the ITS system
   sources (`src/system/`, for example `ksdefs` and the device drivers) and
   the 8080 front-end sources (`src/kshack/*.m80`): they give what ITS and
   the boot process expect.
   A microcode step does what the KS10 data path does with it. The field
   definitions of `ks10` and the DEC KS10 hardware documents (rank 3)
   give the data path. A model of the data path that runs the assembled
   microcode is the executable form of this rank.
   If the control RAM has a DEC microcode, its listing (`KS10.MCR`) has
   this rank for the steps of that microcode. It does not decide the
   behaviour of the ITS microcode. A DEC microcode that runs on the model
   tests the data path: an error there is an error of the data path.
2. The expected values of the DEC KS10 diagnostics: recorded data of the
   machine. A value applies only if the ITS microcode takes the path of
   the DEC microcode, and only to the class of operands of the test.
3. The manuals: the ITS notes in `doc/kshack/` of the same repository, and
   the DEC manuals on <https://bitsavers.org/pdf/dec/pdp10/>. A statement
   for the whole PDP-10 family applies to the KS10 only if no KS10 source
   differs.
4. The behaviour of other implementations: the emulators KLH10 and
   `pdp10-ks`, and KS10FPGA (`3rdparty/KS10FPGA`), which implements the
   data path of the DEC schematics. They find cases to examine. Their
   agreement does not decide a case. A data path detail from KS10FPGA
   has the mark [emulator] until a DEC schematic or manual gives it.
5. Inside this repository:
   - `spec/instructions.*` is the only definition of the instruction set.
   - `spec/devices.*` is the only definition of the I/O device registers.
   - `spec/regmap.*` is the only definition of the PS/PL interface.
   - `spec/capi.*` is the only definition of the C interface of the
     microcode-level model.
   - `spec/state.*` is the only list of the processor state of a
     checkpoint.
   - `spec/ecc.*` is the only definition of the check bits of the
     memory controller.
   - `spec/impldef.*` is the only list of the behaviours in which the
     implementations differ, with the choice of each core
     (`docs/conformance.md` gives the levels A, B and C).
   - `ks10-core-uop` is the reference of the core with the KS10 data
     path in `rtl/`. `ks10-core-soft` is the reference of the pipelined
     core. `docs/conformance.md`, "Comparisons", defines each comparison.
   - `ks10-core-soft` gets no new functions until the core in the PL runs
     ITS (`docs/emulator.md`, "Design decisions", decision 29).
   - The masks of each comparison come from `spec/impldef.toml` through a
     generator (`pdp10::impldef`). Do not write a mask by hand.

The data of the board is in <https://github.com/NeoChen1024/PYNQ-Z2>. The
submodule `3rdparty/PYNQ-Z2` pins the commit that this repository uses. Do not
copy pin tables or measurements from it. Refer to it.

If two sources disagree, do not select one silently. Add the case to
`docs/discrepancies.md` with both statements, then use the higher source.

## Evidence marks

Each statement about the machine in `docs/` or in a code comment has a mark.

| Mark | Meaning |
|---|---|
| **[microcode]** | Read from the microcode source. Give the file and the label |
| **[its]** | Read from the ITS system sources or the 8080 front-end sources. Give the file and the label |
| **[manual]** | Read from a manual. Give the document and the page or section |
| **[emulator]** | Seen in another emulator. Give the emulator and its commit |
| **[measured]** | Measured on the board or in a test. Give the date and the method |
| **[estimate]** | An estimate. Give its basis |

- A value that has no source goes into `docs/unknowns.md`, not into the code
  as a fact.
- Do not write a value that only looks correct.
- A speed increase is a measurement. Give the two numbers and the method.

## Layout

| Path | Contents |
|---|---|
| `spec/` | Instruction table, register map (`regmap.toml`), the C interface (`capi.toml`), the implementation differences (`impldef.toml`), the processor state of a checkpoint (`state.toml`), the check bits of the memory (`ecc.toml`), and their generators. `micro.py` is the microcode assembler |
| `emu/` | The Rust workspace: emulator, software processor, image tools. `pdp10` has the word type, the instruction tables and the implementation differences from `spec/`. `ks10-machine` is the machine around the processor: the memory size, the Unibus adapters, the devices, the 8080 console and boot commands. `ks10-core-soft` is the software processor. `ks10-core-uop` is the microcode-level model. `ks10-capi` is its C interface, a static library. `ks10-csl` is the CSL board with the DEC 8080 console program, for tests only. `plio` is the access to the PL, with the trait `Regs` for a register window and `plio::sim` for the Verilator model of a design. `ks10-pl` is the driver of the first core in the PL (block `ks10`) and the program `ks10-pl`, which checks the core against `ks10-core-uop` on the board or on the Verilator model of `ks10_sys`, with the stop service of the PS (`service.rs`) and the lockstep mode. `memprobe` is the program of the memory path test. `neoks10` is the program `neoks10`: configuration, operator console, control socket, scripts |
| `rtl/` | SystemVerilog: core, memory bridge, panel. `rtl/memprobe/` is the test design of the memory path. `rtl/ks10/` is the first core and its system (`ks10_sys`, `ks10_top`; `docs/pl-core.md`). `rtl/ks10-path/` is the timing experiment of the microcycle (step R1a of `docs/pl-core.md`). `rtl/gen/` has generated files |
| `tb/` | Verilator co-simulation, mutation scripts (`mutate.py`), SymbiYosys proofs. `tb/cachesim/` is the cache model of Part A of the memory path experiment. `tb/memprobe/` tests `rtl/memprobe/`. `tb/ks10/` co-simulates the core (`tb_ks10`) and the system (`tb_ks10_sys`) with the microcode-level model, and has the formal proof of `ks10_regs`. `tb/capi/` is a C++ caller of the C interface. `tb/gen/` has generated files |
| `fpga/` | Vivado scripts and constraints for the PYNQ-Z2. `fpga/memprobe/` builds `rtl/memprobe/`, `fpga/ks10-path/` builds `rtl/ks10-path/`, `fpga/ks10/` builds the system of step R1c |
| `oracle/` | Pinned commits and patch files for the reference emulators |
| `3rdparty/` | Git submodules: `its` is the PDP-10/its fork with the build changes, `PYNQ-Z2` is the board data, `KS10FPGA` is the FPGA KS10 that is a reference for the data path (shallow) |
| `its/` | The files that PDP-10/its needs under `build/<emulator>/` |
| `tests/` | Guest programs, saved random seeds, expected traces |
| `docs/` | The design documents, the proposals, the references, the records and the lists. `architecture.md`, "Documents", is the index. Among them: `verification.md` (the tests and their results), `machine.md` (`ks10-machine`), `csl-model.md` (`ks10-csl`), `pl-core-results.md` (the results of the steps of the core in the PL), `data-path.md` (the KS10 data path), `unknowns.md`, `discrepancies.md`, and the generated `regmap.md` |
| `references/` | Third-party manuals from `third-party.lock`, made by `make references`. Git ignores it |
| `third-party.lock` | Source URL and SHA-256 of each external file |

Build output and downloaded files stay outside the repository tree, or in a
directory that `.gitignore` excludes.

`make gen` writes files from `spec/`: `rtl/gen/`, `tb/gen/`,
`emu/plio/src/regmap.rs`, `emu/pdp10/src/instructions.rs`,
`emu/pdp10/src/impldef/table.rs`,
`emu/ks10-machine/src/devregs.rs`, `docs/regmap.md`, `docs/instructions.md` and
`docs/devices.md`. It also writes `emu/ks10-core-uop/src/fields.rs` from the
field definitions of the ITS microcode, and `emu/ks10-core-uop/src/ucode.rs`
from the microcode that `spec/micro.py` assembles, and from the same
assembly `rtl/gen/ks10_ucode_pkg.sv` (the fields for the logic), the
memory files `rtl/gen/ks10_cram.mem` and `rtl/gen/ks10_drom.mem`, and
`tb/gen/ks10_fields.h` (the fields for the testbench). It writes
`tb/gen/ks10_capi.h`, `emu/ks10-capi/src/capi.rs`, `rtl/gen/ks10_sig_pkg.sv` and
`emu/ks10-core-uop/src/sig_layout.rs` from `spec/capi.toml`,
`docs/impldef.md` from `spec/impldef.toml`, and
`emu/ks10-machine/src/state.rs` and `docs/state.md` from `spec/state.toml`,
and `emu/ks10-machine/src/ecc.rs` and `rtl/gen/ks10_ecc_pkg.sv` from
`spec/ecc.toml`.
It also writes `docs/console.md` from the command table
of `emu/neoks10`. These files are in git, so that a build does not need
the generators. Do not edit them. If they are not current, `make check`
fails.

## Build and verification

| Change | Run before the commit |
|---|---|
| A file in `spec/` | `make gen`, then all rows below |
| The software processor or a device | `make check` |
| The model of the CSL board (`emu/ks10-csl`) | `make check`, `make csl` |
| A file in `rtl/` | `make check`, `make cosim`, and `make formal` for the changed module |
| A new behaviour in `rtl/` | Also `make mutate` for the changed module |
| Steps R2e and R2f of `docs/pl-core.md`, or a change in `rtl/ks10` to the stops, the bus, E167, the APR flags or the time base | Also `make -j8 cosim-long KS10_ITS_DISK=<rp0.dsk>` |
| Before a merge | `make diag` and `make its-boot` |
| A milestone, or a possible fault in a full system | `make its-build` |
| A file in `fpga/`, or a timing claim | `make synth` (100 MHz; other clocks optional), and read the timing report |

- `make check` is: format, lint, unit tests, a check that the generated
  files are current, a C++ caller of the C interface (`tb/capi/`), and a
  short random differential run.
- `make oracle` builds the reference emulators (SIMH `pdp10-ks` and KLH10
  `kn10-ks-its`, pinned in `oracle/*.pin`) with the trace patches of
  `oracle/` into `build/`. The short differential run of `make check`
  uses them, through the variables `KS10_ORACLE` and `KS10_ORACLE_KLH10`
  of `emu/ks10-core-soft/tests/oracle.rs`. Without one, `make check` prints
  SKIPPED for it: a skip is not a pass.
- `make microcode KS10_ITS_DISK=<rp0.dsk>` extracts the listing of the
  microcode from the dump tape of the ITS build (`output.tape`, next to
  `rp0.dsk`) and compares it with the assembly of `spec/micro.py`. It also
  runs the tests of `emu/ks10-core-uop` that need the disk: the RAM file on
  the disk, the boot of ITS, and the protocol of the device stops of
  `tests/deadline.rs` on the boot. The other tests of the model use the
  generated microcode (`ucode.rs`) and are part of `make check`. Run it
  when `emu/ks10-core-uop` or the microcode changes. It extracts the
  listing again only if `output.tape` is newer.
- `make -j verify KS10_ITS_DISK=<rp0.dsk>` runs `make check`, `make
  microcode`, `make diag` and `make its-boot` as parallel jobs, after one
  build of the test programs. It continues after a failure and prints the
  output of each job together. A commit message can name it in place of
  these four rows. `make diag` and `make its-boot` are also `diag-soft`,
  `diag-uop`, `its-boot-soft`, `its-boot-neoks10` and `its-checkpoint`.
- `make mips KS10_ITS_DISK=<rp0.dsk>` runs the fixed workload of
  `tests/mips/` three times and prints the rate of the soft core in
  MIPS. `MIPS_CPU=uop` measures the microcode-level model. Give its
  output before and after a change that is for speed.
- `make csl` extracts the DEC 8080 console program (the ROM images of
  version 5.2 and the tape with its listing) from `references/` and runs
  the tests of `emu/ks10-csl`. Without the files, the tests print SKIPPED.
  With `KS10_ITS_DISK=<rp0.dsk>`, a test also boots from a copy of that
  disk image.
- `make mem-trace KS10_ITS_DISK=<rp0.dsk>` records the main memory
  cycles of the ITS boot on the microcode-level model and runs the cache
  model of `tb/cachesim/` on them (Part A of
  `docs/mem-path-experiment.md`). `make check` runs the tests of the
  cache model.
- `make cross` builds the programs of `emu/` for the board (armv7, musl,
  static), and runs their lint and unit tests for that target (qemu-arm).
- `make cosim` runs the testbenches of `tb/memprobe/` and the
  co-simulation of `rtl/ks10/` (`tb/ks10/`): each single-instruction case
  of `emu/ks10-core-uop/src/cases.rs` against the model at each
  microcycle, for each fill and for `CYCLE_CLOCKS` 1 to 4
  (`KS10_CYCLE_CLOCKS`). It runs the cases again after a load of the
  control RAM through the port of the PS, the directed cases, and random
  microwords (`KS10_FUZZ_RUNS`, and the seeds of
  `tests/ks10-fuzz-seeds.txt`). The case that must end as NOT RUN must
  fail in each build. A run of random microwords that differs
  goes into that file with its seed. It also runs `make cosim-sys-quick`:
  the selftest of the Verilator model of `ks10_sys`, short sessions of
  `ks10-pl --sim` on it with the NOT RUN case that must fail, and the
  lockstep session of DSKAA (`ks10-pl lockstep`) on the build with 3
  clocks and the fill 0, at 40 ns and at `KS10_LOCK_UCYCLE` (1000/3 ns,
  `--ucycle-ns`). Without the files of `make diag`, the lockstep
  sessions print SKIPPED.
- `make cosim-sys` runs the full sessions of `ks10-pl cases` on the
  Verilator model of `ks10_sys`, for each build of `KS10_SYS_CLOCKS`, and
  the lockstep sessions of `ks10-pl lockstep` (DSKAA to DSKAH on the ITS
  microcode; DSKAA to DSKAH, DSKEC and DSKEA on V117; DSKEC on V117 at
  `KS10_LOCK_UCYCLE`) on the build with 3 clocks and the fill 0. Their
  output in `build/tb/ks10/` is the expected text of the same sessions on
  the board, and the `.log` file of each gives its times. A run of
  `ks10-pl` on the board is a board action.
- `make cosim-fuzz` runs more random microwords: `KS10_FUZZ_CAMPAIGN`
  runs from the seed `KS10_FUZZ_SEED` in each build with an empty control
  RAM. Its output gives the microcycles compared and the ends of the runs
  by kind.
- `make cosim-diag` runs the DEC diagnostics that run alone (DSKAA to
  DSKAH) on the Verilator model of the core against the model at each
  microcycle (`tb_ks10 --diag`), on the ITS microcode and on each DEC
  microcode of `KS10_DIAG_COSIM_UCODES` (loaded with `--load-cram`). The
  programs of `KS10_DIAG_COSIM` must pass. Those of
  `KS10_DIAG_COSIM_SUBSM` (DSKEC) run under SUBSM on the DEC microcodes
  only, and must print "END PASS 1." with no "ERROR".
- `make -j8 cosim-long KS10_ITS_DISK=<rp0.dsk>` runs the long programs
  on one build of `tb_ks10` against the model at each microcycle
  (`docs/pl-core.md`, decision 55): the ITS boot to "IN OPERATION" on a
  copy of the disk image, the SMCPU programs that run under SUBSM on the
  ITS microcode and on V117 with the ends of
  `emu/ks10-core-uop/tests/diag.rs`, and DSKDA on V117. The build has 3
  clocks, the fill 0 and 512 Ki words of memory. The 29 jobs run in
  parallel and take about 70 min at `-j8`. The target prints the result
  of each job and the rate of the ITS boot, and fails if a job fails.
  `KS10_COSIM_LONG_PASSES=1` ends each SUBSM program at "END PASS 1.".
  Without the disk image or the files of `make diag`, a job prints
  SKIPPED.
- `make formal MODULE=<name>` runs `tb/memprobe/<name>.sby` or
  `tb/ks10/<name>.sby`, for example `gen`, `regs` or `ks10_regs`. `make
  mutate MODULE=<file>` mutates `rtl/memprobe/<file>.sv` or
  `rtl/ks10/<file>.sv`, for example `memprobe_gen` or `ks10_alu`.
- `make synth` builds `fpga/memprobe` and `fpga/ks10`; `make
  synth-memprobe` and `make synth-ks10` build one of them. `make
  synth-ks10` builds each value of `KS10_SYNTH_CLOCKS` (default: the
  value of the board build) with each fill of `KS10_SYNTH_FILLS` into
  `build/fpga/ks10-c<n>-f<fill>/`. Read `timing.rpt` and `paths_ps.rpt`
  there.
- `tb_ks10 --long-words <cram>` counts the words of the long form in a
  control RAM file. `cargo run --example cram_mem -p ks10-core-uop --
  <file>` writes a listing or a RAM file in that form.
- `make synth-ks10-path` builds the timing experiment of the microcycle
  (`fpga/ks10-path/`) for each value of `PATH_CLOCKS` (default `2 1`),
  to the routed design. Read `build/fpga/ks10-path-<n>/timing.rpt`.
- Run heavy jobs (synthesis, formal proofs, the ITS build) with `nice -n 19`.
- Do not change a file that a test or a synthesis in progress reads.
- State in the commit message which rows you ran. Do not state a result that
  you did not see.

## Tests

- An expected result comes from a different implementation or from recorded
  data. It does not come from the code under test alone.
- The software processor and the logic can have the same error. Their
  agreement is not evidence that one of them is correct.
- A regression test must fail without its fix. Make sure of this before the
  commit.
- Do not change a test to make it pass, unless the test is wrong. Then give
  the source that shows the error.
- Do not add a special case for the input of a test.
- A random test that fails goes into `tests/` with its seed.
- For a new behaviour in the logic, make mutants. A test set that kills no
  mutant of the new code is not sufficient.
- A formal proof has a time limit. A timeout is not a pass and not a fail.
  Report it as a timeout.
- The reference emulators and KS10FPGA are external. Pin them by commit
  in `oracle/`. Keep the trace hook as a patch file. You can read their
  source. Do not copy it.

## Rules for the emulator (Rust)

- A guest program can never cause a panic or a crash of the emulator. A
  guest error is a guest trap or a console message.
- The modes for tests are deterministic: the `ks10-machine` and `ks10-core-soft` libraries, and
  `neoks10 run --pace fast` or `realtime`. In them, all input that
  changes with time (clock, terminal, network) goes through one layer that
  can record and replay it. This layer must exist and work.
- The mode for daily use (`--pace normal`) does not need to be
  repeatable. Tests do not use it.
- One `Machine` structure owns all state. Do not use `Rc<RefCell<_>>`.
- A 36-bit word is its own type. Do not pass guest words as a bare `u64`.
- `unsafe` is permitted in two places only: the module for `mmap` and for
  the PL registers (`plio::mmio`), and the crate of the C interface
  (`ks10-capi`).
- Do not add a dependency without the approval of the owner. Do not use an
  asynchronous runtime.
- Decoders and constants come from `spec/`. Do not write a second copy by
  hand.
- The microcode-level model has a C interface (`ks10-capi`) for the
  co-simulation and for the PL bridge. The software processor has none.
  The C interface passes guest words as `uint64_t`; the Rust side converts
  them to the word type at once.
- Device I/O reads and writes the guest memory directly with `pread` and
  `pwrite`. Do not use `O_DIRECT`.
- The disk image keeps 8 bytes for each word. The tape image keeps the
  format that the ITS tools write. A converter gives the formats of other
  emulators.

## Rules for the logic (SystemVerilog)

- The first core runs the assembled ITS microcode on the KS10 data path.
  The console is the high-level console on the PS
  (`docs/console-interface.md`). The DEC 8080 program runs only in a model
  of the 8080, in tests. The core is multi-cycle. Do not add a pipeline to
  it. The pipelined core is a second core, after the first core runs ITS.
- The first core keeps the structure of the microcode machine: the
  registers and the functions that the microword fields name. For each
  microword that the model runs, it gives the results of the model; the
  control RAM takes other versions of the microcode (`docs/pl-core.md`,
  decisions 9 and 12). Do not copy the chips.
- The co-simulation compares the first core with the microcode-level model
  at each microcycle. The core also gives a record at each completed
  instruction.
- The register map comes from `spec/regmap.*`.
- The PS maps the guest memory without the CPU cache. If you change this,
  you must show how the PS and the PL see the same data.
- A read from the PL cache must not pass a queued write to the same address.
- The front panel is a display only. It must not change the state of the
  processor.

## Conventions

- Bits of a guest word have the DEC numbers: bit 0 is the most significant
  bit, and bit 35 is the least significant bit.
- Guest addresses and guest values are octal in logs, messages and
  documents. Use the helper functions for bit fields and for octal text.
- Memory sizes use IEC units (Ki, Mi, Gi). Mass storage uses SI units.
  State if a size is in words or in bytes.
- Code, comments, messages and documents are in English.

## Board and outside effects

- Load the PL through JTAG or from Linux. Do not write the configuration
  flash unless the owner tells you to do so.
- A command that has an effect outside the board needs the permission of the
  owner in that session. Examples: a connection to a real LAN, a connection
  to the public Chaosnet, a write to a storage medium.
- Automatic tests do not use an outside network.

## Publication and privacy

- You can commit and push without the permission of the owner. Run the
  checks of "Build and verification" first. The project is an experiment
  with no releases.

Do not put these items into a file of the repository or into a commit
message: host names, user names, home directory paths, IP addresses, MAC
addresses, serial numbers.

## Third-party material

- Manuals, diagnostics, system images, and the output of vendor tools stay
  out of the repository.
- For each such file, `third-party.lock` has the URL and the SHA-256. Use a
  bitsavers.org link when one exists.
- Do not invent a URL. If you did not open the link, do not write it.

## Writing

Commit subjects have the form `type(scope): summary`, in the imperative
mood, with no period at the end. The body tells why, and which tests ran.

When a design changes, remove the text of the old design. Do not keep it as
history in the documents; the history is in git.

### Document language

Documents use simplified technical English. Apply these rules to
approximately 80% of the sentences:

- One statement in each sentence.
- A maximum of 25 words in a descriptive sentence, and 20 words in a step.
- Active voice and present tense.
- Put the condition first: "If the queue is full, the core stops."
- A maximum of 3 nouns together, and 6 sentences in a paragraph.
- No metaphors, no idioms, no Latin abbreviations.
- Numbers have units.
- Technical names stay as they are.

### Voice of the documents

`README.md`, `docs/` and the comments in code are public. They are in the
voice of the author of the project.

- Do not write "the owner", "the agent", "the session", or "approved by".
  These words belong to the work rules in this file.
- Write a decision as a design decision with its date. Give the reason,
  not the person who decided.
- Do not repeat a rule of this file in a document. If a document needs
  the rule, link to this file.
- `README.md` is for visitors. Keep it short: the goal, the state, a quick
  start, and links. Details go to `docs/`.
