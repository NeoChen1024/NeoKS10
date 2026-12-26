# The front panel

The system gets a front panel with lamps, in two forms:

- on the screen of a host computer, with a running `neoks10`;
- on HDMI, made by the PL ([`architecture.md`](architecture.md), row
  "Front panel").

| Part | State |
|---|---|
| The table of the lamps and its generator (`spec/panel.toml`, `spec/gen_panel.py`) | Built |
| The samples in `neoks10` (`emu/neoks10/src/panel.rs`) | Built |
| The picture (`emu/ks10-panel`) | Built |
| The host program (`emu/neoks10-panel`) | Built |
| The lamps in the PL (`rtl/panel/panel_signals.sv`, `panel_lamps.sv`) | Built |
| The picture on HDMI (`rtl/panel/panel_video.sv`, `panel_tmds.sv`, `panel_hdmi.sv`) | Built |

## Decisions

2026-11-29:

1. The host panel comes first. A layout is tried on the host before it
   goes to HDMI.
2. The host panel takes samples of the machine state by the wall clock,
   about one for each millisecond. The brightness of each lamp is an
   exponential moving average.

2026-12-26:

3. The host panel is a native window, with the crates `winit` and
   `softbuffer`. It shows 60 pictures in each second, as HDMI does. A page
   in a web browser is not used.
4. The picture has 1280 × 720 pixels, on the host and on HDMI.
5. The panel has the style of the KI10 operator panel ("The layout"). The
   KS10 gives no model for it: its panel has three lamps **[its]**
   (`doc/kshack/ref.1`, command `LT`).
6. HDMI also shows the activity of the devices. The PS writes it to a
   register of the PL, because the devices are on the PS.

Rules that exist:

- The front panel is a display only. It must not change the state of the
  processor (AGENTS.md, "Rules for the logic").
- On HDMI, the PL makes the video signal.

## The layout

The operator panel of the KI10 has four rows of lamps **[manual]** (KI10
Central Processor Maintenance Manual, A-MN-KI10-0-MAN1, 3.1.1
"Indicators"; [the text of chapter 3 and a photograph of the
panel](https://retrocmp.com/projects/blinkenbone/simulated-panels/230-virtual-pdp-10-ki10-understanding-the-console)).
The lower part of this panel has the same rows. Bit n of the PC, of the
instruction and of the memory data is in the same column.

The differences from the KI10:

- The switches and the keys are not there.
- The processor modes are EXEC and USER. The KI10 has four modes.
- MEMORY DATA is the word at ADDRESS. The KI10 shows there what the
  operator or the program selects.
- PI REQUEST of the KI10 is PROGRAM PI REQUEST: the requests of `WRPI`.
- The upper part has the program flags, the flags of the processor and
  the devices. On the KI10, the flags are on the panels at the tops of
  the cabinets, and the upper part has the maintenance panel.

`spec/panel.toml` has each lamp, with what it shows. The lamps of the
instruction show the instruction at the PC, before the processor does it.
In the PL, they show the instruction in progress.

## One definition

`spec/panel.toml` has the lamps, their places and labels, the colours and
the time constant of the brightness. `spec/panel_font.txt` has two small
fonts. `make gen` writes from them:

| File | Contents |
|---|---|
| `emu/ks10-panel/src/table.rs` | The signals, the colours, the shape of a lamp |
| `rtl/gen/panel_pkg.sv` | The same for the PL, with the numbers of its filter |
| `rtl/gen/panel_map.hex` | One word for each cell of the picture |
| `rtl/gen/panel_tiles.hex` | The patterns of the cells |

The host program and the PL use the same two hexadecimal files. Thus the
layout on the host is the layout on HDMI.

## The drawing model

The PL cannot hold a full picture. **[estimate]** 1280 × 720 pixels at
1 bit for each pixel are 25 block RAMs of 36 Kibit, and the block RAMs
are for the memory cache.

So the picture is a grid of 160 × 45 cells of 8 × 16 pixels:

- A text cell shows one tile in two of the 8 colours. The generator draws
  the text, the frames and the name plate, and makes one tile of each
  different pattern. Text can thus start at any pixel.
- Two lamp cells show one lamp: a fixed shape of 16 × 16 pixels, with a
  brightness.

The PL has the map (7200 words of 16 bits) and the tiles (at most 512, of 16
bytes) in block RAM.

The host program draws with this model only. A layout that the host can
draw is then a layout that the PL can draw.

## Brightness

A lamp that changes faster than the eye can see must look dim, not
random. Both forms of the panel show, for each lamp, the share of time
that its signal is 1, with the lag of a lamp filament. The colour of the
lamp follows the transfer function of sRGB, so that the light on the
screen follows the share of time.

### On the host

- The machine thread takes a sample between two instructions. The time
  between two samples is a random one from 0.7 ms to 1.3 ms. With `--pace
  normal`, the 1 ms clock of the guest comes from the wall clock
  ([`emulator.md`](emulator.md), "Time"). A sample at the same phase each
  time would always show the clock interrupt routine.
- With `--pace normal`, a batch of instructions ends at the time of the
  next sample. The path of a normal instruction gets no new work.
- A sample reads the state of the processor. It computes the address and
  the memory data from the instruction, the ACs and the page tables,
  without a change to them.
- Each lamp keeps the state of the last sample until the next one. While
  the emulator sleeps in the idle loop of ITS, the lamps show the idle
  loop.
- A lamp of a device is on for 40 ms after the last work of the device.
  **[estimate]** A shorter time does not show.
- 60 times in each second, `neoks10` sends the share of time of each lamp.
  The host program computes the exponential moving average.

### In the PL

`rtl/panel/panel_lamps.sv` computes the brightness from the clock of the
core:

- In each sweep of 181 clocks, the logic looks at each lamp once. 181 is a
  prime number, so a loop of a program does not run in step with it.
- At each look, the brightness moves by 1/16384 of its distance to 0 or to
  the full brightness. This is an exponential moving average with a time
  constant of 29.66 ms. The generator computes both numbers from the time
  constant of the table.
- At the first blank line of the picture, the logic copies the brightness of
  all lamps in one sweep. All lamps of a picture are thus of one time.

The PL looks at each lamp about 9200 times for each picture, and the host
about 17 times. A lamp that is on for a small share of the time has more
noise on the host.

The lamps get their signals from these places:

| Signals | Source |
|---|---|
| PC, flags, PI system, APR flags, AC block, paging | The registers of the core |
| Instruction, address | The instruction in the stage X of the core. An indirect word shows its own address |
| Memory data | The last word that an instruction read or wrote at its address |
| Run, stop, devices | The register `PANEL`, which `neoks10` writes |

With `--cpu pl`, `neoks10` takes no samples. It writes `PANEL` when one of
these lamps changes, and the clients of the control socket get the
brightness that the PL computed (`PANEL_LAMPS`). `neoks10` turns off the
lamps of `PANEL` at its end.

## Rules of the host panel

- The panel has no effect on the guest. A replay gives the same state
  hashes with the panel and without it.
- The samples depend on the wall clock. They are not part of a record, and
  no test compares them.
- Without a panel, the emulator takes no samples.
- The host program can have controls that HDMI does not have (halt,
  continue, examine). They are in a part of the window that is clearly
  apart from the panel, and they use the commands of the operator
  console.

## The host program

`neoks10-panel` shows the panel in a window. It is a client of the control socket of a running `neoks10`
([`emulator.md`](emulator.md), "The control socket"). `neoks10` itself has
no graphics library.

```sh
neoks10-panel [--control PATH | --command TEXT] [--scale N] [--tau MS]
              [--picture FILE [--after MS]]
```

- The window shows each pixel of the picture as N × N pixels of the screen.
  N is a whole number. At the start, it is the scale of the desktop, rounded,
  or the number of `--scale`. `+` and `-` change it. Without `--scale`, the
  window is not larger than the screen.
- If the size of the window changes, N is the largest number that fits. The
  rest of the window has the colour of the frame.
- F11 changes to the full screen and back.
- On Wayland, the compositor gives the time of each picture. On X11, a
  timer gives it. If no lamp changes, the program draws nothing.
- `--tau` tries another time constant.
- `--picture` writes one picture as a PPM file and opens no window.
- `--command` takes the frames from a shell command in place of the
  socket. The command prints what `neoks10 ctl panel` prints. Thus the
  host shows the panel of a `neoks10` on the board:
  `neoks10-panel --command 'ssh BOARD neoks10 ctl --control PATH panel'`.
- `make cross` does not build this program: the board has no window
  system.

### The frames

After the command `panel`, the reply gives the names and the sizes of the
signals. The program compares them with its own table. Then each line of
the connection is one frame: two hexadecimal digits for each lamp, from
00 (never on) to ff (always on). The connection takes no more commands. A
connection that is too slow loses frames; the machine does not wait for
it.

## The picture on HDMI

The video mode is 1280 × 720 at 60 Hz, progressive (CEA-861, video code 4),
with a pixel clock of 74.25 MHz. An MMCM makes it from the 100 MHz of the
core: 100 MHz × 37.125 / 5 / 10. The serial clock has 371.25 MHz, with a bit
at each edge.

The signal is that of DVI 1.0: it has no sound, no data between the lines
and no information about the colours. A screen decides itself if the colours
use the full range (0 to 255) or the limited range (16 to 235). With the
limited range, the black of the panel is darker.

The picture is always on the output, also without `neoks10` and without a
screen. The logic does not read the EDID or the hot plug signal of the
screen.

The panel uses about 700 LUTs, 560 registers and 8 block RAMs of 36 Kibit.

`make cosim-panel` runs the logic without the core and without the cells of
the FPGA (`tb/panel/`). The testbench decodes the TMDS characters, checks
them and the video mode, and the test compares each pixel with the picture
of `emu/ks10-panel`. `make cosim-pl` checks the signals with short programs.

## Open items

1. **The time constant.** The table has 30 ms, which has no source. A test
   by eye can find a better value.
