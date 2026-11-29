/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The RAM file and its address ([manual] DPE6, DPE7, DPE8; docs/pl-core.md, "Parts of
// the core"). The reference is emu/ks10-core-uop, `Machine::ram_address`.
//
// The RAM file is distributed RAM: a microcycle reads the old word, and the
// new word loads at its end. One address serves the read and the write.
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
    input  logic [9:0]  num_low,      // # bits 08-17, the RAMADR 7 address
    input  logic [3:0]  ac,
    input  logic [3:0]  xr,
    input  logic        xr_prev,
    input  logic [2:0]  cur_block,
    input  logic [2:0]  prev_block,
    input  logic        ac_ref,
    input  logic        vma_previous,
    input  logic [9:0]  vma_ram,      // VMA 26-35 [manual] (DPE5 E318, E324)
    // The write port of the PS, while the core is stopped.
    input  logic        port_we,
    input  logic [9:0]  port_address,
    input  logic [35:0] port_data,
    output logic [9:0]  address,
    output logic [35:0] rdata
);
  (* ram_style = "distributed" *) logic [35:0] ram[1024] = '{default: FILL_WORD};

  always_comb begin
    case (ramadr)
      3'd0: address = {3'b000, cur_block, ac};
      // A 74LS181 combines AC and ACN: ACALU 25 gives ACN, 62 AC+N without a
      // carry into the block [manual] (DPE6). The microcode uses 62 only
      // [microcode] (USED_* of rtl/gen/ks10_ucode_pkg.sv).
      3'd1: address = {3'b000, cur_block, acalu == 6'o25 ? acn : ac + acn};
      3'd2: address = {3'b000, xr_prev ? prev_block : cur_block, xr};
      3'd4:
      address = ac_ref ? {3'b000, vma_previous ? prev_block : cur_block, vma_ram[3:0]}
                       : {1'b1, vma_ram[8:0]};
      3'd6: address = vma_ram;
      // #: DBM bits 26-28 and 11-17 [manual] (DPE6). Each word of the microcode
      // with RAMADR 7 has DBM 7 (#,,#) [microcode] (USED_* of
      // rtl/gen/ks10_ucode_pkg.sv), so this is # bits 08-17 (decision 12).
      3'd7: address = num_low;
      default: address = 10'd0;  // RAMADR 3 and 5: not in the microcode [microcode]
    endcase
  end

  assign rdata = ram[address];

  always_ff @(posedge clk) begin
    if (ce) begin
      if (we) ram[address] <= wdata;
    end else if (port_we) begin
      ram[port_address] <= port_data;
    end
  end
endmodule
