# NeoKS10

A KS10-compatible PDP-10 processor in the programmable logic of a
[PYNQ-Z2](https://github.com/NeoChen1024/PYNQ-Z2) board, built to run
[ITS](https://github.com/PDP-10/its), the Incompatible Timesharing System.
The goal is the fastest KS10: no part copies the speed or the timing of
a real KS10 ([`docs/architecture.md`](docs/architecture.md), "Design
decisions").

The processor in the FPGA will be a pipelined PDP-10 of its own design. It
follows the contract of [`docs/conformance.md`](docs/conformance.md) and
is not built yet. Memory, disks, tapes, terminals and a model of the 8080
console are software on the ARM cores of the same chip.

## Status

- `neoks10`, an emulator in Rust, boots ITS 1652 from the disk of an ITS
  build, and a user can log in. It also builds ITS from source (`make
  its-build`).
- It passes the DEC KS10 CPU diagnostics that apply to the ITS microcode
  (`make diag`).
- Random instruction tests compare it with two other emulators, SIMH
  `pdp10-ks` and KLH10. Each fault that they found is fixed or recorded
  in [`docs/discrepancies.md`](docs/discrepancies.md).
- A model of the KS10 data path runs the ITS microcode. It passes the
  same diagnostics and boots ITS to a login
  ([`docs/microcode-model.md`](docs/microcode-model.md)). It also runs
  the DEC microcode and passes the DEC processor diagnostics on it, the
  paging tests included, except the cache test DSKEB. It boots the
  TOPS-10 7.04 KS tape to the monitor. TOPS-10 and TOPS-20 are possible
  later goals.
- The DEC memory and device diagnostics run on the model. They find open
  errors in the device model
  ([`docs/verification.md`](docs/verification.md), "Second round: memory
  and device diagnostics").
- The memory path between the FPGA and the ARM memory is measured on the
  board ([`docs/mem-path-experiment.md`](docs/mem-path-experiment.md)).
- An earlier core in the FPGA ran the ITS microcode on the KS10 data path.
  On the board, it passed DEC diagnostics and agreed with the model. By
  estimate, it is too slow for the goal, so its work ended. It is in
  [`archive/ucode-core`](archive/ucode-core/README.md).
- The pipelined core ([`docs/core.md`](docs/core.md)) runs the integer, the
  floating point and most executive instructions in simulation, with paging
  and interrupts. It boots ITS in simulation and agrees with the emulator at
  each instruction.
  It runs the DEC diagnostics that need no paging without an error; the
  emulator does the rare instructions and the devices.
  `neoks10 run --cpu pl` boots ITS on the board at 100 MHz, and the emulator gives
  the same state from the record of the run. A loop with floating point runs at
  35.4 million instructions in each second.
- A front panel with lamps in the style of the KI10 shows a running
  `neoks10` in a window ([`docs/front-panel.md`](docs/front-panel.md)). The
  same panel on the HDMI output of the board is not built yet.

The parts, the plan and the state of each step are in
[`docs/architecture.md`](docs/architecture.md).

## Quick start

You need Rust, Python 3 and the build tools of PDP-10/its. The commands
run on a Linux host.

```sh
git clone --recursive https://github.com/NeoChen1024/NeoKS10
cd NeoKS10

# Build ITS once with the SIMH KS10 emulator. It takes a long time.
make -C 3rdparty/its EMULATOR=pdp10-ks

# Boot it in neoks10, log in and list SYS; (a scripted run).
make its-boot KS10_ITS_DISK=3rdparty/its/out/pdp10-ks/rp0.dsk
```

To use the system yourself, write a small configuration file and start
the operator console:

```sh
cd emu && cargo build --release -p neoks10
cp ../3rdparty/its/out/pdp10-ks/rp0.dsk /tmp/rp0.dsk
printf '[disk.0]\nimage = "/tmp/rp0.dsk"\n' > /tmp/its.toml
target/release/neoks10 run /tmp/its.toml
```

The terminal is the KS10 console terminal (CTY). Ctrl-] opens the
console prompt. Type `boot disk`, then an empty line to return to the CTY.
At the `DSKDMP` prompt, type `its`, then ESC and `g`. The console commands
are in [`docs/console.md`](docs/console.md).

The front panel is a program of its own. Start it while `neoks10` runs:

```sh
cargo run --release -p neoks10-panel -- --control /tmp/neoks10.sock
```

Other targets: `make check` (formatting, lint, unit tests and the short
differential run), `make references` (downloads the manuals and the
tapes), then `make diag` (the DEC diagnostics), `make oracle` (builds the
reference emulators).

## Documents

[`docs/architecture.md`](docs/architecture.md), "Documents", lists all
the documents. The main ones:

- [`docs/architecture.md`](docs/architecture.md): the parts, the
  verification and the plan.
- [`docs/conformance.md`](docs/conformance.md): what each core must do
  to be a correct KS10 for ITS.
- [`docs/emulator.md`](docs/emulator.md): the design of `neoks10`.
- [`docs/microcode-model.md`](docs/microcode-model.md): the
  microcode-level model.
- [`docs/discrepancies.md`](docs/discrepancies.md): the cases in which
  two sources disagree.

## Sources

The ITS KS10 microcode ([`src/kshack/`](https://github.com/PDP-10/its/tree/master/src/kshack))
defines the behaviour. The DEC KS10 manuals and schematics on
[bitsavers](https://bitsavers.org/pdf/dec/pdp10/KS10) describe the data
path that runs it. [`AGENTS.md`](AGENTS.md) gives the full order of the
sources. Manuals, diagnostics and system images are not in this
repository; [`third-party.lock`](third-party.lock) gives the URL and the
SHA-256 of each, and `make references` downloads them.

## Related projects

- [PDP-10/its](https://github.com/PDP-10/its): the ITS sources and the
  scripts that build the system in an emulator.
- [KS10FPGA](https://github.com/KS10FPGA/KS10FPGA): a KS10 that runs the
  DEC microcode in an FPGA. This project reads it as a reference for the
  data path.
- [PDP-10/klh10](https://github.com/PDP-10/klh10) and
  [larsbrinkhoff/ka10-simh](https://github.com/larsbrinkhoff/ka10-simh):
  the emulators that the differential tests compare with.
- [aap/fpdpga](https://github.com/aap/fpdpga): the PDP-6 and the KA10 in an
  FPGA.

## License

The original work in this repository is under the [MIT License](LICENSE).
Third-party material keeps its own license: the submodules in `3rdparty/`,
the reference emulators that `oracle/` patches, and the files in
`third-party.lock`.

## Credits

The maintainers of PDP-10/its keep ITS and its build alive. bitsavers.org
keeps the DEC documents available.
