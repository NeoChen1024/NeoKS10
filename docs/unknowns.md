# Unknowns

Values and causes of the machine that have no source yet. Each item has
one of these kinds:

- **Answer not found:** the machine has an answer, and no source of this
  project gives it yet. When an item gets a source, move the value to its
  place and remove the item here.
- **Approximated:** a manual gives the value, and the models use an
  estimate in instructions in its place. [`time.md`](time.md) proposes
  device times in nanoseconds.
- **Implementation-defined:** the PRM and the DEC diagnostics do not
  define it, and no source decides what the KS10 does. Its case in
  `spec/impldef.toml` takes this item as its source and has the state
  open ([`conformance.md`](conformance.md)).
- **Design open:** a question of the first core in the PL that a
  measurement must answer. Only the section "The first core in the PL"
  has these items.

## KS10 processor and devices

- **Answer not found.** The instruction times of the KS10, for the
  virtual time of the emulator ([`emulator.md`](emulator.md), "Time").
- **Approximated.** The device times in `emu/ks10-machine`, all
  estimates in instructions at 1 µs each (the default rate of `run
  --mips`): the RP06 seek and transfer time (`rh11.rs`, DELAY = 100),
  the DZ11 character time (`dz11.rs`, 9600 baud), the CH11 transmission
  time (`ch11.rs`), the TM03 command time and rewind time (`tm03.rs`,
  DELAY = 100, REWIND_TIME = 1000).
- **Answer not found.** What the TM03 does at the end of the recorded data of a tape image. A
  real drive reads blank tape. `emu/ks10-machine` stops the command with
  "operation incomplete" (OPI) and attention.
- **Answer not found.** How the TM03 packs a record in reverse order if its frame count is not
  a multiple of the frames of a word. `emu/ks10-machine` reverses the order of
  the words only. ITS does not use Read Reverse **[its]** (`nmtape.30`).
- **Answer not found.** The serial number of the TM03 and the TM03 check character. `emu/ks10-machine`
  gives 0.
- **Answer not found.** The parity bits of the UBA paging RAM as read (%UPPAR, %UPPVL), the
  serial number of the RP06, the CH11 check word, and how the IMP
  interface counts its address register in 32-bit mode. `emu/ks10-machine` gives
  0 or leaves the register as it is.
- **Answer not found.** Whether a device read (NPR) with corrected data
  sets APR flag 29. MMCA CORRECTED DATA presets the flag with no gate for
  the cycles of the processor (MP00540 MMCA rev B1, E403; DPMB rev B,
  E147), but the backplane wiring is not traced. The models set it
  **[estimate]**. [`memory-word.md`](memory-word.md), open item 1.
- **Answer not found.** What a device sees after a device read with bad
  data while `%UBDXF` is set. The adapter gives no SSYN (MP00540 UBA4 rev
  C, E88; UBA2 rev C, E55, E71); the models end the transfer with NEM, as
  for a timeout **[estimate]**. A half-word write of a device after a
  read with bad data also ends with NEM (UBA2 E67; EK-OKS10-TM-002
  5.7.6: no write) **[estimate]**.
- **Answer not found.** Whether the bus RESET (register 100 ← 200)
  clears the UBA paging RAM. The 8080 writes map entry 1 for the boot,
  then resets the bus again before the start (`dr.m80`, `DSKSEQ`;
  `cmds.m80`, `BT.GO`, `MRCMD`) **[its]**. The high-level console resets
  once, before the boot ([`console-interface.md`](console-interface.md)).
- **Implementation-defined.** Floating point instructions with unnormalized operands. The KS10
  microcode handles them in its own way **[microcode]** (`flt.5`). SIMH
  follows the KL10; KLH10 is not yet run with such operands. The
  differential run does not compare them ([`verification.md`](verification.md),
  "Differential runs"). The case `float-unnormalized` of
  [`impldef.md`](impldef.md) holds them.

## The microcode-level model

[`microcode-model.md`](microcode-model.md), "The data path", gives what
the manual and the field definitions give. The items below need the
schematics (MP00540), the bus timing of the KS10, or a word that the ITS
microcode does not have.

### Data path connections

- **Answer not found.** Backplane inputs of the microsequencer that the CRA sheets do not
  trace: NICOND inputs 0, 4 and 6 (EA1, EF1, EK1), the MUL dispatch input
  FK2, and the page fail dispatch inputs EU1, FE2, FL2, FS2. The ITS
  microcode depends on EA1, EF1 and EK1 being inactive, and does not read
  the others **[microcode]** (the ITS listing 262, read 2026-11-27): the NICOND
  block (60–77) has its words at 61, 62, 63, 65, 67, 71, 72, 73, 75 and
  77, and the assembler put other words at 60, 64, 66, 70, 74 and 76;
  every `DISP/MUL` word has `J` bit 10 set; no word uses `DISP/PAGE
  FAIL`. The model takes EA1, EF1 and EK1 as inactive.
- **Answer not found.** Which registers DP RESET and CRAM RESET clear
  **[its]** (hcore.m80, MRINT). DP RESET clears the APR flags
  **[manual]** (MP00540 DPMA E23, E87; DPMB). At a master reset
  (`console_reset`), the model sets the CRAM address to 0 and leaves the
  rest; the power-up sequence sets the state that the microcode uses.
  Elsewhere the model treats CRAM RESET as a microword of all 0 bits that
  dispatches on the diagnostic address **[manual]** (EK-OKS10-TM-002
  5.4.6). Both forms give the address 0. A master reset in the
  co-simulation of step R2 needs one of the two forms in both the model
  and the core.
- **Answer not found.** The inputs 0 of DBM bits 33–35 have no
  connection on the drawing **[manual]** (MP00540 DPM2 E187, E165, E188,
  pin 12). The model takes them as 1, as an open
  TTL input **[estimate]**. The ITS microcode masks these bits in each
  use of `DBM/APR FLAGS` (inout, `RDAPR`, `APRSZ`, `APRSO`; `WRAPR` and
  `TOCK` load only bits 24–31) **[microcode]**.
- **Answer not found.** The tick at which CSL5 E32 takes PAGE FAIL DELAY. VMA JUST LOADED is 1
  for one tick after a word that loads VMA **[manual]** (MP00540 DPMC
  E10). The model takes it
  as 0 in the word that completes the cycle, so a page fail takes place
  in that word also if the word before it loaded VMA **[estimate]**. The
  same holds for CACHE HIT, which needs VMA JUST LOADED 0 **[manual]**
  (DPM7 E41).
- **Answer not found.** The D input of CSL5 E53 (FS (1)). While `MULTI SHIFT` and FE SIGN are
  both 1, the DPE/M clock needs FS (1) **[manual]** (MP00540 CSL5 rev D,
  E52, E45). The model clocks the data path at each repeat, as the
  manual describes **[manual]** (EK-OKS10-TM-002 5.4.1, bit 79).
- **Answer not found.** Whether two of the eight SCAD codes give the same
  function. The manual names seven functions **[manual]**
  (EK-OKS10-TM-002, 5.5.4). The microcode field has eight codes
  **[microcode]** (`ks10.47`, field `SCAD`). [`discrepancies.md`](discrepancies.md),
  "SCAD: seven or eight functions", quotes both. The table on DPM3 can answer it. The model
  gives eight functions.
- **Answer not found.** MP00540 has DPE9 at rev B and rev A1, and CRA2
  at rev A1 and rev B ([`microcode-model.md`](microcode-model.md), "The
  data path"). The code cites both revisions of each: DPE9 rev A1 for the
  flags in `emu/ks10-core-uop`, rev B for PCU in `emu/ks10-core-soft`.
  Whether the cited gates differ between the revisions is not checked.
  The code cites CRA1 rev A1; the CRA1 sheet on page 172 of MP00540 is
  rev B **[manual]**, and a sheet of rev A1 was not looked for.

### Bus timing

- **Answer not found.** The time of a reference to nonexistent memory. NXM ERR sets three
  bus cycles after COM/ADR **[manual]** (EK-OKS10-TM-002 5.6.5;
  M8621-0-DPMC rev D, E4). The microcode-level model adds no time for the wait.
- **Answer not found.** The I/O cycles of the model in microcycles
  ([`microcode-model.md`](microcode-model.md), "I/O cycles"): how long a
  Unibus adapter asserts I/O BUSY before its data cycle, and after a
  write. The model uses 4 microcycles **[estimate]**. This value and the
  other timing estimates here are verification targets: the DEC
  diagnostics and a test on a real KS10 can check them. The
  co-simulation with `rtl/` cannot, because the core copies the model,
  and a comparison with `emu/ks10-core-soft` cannot
  ([`microcode-model.md`](microcode-model.md), "Time and the boot of
  ITS").
- **Answer not found.** What a Unibus adapter does on a read or a write of an address with no
  device. The model gives no I/O BUSY and no data cycle, so IOWAIT ends
  in the page fail "nonexistent I/O register" (inout, IOW5; ksdefs,
  `%PFNXI`), as `emu/ks10-core-soft` does. DSUBA test 10 writes to a
  register with no device. It expects both TIMOUT and NED in the status
  of the adapter ("TIMOUT AND NED DID NOT BOTH SET ON WRITING TO A
  NON-EXISTENT DEVICE", [`verification.md`](verification.md), "Second
  round: memory and device diagnostics").
  This gives the effect of a write. The time of the time-out and the
  effect of a read are still not known.
- **Answer not found.** The time from the command/address of a status read to its data cycle.
  The microcode-level model takes 2 microcycles, as for the console.

### Effects that no ITS word shows

- **Answer not found.** The content of the page table and the cache
  directory at power on, and its parity (DPM6, DPM7, DPM9). The model
  keeps no parity bits and marks an entry that nothing wrote. The ITS
  boot loader sweeps both tables with `WRUBR` at 1004, its fifth
  instruction **[measured]** 2026-11-27
  (`emu/ks10-core-uop/tests/its_boot.rs`).
- **Answer not found.** Three orders of effects in one microcycle of the
  model that the drawings do not decide. In each, the core of step R1
  follows the model, and no word of the microcode can show a difference
  **[microcode]** (a scan of the words that `spec/micro.py` assembles, in
  the review of step R1, 2026-11-29):
  - `load_vma` takes USER and PCU of the program flags after the flag
    load of the same word. The flip-flops of DPE9 change at the clock, so
    the hardware probably takes the old flags **[estimate]**. No word
    loads the flags and VMA together.
  - `spec` computes TRAP CYCLE after the loads of the APR enables and the
    flags in the same word. No word combines those functions.
  - In a `MULTI SHIFT` word with FE SIGN 0, the DPE/M clock is off, but
    the model still loads the copy of the 1 ms flag for `SKIP/-1 MS`,
    PAGE WRITE EN and the strobes of the page table and the cache
    directory. Its page fail path holds them. DPMC E3 is in the DPM
    group, so one of the two paths is probably wrong **[estimate]**.
- **Answer not found.** Two results of the model in words where DP
  depends on D and the DBus takes DP. The ITS microcode has no such word;
  random microwords reach both, and the core of step R1b follows the
  model ([`pl-core.md`](pl-core.md), "Step R1b"):
  - DBM inputs 1 (DP 35) and 2 (DP 09–17) take a bit of DP if it is the
    same for D = 0 and for D of all ones (`Machine::dp_bit`,
    `Machine::dbm_exp`, `Alu::early`). For a sum or a difference, a bit
    can be the same for these two values of D and differ for the D of
    the word. On the KS10 these words close a loop through DP, DBM, the
    DBus and D; its result is not known **[estimate]**.
  - With `RAMADR` 7, DBM 3 and SPEC 1 to 5, and DBUS 2 (the RAM file),
    `Machine::ram_address` marks the byte loop of DBM, and
    `Machine::step_word` then checks it with the RAM file word as D. On
    the KS10 the loop goes through the RAM file address and the RAM file,
    not through DBM into D **[estimate]**.

## CSL board

The model of the board in `emu/ks10-csl` needs these answers. Until
then, the model takes each value as a parameter, or stops.

- **Answer not found.** The level of the bits 4 to 7 of the ports 302 and
  303, and of port 100 bit 5. No element of the CSL drawings drives the
  first, and the multiplexer input of the second has no connection
  **[manual]** (MP00540 CSLA rev C, E157, E112). The model reads the bits 4 to 7 as 1,
  and the input of port 100 bit 5 as high.
- **Answer not found.** If CSL5 ENABLE (0) H runs while the KS10 clock is
  stopped. If it does, INT 10, RUN, EXECUTE and CONTINUE reach the KS10
  through E170 and E163 at once **[manual]** (MP00540 CSL4 rev C, CSL5
  rev D). The model holds INT 10 until the clock runs.
- **Answer not found.** The groups of control RAM bits that each
  diagnostic write function selects on the drawings (CRA4, CRM3). The
  model takes them from the 8080 program and `.RAMFILE`
  (`ks10_core_uop::cram::write_segment`). The CRAM load of the boot gives
  the control RAM of `spec/micro.py` with them.
- **Answer not found.** The items of [`csl-registers.md`](csl-registers.md) that
  the drawings do not settle ("7. Unclear items (U1 to U10)").
- **Answer not found.** Why the disk program loses ESC that arrives in
  word 32 during the load of ITS, without an echo
  ([`csl-model.md`](csl-model.md), "Results"). In `dskdmp`, only
  `LOADG1` clears word 32 without `TYI` **[its]**.
- **Answer not found.** The baud rate of the CTY line of a board, and
  thus the time of the 8080 for one character. DIP switches set it
  **[manual]** (MP00540 CSL2 rev E, E10 and the 34702 E4; CSL9 rev D,
  E11), and the 8080 cannot read it. The 8080 program sets the mode of
  its UART from switches but gives no baud rate (`hcore.m80`, `PWRUP`).
  For each output character it waits for the transmitter before it
  clears word 33 (`CTYPCHR`) **[its]**. Two values take its place:
  - `OUTPUT_DELAY` in `emu/ks10-machine/src/console.rs`: 1000
    instructions **[estimate]** (basis: 9600 baud at 1 µs for each
    instruction).
  - The time of one character in the model of the board, a parameter
    (`char_states` in `emu/ks10-csl/src/board.rs`). The place of a bell
    in the CTY output of ITS changes with it
    ([`csl-model.md`](csl-model.md), "Results").

## The first core in the PL

[`pl-core.md`](pl-core.md) depends on these values:

- **Design open.** Whether the whole core meets timing with a
  microcycle of 2 clocks of 100 MHz. The path alone has a slack of
  0.18 ns at 2 clocks **[measured]** (2026-11-29, step R1a, the routed
  path in Vivado); the core uses 3 clocks until step R4
  ([`pl-core.md`](pl-core.md), decision 13, and "Timing experiment" in
  "Microcycle"). Since step R1c, the long form of decision 26 keeps the
  copy of the 2901 function with D = 0 out of the paths of the D input.
  The system of step R1c meets timing with 3 clocks and misses 2 clocks
  by 2.02 to 2.31 ns **[measured]**; its board build uses 3 clocks
  ([`pl-core.md`](pl-core.md), decisions 25 and 26, "Step R1c").
- **Design open.** The read of the control RAM in the clock of a write of
  the PS to the same word: Verilator does not model it. The design does
  not use the value ([`pl-core.md`](pl-core.md), decision 22); the run
  on the board covers it.
- **Design open.** The share of the microcycles of the long form in the
  ITS boot ([`pl-core.md`](pl-core.md), decision 26). Each takes
  CYCLE_CLOCKS more clocks. In the single-instruction cases of the
  co-simulation, the share is 0.32 % **[measured]** 2026-11-30; the boot
  is not measured.
- **Answer not found.** The miss rate of the PL cache for the workloads
  other than the ITS boot (Part A of
  [`mem-path-experiment.md`](mem-path-experiment.md); the boot is A1).
  The pipelined core needs it more than the first core.
- **Answer not found.** The speed of the co-simulation in Verilator, for
  the ITS boot of 904 million microcycles.
- **Design open.** How the PS reads and loads the copies of the
  processor state in the hardware of the core (APR, PI, the AC blocks,
  the microcode address) for a checkpoint: registers, or the microcode
  through the console ([`pl-core.md`](pl-core.md), "Registers").
- **Answer not found.** Why the PS stops if a design writes with 64-bit
  beats on an HP port after 32-bit writes and a change of `32BitEn` from
  1 to 0 ([`mem-path-experiment.md`](mem-path-experiment.md), "M2c:
  32-bit beats (B7)"). Thus a design uses one data width on a port from
  a reset of the PS.
