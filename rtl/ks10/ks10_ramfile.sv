/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The RAM file and its address ([manual] DPE6, DPE7, DPE8; docs/pl-core.md, "Parts of
// the core"). The reference is emu/ks10-core-uop, `Machine::ram_address`.
//
// The RAM file is distributed RAM: a microcycle reads the old word, and the
// new word loads at its end. One address serves the read and the write of a
// microcycle. For RAMADR 7, the read takes the DBM word with DP before the
// clock from the register of ks10_core (`dbm_rd`), and the write takes it
// from the 2901 unit (`dbm`); at the end of each word that reads the RAM
// file there, the two are the same (decision 26 of docs/pl-core.md).
//
// While the core is stopped, the write address is the address of the port
// of the PS. The read of the core keeps its own address, so no multiplexer
// enters its path. The PS reads through a read port of its own at the port
// address, which comes from registers of the register block (decision 22
// of docs/pl-core.md). So no path from the state of the core reaches the
// read data of the PS through an address: the read data changes only at a
// write of the RAM file.
//
// Sources. A comment that names a sheet and its chips reads that drawing of
// MP00540 [manual]: M8620-0-DPE5 rev A1, DPE6, DPE7
// and DPE8 rev B.
module ks10_ramfile
  import ks10_ucode_pkg::*;
#(
    parameter logic [35:0] FILL_WORD = 36'h0
) (
    input  logic        clk,
    input  logic        ce,
    input  logic        we,           // FMWRITE or RAMFILE WRITE, not a page fail
    input  logic [35:0] wdata,        // the DBus
    input  logic [2:0]  ramadr,
    input  logic [5:0]  acalu,
    input  logic [3:0]  acn,
    /* verilator lint_off UNUSEDSIGNAL */
    input  logic [35:0] dbm,          // the DBM word: RAMADR 7 takes 10 bits
    input  logic [35:0] dbm_rd,       // the same for the read
    /* verilator lint_on UNUSEDSIGNAL */
    input  logic [3:0]  ac,
    input  logic [3:0]  xr,
    input  logic        xr_prev,
    input  logic [2:0]  cur_block,
    input  logic [2:0]  prev_block,
    input  logic        ac_ref,
    input  logic        vma_previous,
    input  logic [9:0]  vma_ram,      // VMA 26-35 [manual] (DPE5 E318, E324)
    input  logic        busy,         // a microcycle is in progress
    // The port of the PS, while the core is stopped.
    input  logic        port_we,
    input  logic [9:0]  port_address,
    input  logic [35:0] port_data,
    output logic [35:0] port_rdata,
    output logic [9:0]  address,      // the write address
    output logic [35:0] rdata
);
  (* ram_style = "distributed" *) logic [35:0] ram[1024] = '{default: FILL_WORD};

  logic [9:0] base, ra;
  always_comb begin
    case (ramadr)
      3'd0: base = {3'b000, cur_block, ac};
      // A 74LS181 combines AC and ACN: ACALU 25 gives ACN, 62 AC+N without a
      // carry into the block [manual] (DPE6). The model stops for the other
      // functions (`Machine::ram_address`).
      3'd1: base = {3'b000, cur_block, acalu == 6'o25 ? acn : ac + acn};
      3'd2: base = {3'b000, xr_prev ? prev_block : cur_block, xr};
      3'd4:
      base = ac_ref ? {3'b000, vma_previous ? prev_block : cur_block, vma_ram[3:0]}
                    : {1'b1, vma_ram[8:0]};
      3'd6: base = vma_ram;
      default: base = 10'd0;  // RAMADR 3 and 5: the model stops
    endcase
  end
  // #: DBM bits 26-28 and 11-17 [manual] (DPE6), with the DBM select of the
  // word (`Machine::ram_address`).
  assign address = ramadr == 3'd7 ? {dbm[35-26:35-28], dbm[35-11:35-17]} : base;
  assign ra = ramadr == 3'd7 ? {dbm_rd[35-26:35-28], dbm_rd[35-11:35-17]} : base;

  logic [9:0] wa;
  assign wa = busy ? address : port_address;
  assign rdata = ram[ra];
  assign port_rdata = ram[port_address];

  always_ff @(posedge clk) begin
    if (busy ? ce && we : port_we) ram[wa] <= busy ? wdata : port_data;
  end
endmodule
