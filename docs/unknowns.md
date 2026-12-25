# Unknowns

Values and causes of the machine that have no source yet. Each item has
one of these kinds:

- **Answer not found:** the machine has an answer, and no source of this
  project gives it yet. When an item gets a source, move the value to its
  place and remove the item here.
- **Approximated:** a manual gives the value, and the models use an
  estimate in its place.
- **Implementation-defined:** the PRM and the DEC diagnostics do not
  define it, and no source decides what the KS10 does. Its case in
  `spec/impldef.toml` takes this item as its source and has the state
  open ([`conformance.md`](conformance.md)).

## KS10 processor and devices

- **Answer not found.** The instruction times of the KS10, for the
  virtual time of the emulator ([`emulator.md`](emulator.md), "Time").
- **Approximated.** The device times in `emu/ks10-machine`, in ns of
  device time: the estimates of the time base in instructions at 1000 ns
  each ([`time.md`](time.md), "Units of the constants"). The RP06 seek
  and transfer time (`rh11.rs`, DELAY = 100 µs), the DZ11 character
  time (`dz11.rs`, 9600 baud), the CTY output and input times
  (`console.rs`), the CH11 transmission time (`ch11.rs`), the TM03
  command time and rewind time (`tm03.rs`, DELAY = 100 µs, REWIND_TIME
  = 1 ms).
- **Answer not found.** What the TM03 does at the end of the recorded data of a tape image. A
  real drive reads blank tape. `emu/ks10-machine` stops the command with
  "operation incomplete" (OPI) and attention.
- **Answer not found.** How the TM03 packs a record in reverse order if its frame count is not
  a multiple of the frames of a word. `emu/ks10-machine` reverses the order of
  the words only. ITS does not use Read Reverse **[its]** (`nmtape.30`).
- **Answer not found.** The serial number of the TM03 and the TM03 check character. `emu/ks10-machine`
  gives 0.
- **Answer not found.** The parity bits of the UBA paging RAM as read (%UPPAR, %UPPVL), and the
  serial number of the RP06. `emu/ks10-machine` gives 0.
- **Answer not found.** The time of a transfer of the IMP interface (`imp.rs`, `IMP_TIME`), and its
  address register after an output without an IMP. The first is an **[estimate]**, and the
  register stays as it is.
- **Answer not found.** The polynomial of the CRC in the check word of the CH11.
  `emu/ks10-machine` gives the Internet checksum, which CHUDP has in its place.
  ITS does not compare the word, except in a build for KLH10, which expects
  this checksum **[its]** (`chaos.292`, `CHSRCZ`).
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
- **Answer not found.** The value of TDN (transmit done) of the CH11 at
  power on and after a bus reset. `ks10_machine::Ch11::new` and
  `Ch11::reset` set it to 1, and no source of this project gives that
  value. With TDN 1, a CSR write that sets TEN requests a transmit
  interrupt at once. `ch11.defs1` gives that TDN sets when the
  transmitter is done (%CATDN), that TCL makes the transmitter ready
  (%CATCL), and that the first word written to the buffer clears TDN
  (CH%WBF). It gives no value of TDN after the I/O reset of the CSR
  (%CARST) or a bus reset **[its]**. The CH11 device program of
  `cases::device_programs` writes TCL with TEN, so it does not depend on
  the value at reset.
- **Implementation-defined.** Floating point instructions with unnormalized operands. The KS10
  microcode handles them in its own way **[microcode]** (`flt.5`). SIMH
  follows the KL10; KLH10 is not yet run with such operands. The
  differential run does not compare them ([`verification.md`](verification.md),
  "Differential runs").
  - `ks10-core-soft` and the pipelined core use the rule for normalized
    operands (design decision 2026-12-25): the sum or the product, then the
    normalization and the rounding. The case `float-unnormalized` of
    [`impldef.md`](impldef.md) records it.
  - **[measured]** 2026-12-25: MacLisp and the numeric programs of `make
    perf` use such operands in FAD, FADR, DFAD and FSC (8350 of 418369
    operations), for example FAD of a word and 0 to normalize it. They do
    not use them in FMP, FDV, DFMP and DFDV. In each of the 8350 operations,
    the result is that of the microcode on `ks10-core-uop`.
  - With random unnormalized operands, the two agree in FDV, FDVR, FSC, FIX
    and FIXR. They differ in up to 8 % of the cases of FAD, FADR, FSB and
    FSBR, in up to 18 % of FMP and FMPR, in 34 % to 80 % of DFAD and DFSB, in
    98 % or more of DFMP, and in 20 % of DFDV with two such operands. Two
    operands with the sign 1 and the fraction 0 differ in each FMP.
- **Answer not found.** Why the SUBSM programs on the ITS microcode make
  no progress below 112 Ki words on the model **[measured]** 2026-12-02
  (`tests/diag.rs` in a changed copy, with the memory size of
  `Machine::set_memory_words`, runs of 3 million to 15 million
  instructions). DSKAI prints
  "SWITCHES =" and then loops at 20000 and 20001 (DIAMON, the empty
  monitor start of SUBSM.SEQ) at 64 Ki, 80 Ki and 96 Ki words, with no
  line "MEMORY MAP". At 112 Ki, 128 Ki and 512 Ki words, it prints the
  memory map and runs its test code. DSKBA does the same at 64 Ki words.
  The other programs were not run at each size; that they behave the
  same is an **[estimate]** (basis: they have the same start in SUBSM).
  The page at 400000 that SUBSM uses on the ITS microcode
  ([`verification.md`](verification.md), "Which programs apply") is not
  the cause: a run at 128 Ki words without that page runs. The board of
  steps R2c to R2f has 64 Ki words, so it runs only DSKAA to DSKAH on
  the ITS microcode ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 56).

## The microcode-level model

[`data-path.md`](data-path.md) gives what the manual and the field
definitions give. The items below need the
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
  FAIL`. The model takes EA1, EF1 and EK1 as inactive. Since step R2c,
  the model and the core take EU1, FE2, FL2 and FS2 as 0
  ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 33).
- **Answer not found.** Which registers DP RESET and CRAM RESET clear
  **[its]** (hcore.m80, MRINT). DP RESET clears the APR flags
  **[manual]** (MP00540 DPMA E23, E87; DPMB). At a master reset
  (`console_reset`), the model and the core set the CRAM address to 0
  and clear the list of decision 37 of [`pl-core.md`](../archive/ucode-core/docs/pl-core.md) with
  one control. The power-up sequence sets the rest of the state that
  the microcode uses. For `ks10-csl`, the model treats CRAM RESET as a
  microword of all 0 bits that dispatches on the diagnostic address
  **[manual]** (EK-OKS10-TM-002 5.4.6). Both forms give the address 0.
  Since step R2a, DIAG ADR reads 0 outside the cleared word.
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
  in that word also if the word before it loaded VMA **[estimate]**.
  The model and the core keep this definition
  ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 33).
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
  at rev A1 and rev B ([`data-path.md`](data-path.md), "Drawings and
  revisions"). The code cites both revisions of each: DPE9 rev A1 for the
  flags in `emu/ks10-core-uop`, rev B for PCU in `emu/ks10-core-soft`.
  Whether the cited gates differ between the revisions is not checked.
  The code cites CRA1 rev A1; the CRA1 sheet on page 172 of MP00540 is
  rev B **[manual]**, and a sheet of rev A1 was not looked for.

### Bus timing

- **Answer not found.** The time of a reference to nonexistent memory. NXM ERR sets three
  bus cycles after COM/ADR **[manual]** (EK-OKS10-TM-002 5.6.5;
  M8621-0-DPMC rev D, E4). The microcode-level model adds no time for the
  wait, and the core in the PL does the same since step R2c
  ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), "Memory").
- **Answer not found.** What a Unibus adapter does on a read or a write of an address with no
  device. The model gives no answer, so I/O LATCH stays 0 and IOWAIT
  ends in the page fail "nonexistent I/O register" (inout, IOW5; ksdefs,
  `%PFNXI`), as `emu/ks10-core-soft` does. DSUBA test 10 writes to a
  register with no device. It expects both TIMOUT and NED in the status
  of the adapter ("TIMOUT AND NED DID NOT BOTH SET ON WRITING TO A
  NON-EXISTENT DEVICE", [`verification.md`](verification.md), "Second
  round: memory and device diagnostics").
  This gives the effect of a write. The time of the time-out and the
  effect of a read are still not known.

### Effects that no ITS word shows

- **Answer not found.** The content of the page table and the cache
  directory at power on, and its parity (DPM6, DPM7, DPM9). The ITS
  boot loader sweeps both tables with `WRUBR` at 1004, its fifth
  instruction **[measured]** 2026-11-27
  (`emu/ks10-core-uop/tests/its_boot.rs`). Since step R2a, the model has
  no cache directory ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 29). Since
  step R2c, each entry of the page table is invalid at power on, with no
  parity (decision 33).
- **Answer not found.** Three orders of effects in one microcycle that
  the drawings do not decide. No word of ITS 262, V117, V123 or V130 can
  show a difference **[measured]** 2026-11-30 (a static scan;
  [`pl-core.md`](../archive/ucode-core/docs/pl-core.md), decision 32). The model and the core take
  the values before the clock in each of them (decision 32):
  - A VMA load in a word that also loads the program flags. VMA takes
    USER and PCU before the flag load. The flip-flops of DPE9 change at
    the clock, so the hardware probably takes the old flags
    **[estimate]**. No word loads the flags and VMA together.
  - TRAP CYCLE in a `SPEC/NICOND` word that also loads the APR enables
    or the flags. TRAP CYCLE takes the NICOND value of the dispatch of
    the word. No word combines those functions.
  - The copy of the 1 ms flag for `SKIP/-1 MS`, PAGE WRITE EN and the
    write of the page table in a `MULTI SHIFT` word with FE SIGN 0. The
    DPE/M clock is off, and the model and the core hold them, as in a
    page fail. DPMC E3 is in the DPM group, so this is probably the
    behaviour of the hardware **[estimate]**.
- **Answer not found.** The result of a word where DP depends on D and
  the DBus takes DP. On the KS10 such a word closes a loop through DP,
  DBM, the DBus and D; its result is not known. With `RAMADR` 7 and a
  DBM input of DP, the loop goes through the RAM file address and the
  RAM file. No supported microcode has such a word, except the bits
  outside the byte in the words of the macro `[]_FE` (`ks10.47`:1637;
  ITS 0121 and 3320), which the next word masks **[measured]**
  2026-11-30 (a static scan of ITS 262, V117, V123 and V130). The model
  and the core take Y with D = 0 for DP before the clock in each word,
  and `RAMADR` 7 takes the number field ([`pl-core.md`](../archive/ucode-core/docs/pl-core.md),
  decisions 30 and 31). The PS check warns on such a word, but not for
  the bits outside an inserted byte (decision 40).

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

## Board

- **Answer not found.** Why the PS stopped one time on 2026-12-25, in the first minute after a JTAG
  load of the bitstream of c248a5b. The load gave DONE. Over JTAG, the debug port gave
  "AHB AP transaction error", and no reset through JTAG was possible. Only a power cycle
  helped. After it, two loads of the same file worked, and all tests of the board passed.
  A read of the PL registers that gets no answer has the same effect (the board
  repository, `docs/pl-interface.md`). A load does not isolate the ports between the PS and
  the PL. Neither one is shown to be the cause.
