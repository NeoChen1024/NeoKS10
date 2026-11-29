# CSL board: registers and wiring

This document gives the console registers and the wiring of the M8616
(CSL) board. It is the DEC board of the 8080 console program. It is not
the register map of the PL core: [`regmap.md`](regmap.md) gives that.

The source is MP00540 (KS10 maintenance schematics, March 1981;
`third-party.lock`), PDF pages 11 to 23. Each statement is **[manual]**
MP00540 with the sheet and the element number, unless it has another
mark. A conclusion from the wiring is a reading of MP00540 and has the
same mark. A statement from the Intel data sheets has **[manual]** with
a page of 98-153B (Intel 8080 Microcomputer Systems User's Manual,
September 1975). A statement about the 8080 program has **[its]**. For
a CONDEF.M80 symbol, the file is `3rdparty/its/src/kshack/condef.m80`,
and the label is the symbol. Some statements come from other data
sheets, which are not in a source of this project. Each of them points
to U9 in section 7.

The model in `emu/ks10-csl/src/ks10.rs` uses these tables.
[`csl-model.md`](csl-model.md) gives the model, and
[`unknowns.md`](unknowns.md) gives the open items.

The tables come from renders of the PDF at 220 to 600 dpi, read on
2026-11-28.

## Sheet revisions (title blocks)

| PDF page | Sheet | Title | Rev |
|---|---|---|---|
| 11 | M8616-0-CSL1 | CLK, KS10 ARB. | D |
| 12 | M8616-0-CSL2 | CONSOLE CONTROL | E |
| 13 | M8616-0-CSL3 | ADDRESS DECODE | D |
| 14 | M8616-0-CSL4 | CPU CONTROL | C |
| 15 | M8616-0-CSL5 | CPU CLK CONTROL | D |
| 16 | M8616-0-CSL6 | DATA PATH 1 | C |
| 17 | M8616-0-CSL7 | DATA PATH 2 | B |
| 18 | M8616-0-CSL8 | DATA PATH 3 | B |
| 19 | M8616-0-CSL9 | REM DIAG | D |
| 20 | M8616-0-CSLA | CPU CLK CONTROL (read multiplexers) | C |
| 21 | M8616-0-CSLB | MISC (connectors J1/J2, terminators) | C |
| 22 | M8616-0-CSLC | POWER AND GROUND | C |
| 23 | M8616-0-CSLD | BATTERY +5V DIPS | A |

## 0. Conventions found on the drawings

### 0.1 Data bus names, BUS and BUF

- The data pins D0..D7 of the 8080 E24 go to D0..D7 of the 8228 E50.
  The 8228 pins DB0..DB7 are `CSL CSL BUS 0..7 H` (CSL2).
- The PROM outputs 0M..7M and the data pins 0..7 of the 8251s connect
  to `CSL CSL BUS 0..7 H` in the same order.
- So `CSL CSL BUS k H` is 8080 data bit k. Bit 0 is the least
  significant bit. The bus is not inverted.
- `CSL6 CSL BUF k H` exists only for k = 0..5. The 8097 3-state buffer
  E130 (CSL6) drives it.
- The sections of E130 connect BUS 4 to BUF 4, BUS 1 to BUF 1, BUS 2 to
  BUF 2, BUS 5 to BUF 5, BUS 0 to BUF 0 and BUS 3 to BUF 3.
- Both enables of E130 are on GND, so the buffer is always on. The
  outputs have no bubble.
- So `BUF k` is `BUS k`, with the same polarity. The 8097 is
  non-inverting by its data sheet. The drawing does not show this (U9).

### 0.2 Leading minus sign in a signal name

A name written `-X L` is the complement of `X L`. It is the same wire as
`X H`. In the same way, `-X H` is the same wire as `X L`. The drawings
show this:

- CSL6 E156 pin 14 makes `CSL6 MAINT ENB L`. CSL1 E27 receives it as
  `-CSL6 MAINT ENB H`.
- CSL5 E54 makes `CSL5 DPE/M CLK ENABLE L`. CSLA E157 receives it as
  `-CSL5 DPE/M CLK ENABLE H`.
- CSL3 E143 has `WRT 204 H = NOR(Y2 L, -CSL2 ADR 0 B L)` and
  `WRT 205 H = NOR(Y2 L, CSL6 ADR 0 L)`. Ports 204 and 205 are different
  only if `-CSL2 ADR 0 B L` carries the level of ADR 0 H.
- Pin 12 (C/D) of the CSL2 8251 is `-CSL2 ADR 0 L`, which is ADR 0 H.
  So port 200 (A0 = 0) is the data port. CONDEF.M80 has
  `CTYDAT = 200` and `CTYCTL = 201` **[its]**, which agrees.
- The CSLA read select is `-CSL2 ADR 0 H`, which is ADR 0 L. So port 301
  selects the I0 inputs. The CONDEF.M80 bits of SMSTS = 301
  (NONXMEM = 100, ARBRESP = 20, DATACK = 1) **[its]** match the I0
  inputs (section 2.5).

### 0.3 Address signals

- `CSL2 ADR n H` is 8080 A_n (CSL2, E24).
- E71 (74LS04) makes `CSL2 ADR 0 L` and `CSL2 ADR 1 L`. E136 (CSL2)
  makes `CSL2 ADR 0 B H`.
- E136 pin 12 makes `CSL6 ADR 0 L` from the input `CSL2 ADR 0 H`
  (CSL6).

## 1. Console register WRITE

### 1.1 Write decode (CSL3 rev D)

| Element | Inputs | Outputs |
|---|---|---|
| E169 74LS138 | A,B,C = ADR 1,2,3 H; G2A, G2B = `CSL2 CSL REG WRT L` (8228 I/O W); G1 = `CSL2 ADR 6 H` | Y0..Y7 = `CSL3 CSL REG WRT 100,102,104,106,110,112,114,116 L` |
| E108 74LS138 | A,B,C = ADR 1,2,3 H; G1 = `CSL2 ADR 7 H`; G2A (4), G2B (5) = `CSL2 CSL REG WRT L`, the E169 enable net (U1) | Y0 = WRT 200 L, Y1 = WRT 202 L, Y2 -> E143 (204/205), Y3 -> E71 -> WRT 206 H, Y4 -> E136 -> WRT 210 H, Y5 -> E136 -> WRT 212 H, Y6/Y7 unused |
| E143 7402 | NOR(WRT 100 L, -CSL2 ADR 0 B L) | `CSL3 CSL REG WRT 100 H` (A0 = 0 only) |
| E143 7402 | NOR(WRT 100 L, CSL6 ADR 0 L) | `CSL3 CSL REG WRT 101 H` (A0 = 1 only) |
| E143 7402 | NOR(E108 Y2, -CSL2 ADR 0 B L) | `CSL3 CSL REG WRT 204 H` (A0 = 0) |
| E143 7402 | NOR(E108 Y2, CSL6 ADR 0 L) | `CSL3 CSL REG WRT 205 H` (A0 = 1) |
| E136 74LS04 | WRT 116 L | WRT 116 H |

- E169 and E108 do not decode A0. So each strobe of the 4x4 memories
  (102..115) covers an even port and the odd port after it.
- Ports 206, 210, 212 and 116 also respond to the odd port after them
  (207, 211, 213 and 117).
- A4 and A5 are not decoded.
- No line from `CSL2 ADR 6 H` reaches E108. E169 has no A7 term, and
  E108 has no A6 term. So a write to 3x0-3x7 strobes both a 1xx
  register and a 2xx register. The program does not write 3xx.

### 1.2 Write 100 (A0 = 0) and the power-up reset

| 8080 bit | Element (sheet) | Signal | Polarity / note |
|---|---|---|---|
| 7 | E138 74LS175 D1, out Q-bar pin 6 (CSL3) | `CSL3 RESET L` | Stored inverted: bit 7 = 1 drives RESET L low (asserted). E138 CLR = `CSL5 PANEL RESET L` |
| 6 | E138 D0, Q pin 2 (CSL3) | `CSL3 PE DETECT H` | true |
| 5 | E138 D2, Q pin 10 (CSL3) | `CSL3 CRM DETECT H` | true |
| 4 | E138 D3, Q pin 15 (CSL3) | `CSL3 DP PE DETECT H` | true |
| 3 | E151 74LS74 (pins 12/11/9) (CSL3) | `CSL3 CACHE EN H` | true; PRE/CLR on +3VB (no reset) |
| 2 | E142 74LS74 (pins 2/3/5) (CSL4) | `CSL4 1 MSEC EN H` | true; PRE/CLR on +3VB |
| 1 | none found | - | U2 (section 7) |
| 0 | none found | - | U2 (section 7) |

Bits 2-6 use `CSL CSL BUS k H`, not BUF. `CSL3 CSL REG WRT 100 H`
clocks all of them. CONDEF.M80 `DEFLTE = 174` (cache, 1 ms, all parity)
**[its]** matches bits 6..2.

The reset chain (CSL5):

- E145 74LS74 (pins 1-6) has D = GND and CLR = `CSL5 PANEL RESET L`.
  Its CLK is the Q-bar output of E159, a 74LS123 4.6 ms one-shot on
  `CSL5 AC LO H`. Its PRE is `CSL3 CSL REG WRT 100 L`. Its Q pin 5 is
  `CSL5 RESET (1) L`.
- A panel reset or AC LO asserts `CSL5 RESET (1) L`.
- `CSL3 CSL REG WRT 100 L` is E169 Y0. So a write to port 100 presets
  E145 and ends `CSL5 RESET (1) L`.
- E169 does not decode A0 (section 1.1). So a write to port 101 likely
  also ends `CSL5 RESET (1) L`. This is a reading of the wiring. No
  note on the drawing states it (U3).
- E131 74S00 works as an OR of low inputs. `CSL5 RESET H` is asserted if
  `RESET (1) L` or `CSL3 RESET L` is asserted. E136 makes
  `CSL5 RESET L`, and E122 makes `CSL5 RESETB L`.
- CSL9 E65 asserts `CSL9 USART CLR H` if `CSL5 RESET (1) L` or
  `CSL9 CLR USART L` is asserted. `CSL9 CLR USART L` has a pull-up and
  goes only to a test socket.
- So both 8251s stay in reset until the first write to port 100. A
  write to port 101 likely ends this reset too (U3).

### 1.3 Write 101 (A0 = 1), E107 74LS175 (CSL3), CLK = WRT 101 H, CLR = +3VA

| 8080 bit | Path | Signal | Polarity |
|---|---|---|---|
| 0 (BUF 0) | E107 D2 -> Q pin 10 -> E104 75452 (both inputs) | `CSL3 FAULT\C\ L` | bit = 1 -> output low (asserted) |
| 1 (BUF 1) | E107 D0 -> Q pin 2 -> E104 75452 | `CSL3 REMOTE\C\ L` | bit = 1 -> low |
| 2 (BUF 2) | E107 D1 -> Q pin 7 -> E105 75452 | `CSL3 STATE\C\ L` | bit = 1 -> low |
| 3 (BUF 3) | E107 D3 -> Q-bar pin 14 | `CSL3 DTR L` | stored inverted; bit = 1 -> DTR L low (asserted) |
| 4-7 | none | - | not stored |

Port 101 differs from port 100 in these points:

- The decode is different: E143 with `CSL6 ADR 0 L`.
- The register is different: E107.
- It uses `CSL6 CSL BUF 0..3`, not `CSL CSL BUS 2..7`.
- It has no reset.
- E107 has no connection to the E145 reset flop. But `WRT 100 L`
  presets that flop, and `WRT 100 L` is active for both 100 and 101
  (section 1.2, U3).

`CSL3 DTR L` goes to CSL9 as `-CSL3 DTR H`. Through E182 1488 it makes
`CSL9 EIA REM DIAG DIR H`, and through E110 7437 it makes
`CSL9 TTL REM DIAG DIR H` (the KLINIK line).

CONDEF.M80 has `LIGHTS = 101`, `DTR = 101` and `STBIT = 4` (the state
light is bit 2) **[its]**. These agree.

### 1.4 Writes 102-115: the 74LS170 4x4 memories and the 8646 bus transceivers

Each 74LS170 (CSL6, CSL7, CSL8) has this wiring:

- WR ADR: pin 13 (drawn "0") is `-CSL2 ADR 0 H` or `-CSL6 ADR 0 H`.
  Both have the level of ADR 0 L. Pin 14 (drawn "1") is GND.
- RD ADR: pin 4 (drawn "0") is `CSL4 DATA CYCLE H`. Pin 5 (drawn "1") is
  GND. RD EN pin 11 is GND, so the read is always on.
- WR EN pin 12 is the strobe of the decoder (WRT 102/104/106/110/112/114
  L). It is active for the even port and for the odd port.
- An even port (A0 = 0, select pin 13 high) writes the word that is read
  while `CSL4 DATA CYCLE H` is 1 (the data cycle).
- An odd port (A0 = 1, select pin 13 low) writes the word that is read
  while DATA CYCLE is 0 (the COM/ADR cycle).
- The program agrees. CONDEF.M80 has `W2835 = 102` ... `W0003 = 112`
  for the data, and `A2835 = 103` ... `A0003 = 113` for the address
  **[its]**.
- By the 74LS170 data sheet, pin 13 is the WB input. The drawing does
  not show this. Read and write both use the B bit. So the two locations
  are 0 and 2 in the numbering of the data sheet (U9).
- The outputs are open collector, with 1 kOhm pull-ups. They go to the
  8646 pins `TRN Dn`. The 8646 bus pins `BUS Dn` (bubbled) are
  `BUS DATA nn L` on the KS10 bus. The 8646 pins `REC Dn` are
  `CSLx R DATA nn H`.
- The 8646 control: TRN EN is `CSL4 T ENB L` or `CSL4 T ENB A L`.
  TRN CLK is `CSLA T CLK A/B H`. REC LCH is `CSL9 R CLK A/B L`; E68 uses
  `-CSL9 R CLK L`.

The bit mapping, from 8080 bit k to the KS10 bus bit (DEC numbering):

| Ports | 74LS170 (sheet) | 8646 | Mapping, from the traced wires |
|---|---|---|---|
| 102/103 | E158 (CSL6): BUS 0,1,2,3 | E139 | BUS0->35, BUS1->34, BUS2->33, BUS3->32 |
| 102/103 | E144 (CSL6): BUS 4,5,6,7 | E132 | BUS4->31, BUS5->30, BUS6->29, BUS7->28 |
| 104/105 | E115 (CSL6): BUS 0,1,2,3 | E111 | BUS0->27, BUS1->26, BUS2->25, BUS3->24 |
| 104/105 | E123 (CSL6): BUS 4,5,6,7 | E118 | BUS4->23, BUS5->22, BUS6->21, BUS7->20 |
| 106/107 | E116 (CSL7): BUS 0,1,2,3 | E97 | BUS0->19, BUS1->18, BUS2->17, BUS3->16 (nets `CSL7 TD16..TD19 H`) |
| 106/107 | E94 (CSL7): BUS 4,5,6,7 | E82 | BUS4->15, BUS5->14, BUS6->13, BUS7->12 |
| 110/111 | E87 (CSL7): BUS 0,1,2,3 | E83 | BUS0->11, BUS1->10, BUS2->09, BUS3->08 |
| 110/111 | E79 (CSL7): BUS 4,5,6,7 | E74 | BUS4->07, BUS5->06, BUS6->05, BUS7->04 |
| 112/113 | E69 (CSL8): BUF 0,1,2,3 | E66 | BUF0->03, BUF1->02, BUF2->01, BUF3->00 |
| 114/115 | E62 (CSL8): BUF 0,1,2,3 | E68 | see next table |

- The rule: bit k of port 102+2p goes to KS10 bit 35-8p-k (p = 0..4).
- Port 112 has only bits 0-3. Bits 4-7 of ports 112 and 113 are not
  stored.
- The bus side is asserted low (`BUS DATA nn L`). The 4x4 memory stores
  the true value: a bit of 1 drives the line low.

Write 114/115: E62 74LS170 (CSL8), with WR EN =
`CSL3 CSL REG WRT 114 L`, goes to the 8646 E68:

| 8080 bit | 8646 pin | KS10 bus signal | Receive net |
|---|---|---|---|
| 0 (BUF 0) | TRN D3 | `BUS DATA CYCLE L` | `CSL8 R DATA H` |
| 1 (BUF 1) | TRN D0 | `BUS I/O DATA CYCLE L` | `CSL8 R I/O DATA H` |
| 2 (BUF 2) | TRN D1 | `BUS COM/ADR CYCLE L` | `CSL8 R COM/ADR H` |
| 3 (BUF 3) | TRN D2 | `BUS BAD DATA CYCLE L` | `CSL8 R BAD DATA H` |
| 4-7 | - | not stored | - |

Port 114 (even) holds the word for the data cycle. Port 115 (odd) holds
the word for the COM/ADR cycle. CONDEF.M80 has `DTARB = 114` and
`BUSARB = 115` **[its]**.

`CSL3 CSL REG WRT 114 L` has two more effects on CSL3:

- It clears E145 (pin 13), so `CSL3 NEXM H` becomes 0.
- Through the gate E100 74S08, together with `CSL8 MEM BUSY L`, it
  clears E135 (pin 13). E135 is the start flop of the NXM timer. The
  label of the gate is not clear (U10).

Parity:

- The 8080 does not write the parity.
- The 74S280 E133 (CSL8) makes `BUS PARITY RIGHT L` (through E146
  TRN D2). Its inputs are the 8646 OD-PAR outputs TPR1..TPR4 and TD18,
  TD19.
- The 74S280 E67 makes `BUS PARITY LEFT L` (through E59 TRN D1) from
  TPL1..TPL4 and TD16, TD17.
- The received parity is `CSL8 R PAR RIGHT H` (E146 REC D2) and
  `CSL8 R PAR LEFT H` (E59 REC D1).

Other bus lines on CSL8:

- E167 drives `BUS AC LO L` from `CSL5 AC LO H`, and `BUS RESET L` from
  `CSL5 RESET H`. Its TRN EN is GND, so it always drives these lines.
- E167 receives `CSL8 R AC LO H`, `CSL8 R RESET H` and
  `CSL8 R I/O BUSY H`. E59 receives `CSL8 R MEM BUSY H`.

### 1.5 Write 116, E171 half 1 (CSL4), CLK = `CSL3 CSL REG WRT 116 H`

| 8080 bit | Path | Signal |
|---|---|---|
| 0 (BUS 0) | E171 D pin 2 -> Q pin 5 -> E170 74S175 D3 (pin 13) -> R3 pin 15 -> E163 74S175 D (pin 5) -> Q-bar pin 6 | `CSL4 INT 10 L` (to the KS10, FT2) |

E171 CLR (pin 1) is `CSL4 INT 10 L`. So the flop clears itself when
INT 10 is asserted, and the output is a pulse. E170 and E163 clock on
`CSL5 ENABLE (0) H` and clear on `CSL5 RESET L`. Bits 1-7 are not used.

### 1.6 Write 204 (A0 = 0), E156 74LS174 (CSL4), CLK = WRT 204 H, CLR = `CSL5 RESET L`

| 8080 bit | E156 | Signal |
|---|---|---|
| 0 (BUF 0) | D0 -> R0 pin 2 | `CSL4 CRA/M RESET H` |
| 1 (BUF 1) | D2 -> R2 pin 7 | `CSL4 STACK RESET H` |
| 2 (BUF 2) | D1 -> R1 pin 5 | `CSL4 DP RESET H` |
| 3 (BUF 3) | D5 -> R5 pin 15 | `CSL4 SS MODE H` |
| 4 (BUF 4) | D4 -> R4 pin 12 | `CSL4 CRAM ADR LOAD H` |
| 5 (BUF 5) | D3 -> R3 pin 10 | `CSL4 CRAM WRITE H` |
| 6, 7 | - | not stored (no BUF 6/7 exists) |

All outputs are true (Q outputs).

### 1.7 Write 205 (A0 = 1)

| 8080 bit | Element (sheet) | Signal | Polarity / reset |
|---|---|---|---|
| 0 (BUF 0) | E155 74LS174 D1 -> R1 pin 5 (CSL4) | `CSL4 DIAG 1 H` | true; CLR `CSL5 RESET L` |
| 1 (BUF 1) | E155 D0 -> R0 pin 2 | `CSL4 DIAG 2 H` | true |
| 2 (BUF 2) | E155 D3 -> R3 pin 10 | `CSL4 DIAG 4 H` | true |
| 3 (BUF 3) | E155 D4 -> R4 pin 12 | `CSL4 DIAG 8 H` | true |
| 4 (BUF 4) | E155 D2 -> R2 pin 7 | `CSL4 TRAP EN H` | true |
| 5 (BUF 5) | E155 D5 -> R5 pin 15 | no connection | - |
| 5 (BUS 5) | E161 74LS74 (pins 12/11/9) (CSL4) | `CSL4 10 INT H` | true; PRE (pin 10) = `DPMB CSL INTERRUPT L` (the KS10 sets it); CLR = +3VB |
| 6 (BUS 6) | E156 74LS175 D3 -> Q-bar pin 14 (CSL6) | `CSL6 MAINT ENB L` | stored inverted: bit 6 = 1 -> MAINT ENB L low; CLR `CSL5 RESET L` |
| 7 (BUS 7) | E156 74LS175 D0 -> Q pin 2 (CSL6) | `CSL6 CLK 0 H` | true |

- Bit 5 goes to two flops: E155 R5 and E161. Only E161 has an output.
- Port 301 bit 7 reads `CSL4 10 INT H` back (section 2.5). It is not
  wired to the INT pin of the 8080.
- CONDEF.M80 `TRPDEF = 20` (bit 4) **[its]** agrees.
- MAINT ENB and CLK 0 select the source of the master clock on CSL1
  (section 4).

### 1.8 Write 206 (CSL5), CLK = `CSL3 CSL REG WRT 206 H`

| 8080 bit | Path | Signal |
|---|---|---|
| 0 (BUF 0) | "E48" or "E40" 74LS74 (pins 2/3/5, glyph unclear, U8, CLR `CSL5 RESETB L`) -> E47 74S74 D (CLK `CSL9 R CLK H`, CLR `CSL5 RESETB L`) Q pin 9 | `CSL5 CLK RUN H` (level) |
| 1 (BUF 1) | E55 74LS74 (pins 2/3/5, CLR `CSL5 ENABLE+RESET L`) -> E48 74S175 (CLK `CSL1 T CLK H`) -> E49 74S175 -> Q pin 7 | `CSL5 SINGLE CLK (1) H` |
| 2-7 | - | not stored |

`CSL5 ENABLE+RESET L` clears E55. So bit 1 requests one clock enable.
U6 gives the open question of the pulse length.

### 1.9 Write 210 (CSL4 and CSL3), CLK = `CSL3 CSL REG WRT 210 H`

| 8080 bit | Element (sheet) | Signal | Note |
|---|---|---|---|
| 0 (BUF 0) | E121 74LS174 D4 -> R4 pin 12 (CSL4) | `CSL4 CLOSE LATCHS H` | CLR `CSL5 RESETB L` |
| 1 (BUF 1) | E121 D3 -> R3 pin 10 | `CSL4 LATCH DATA (1) H` | |
| 2 (BUF 2) | E121 D2 -> R2 pin 7 | `CSL4 CRA R CLK ENB (1) H` | |
| 3 (BUF 3) | E121 D5 -> R5 pin 15 | `CSL4 CRA T CLK ENB (1) H` | |
| 4 (BUF 4) | E121 D0 -> R0 pin 2 | `CSL4 XMIT DATA (1) H` | |
| 5 (BUF 5) | E121 D1 -> R1 pin 5 | `CSL4 XMIT ADR (1) H` | |
| 6 (BUS 6) | E129 74LS74 (pins 2/3/5) (CSL4) | `CSL4 BUS REQ H` | PRE +3VB; CLR = E114 (`CSL5 RESETB L` or `CSL4 GRANT (1) L`) |
| 7 (BUS 7) | E151 74LS74 (pins 2/3/5) (CSL3) | `CSL3 MEM H` | CLR `CSL5 RESET L` |

- WRT 210 H also clocks E92 74S74 (pins 2/3/5/6, CSL4). E92 has
  D = +3VA. Its PRE comes from E98 NAND(`GRANT (1) H`,
  `LATCH DATA (1) H`). Its outputs are `CSL4 LATCH DATA ENB (1) H/L`.
- `CSL3 MEM H` goes to E135 (CSL3) and to E86 (CSL4, RETURN DATA). It
  marks a memory cycle, not an I/O cycle, for the NXM timer.

### 1.10 Write 212 (CSL4), CLK = `CSL3 CSL REG WRT 212 H`

| 8080 bit | Path | Signal | Cleared by |
|---|---|---|---|
| 0 (BUS 0) | E171 half 2 (pins 12/11/9) -> E163 74S175 D pin 4 -> Q pin 2 | `CSL4 CONTINUE H` (E125 -> `CSL4 CONTINUE L`) | E171 CLR pin 13 = E168 NAND(`CSL4 CPM CMD LD H`, `CRM2 # 12B H`) |
| 1 (BUF 1) | E149 74LS74 (pins 12/11/9) -> E170 74S175 D1 -> R1 pins 7/6 | `CSL4 EXECUTE B H/L`; E168 -> `CSL4 EXECUTE H`; E125 -> `CSL4 EXECUTE L` | E149 CLR pin 13 = E168 NAND(CPM CMD LD, `CRM2 # 13B H`) |
| 2 (BUF 2) | E135 74LS74 (pins 2/3/5) -> E170 D2 -> R2 Q pin 10 = `CSL4 RUN (1) H`; Q-bar pin 11 -> E125 -> `CSL4 RUN H` | RUN | E135 CLR pin 1 = E98 NAND(CPM CMD LD, `CRM2 # 14B H`) |

- E170 and E163 have CLK `CSL5 ENABLE (0) H` and CLR `CSL5 RESET L`.
- E114 makes `CSL4 CPM CMD LD H` = AND(`CSL5 CRAM CLK H`,
  `CSL4 SPEC H`). E125 makes `CSL4 SPEC H` as the inverse of
  `CRA2 SPEC/CONSOLE L`.
- E161 half 1 makes `CSL4 HALT LOOP (1) H`. It has D = GND and CLK
  `CSL5 RESET H`. `CRM2 # 15B` with CPM CMD LD sets it, and
  `CRM2 # 16B` with CPM CMD LD clears it. Port 300 bit 3 reads it.

### 1.11 Write 200-203: the USARTs (CSL3, CSL2, CSL9)

- E70 74S11 is AND(WRT 200 L, WRT 202 L, RD 200 L). Its output is low if
  any of these inputs is low.
- E63 makes `CSL3 USART 1 EN L` = OR(E70, `-CSL2 ADR 1 L`). It selects
  the CTY 8251 E42 (CSL2) for A1 = 0 (ports 200/201).
- E63 makes `CSL3 USART 2 EN L` = OR(E70, `CSL2 ADR 1 L`). It selects
  the KLINIK 8251 E6 (CSL9) for A1 = 1 (ports 202/203).
- On both 8251s, C/D pin 12 is `-CSL2 ADR 0 L` (= ADR 0 H). So the even
  port is data, and the odd port is control and status.

## 2. Console register READ

### 2.1 Read decode (CSL3)

E93 74LS139, with A = ADR 6 H, B = ADR 7 H and G = `CSL2 CSL REG RD L`:

| Output | Ports | Signal |
|---|---|---|
| Y0 | 000-077 | `CSL3 CSL REG RD 0 L` |
| Y1 | 100-177 | `CSL3 CSL REG RD 100 L` |
| Y2 | 200-277 | `CSL3 CSL REG RD 200 L` (to the USART enables) |
| Y3 + E101 OR with `-CSL2 ADR 1 L` (= A1 H) | 3x0, 3x1 (A1 = 0) | `CSL3 CSL REG RD 300 L` |
| Y3 + E101 OR with `CSL2 ADR 1 L` | 3x2, 3x3 (A1 = 1) | `CSL3 CSL REG RD 302 L` |

The read decode does not use A2..A5.

### 2.2 Read multiplexers (CSLA rev C): polarity and select

- Ports 0-3 and 100-103 use 74LS353 (dual 4-to-1). Ports 300-303 use
  74LS258 (quad 2-to-1). The drawing shows bubbles on the outputs of
  both.
- The output nets have the names `-CSL CSL BUS k L`, which are
  `CSL CSL BUS k H`.
- So the 8080 reads the complement of the electrical level of the named
  input. The tables below write this as "bit = NOT(input)".
- The drawing shows the bubbles. That the LS353 and LS258 outputs invert
  comes from the data sheets (U9).
- The 74LS353 select inputs are pin 2 (drawn "2") = `-CSL2 ADR 1 H`
  (= A1 L) and pin 14 (drawn "1") = `-CSL2 ADR 0 H` or `-CSL6 ADR 0 H`
  (= A0 L).
- The selected input number is 3 - (port & 3). Port x0 selects input 3,
  x1 input 2, x2 input 1 and x3 input 0.
- The 74LS258 select pin 1 is `-CSL2 ADR 0 H` or `-CSL6 ADR 0 H`
  (= A0 L). An even port selects the inputs "1-Dx", and an odd port
  selects the inputs "0-Dx".
- The pin numbers on the drawing match the data sheet (I0a = 2,
  I1a = 3, ... S = 1, OE = 15) (U9).

### 2.3 Reads 0-3: KS10 data from the 8646 receive latches (E119, E112, E148, E113, E127, E120, E126, all EN = RD 0 L)

| Port | b7 | b6 | b5 | b4 | b3 | b2 | b1 | b0 |
|---|---|---|---|---|---|---|---|---|
| 0 | 28 | 29 | 30 | 31 | 32 | 33 | 34 | 35 |
| 1 | 20 | 21 | 22 | 23 | 24 | 25 | 26 | 27 |
| 2 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 |
| 3 | 04 | 05 | 06 | 07 | 08 | 09 | 10 | 11 |

- Each entry is `NOT CSLx R DATA nn H`: the 8080 gets the complement.
- The elements are: b7 E119 YB, b6 E148 YB, b5 E112 YB, b4 E119 YA,
  b3 E113 YB, b2 E126 YA, b1 E127 YB, b0 E120 YB.
- `R DATA nn H` is true data. A low `BUS DATA nn L` on the KS10 bus
  gives a high R DATA H.
- CONDEF.M80 has `D2835 = 0`, `D2027 = 1`, `D1219 = 2` and
  `D0411 = 3` **[its]**, which agree.

### 2.4 Reads 100-103 (EN = RD 100 L). Each bit is NOT(the named signal level).

| Bit | Element | 100 (input 3) | 101 (input 2) | 102 (input 1) | 103 (input 0) |
|---|---|---|---|---|---|
| 7 | E154 YB | `CSL3 RECIEVE PE H` | `CSLA PI REQ 1 H` | `CSL8 R AC LO H` | `-UBA5 ADPT1 PARITY ERR H` |
| 6 | E154 YA | `-UBA5 ADPT3 PARITY ERR H` | `CSLA PI REQ 2 H` | `CSL8 R RESET H` | `-UBA5 ADPT4 PARITY ERR H` |
| 5 | E112 YA | `-(NC) CSLA ED1\#400\ H` (no connection) | `CSLA PI REQ 3 H` | `CSL8 R MEM BUSY H` | `CSL8 R PAR RIGHT H` |
| 4 | E148 YA | `CSL3 CRAM PE H` | `CSLA PI REQ 4 H` | `CSL8 R I/O BUSY H` | `CSL8 R PAR LEFT H` |
| 3 | E113 YA | `-MMC7 MEM PARITY ERR H` | `CSLA PI REQ 5 H` | `CSL8 R BAD DATA H` | `CSL8 R DATA 00 H` |
| 2 | E120 YA | `CSL3 DP PE H` | `CSLA PI REQ 6 H` | `CSL8 R COM/ADR H` | `CSL8 R DATA 01 H` |
| 1 | E127 YA | `CSL3 CRA PE H` | `CSLA PI REQ 7 H` | `CSL8 R I/O DATA H` | `CSL8 R DATA 02 H` |
| 0 | E126 YB | `-UBA5 ADPT2 PARITY ERR H` | `MMC9 REF ERR B H` | `CSL8 R DATA H` | `CSL8 R DATA 03 H` |

Notes:

- Bits 0-3 of port 103 are `NOT R DATA 03..00`. They are KS10 bits 0-3:
  bit k goes to KS10 bit 3-k. CONDEF.M80 has `D0003 = 103` **[its]**.
- E160 and E125 (74LS04) make `CSLA PI REQ n H` as the inverse of
  `BUS PI REQ n L`.
- The signals `CSL3 xxx PE H` come from the 25LS08 parity-error
  registers E141 (CRA PE, CRAM PE, DP PE, RECIEVE PE) on CSL3.
  `CSLA T CLK D H` clocks them, and `CSL3 PE (0) L` enables them.
- CONDEF.M80 has `REFERR = 101`, `R.BUSY = 102` and `R.RESET = 102`
  **[its]**, which agree.

### 2.5 Reads 300-303 (74LS258). Each bit is NOT(the named signal level).

| Bit | Element | 300 (I1, EN RD 300 L) | 301 (I0, EN RD 300 L) |
|---|---|---|---|
| 7 | E166 YC | `CSLA STOP # H` = switch E173 #3 (CTY stop bits) | `CSL4 10 INT H` |
| 6 | E166 YA | `CSLA CHAR LENGTH 1 H` = switch E173 #2 (CTY) | `CSL3 NEXM H` |
| 5 | E166 YB | `CSLA REM DIAG STOP BIT # H` = switch E173 #7 (KLINIK) | `(DL1) SPARE \#400\ H` (pulled up by E165) |
| 4 | E166 YD | `CSLA REM DIAG CHAR LENTH H` = switch E173 #4 (KLINIK) | `CSL4 BUS REQ H` |
| 3 | E164 YB | `CSL4 HALT LOOP (1) H` | `CSL3 PE (1) H` |
| 2 | E164 YC | `CSL4 RUN (1) H` | `PANEL CONSOLE ENABLE \#400\ H` (DE1, pulled up by E165) |
| 1 | E164 YA | `CSL4 EXECUTE B H` | E117 7414 inverse of `PANEL BOOT \#400\ L` (DM1, pulled up by E137, 10 nF) |
| 0 | E164 YD | `CSL4 CONTINUE H` | `CSL4 DATA ACK H` |

| Bit | Element | 302 (I1, EN RD 302 L) | 303 (I0, EN RD 302 L) |
|---|---|---|---|
| 3 | E157 YB | `REMOTE DIAG PROT\#400\ H` (FR1, pulled up by E165) | `CSL4 R CLK ENB (0) H` |
| 2 | E157 YD | `REMOTE DIAG ENB\#400\ H` (FS1, pulled up by E148) | `CSLA CRAM CLK ENB H` (E71 inverse of `CSL5 CRA/M CLK ENABLE L`) |
| 1 | E157 YC | `CSL9 TERMINAL CARRIER H` (CTY) | `-CSL5 DPE/M CLK ENABLE H` |
| 0 | E157 YA | `CSL9 CARRIER H` (KLINIK) | `-CSL3 RAM ERROR H` |
| 4-7 | - | not driven by any element on CSL1-CSLD | U4 (section 7) |

- Switch polarity: an E173 switch connects its net to GND when it is ON.
  Each net has a 1 kOhm pull-up (E165).
- So ON makes the net low, and the 8080 bit is 1 before the `CMA` of the
  program. The `CMA` after IN 300/301 changes this to "ON = 0"
  **[its]** (section 6).
- The CSL2 and CSL9 tables give the roles of the switches. E173 #2/#3
  are the CTY rows of the baud table, and #4/#7 are the KLINIK rows.
- At 110 baud, all four switches are OFF. At the other rates, #3 (CTY)
  and #7 (KLINIK) are ON, and #2 and #4 are OFF.
- CONDEF.M80 has `RUNFP = 300`, `TTYSW = 300`, `SMSTS = 301`,
  `BOOTSW = 301`, `CARRIER = 302`, `NONXMEM = 100` (bit 6 of 301),
  `ARBRESP = 20` (bit 4) and `DATACK = 1` (bit 0) **[its]**. These
  agree with this table.
- E129 half 2 (CSL4) makes `CSL4 DATA ACK H`. `CSL3 CSL REG RD 0 L`
  (pin 13) clears it. So a read of a port in 0..77 clears DATA ACK.

### 2.6 Read 200-203

The 8251s give the data and the status (section 1.11). No other source
drives the bus for these ports.

## 3. 8080 interrupt, INTA, 8251 wiring, baud rate

### 3.1 INT and related 8080 pins (CSL2 E24)

| 8080 pin | Net | Source |
|---|---|---|
| INT (14) | E23 74LS32 pin 3 | OR(`CSL2 R RDY H`, E23 pin 11) |
| | E23 pin 11 | OR(`CSL9 TEST INT H`, `CSL9 R RDY H`) |
| | `CSL2 R RDY H` | CTY 8251 E42 RxRDY (pin 14) |
| | `CSL9 R RDY H` | KLINIK 8251 E6 RxRDY (pin 14) |
| | `CSL9 TEST INT H` | E28 74S04 inverse of `CSL9 TEST INT L`, which has a 1 kOhm pull-up (E5) and goes only to test socket XE17 pin 4. Normally low |
| INTE (16) out | `CSL2 INT EN H` | goes only to XE17 pin 1 |
| HOLD (13) | `CSL9 8 HOLD H` | E71 inverse of `CSL9 8 HOLD L` (pull-up, XE17 pin 2). Normally low |
| WAIT (24) out | `CSL2 8 WAIT H` | XE17 pin 9 only |
| READY (23) | 8224 READY | 8224 RDYIN = `CSL2 RDY IN H` (pull-up, XE17 pin 3) |
| RESET (12) | 8224 RESET | 8224 RESIN = `CSL5 PANEL RESET L` |

Nothing else drives INT: no TxRDY, no `CSL4 10 INT H` and no timer. A
note on CSL9 says "XE17 IS NOT USED, SOCKET IS FOR GR TEST".

### 3.2 Interrupt acknowledge

- 8228 E50 (CSL2): INTA pin 23 goes to +12.0 V through R32 1 kOhm.
  BUSEN pin 22 goes to a short stub (U5).
- The Intel 8228 data sheet gives the next rule; the drawing does not.
  If INTA connects to +12 V through 1 kOhm, the 8228 puts RST 7
  (377 octal) on the data bus during interrupt acknowledge **[manual]**
  (98-153B, page 5-8).
- No other driver on the drawings answers INTA. So the instruction is
  RST 7 **[manual]** (98-153B, page 5-8; the wiring of MP00540 CSL2).

### 3.3 8251 wiring

| Pin | CTY E42 (CSL2) | KLINIK E6 (CSL9) |
|---|---|---|
| D0-D7 | `CSL CSL BUS 0-7 H` | same |
| C/D (12) | `-CSL2 ADR 0 L` (= A0 H) | same |
| CS (11) | `CSL3 USART 1 EN L` | `CSL3 USART 2 EN L` |
| RD (13) / WR (10) | `CSL2 CSL REG RD L` / `CSL2 CSL REG WRT L` | same |
| RESET (21) | `CSL9 USART CLR H` | same |
| CLK (20) | 34702 E4 S2 (pin 1) | 34702 E11 S2 (pin 1) |
| TxC (9), RxC (25) | both to 34702 E4 Y (pin 10; the CSL2 print looks like "18", but the part has 16 pins and CSL9 reads 10) | both to 34702 E11 Y (pin 10) |
| CTS (17) | GND | GND |
| DSR (22) | no connection | no connection |
| DTR (24), RTS (23) | no connection | no connection |
| TxRDY (15), TxEMPTY (18), SYNDET (16) | no connection | no connection |
| RxRDY (14) | `CSL2 R RDY H` -> INT | `CSL9 R RDY H` -> INT |
| RxD (3) | `CSL9 TERMINAL SI H` (E124 1489L from `CSL8 TERMINAL REC DATA L`) | `CSL9 REM DIAG SI H` (E117 7414 from `CSL8 REM DIAG DATA B L`) |
| TxD (19) | `CSL2 SO H` -> E182 1488 -> `CSL9 TERMINAL XMIT DATA L` | `CSL9 SO H` -> E22 -> E182 1488 (EIA) and E110 7437 (TTL) REM DIAG XMT DATA |

- Line outputs on CSL9: `CSL9 TERMINAL RTS H` and `CSL9 TERMINAL DTR H`
  are 1488 gates with their inputs on GND. So they are always asserted.
  `CSL9 REM DIAG RTS H` is the same.
- The KLINIK DTR comes from port 101 bit 3 (section 1.3).
- Carrier inputs: E124 makes `CSL9 TERMINAL CARRIER H` from
  `CSL8 TERMINAL CARRIER L`. `CSL9 CARRIER H` is
  `CSL8 EIA REM DIAG CARRIER L` (E124) OR `CSL8 TTL REM DIAG CARRIER L`
  (E131). Port 302 reads both.

### 3.4 Clocks of the 8080 and the 8251s

- The Y2 14.746 MHz crystal is on 8224 E35 XTAL1/XTAL2 (C38 10 pF). The
  8224 outputs PH1/PH2 go to the 8080. 8224 PH2 TTL (pin 6) is
  `CSL2 PH2 H`.
- 8224 OSC (pin 12) clocks E72 74LS161.
  - E72 has D8 = GND and D2 = GND. D4 and D1 are `CSL2 2.45 MHZ H`,
    which is its own QD output.
  - LOAD is E65 NAND(QD pin 11, QB pin 13). CLR, ENP and ENT are on
    +3VA.
  - The wiring is **[manual]** (MP00540 CSL2, E72 and E65). The 74LS161
    has a synchronous load and a count order (U9).
  - So the counter counts 5, 6, 7, 8, 9, 10 and then loads 5 again: it
    divides by 6. QD is `CSL2 2.45 MHZ H` = 14.7456 MHz / 6 =
    2.4576 MHz.
- The 8080 clock: by the 8224 data sheet, PH1/PH2 = crystal / 9 =
  1.6384 MHz, which gives a state of 610 ns **[manual]** (98-153B,
  page 5-2; not on the drawing).
- 34702 E4 (CTY) and E11 (KLINIK) have CLK IN (5) = `CSL2 2.45 MHZ H`
  and CLK EN (4) = GND. Their XTAL pins are open.

### 3.5 Baud rate

The DIP switches connect directly to the rate inputs of the 34702. The
8080 cannot read or set the rate.

- CTY E4 (CSL2): R0 (11) = E10 #6, R1 (12) = E10 #5, R2 (13) = E10 #4,
  R3 (14) = E10 #3. Each input has a 1 kOhm pull-up (E5). A switch that
  is ON connects the input to GND.
- KLINIK E11 (CSL9): R0..R3 come from E10 #8, #7, #2, #1. The order of
  the individual wires is not traced (U7).

CTY table (CSL2, "CONSOLE TERMINAL"):

| Baud | E10 #3 | #4 | #5 | #6 | E173 #2 | E173 #3 |
|---|---|---|---|---|---|---|
| 110 | OFF | OFF | OFF | OFF | OFF | OFF |
| 150 | ON | OFF | OFF | OFF | OFF | ON |
| 300 (* LA36) | OFF | ON | OFF | OFF | OFF | ON |
| 600 | OFF | OFF | OFF | ON | OFF | ON |
| 1200 (*** LA120) | OFF | OFF | ON | OFF | OFF | ON |
| 1800 | ON | OFF | ON | OFF | OFF | ON |
| 2400 | ON | ON | OFF | OFF | OFF | ON |
| 4800 | OFF | ON | ON | OFF | OFF | ON |
| 9600 | ON | ON | ON | OFF | OFF | ON |

KLINIK table (CSL9, "REMOTE DIAGNOSIS"; * = normal factory setting at 300):

| Baud | E10 #1 | #2 | #7 | #8 | E173 #4 | E173 #7 |
|---|---|---|---|---|---|---|
| 110 | OFF | OFF | OFF | OFF | OFF | OFF |
| 150 | ON | OFF | OFF | OFF | OFF | ON |
| 300 * | OFF | ON | OFF | OFF | OFF | ON |
| 600 | OFF | OFF | OFF | ON | OFF | ON |
| 1200 | OFF | OFF | ON | OFF | OFF | ON |
| 1800 | ON | OFF | ON | OFF | OFF | ON |
| 2400 | ON | ON | OFF | OFF | OFF | ON |
| 4800 | OFF | ON | ON | OFF | OFF | ON |
| 9600 | ON | ON | ON | OFF | OFF | ON |

E173 #2/#3 (CTY) and #4/#7 (KLINIK) are the switches that port 300
reads in bits 6/7 and 4/5 (section 2.5). The 8080 uses them for the
8251 mode: the character length and the stop bits **[its]** (hcore.m80,
`INITIALIZE UARTS`, the code before `OUT CTYCTL`).

## 4. KS10 clock (CSL1, CSL5, CSLA)

- CSL1 T1 is a "26.666 MHz CRYSTAL OSC". Its output goes to the input
  3-DA of E27 74LS153.
- E27 (one section) has SEL pin 2 = `-CSL6 MAINT ENB H` (pull-up R19)
  and SEL pin 14 = `-CSL1 MARGIN SEL\#400\ H` (pull-up E89). Its inputs
  are:
  - 0-DA and 1-DA (pins 10, 11 tied): `CSL6 CLK 0 H` (port 205 bit 7).
  - 2-DA: `CSL1 MARGIN CLK\#400\ H`, the margin clock of the backplane.
  - 3-DA: the 26.666 MHz oscillator.
- In normal operation, both selects are high, and E27 selects the
  oscillator.
- If port 205 bit 6 is 1, MAINT ENB L is low, and E27 selects input 0
  or 1. Then the 8080 clocks the KS10 with writes of 205 bit 7.
- E27 YA clocks both halves of E14 74S74.
  - Half 2 (pins 12/11/9/8) has D = `CSL1 MASTER R CLK (0) H` (half 1
    pin 5). Its Q pin 9 is `CSL1 MASTER T CLK (1) H`.
  - Half 1 (pins 2/3/5) has D = the Q-bar output of half 2 (pin 8). Its
    pin 5 is `CSL1 MASTER R CLK (1) L`.
  - The two halves are a 2-stage Johnson ring, which divides by 4. The
    MASTER T and MASTER R clocks have a period of 4 x 37.5 ns = 150 ns
    (6.67 MHz). They are 37.5 ns apart **[manual]** (MP00540 CSL1, E27
    and E14; a reading of the wiring).
- The T and R clocks to the boards go through the PDLT delay lines E38,
  E31, E9, E26 and E2, and through 74S37 drivers
  (`CSL1 T CLK CRA/CRM/DPE/DPM/...`, `CSL1 R CLK ...`).
- The delay lines are drawn "15-30 NS". Their taps are set at the
  factory ("NOTE 1: FACTORY ADJUSTMENT ONLY!").
- CSL5 gates the microcycle, so the microcycle has no fixed length. E29
  74S74 (CLK `CSL1 R CLK H`) makes `CSL5 ENABLE (1) H/L` from E34 74S64
  (AND-OR-INVERT). The terms of E34 are:
  - `SINGLE CLK (1)`;
  - `FS (1)`;
  - `PAGE FAIL START (1)`;
  - the AND of E70(`CLK RUN H`, `ENABLE (0) H`, `CSL3 PE (0) H`),
    `-CSL5 WRT DLY H`, `-CSL5 READ DLY H` and
    `CSL5 T COUNT DONE (1) H`.
- `T COUNT DONE` comes from two parts. The first is E15 74LS153, which
  the CRAM T field selects (`-CRA6 T00 L`, `-CRA6 T01 L` through
  E28/E44). The second is the E16 74LS74 "+2" counter, which
  `CSL1 R CLK H` clocks.
- So the T field of a microinstruction sets its length in 150 ns master
  periods. The manual gives 2 + T periods for T = 0 to 3 **[manual]**
  (EK-OKS10-TM-002 5.2.1; [`time.md`](time.md)).
- The 8080 crystal (14.746 MHz, CSL2) and the KS10 oscillator
  (26.666 MHz, CSL1) are separate. No drawing shows a phase or frequency
  relation between them.

## 5. 8080 memory decode (CSL2 rev E)

| Item | Wiring |
|---|---|
| PROM select | E36 74LS138: A/B/C = A11/A12/A13; G1 (6) = `CSL2 8 ENB H`; G2A (4) = `CSL2 PROM RD L` (8228 MEMR, pin 24); G2B (5) = GND |
| PROMs (2716) | Y0 `CSL2 2K L` -> E81 OE (pin 20) = 000000-003777; Y1 `4K L` -> E73 = 004000-007777; Y2 `6K L` -> E58 = 010000-013777; Y3 `8K L` -> E18 = 014000-017777 (octal). CE (pin 18) = GND. A0-A10 to all four. Y4-Y7 (A13 = 1) unused |
| RAM select | E65 74LS00 NAND(`CSL2 8 ENB H` (pull-up E5), `CSL2 ADR 13 H`) -> CHIP EN (pin 8) of both 2114 (E88: data bits 0-3, E80: bits 4-7). Drawn speed "450ns" |
| RAM address | A0-A9 only (2114 address pins in a permuted order, which does not matter) |
| RAM write | WR EN (pin 10) = `CSL2 RAM WRT L` (8228 MEMW, pin 26) |
| A14, A15 | 8080 pins 39 and 36: no wire drawn |
| `CSL2 8 ENB H` | 1 kOhm pull-up, otherwise only test socket XE17 pin 5. Normally high |

Consequences **[manual]** (MP00540 CSL2, E24, E36 and E65; a reading
of the wiring):

- ROM: 8 KiB at 000000-017777. A14 and A15 are not decoded, so the ROM
  repeats at each address with A13 = 0: 040000-057777, 100000-117777,
  140000-157777.
- RAM: 1 KiB at 020000-021777. It repeats at each address with A13 = 1:
  8 copies in 020000-037777, and again in 060000-077777, 120000-137777,
  160000-177777.
- MEMR and the memory cycle do not qualify the RAM chip enable. The chip
  enable is on whenever A13 = 1. The 2114 drives the bus when its WE is
  high.
- During IN and OUT, the port number is on A8-A15 and on A0-A7. So the
  ports with bit 5 set (040-077, 140-177, 240-277, 340-377) also enable
  the RAM. The program does not use these ports.
- CONDEF.M80 has `RAMST = 8192.` (020000 octal) **[its]**, which
  agrees.

## 6. Check of the read polarity against the 8080 program

Source: `3rdparty/its/src/kshack/*.m80` (rank 1) **[its]**. Each row
gives the port, what the program does, and the result from the drawing.

| Port (symbol) | Program (file, label) | Drawing (section 2) | Agrees |
|---|---|---|---|
| 0-3, 103 (D2835..D0003) | `IN`, then `CMA` (subrtn.m80, `RDATP`; cmds.m80, `READC`); 103 then `ANI 17` | NOT R DATA; 103 bits 4-7 are not data | yes |
| 102 (R.BUSY) | `CMA`, `ANI 60` = I/O BUSY, MEM BUSY (subrtn.m80, `RPTPAR`) | 102 bit 4 R I/O BUSY, bit 5 R MEM BUSY, inverted | yes |
| 101 (REFERR) | `CMA`, `ANI 1` (subrtn.m80, `RPTPAR`); hcore.m80, `N3`, "TRUE .LO." | 101 bit 0 NOT MMC9 REF ERR B | yes |
| 100 (SMPAR) | `CMA` "FIX THE HARDWARE INVERSION" (subrtn.m80, `HRDERR`) | 100 inverted | yes |
| 300 (TTYSW/RUNFP) | `CMA` (hcore.m80, the UART setup after `CLRLP`); bit 3 HALT LOOP "TRUE .LO." (hcore.m80, `N2`); bit 2 RUN "TRUE LO" (cmds.m80, `SICMD`); bit 0 CONTINUE after `CMA` (cmds.m80, `DNF`) | bits 3/2/0 = NOT HALT LOOP/RUN/CONTINUE | yes |
| 301 (SMSTS/BOOTSW) | `CMA` (subrtn.m80, `BUSRESP`); bit 1 BOOT "TRUE .LO." (hcore.m80, `SYSUP1`); bit 3 parity error "TRUE .LO." (hcore.m80, `N1`); bit 2 console enable "LO if enabled" (hcore.m80, `END.USR`); bit 7 minus = 10 interrupt pending (hcore.m80, `LIVE10`) | bit 1 NOT(inverted BOOT L), bit 3 NOT PE(1), bit 2 NOT CONSOLE ENABLE, bit 7 NOT 10 INT | yes |
| 302 (CARRIER) | `ANI 1`; high = carrier false -> HANGUP (hcore.m80, `N00`) | bit 0 NOT CSL9 CARRIER H | yes |

No read in this list contradicts the drawing. The port symbols of
CONDEF.M80 (sections 0.2 and 2.3-2.5) also agree.

## 7. Unclear items (U1 to U10)

- U1: E108 (CSL3) pins 4 and 5 (G2A, G2B). Two lines continue the net
  of E169 pins 4 and 5, which is `CSL2 CSL REG WRT L`. Section 1.1 uses
  this reading. A small doubt remains in the reading of these two lines.
- U2: port 100 bits 0 and 1. No element on CSL1-CSLD uses them. The
  trace of the drawings found only E138, E151, E142 and E145.
- U3: does a write to port 101 end the power-up reset? Section 1.2
  says that it likely does.
  - `CSL3 CSL REG WRT 100 L` (E169 Y0) also responds to port 101. The
    E145 PRE on CSL5 uses this signal.
  - This reading follows from the wiring. No note on the drawing states
    it, and no measurement on a KS10 confirms it.
- U4: port 302/303 bits 4-7. No driver was found. Their value depends
  on the input of the 8228 and the 8080 with a floating bus.
- U5: 8228 E50 BUS EN pin 22. The drawing shows a short line with a tick
  mark. Its source is not clear; it is probably GND.
- U6: the exact pulse width of `SINGLE CLK` (206 bit 1). The drawing
  gives the parts, not the timing. The count of each T value comes from
  the manual (section 4).
- U7: KLINIK E11 R0..R3 to E10 #8/#7/#2/#1. The individual crossing
  wires near the pull-ups are not clear. The CTY E4 mapping (#6->R0,
  #5->R1, #4->R2, #3->R3) is clear. The wiring of E4/E11 pin 15
  (R EXT) is not clear.
- U8: duplicate element numbers.
  - CSL4 labels the port-204 register "6 D FF 74LS174 E156". CSL6
    labels the register of port 205 bits 6/7 "4 D FF 74LS175 E156".
    Both labels say E156.
  - The 206 bit 0 flop on CSL5 (74LS74, pins 1-6) reads "E48" or "E40".
    The last glyph is not clear. CSL5 also has a 74S175 E48 (SINGLE CLK,
    T COUNT DONE). CSL1 has a 74LS74 E40 that uses only pins 8-13. So
    "E40" fits better.
- U9: these facts come from data sheets, not from the drawing:
  - the 74LS170 location numbers (0 and 2);
  - the outputs of the 8097 (non-inverting), 74LS353 and 74LS258
    (inverting);
  - the pin numbers of the 74LS353 and 74LS258 (section 2.2);
  - the synchronous load and the count order of the 74LS161 E72
    (section 3.4).

  The drawing shows bubbles only on the LS353/LS258 outputs and on the
  8646 bus pins.
- U10: the gate between `CSL3 CSL REG WRT 114 L` and E135 (section 1.4).
  Its label reads E100 or E108. E108 is the 74LS138 on the same sheet.
  CSL4 has a 74S08 E100.
