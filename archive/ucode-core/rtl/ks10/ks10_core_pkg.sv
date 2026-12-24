// Shared helpers of the first core (docs/pl-core.md, "Parts of the core").
//
// Bit numbers:
// - A 36-bit word is [35:0]: DEC bit k is bit 35-k.
// - A value of the 2901 unit is [39:0]: DEC bit k (-2 to 37) is bit 37-k,
//   so bit -2 is 39, bit 00 is 37, bit 35 is 2 and bit 37 is 0. DP is
//   [37:2] of Y (emu/ks10-core-uop, alu.rs, `word`).
// - SCAD, SC and FE are [9:0]: SCAD bit 0k is bit 9-k.
package ks10_core_pkg;

  // TICK_MODE of the time base (ks10_time; decision 36 of
  // docs/pl-core.md): the event of the counters. The values 0 and 3 are
  // off: no event.
  localparam logic [1:0] TICK_DEVICE = 2'd1;  // device time: each microcycle
  localparam logic [1:0] TICK_WALL = 2'd2;    // wall clock: each clock

  // The D input of the 2901 unit for a 36-bit word: two copies of bit 00
  // at the left, two 0 bits at the right [manual] (M8620-0-DPE1 rev A1,
  // E505 D0-D3; M8620-0-DPE2 rev A1, E523 D0-D3).
  function automatic logic [39:0] d_input(input logic [35:0] w);
    return {w[35], w[35], w, 2'b00};
  endfunction

  // DBM input 1, BYTES [manual] (M8621-0-DPM1 and DPM2 rev B): DEC bit b
  // (0 to 34) is SCAD bit 1 + b mod 7. Bit 35 is 0 here; the users add DP 35.
  function automatic logic [35:0] bytes(input logic [9:0] scad);
    logic [35:0] v;
    v = '0;
    for (int b = 0; b < 35; b++) v[35-b] = scad[8-(b%7)];
    return v;
  endfunction

  // The highest PI level (1 is the highest) of a 7-bit mask in which level n
  // is bit 7-n; 0 if the mask is 0: a 74148 [manual] (M8620-0-DPEB rev B, E147).
  function automatic logic [2:0] highest_level(input logic [6:0] mask);
    logic [2:0] l;
    l = 3'd0;
    for (int n = 7; n >= 1; n--) if (mask[7-n]) l = 3'(n);
    return l;
  endfunction

endpackage
