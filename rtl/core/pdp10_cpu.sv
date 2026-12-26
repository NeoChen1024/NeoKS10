// The pipelined core with its memory bridge (docs/core.md). The PS sees the
// core as stopped only if all stores are in its memory.
module pdp10_cpu
  import pdp10_pkg::*;
#(
    parameter logic BYPASS   = 1'b1,
    parameter logic AHEAD    = 1'b1,
    parameter logic TARGETS  = 1'b1,
    parameter int   SET_BITS = 10
) (
    input logic clk,
    input logic rst,      // of the core; the cache keeps its content
    input logic rst_mem,  // of the bridge, with the memory port

    input  logic       run,
    input  logic       start,
    output logic       stopped,
    output logic       stop_instr,
    input  logic [31:0] limit,
    output logic [31:0] done,
    output logic [ 8:0] dirty,
    output logic [30:0] pc_word,
    input  logic       st_we,
    input  logic [7:0] st_a,
    input  word_t      st_d,
    output word_t      st_q,

    input  logic [31:0] base,
    input  logic [11:0] mem_pages,
    input  logic        clr,
    input  phys_t       clr_a,
    input  logic [10:0] clr_n,

    output logic        io_req,
    output logic        io_write,
    output logic        io_byte,
    output logic [21:0] io_a,
    output word_t       io_d,
    input  logic        io_done,
    input  logic        io_bad,
    input  word_t       io_word,

    output logic    rec_valid,
    output record_t rec,
    output view_t   view,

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
    input  logic        bvalid
);
  logic im_en, im_hit, dm_en, dm_hit, dm_way;
  logic i_req, i_first, i_done, i_bad, d_req, d_store, d_done, d_bad, d_way, filling;
  logic wm_en, wm_hit, wm_way, wm_ok, core_stopped, idle;
  logic drops, drops_all;
  logic [16:0] drops_a;
  phys_t im_a, dm_a, i_a, d_a, wm_a;
  word_t im_d, dm_d, i_word, d_word, wm_d;
  assign stopped = core_stopped && idle;
  pdp10_core #(.BYPASS(BYPASS), .AHEAD(AHEAD), .TARGETS(TARGETS)) core (.stopped(core_stopped), .*);
  pdp10_mem #(.SET_BITS(SET_BITS)) mem (.rst(rst_mem), .*);
endmodule
