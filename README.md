# NeoKS10

A KS10-compatible PDP-10 in an FPGA, built to run [ITS](https://github.com/PDP-10/its), the Incompatible Timesharing
System, as fast as I can make it go. It lives on a [PYNQ-Z2](https://github.com/NeoChen1024/PYNQ-Z2) board: a pipelined
processor of my own design in the programmable logic, and a Rust program on the ARM cores next to it that plays the
rest of the machine (disks, tapes, terminals, network, console).

It is not a museum replica. Nothing here copies the speed or the timing of a real KS10, and quirks that no software
needs are not reproduced bug for bug. What counts is that ITS is happy: it boots on the board, talks TELNET and FTP,
compiles MUDDLE, and rebuilds itself from source.

![The front panel while ITS runs the MUDDLE compiler](docs/images/front-panel.png)

No board? The same Rust program is also a complete emulator that runs on a Linux PC.

## What's in here

* `neoks10` ([docs](docs/emulator.md)): the emulator, and the program that runs on the board. One machine with three
  interchangeable processors:
  * `--cpu soft`: a fast interpreter in Rust, and the reference that everything else is compared with.
  * `--cpu pl`: the pipelined core in the FPGA.
  * `--cpu uop`: a model of the KS10 data path that runs the real microcode, one microinstruction at a time.
* The core ([docs](docs/core.md)): 6 stages at 100 MHz, in SystemVerilog, with paging, a 16 Ki-word cache, a table of
  jump targets and floating point in hardware. The ARM side does the devices and the rare instructions.
* Networking ([Chaosnet](docs/emulator.md#chaosnet), [TCP/IP](docs/emulator.md#tcpip)): Chaosnet over UDP, and TCP/IP
  through a user-mode NAT like the one in QEMU, so it needs no root and no TUN device. TELNET, FTP, SMTP and FINGER
  work.
* The front panel ([docs](docs/front-panel.md)): blinkenlights in the style of the KI10, in a window on your desktop
  or straight from the FPGA over HDMI. The real KS10 has three lamps, which is no way to live.
* Tools for when things go wrong: record and replay of a complete run, checkpoints, breakpoints, scripts, and a control
  socket ([docs](docs/emulator.md#operator-console)).
* [`archive/`](archive): things that ended. The big one is my [first core](archive/ucode-core/README.md), which ran the
  original microcode on the original data path. It was faithful, and much too slow.

## Quickstart

### On a PC

You need Rust, Python 3 and the build tools of [PDP-10/its](https://github.com/PDP-10/its). ITS has to be built once,
which takes a while:

```shell
git clone --recursive https://github.com/NeoChen1024/NeoKS10
cd NeoKS10
make -C 3rdparty/its EMULATOR=pdp10-ks
(cd emu && cargo build --release -p neoks10 -p neoks10-panel)
```

Work on a copy of the disk, and describe the machine in a small file:

```shell
mkdir ~/its && cp 3rdparty/its/out/pdp10-ks/rp0.dsk ~/its/
cat > ~/its/its.toml <<'END'
[disk.0]
image = "rp0.dsk"

[chaosnet]          # alone, this gives ITS the date

[imp.forward]
10023 = 23          # telnet localhost 10023, then Ctrl-Z
END
emu/target/release/neoks10 run ~/its/its.toml
```

Your terminal is now the console terminal of the KS10. To boot:

1. `Ctrl-]` opens the operator console. Type `boot disk`, then an empty line to go back.
2. At `DSKDMP`, type `its` and Return, then `ESC` and `g`.
3. Wait until ITS is up and prints the time (`IT IS NOW ...`), press `Ctrl-Z`, and log in with `:login yourname`.

`Ctrl-]` and `quit` ends it; [docs/console.md](docs/console.md) has the other commands. For the lamps, run this in
another terminal:

```shell
emu/target/release/neoks10-panel --control ~/its/neoks10.sock
```

### On the board

The PYNQ-Z2 needs the Linux system from [its own repository](https://github.com/NeoChen1024/PYNQ-Z2), which is also the
submodule `3rdparty/PYNQ-Z2`. You also need Vivado for the bitstream, the USB cable of the board to load it, and the
Rust target `armv7-unknown-linux-musleabihf`:

```shell
make synth                                                      # writes build/fpga/core-10/core.bit
sh 3rdparty/PYNQ-Z2/jtag/load.sh build/fpga/core-10/core.bit    # gone at power-off, flash is not touched
(cd emu && cargo build --release -p neoks10 --target armv7-unknown-linux-musleabihf)
```

Copy `emu/target/armv7-unknown-linux-musleabihf/release/neoks10` to the board with your disk and `its.toml`, then:

```shell
sudo ./neoks10 run its.toml --cpu pl
```

The front panel comes up on HDMI by itself (1280×720).

## Does it actually work?

I don't trust a processor just because it boots, so there is a lot of machinery to catch it lying:

* The emulator runs the DEC KS10 processor diagnostics, and random instructions against two other emulators, SIMH
  `pdp10-ks` and KLH10. Every disagreement is fixed or written down in [docs/discrepancies.md](docs/discrepancies.md).
* The FPGA core runs in Verilator next to the emulator, which checks each instruction: random programs, the DEC
  diagnostics that need no paging, and a boot of ITS with a login and an assembly.
* A run on the board can be recorded and replayed on a PC. The final state, the output and the disk must be the same.
* The microcode model boots ITS on the ITS microcode. With DEC's microcode, it gets the TOPS-10 7.04 tape as far as the
  monitor.

Not everything is perfect: some of the DEC device diagnostics still find faults in my device model.
[docs/verification.md](docs/verification.md) has the full list, including what fails.

## Rough numbers

* On the board, at 100 MHz: about 35 MIPS in a MacLisp floating point loop. An instruction takes 2 to 3 clocks,
  depending on the work.
* For scale, Foonly, Inc. gave 0.4 MIPS for a real KS10, 1.5 MIPS for a KL10, and
  [3.5](https://bitsavers.trailing-edge.com/pdf/dec/pdp10/KC10_Jupiter/memos/foonly_19840410.pdf) to
  [4.5 MIPS](https://bitsavers.trailing-edge.com/pdf/foonly/Foonly_Product_Overview.pdf) for their own F1, the one-off
  ECL machine that rendered parts of *Tron*, and in their words the fastest PDP-10 type machine available. So the board
  is roughly 90 times a KS10, and 8 to 10 times an F1. They do not say what programs they ran, so take that with a
  grain of salt.
* On a PC (`--cpu soft`, Ryzen 7 5700X3D): about 25 MIPS in `make mips`.
* Boot to login: about 5 seconds on the board, if it does not wait for the real time (`--pace fast`).
* ITS rebuilds itself from source in 33 minutes on the board, and in 22 minutes on the PC.
* The core and the front panel take about 12,000 LUTs, 48 block RAMs and 18 DSP blocks of the Zynq-7020.

## Docs and roadmap

* Start with [docs/architecture.md](docs/architecture.md): the parts, the design decisions, the plan, and an index of
  everything else.
* [docs/conformance.md](docs/conformance.md) says what a core must do to count as a KS10, and what it may ignore.
* Parked ideas: [two instructions in each clock](docs/dual-issue.md), where a first prototype gained only about 1 %,
  and running TOPS-10 or TOPS-20 on the FPGA core.
* `make check` runs the lint, the unit tests and short random runs. [AGENTS.md](AGENTS.md) has the other targets and the
  rules of the repository.

The ITS microcode defines the behaviour, and the DEC manuals and schematics on
[bitsavers](https://bitsavers.org/pdf/dec/pdp10/KS10) fill the gaps. Manuals, diagnostics and system images are not in
this repository; `make references` downloads them from the list in [third-party.lock](third-party.lock).

## License

MIT; see [LICENSE](LICENSE). Third-party material keeps its own license: the submodules in `3rdparty/`, the emulators
that `oracle/` patches, and the files in `third-party.lock`.

## Credits

* [PDP-10/its](https://github.com/PDP-10/its), for keeping ITS and its build alive.
* [bitsavers](https://bitsavers.org/pdf/dec/pdp10/KS10), for keeping the DEC documents available.
* [KLH10](https://github.com/PDP-10/klh10) and [SIMH `pdp10-ks`](https://github.com/larsbrinkhoff/ka10-simh), the
  emulators that mine has to agree with.
* [KS10FPGA](https://github.com/KS10FPGA/KS10FPGA), a KS10 that runs the DEC microcode in an FPGA, and my reference for
  the data path.
* [fpdpga](https://github.com/aap/fpdpga), the PDP-6 and the KA10 in an FPGA.
