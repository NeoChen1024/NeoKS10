// The logic of step P6 (docs/core.md) without the cells of the FPGA: the core
// with its bridge, its registers, and the lamps of the front panel. tb/core/tb_pl.cpp and
// rtl/core/pdp10_top.sv use it.
/* verilator lint_off ASCRANGE */  // lamp 0 is the first one
module pdp10_pl
  import pdp10_pkg::*;
#(
    parameter logic [31:0] BUILD    = 32'h0,
    parameter int          CLK_MHZ  = 100,
    parameter int          SET_BITS = 10
) (
    input logic clk,
    input logic rst,

    input  logic [19:0] s_awaddr,
    input  logic [11:0] s_awid,
    input  logic        s_awvalid,
    output logic        s_awready,
    input  logic [31:0] s_wdata,
    input  logic        s_wlast,
    input  logic        s_wvalid,
    output logic        s_wready,
    output logic [11:0] s_bid,
    output logic        s_bvalid,
    input  logic        s_bready,
    input  logic [19:0] s_araddr,
    input  logic [11:0] s_arid,
    input  logic [ 3:0] s_arlen,
    input  logic        s_arvalid,
    output logic        s_arready,
    output logic [31:0] s_rdata,
    output logic [11:0] s_rid,
    output logic        s_rlast,
    output logic        s_rvalid,
    input  logic        s_rready,
    output logic        irq,

    output logic        arvalid,
    input  logic        arready,
    output logic [31:0] araddr,
    input  logic        rvalid,
    input  logic [63:0] rdata,
    input  logic [ 1:0] rresp,
    input  logic        rlast,
    output logic        awvalid,
    input  logic        awready,
    output logic [31:0] awaddr,
    output logic        wvalid,
    input  logic        wready,
    output logic [63:0] wdata,
    input  logic        bvalid,
    input  logic [ 1:0] bresp,

    // The brightness of the lamps, for the picture (panel_lamps.sv).
    input  logic       pix_clk,
    input  logic       pix_blank,
    input  logic [7:0] pix_a,
    output logic [7:0] pix_q
);
  logic bus_error;
  always_ff @(posedge clk) bus_error <= !rst && (bus_error || bvalid && bresp != 0);
  logic rst_core, run, start, stopped, stop_instr, st_we, clr;
  logic [31:0] limit, done, base;
  logic [8:0] dirty;
  logic [30:0] pc_word;
  logic [7:0] st_a;
  word_t st_d, st_q, io_d, io_word;
  logic [11:0] mem_pages;
  phys_t clr_a;
  logic [10:0] clr_n;
  logic io_req, io_write, io_byte, io_done, io_bad, rec_valid;
  logic [21:0] io_a;
  record_t rec;
  view_t view;
  logic [31:0] panel;
  logic [7:0] lamp_a, lamp_q;
  logic [0:panel_pkg::LAMPS-1] lamps;
  panel_signals signals (.ps(panel), .*);
  panel_lamps brightness (.a(lamp_a), .q(lamp_q), .*);
  // Two ways of 8 words for each number of a set.
  pdp10_regs #(.BUILD(BUILD), .CLK_MHZ(CLK_MHZ), .CACHE_LOG2(SET_BITS + 4)) regs (.*);
  pdp10_cpu #(.SET_BITS(SET_BITS)) cpu (.rst(rst_core), .rst_mem(rst), .*);
endmodule
