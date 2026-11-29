/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The RAM file and its address ([manual] DPE6, DPE7, DPE8; docs/pl-core.md, "Parts of
// the core"). The reference is emu/ks10-core-uop, `Machine::ram_address`.
//
// The RAM file is distributed RAM: a microcycle reads the old word, and the
// new word loads at its end. One address serves the read and the write of a
// microcycle. While the core is stopped, the write address is the address
// of the port of the PS, and the PS reads at that address (the second read
// port of the dual-port RAM; decision 22 of docs/pl-core.md). The read of
// the core keeps its own address, so no multiplexer enters its path.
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
    output logic [9:0]  address,
    output logic [35:0] rdata
);
  (* ram_style = "distributed" *) logic [35:0] ram[1024] = '{default: FILL_WORD};

  always_comb begin
    case (ramadr)
      3'd0: address = {3'b000, cur_block, ac};
      // A 74LS181 combines AC and ACN: ACALU 25 gives ACN, 62 AC+N without a
      // carry into the block [manual] (DPE6). The model stops for the other
      // functions (`Machine::ram_address`).
      3'd1: address = {3'b000, cur_block, acalu == 6'o25 ? acn : ac + acn};
      3'd2: address = {3'b000, xr_prev ? prev_block : cur_block, xr};
      3'd4:
      address = ac_ref ? {3'b000, vma_previous ? prev_block : cur_block, vma_ram[3:0]}
                       : {1'b1, vma_ram[8:0]};
      3'd6: address = vma_ram;
      // #: DBM bits 26-28 and 11-17 [manual] (DPE6), with the DBM select of the
      // word (`Machine::ram_address`).
      3'd7: address = {dbm[35-26:35-28], dbm[35-11:35-17]};
      default: address = 10'd0;  // RAMADR 3 and 5: the model stops
    endcase
  end

  logic [9:0] wa;
  assign wa = busy ? address : port_address;
  assign rdata = ram[address];
  assign port_rdata = ram[wa];

  always_ff @(posedge clk) begin
    if (busy ? ce && we : port_we) ram[wa] <= busy ? wdata : port_data;
  end
endmodule
