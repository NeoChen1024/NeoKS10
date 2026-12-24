# DEC diagnostics and the C interface of the archived core

These two sections are from `docs/verification.md` and
`docs/microcode-model.md` at the time of the archive. The paths are those
of the tree in which the core was built ([`README.md`](../README.md)).

## DEC diagnostics on the core in the PL

`make cosim-diag` runs the programs that run alone, DSKAA to DSKAH, and
DSKEC under SUBSM, on the Verilator model of the core of
[`pl-core.md`](pl-core.md). The model
runs beside it, and the two are compared at each microcycle
([`pl-core.md`](pl-core.md), "Verification"). The build has 3 clocks for
each microcycle and the fill 0, as `tests/diag.rs` has. The programs run
on the ITS microcode of the build. They run again on the DEC microcodes
V117, V123 and V130 of "DEC diagnostics on the DEC microcode" (the
variable `KS10_DIAG_COSIM_UCODES`). The testbench loads each through the
port of the PS into a build with an empty control RAM, and the model
gets the same words (`tb_ks10 --load-cram`).

**[measured]** 2026-12-02, the core of step R2d (PASCNT is octal):

| Microcode | DSKAA to DSKAG | Microcycles compared | DSKAH | Microcycles compared |
|---|---|---|---|---|
| ITS | Pass (PASCNT 100) | 3 428 249 | Pass (PASCNT 10), 952 WRU cycles | 1 471 411 |
| V117 | Pass (PASCNT 100) | 3 425 626 | Pass (PASCNT 10), 952 WRU cycles | 1 470 110 |
| V123 | Pass (PASCNT 100) | 3 425 626 | Pass (PASCNT 10), 952 WRU cycles | 1 470 110 |
| V130 | Pass (PASCNT 100) | 3 425 626 | Pass (PASCNT 10), 952 WRU cycles | 1 470 110 |

No microcycle differs. DSKAH has WRU cycles, and the testbench answers
each I/O stop of the core with the answer of the model. These programs
write no page table entry, so they do not test paging.
[`pl-core-results.md`](pl-core-results.md), "Step R2c" and "Step R2d",
gives the count of each program.

DSKEC, the paging diagnostic of the DEC microcode, runs on V117, V123
and V130 only (the variable `KS10_DIAG_COSIM_SUBSM`). It runs under
SUBSM with the switches of "DEC diagnostics on the DEC microcode", and
its pass criterion is "END PASS 1." on the CTY with no "ERROR". The
script of the CTY of the model answers the questions of SUBSM, and the
testbench serves the device stops of the core with the model
([`pl-core.md`](pl-core.md), decision 54).

**[measured]** 2026-12-02, the core of step R2e2, `make cosim-diag`:

| Microcode | Result | Instructions | Microcycles compared | Page writes (with VMA SWEEP) | Page fail words | Device stops: doorbell, deadline, CTY |
|---|---|---|---|---|---|---|
| V117 | "END PASS 1." | 2 729 156 | 18 140 835 | 576 659 (554 606) | 22 964 | 344, 1079, 8 |
| V123 | "END PASS 1." | 2 729 156 | 18 140 835 | 576 659 (554 606) | 22 964 | 344, 1079, 8 |
| V130 | "END PASS 1." | 2 841 586 | 18 127 347 | 576 659 (554 606) | 22 963 | 345, 1079, 8 |

No microcycle differs, and each device stop of the core is the stop
that the testbench predicts.

`make cosim-long` runs the long programs on one build of the core with
3 clocks, the fill 0 and 512 Ki words ([`pl-core.md`](pl-core.md),
decision 55). The SMCPU programs that run under SUBSM run on the ITS
microcode and on V117, with the switches and the ends of
`emu/ks10-core-uop/tests/diag.rs`: "END PASS n." for the iterations n
of SMCPU.CMD, and DSKCG on the ITS microcode up to test 9. DSKDA runs on
V117 with the right half of the switches 010000. The ITS boot runs to
"IN OPERATION" on a copy of the disk image.

**[measured]** 2026-12-02, the core of step R2e2, `make -j8 cosim-long`:

| Microcode | Programs | Result | Microcycles compared |
|---|---|---|---|
| ITS | The ITS boot | "IN OPERATION" | 126 122 504 |
| ITS | DSKAI to DSKCF (11 programs) | "END PASS 64." each, no "ERROR" | 469 053 171 |
| ITS | DSKCG | Tests 1 to 8, no "ERROR" | 18 065 341 |
| ITS | DSKBA | "END PASS 1.", no "ERROR" | 614 705 118 |
| V117 | DSKAI to DSKCF (11 programs) | "END PASS 64." each, no "ERROR" | 469 492 786 |
| V117 | DSKCG | "END PASS 64.", no "ERROR" | 319 200 830 |
| V117 | DSKBA, DSKEA | "END PASS 1.", no "ERROR" | 83 643 446, 50 667 541 |
| V117 | DSKDA, right half 010000 | "END PASS 1.", no "ERROR" | 906 534 873 |

No microcycle differs. [`pl-core-results.md`](pl-core-results.md),
"Step R2e2", gives the count of each job and the rate.

`ks10-pl lockstep` runs DEC diagnostics on the system `ks10_sys`: on the
board, or on its Verilator model with `--sim`
([`pl-core.md`](pl-core.md), decision 56, and "Verification", "The
lockstep mode"). The core runs at full speed with `RUN_LIMIT` 1000, and
the PS serves its stops with its own devices and its own `Console`. At
each stop the model steps to the same microcycle, and the cause, the
counts, `STOP_TIME`, the signature and the effects of the PS must be
those of the model. At each LIMIT stop and at the end of each program,
`TIME`, `TIME_REM`, `MSEC` and `MSEC_REM` of the core are compared with
the time base of the model. At the end of each program the state, all
guest memory, the page table and the CTY text of the PS are compared.
`make cosim-sys` runs three sessions on the Verilator model of the build
with 3 clocks and the fill 0, each from one power on. The third changes
the increment of both sides to 1000/3 ns after the power-up
(`--ucycle-ns`; [`pl-core.md`](pl-core.md), decisions 64, 68 and 69).

**[measured]** 2026-12-03, `make cosim-sys` on the fix commit of step
R2e3, b5ac61c4 (the times are those of the `.log` files):

| Session | Programs | Result | Microcycles | Stops for the PS: I/O, DOORBELL, DEADLINE, CTY | Time |
|---|---|---|---|---|---|
| `sys-lockstep-its.txt` | DSKAA to DSKAH, ITS microcode | Pass (PASCNT 100, DSKAH 10) | 4 898 000 | 952, 0, 196, 0 | 47.1 s |
| `sys-lockstep-v117.txt` | DSKAA to DSKAH, V117 | Pass (PASCNT 100, DSKAH 10) | 4 894 000 | 952, 0, 195, 0 | 47.5 s |
| The same session | DSKEC under SUBSM, V117 | "END PASS 1." | 18 143 000 | 1, 345, 1080, 8 | 140.0 s |
| The same session | DSKEA under SUBSM, V117 | "END PASS 1." | 50 634 000 | 70, 359, 2187, 8 | 372.2 s |

Each program passes, and each stop is equal. The microcycles of a
program count from the master reset before it to the stop at which its
end shows, a multiple of `RUN_LIMIT`. The time of a row is the sum of
its programs; the ITS session takes 48.8 s and the V117 session 561.5 s.

**[measured]** 2026-12-03, the same two sessions on the board, with the
bitstream of `BUILD` b5ac61c4 and the fill 0: each standard output is
equal, byte for byte, to the text of `make cosim-sys`. The ITS session
takes 90.8 s, and the V117 session 1350.5 s (DSKEC 331.7 s, DSKEA
928.2 s). [`pl-core-results.md`](pl-core-results.md), "Step R2e3", has
all the board sessions.

**[measured]** 2026-12-03, `make cosim-sys` on f107c53 (step R2f): the
texts of the two sessions of the table above are byte for byte those of
step R2e3.
The third session, `sys-lockstep-v117-u333.txt`, DSKEC under SUBSM on
V117 at 1000/3 ns: "END PASS 1.", 1 107 220 instructions, 10 658 000
microcycles, equal at 10 657 LIMIT stops; stops for the PS: I/O 1,
DOORBELL 345, DEADLINE 3821, CTY 8; 86.0 s. At the change, `TIME` is
25 640 ns, and the MSEC remainder 1240 of 10 000 becomes 3720 of
30 000.

## The C interface

`emu/ks10-capi` is the C interface of the model, for the testbench of the
co-simulation. `spec/capi.toml` defines it; `make gen` writes the header
`tb/gen/ks10_capi.h` and the Rust types of the crate. Each function of the
crate has the function type of `spec/capi.toml`, so a function that
differs does not compile.

- `ks10_uop_new`, `ks10_uop_master_reset`, `ks10_uop_deposit` and
  `ks10_uop_start` make a model, run its power-up sequence, load a
  program and start it with ST.
- `ks10_uop_next_record` runs to the next instruction record, or stops
  after a number of microcycles (`KS10_LIMIT`, for example in the halt
  loop).
- `ks10_uop_step` runs one microcycle and writes a microcycle record
  (`ks10_ucycle`): the state after the microcycle, the writes of the
  microcycle, and the log of the bus and the devices (the answer to an
  I/O cycle, INT 10, the bus request lines, the device writes to main
  memory). For the I/O cycles of the microcycle, the record has the
  request and the answer (`io`, `io_address`, `io_word`,
  `io_write_address`, `io_data`). `bus` has I/O LATCH, its copy for
  `SKIP/-IO BUSY` and the pending read ("I/O cycles").
  `ks10_uop_take_record` gives the instruction record of the last step,
  and `ks10_uop_device_writes` the words of the device writes. The model
  keeps the log in `Machine::log` (`CycleLog`).
- The record also has `io_bus_req` and `io_deadline`: the bus requests
  of the devices and the deadline after the I/O cycles of the word and
  before its devices. The PS writes them as `BUS_REQ` and `DEADLINE` at
  an I/O stop ([`pl-core.md`](pl-core.md), decisions 44 and 54).
  `io_deadline` is 0 in a word without an I/O cycle. A word that does
  not reach the step of the data path (a page fail) has the requests
  from before the word.
- The functions of the device side ([`pl-core.md`](pl-core.md),
  decision 54): `ks10_uop_device_deadline` gives
  `Machine::device_deadline` and the watch of word 32 in the form of
  `CTY_WATCH` (ENABLE and address 32 while host input waits).
  `ks10_uop_bus_requests` gives `Io::requests`. `ks10_uop_cty_output`
  gives the CTY text. `ks10_uop_script_answer` and
  `ks10_uop_script_tick` are the `Script` of the console; a tick returns
  1 if the console got input. `ks10_uop_attach_disk` attaches a disk
  image for reading and writing. `ks10_uop_boot_disk_load` is the disk
  part of BT (`boot::boot_disk_load`) without the microcode load, the
  master reset and the start. `ks10_uop_set_console_data` sets the
  console data word for EXECUTE. Each runs no microcycle.
- `ks10_uop_ctrl_master_reset` does the clears of `CTRL.MASTER_RESET`
  without a microcycle ([`pl-core.md`](pl-core.md), decision 37). The
  caller then deposits all ones in word 0 and runs to HALT LOOP; that
  reaches the microcycle and the address of `ks10_uop_master_reset`.
- `ks10_uop_set_memory_words` makes the words at a size and above
  nonexistent; it cannot make main memory larger.
  `ks10_uop_page_table` and `ks10_uop_set_page_table` read and write an
  entry of the page table, as the port `PAGE_TABLE` of the core does.
- `ks10_uop_set_ucycle_ns` sets `ucycle_ns` as Q + R/D ns, and
  `ks10_uop_set_time` sets `time_ns`, the MSEC counter and their
  remainders. Each refuses a value outside the range of
  [`time.md`](../../../docs/time.md) with `KS10_BAD_ARG`. The microcycle record has
  the four counters after the microcycle and the bit `tick`: the MSEC
  counter carried at the end of the microcycle.
- A stop of the model gives `KS10_STOP`, and `ks10_uop_stop_text` gives
  its reason. A NULL pointer gives `KS10_NULL`. A panic does not cross
  the interface: it gives `KS10_PANIC`.
