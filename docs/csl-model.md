# The model of the CSL board

State (2026-11-30): the model runs the DEC console program, version 5.2,
with `ks10-core-uop` as the KS10. It boots ITS from the disk to `IN
OPERATION`, with typed input. The recorded effects and the comparison
test do not exist yet ([`console-interface.md`](console-interface.md),
"Comparison").

This document is the design of `emu/ks10-csl`: a model of the M8616 (CSL)
board of the KS10 that runs the DEC 8080 console program. The model is
for tests only. The system in daily use has the high-level console, and
[`console-interface.md`](console-interface.md) gives its effects against
the 8080 program. [`csl-registers.md`](csl-registers.md) gives the
registers and the wiring of the board. This document gives what the
model does with them.

## The program

The model runs version 5.2 of the program from its ROM images
(decision 1).

- Version 5.2: `KS10_CSL_V5.2.zip` has the four 2 KiB images of the board.
  The tape `ks10_8080_microcode` has the listing `KNS10.PNT`, the sources
  in one file (`KS.MAS`; `SEP.TEC` splits it into the files of version
  4.2), the build file `M80.CTL` and the notes `V5-2.NOT` (both files in
  `third-party.lock`; `make csl` extracts them).
- Version 4.2: the sources are in the syntax of the DEC cross assembler
  (`CROSS.EXE` on the tape, a TOPS-10 program). An assembler of this
  project has an exact check: the sources of version 5.2 must give the
  four images.
- The rows of [`console-interface.md`](console-interface.md) cite version
  4.2. That document says how a row is checked against version 5.2.

### The ports of the program

**[manual]** `KNS10.PNT` (version 5.2), all `IN` and `OUT` instructions,
read with a script on 2026-11-28: the program uses these ports (octal,
names of `CONDEF.M80`). [`csl-registers.md`](csl-registers.md) gives the
source of each one from the CSL drawings of MP00540. **[manual]**
EK-OKS10-TM-002 Table 5-9 gives the control flip-flops of each register
write, and Table 5-10 the flip-flops of each bus operation.

| Ports | IN | OUT |
|---|---|---|
| 0 to 3 | bus data `D2835` to `D0411` | |
| 100 to 103 | `SMPAR`, `REFERR`, `R.BUSY`, `D0003` | `RESET`, `LIGHTS`/`DTR`, bus data `W2835` to `W0003` and addresses `A2835` to `A0003` |
| 104 to 116 | | bus data and addresses, `DTARB`, `BUSARB`, `INT2KS` |
| 200 to 203 | UARTs: `CTYDAT`, `CTYCTL`, `REMDAT`, `REMCTL` | the same |
| 204 to 212 | | `CRMCTL`, `DIAG`, `CLKCTL`, `BUSCTL`, `CPUCTL` |
| 300 to 303 | `RUNFP`/`TTYSW`, `SMSTS`/`BOOTSW`, `CARRIER`, 303 | |

## The model

### The 8080

The 8080 of the model is the crate `x80-core` (decision 2). The crate
cites Intel 98-153B, but it is not a source of this project: statements
about the 8080 and the 8251 cite 98-153B (`third-party.lock`).

- **[manual]** EK-OKS10-TM-002 5.8.1 (p. 5-70 to 5-75): the board has an
  8080A with an 8224 clock generator and an 8228 bus driver, two 8251
  USARTs, 1 KiB of RAM (two 2114) and 8 KiB of ROM (four 2716). The
  crystal is 14.746 MHz, and the 8080A clock is that frequency divided by
  9: 1.638 MHz, so a state is 610 ns. Table 5-8 gives the ROM chips at 0,
  4000, 10000 and 14000 (octal), the RAM at 20000 to 21777, and the
  decode of the register reads and writes.
- Time counts in 8080 states. The model takes the crystal as 14.7456 MHz
  **[estimate]**. Basis: 14.746 MHz is this value rounded to 3 decimal
  places, and [`csl-registers.md`](csl-registers.md), "3.4 Clocks of the
  8080 and the 8251s", uses it for the USART clock.
- The model has the ROM, the RAM and the two USARTs at ports 200 to 203.
  The ROM and the RAM repeat in the address space of the 8080
  ([`csl-registers.md`](csl-registers.md), "5. 8080 memory decode (CSL2
  rev E)"). The program does not use those addresses, and the model
  stops at them.
- At an interrupt, the model gives `RST 7`
  ([`csl-registers.md`](csl-registers.md), "3.2 Interrupt
  acknowledge"). INT is RxRDY of either USART (same document, "3.1 INT
  and related 8080 pins (CSL2 E24)"). The 8080 samples INT before each
  instruction.

### The USARTs

- The USARTs stay in reset until the power-up reset ends
  ([`csl-registers.md`](csl-registers.md), "1.2 Write 100 (A0 = 0) and
  the power-up reset").
- The USART model has the asynchronous mode, the transmitter, the
  receiver and the status **[manual]** (98-153B, p. 5-136 to 5-142). A
  received character sets RxRDY, and the read of the data clears it. If
  RxRDY is still set, the new character replaces the old one and sets
  the overrun flag. The line has no parity or framing errors.
- A character in the transmit buffer starts when the character before
  ends **[manual]** (98-153B, p. 5-139). At the end of a run, the model
  moves both USARTs to the time of the board. So the CTY output is
  current also if the program does not read the status.
- A character typed on the CTY arrives one character time after the line
  is free (`Csl::type_cty`). The 8080 program deposits each character in
  word 32. It does not wait for the KS10 to take the one before
  (`hcore.m80`, `TENCHR`) **[its]**. So a burst of input faster than the
  KS10 takes it loses characters, as on the board.
- The switches of port 300 (E173), the carrier inputs and the time of one
  character are parameters of the model
  ([`unknowns.md`](unknowns.md), "CSL board").

### The KS10 side

The KS10 side (`emu/ks10-csl/src/ks10.rs`) has the bits of each register
from the drawings ([`csl-registers.md`](csl-registers.md)): MP00540 CSL3
rev D, CSL4 rev C, CSL5 rev D, CSL6 rev C, CSL7 and CSL8 rev B, CSLA
rev C.

- While CSL5 RESET holds, the model keeps the registers 204, 205 and 210
  and RUN, EXECUTE and CONTINUE clear, and a write to them is lost
  ([`csl-registers.md`](csl-registers.md), sections 1.6, 1.7, 1.9 and
  1.10). At power-up, `MRINT` writes 204 in the reset.
- A read gives the complement of the signal, and the program complements
  each read with `CMA` ([`csl-registers.md`](csl-registers.md), "2.2
  Read multiplexers (CSLA rev C): polarity and select" and "6. Check of
  the read polarity against the 8080 program").
- The program writes the KS10 word into the 4x4 memories (ports 102 to
  115). An odd port writes the word of the command/address cycle, and an
  even port the word of the data cycle
  ([`csl-registers.md`](csl-registers.md), "1.4 Writes 102-115: the
  74LS170 4x4 memories and the 8646 bus transceivers").
- The data word of ports 102 to 112 is the console instruction register
  **[manual]** (MP00540 CSL4 rev C, E90, E106). Register 114 bit 1 gives
  I/O DATA CYCLE.
- The model reaches the KS10 through the trait `Ks10`, at the level of
  the bus functions **[manual]** (EK-OKS10-TM-002 Table 5-10). `Detached`
  is a board without a KS10. The microcode-level model implements the
  trait: its memory, its Unibus adapters and devices, its device time,
  and its inputs RUN, EXECUTE, CONTINUE, TRAP EN, CACHE EN and 1 MSEC EN.
- A bus function completes at the write to register 210. The model has
  the memory read and write, the I/O register read and write, and the
  examine bus. The other functions, SINGLE CLK alone and the maintenance
  clock stop the run. If the KS10 clock runs, the function completes
  between two processor cycles. This is a choice of the model.
- Register 206 bit 0 is CLK RUN ([`csl-registers.md`](csl-registers.md),
  "1.8 Write 206 (CSL5), CLK = `CSL3 CSL REG WRT 206 H`"). While it is
  set, the KS10 runs with the 8080: after each 8080 instruction, the
  processor runs for the same time. An 8080 state is 9 / 14.7456 MHz
  ("The 8080"). A T clock is 150 ns, and a processor cycle is 2 + T T
  clocks **[manual]** (EK-OKS10-TM-002 5.2.1). So a state is 9375/2304
  T clocks. The two clocks have separate crystals
  ([`csl-registers.md`](csl-registers.md), "4. KS10 clock (CSL1, CSL5,
  CSLA)"). The model runs both at the nominal rate.
- At the start of the clock, a clear microinstruction register runs one
  cycle with the zero word. Its dispatch selects the diagnostic address,
  so the microcode starts there **[manual]** (EK-OKS10-TM-002 5.4.6;
  `SM1` loads 0).
- The CRAM load goes through the CRA **[manual]** (EK-OKS10-TM-002
  5.3.8). The write 210/144 latches bits 24 to 35 of the COM/ADR word
  (CRA R CLK). Register 204 gives CRA/M RESET, DP RESET, CRAM ADR LOAD
  and CRAM WRITE, and register 205 the diagnostic function
  ([`csl-registers.md`](csl-registers.md), sections 1.6 and 1.7). The
  model sends the edges of 204 to the KS10.
- INT 10 (register 116 bit 0) sets CSL4 E171. The request reaches the
  KS10 through E170 and E163, which clock on CSL5 ENABLE (0) H
  ([`csl-registers.md`](csl-registers.md), "1.5 Write 116, E171 half 1
  (CSL4), CLK = `CSL3 CSL REG WRT 116 H`"). The model holds the request
  while the KS10 clock is stopped ([`unknowns.md`](unknowns.md), "CSL
  board"). When the clock runs, it gives the request to the KS10: it
  presets APR flag 31.
- The doorbell of the KS10 (APR flag 25, DPMB CSL INTERRUPT) presets
  CSL4 10 INT (E161). The program reads it on port 301 bit 7
  ([`csl-registers.md`](csl-registers.md), sections 1.7 and 2.5).
- Each write to a port of the KS10 goes into a log. A port, an address or
  a function without a model stops the run with its reason. The model
  does not return a guessed value.

### Device time with the KS10 clock stopped

At power-up the 8080 starts the disk transfers of the boot and waits for
them (`DSKSEQ`, `WAIT`), and the KS10 clock is stopped. The time base of
`ks10-core-uop` advances with the microcycles ([`time.md`](time.md)).
So the devices need time from the board while the clock is stopped
(decision 3).

- Before each access to a KS10 port, the board runs the devices to the
  8080 time of the stopped clock (`Ks10::idle_to`).
- While the clock runs, the microcycles give the time, as without the
  board.
- One millisecond is 1638.4 states of the 8080 clock **[manual]**
  (EK-OKS10-TM-002 5.8.1), and 1 000 000 ns of device time: the events
  of `ucycle_ns` that fit in it (`Machine::idle`).
- The typist counts the quiet time of the KS10 (`Ks10::time`) in
  instructions, the unit of `QUIET`. While the clock is stopped, each
  1000 ns of device time counts as one instruction, the unit of the
  device delays of `ks10-core-soft` ([`time.md`](time.md), "The
  software processor"). This count does not depend on `ucycle_ns`.

### The typist

The tests type with a typist (`emu/ks10-csl/src/typist.rs`), with the
rules of the high-level console (`Script`).

- An answer starts after its prompt, when the CTY output has been quiet
  for `QUIET`, a time of the KS10.
- In an answer, a character goes when the line is free and the KS10 has
  cleared word 32. The line gives the speed.
- These waits are a choice of the tests. The board has no flow control.

## Results

Each entry except the last gives the current result of a test of `make
csl`, with its file. If the file has more than one test, the entry names
the tests. The last entry is an earlier observation that no current test
checks.

- **[measured]** 2026-11-28, `emu/ks10-csl/tests/rom.rs`: the 7016 bytes
  of the listing are the bytes of the images at these addresses (octal):
  E81 at 0, E73 at 4000, E58 at 10000, E18 at 14000. The RAM starts at
  20000 (`KNS10.PNT`, `PWRUP`: `LXI SP,RAMST+^O2000`).
- **[measured]** 2026-11-28, `emu/ks10-csl/tests/power_up.rs`, tests
  `the_rom_prints_its_banner` and `a_bad_rom_byte_prints_a_checksum_error`:
  from power-up, the program prints `KS10 CSL.V5.2` on the CTY and makes
  the 22 writes that the listing gives, from `PWRUP` to `EMCONT`. The ROM
  checksum of `PWRUP` passes. With one changed byte in chip E73, the
  program prints `?CHK2` first. Without a KS10, the run stops at the
  memory read of `EMCONT`: with the switches 0110 and a character time
  of 0, after 450916 states.
- **[measured]** 2026-11-28, `emu/ks10-csl/tests/states.rs`: for each of
  the 244 opcodes of the 8080, `x80-core` takes the number of states of
  98-153B p. 4-15, with the condition true and false. The other 12
  opcodes stop it.
- **[measured]** 2026-11-28, `emu/ks10-csl/tests/ks10.rs`, test
  `without_a_disk_the_boot_fails_at_the_drive_check`, with
  `ks10-core-uop` and no disk:
  - `EM1` reads memory location 0, and `EBCMD` examines the bus.
    `SYSUP` waits, prints `BT AUTO`, and `BTAUT` starts the boot,
    35396146 states (21.6 s) after power-up.
  - `DSKSEQ` writes the UBA page map and the unit number, and `TWAIT 400`
    finds DPR clear in RPDS. The program prints `?BT 001062`
    (`A.BTERR`, with the address 017062 of the failed command) and the
    prompt.
  - Then the null job reads the REMOTE DIAG switches as PROTECT. It
    hangs up the KLINIK line, writes `CARRLOSS` into word 34 and sets
    INT 10 (`HANGUP`, `WRD34`).
- **[measured]** 2026-11-28, `emu/ks10-csl/tests/ks10.rs`, test
  `the_boot_loads_the_control_ram_and_starts_the_disk_program`, `make
  csl KS10_ITS_DISK=<rp0.dsk>` with the disk of the ITS build:
  - The program reads block 1 of cylinder 0, finds `HOM` at 1000, reads
    the page of pointers from word 1103 and the first page of the
    microcode from word 1002.
  - With an empty control RAM in `ks10-core-uop`, `MEM2CRAM` loads all
    2048 words. The result equals the control RAM that `spec/micro.py`
    assembles.
  - `LBINT` reads the pointer to the monitor pre-boot (word 1004). `SM1`
    deposits all ones in location 0 and loads the CRAM address 0.
    `CSCMD` starts the KS10 clock 45026145 states (27.5 s) after
    power-up.
  - The microcode reaches the halt loop, `PASSSRC` deposits 36, 37 and
    40, and `STINT` starts the pre-boot at 1000. The disk program prints
    its prompt `DSKDMP` through the 8080 program after 49000253 states
    (29.9 s).
  - The text after `BT AUTO` is the text of the high-level console on
    the same disk. The boot writes to the disk, so the test boots from a
    copy.
- **[measured]** 2026-11-28, `emu/ks10-csl/tests/ks10.rs`, test
  `the_8080_program_passes_the_cty_input_to_its`, `make csl
  KS10_ITS_DISK=<rp0.dsk>`, with a character time of 1707 states (9600
  baud, a choice of the test):
  - The typist types `its` at the prompt. It types ESC G after the CRLF
    that the disk program prints when it reads commands again after the
    load (`dskdmp`, `READ`) **[its]**.
  - The 8080 program passes the input to the disk program. ITS prints
    `IN OPERATION` after 101910387 states (62.2 s) and 12000354
    instructions, with the time base in instructions. With the time base
    of [`time.md`](time.md) at 40 ns for each microcycle, it prints
    `IN OPERATION` after 118762261 states (72.5 s) and 16492419
    instructions **[measured]** 2026-12-01.
  - The text equals the text of the high-level console, except for the
    place of the bell before `IN OPERATION`. ITS sends ^G without a
    cursor motion (`ts3tty`, `TYOBEL`) **[its]**. The place changes with
    the character time: with 1707 and 3000 states the space comes first,
    and with 17067 states the bell comes first.
- **[measured]** 2026-11-28, runs of the test
  `the_8080_program_passes_the_cty_input_to_its` with other typing rules,
  during the work on the test. The current test types with the waits of
  the typist and does not check this result.
  - If the characters arrive without these waits, characters are lost.
    One character for each 1707 states gave the echo `is` for `its`.
  - ESC that arrived during the load of ITS, 10000 units of KS10 time
    after the echo of CR, was lost without an echo. On the high-level
    console, ESC in word 32 before the load starts is read after the
    load.
  - The cause of the loss is not known ([`unknowns.md`](unknowns.md),
    "CSL board").

## Design decisions

1. 2026-11-28: the model runs version 5.2 of the program first, from its
   ROM images. Version 4.2 of the ITS tree follows, when an assembler
   for its sources exists ("The program"). Reason: the ROM images run
   without an assembler, and the listing gives each byte of them. The
   sources of version 4.2 need the DEC cross assembler, a TOPS-10
   program.
2. 2026-11-28: the 8080 of the model is the crate `x80-core` ("The
   8080"). Reason: it has no dependencies and no `unsafe` code. It gives
   the number of states of each instruction. On an interrupt it reads
   the instruction from the bus, so a model of the board can give an
   `RST`. An opcode without documentation stops it with an error, not
   with a panic.
3. 2026-11-28: while the KS10 clock is stopped, the board gives the
   devices of the KS10 their time ("Device time with the KS10 clock
   stopped"). Reason: a transfer that never completed would send the
   program to its timeout path, and its error would look like a result.
   The rule adds no new estimate.

## Open items

- An assembler for the sources of version 4.2 (decision 1).
- The recorded effects of the 8080 program and the comparison test
  ([`console-interface.md`](console-interface.md), "Comparison").
- The model has no STACK RESET and no diagnostic read.
- The values of the board that have no source are in
  [`unknowns.md`](unknowns.md), "CSL board".
