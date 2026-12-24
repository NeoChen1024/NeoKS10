/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The system of steps R1c to R2f (docs/pl-core.md): the register block on
// M_AXI_GP0 (ks10_regs), the core (ks10_core), the guest memory of
// MEM_WORDS words in block RAM (ks10_gmem), and the signature and trace
// (ks10_sig). It is the design
// under the PS7 (ks10_top) and the top of the Verilator model
// (tb/ks10/tb_ks10_sys.cpp).
//
// The instance names are part of the timing constraints of fpga/ks10:
// the core is `core` with `i_seq` and `i_time` in it, the memory `mem`, the
// register block `regs` and the signature `sig`.
//
// The time base of the core (decisions 36 and 62 of docs/pl-core.md):
// TICK_MODE and the increments are registers of the register block, which
// the PS writes. After the configuration they give device time at 40 ns,
// the default of the model (docs/time.md). The block reads the live
// counters of the core and gives the store of the four counters.
module ks10_sys #(
    parameter logic [31:0] BUILD        = 32'h0,
    parameter logic [39:0] FILL         = 40'h0,
    parameter int          CYCLE_CLOCKS = 3,
    parameter string       CRAM_FILE    = "rtl/gen/ks10_cram.mem",
    parameter string       DROM_FILE    = "rtl/gen/ks10_drom.mem"
) (
    input  logic        clk,
    input  logic        rst,
    input  logic [19:0] awaddr,
    input  logic [11:0] awid,
    input  logic [3:0]  awlen,
    input  logic        awvalid,
    output logic        awready,
    input  logic [31:0] wdata,
    input  logic [3:0]  wstrb,
    input  logic        wlast,
    input  logic        wvalid,
    output logic        wready,
    output logic [11:0] bid,
    output logic [1:0]  bresp,
    output logic        bvalid,
    input  logic        bready,
    input  logic [19:0] araddr,
    input  logic [11:0] arid,
    input  logic [3:0]  arlen,
    input  logic        arvalid,
    output logic        arready,
    output logic [31:0] rdata,
    output logic [11:0] rid,
    output logic [1:0]  rresp,
    output logic        rlast,
    output logic        rvalid,
    input  logic        rready,
    output logic        irq
);
  // The words of the guest memory: the register MEM_WORDS of spec/regmap.toml.
  localparam int MEM_WORDS = int'(ks10_regmap_pkg::MEM_WORDS_RESET);

  // The time base: TICK_MODE and the increments from the register block,
  // the live counters to it, and the store of the four counters.
  logic [1:0] tick_mode;
  logic [19:0] inc_q;
  logic [15:0] inc_r, inc_d;
  logic [11:0] inc_a;
  logic [29:0] inc_b, inc_m;
  logic time_we;
  logic [63:0] time_ns, time_wdata_ns;
  logic [15:0] time_rem, time_wdata_ns_rem;
  logic [11:0] msec, time_wdata_msec;
  logic [29:0] msec_rem, time_wdata_msec_rem;

  logic step, busy, ce, settled, nicond;
  logic mem_req, mem_we, mem_ack;
  logic [21:0] mem_address;
  logic [35:0] mem_wdata, mem_rdata;
  logic cram_we, ram_we, alu_we, flags_we, csl_we, tick, master_reset, pt_we;
  logic [8:0] pt_addr;
  logic [13:0] pt_wdata, pt_rdata;
  logic [10:0] cram_addr;
  logic [107:0] cram_wdata, cram_rdata;
  logic [8:0] drom_addr;
  logic [35:0] drom_rdata, ram_wdata, ram_rdata;
  logic [9:0] ram_addr;
  logic [4:0] alu_index;
  logic [39:0] alu_wdata, alu_rdata;
  logic [3:0] stack_index;
  logic [11:0] stack_rdata;
  logic [17:0] flags_wdata;
  logic [6:0] csl_wdata;
  logic [63:0] cycles, instructions;
  logic [11:0] upc;
  logic [3:0] sp, writes;
  logic [39:0] q;
  logic [35:0] dp, vma, mb, apr_enables, pi, ram_word;
  logic [9:0] sc, fe, ram_address;
  logic [12:0] ir;
  logic [4:0] xr, cycle, e603;
  logic [5:0] blocks;
  logic [8:0] vma_flags;
  logic [17:0] flags;
  logic [7:0] apr_flags, csl;
  logic [21:0] log_mem_address;
  logic [27:0] latches, sig_latches;
  logic [15:0] gmem_addr;
  logic gmem_we;
  logic [35:0] gmem_wdata, gmem_rdata;
  logic [3:0] mem_wait;
  logic [31:0] signature, trace_rdata;
  logic [11:0] trace_addr;
  // The I/O cycles: the request of the core and the answer of the PS.
  logic io_cmd, io_wwait, req_byte, req_wru, req_vector, io_reply, io_reply_latch;
  logic [21:0] req_address;
  logic [2:0] req_level, bus;
  logic [35:0] io_data, io_reply_word;
  // The device stops (decisions 41 to 49): the conditions of the core,
  // the registers of the PS and the answer.
  logic dev_doorbell, dev_due, dev_watch, dev_done, dev_reply, dev_reply_int10, watch_en, sample;
  logic [63:0] stop_time, deadline;
  logic [21:0] watch_addr;
  logic [6:0] bus_req, bus_req_apr;

  /* verilator lint_off UNUSEDSIGNAL */
  logic [17:0] regs_dbg;  // for the formal proof of ks10_regs only
  logic io_hold;  // for the co-simulation of the core only
  logic [114:0] regs_dbg_axi;
  logic early_load;  // for the co-simulation of the core only
  logic [159:0] regs_dbg_hold;  // for the formal proof of ks10_regs only
  logic time_tick;  // for the co-simulation of the core only
  /* verilator lint_on UNUSEDSIGNAL */

  (* keep_hierarchy = "yes" *)
  ks10_regs #(
      .BUILD(BUILD),
      .FILL(FILL),
      .CYCLE_CLOCKS(CYCLE_CLOCKS)
  ) regs (
      .clk,
      .rst,
      .awaddr,
      .awid,
      .awlen,
      .awvalid,
      .awready,
      .wdata,
      .wstrb,
      .wlast,
      .wvalid,
      .wready,
      .bid,
      .bresp,
      .bvalid,
      .bready,
      .araddr,
      .arid,
      .arlen,
      .arvalid,
      .arready,
      .rdata,
      .rid,
      .rresp,
      .rlast,
      .rvalid,
      .rready,
      .irq,
      .step,
      .busy,
      .ce,
      .settled,
      .nicond,
      .cycles,
      .instructions,
      .upc,
      .sp,
      .dp,
      .sc,
      .fe,
      .ir,
      .xr,
      .blocks,
      .vma,
      .vma_flags,
      .cycle,
      .mb,
      .flags,
      .apr_enables,
      .apr_flags,
      .pi,
      .writes,
      .ram_address,
      .mem_address(log_mem_address),
      .ram_word,
      .csl,
      .latches,
      .e603,
      .io_cmd,
      .io_wwait,
      .req_address,
      .req_byte,
      .req_wru,
      .req_vector,
      .req_level,
      .io_data,
      .bus,
      .io_reply,
      .io_reply_word,
      .io_reply_latch,
      .dev_doorbell,
      .dev_due,
      .dev_watch,
      .dev_done,
      .stop_time,
      .deadline,
      .bus_req,
      .watch_en,
      .watch_addr,
      .dev_reply,
      .dev_reply_int10,
      .cram_we,
      .cram_addr,
      .cram_wdata,
      .cram_rdata,
      .drom_addr,
      .drom_rdata,
      .ram_we,
      .ram_addr,
      .ram_wdata,
      .ram_rdata,
      .alu_we,
      .alu_index,
      .alu_wdata,
      .alu_rdata,
      .stack_index,
      .stack_rdata,
      .flags_we,
      .flags_wdata,
      .csl_we,
      .csl_wdata,
      .tick,
      .master_reset,
      .pt_we,
      .pt_addr,
      .pt_wdata,
      .pt_rdata,
      .gmem_addr,
      .gmem_we,
      .gmem_wdata,
      .gmem_rdata,
      .mem_wait,
      .sample,
      .signature,
      .trace_addr,
      .trace_rdata,
      .time_ns,
      .time_rem,
      .msec,
      .msec_rem,
      .tick_mode,
      .inc_q,
      .inc_r,
      .inc_d,
      .inc_a,
      .inc_b,
      .inc_m,
      .time_we,
      .time_wdata_ns,
      .time_wdata_ns_rem,
      .time_wdata_msec,
      .time_wdata_msec_rem,
      .dbg(regs_dbg),
      .dbg_axi(regs_dbg_axi),
      .dbg_hold(regs_dbg_hold)
  );

  (* keep_hierarchy = "yes" *)
  ks10_core #(
      .FILL(FILL),
      .CYCLE_CLOCKS(CYCLE_CLOCKS),
      .CRAM_FILE(CRAM_FILE),
      .DROM_FILE(DROM_FILE),
      .MEM_WORDS(MEM_WORDS)
  ) core (
      .clk,
      .step,
      .busy,
      .mem_req,
      .mem_we,
      .mem_address,
      .mem_wdata,
      .mem_ack,
      .mem_rdata,
      .io_reply,
      .io_reply_word,
      .io_reply_latch,
      .deadline,
      .bus_req,
      .watch_en,
      .watch_addr,
      .dev_reply,
      .dev_reply_int10,
      .cram_we,
      .cram_addr,
      .cram_wdata,
      .cram_rdata,
      .drom_raddr(drom_addr),
      .drom_rdata,
      .ram_we,
      .ram_addr,
      .ram_wdata,
      .ram_rdata_ps(ram_rdata),
      .alu_we,
      .alu_index,
      .alu_wdata,
      .pt_we,
      .pt_addr,
      .pt_wdata,
      .pt_rdata,
      .dbg_alu_index(alu_index),
      .dbg_alu_data(alu_rdata),
      .dbg_stack_index(stack_index),
      .dbg_stack_data(stack_rdata),
      .flags_we,
      .flags_wdata,
      .csl_we,
      .csl_wdata,
      .ps_tick(tick),
      .master_reset,
      .tick_mode,
      .inc_q,
      .inc_r,
      .inc_d,
      .inc_a,
      .inc_b,
      .inc_m,
      .time_we,
      .time_wdata_ns,
      .time_wdata_ns_rem,
      .time_wdata_msec,
      .time_wdata_msec_rem,
      .o_ce(ce),
      .o_settled(settled),
      .o_nicond(nicond),
      .o_cycles(cycles),
      .o_instructions(instructions),
      .o_upc(upc),
      .o_sp(sp),
      .o_q(q),
      .o_dp(dp),
      .o_sc(sc),
      .o_fe(fe),
      .o_ir(ir),
      .o_xr(xr),
      .o_blocks(blocks),
      .o_vma(vma),
      .o_vma_flags(vma_flags),
      .o_cycle(cycle),
      .o_mb(mb),
      .o_flags(flags),
      .o_apr_enables(apr_enables),
      .o_apr_flags(apr_flags),
      .o_pi(pi),
      .o_writes(writes),
      .o_ram_address(ram_address),
      .o_mem_address(log_mem_address),
      .o_ram_word(ram_word),
      .o_csl(csl),
      .o_latches(latches),
      .o_e603(e603),
      .o_bus(bus),
      .o_io_cmd(io_cmd),
      .o_io_wait(io_wwait),
      .o_io_hold(io_hold),
      .o_req_address(req_address),
      .o_req_byte(req_byte),
      .o_req_wru(req_wru),
      .o_req_vector(req_vector),
      .o_req_level(req_level),
      .o_io_data(io_data),
      .o_dev_doorbell(dev_doorbell),
      .o_dev_due(dev_due),
      .o_dev_watch(dev_watch),
      .o_dev_done(dev_done),
      .o_stop_time(stop_time),
      .o_bus_req_apr(bus_req_apr),
      .o_time_ns(time_ns),
      .o_time_rem(time_rem),
      .o_msec(msec),
      .o_msec_rem(msec_rem),
      .o_tick(time_tick),
      .o_early_load(early_load)
  );

  // The record of a microcycle whose read, WRU or vector wait a master
  // reset ends (decision 49): the device part of DPEB E167 is BUS_REQ, which
  // the core loads at the end of that clock; the APR part keeps its value.
  assign sig_latches = master_reset && io_cmd
                       ? {latches[27:15], bus_req_apr | bus_req, latches[7:0]} : latches;

  (* keep_hierarchy = "yes" *)
  ks10_gmem #(
      .FILL_WORD(FILL[37:2]),
      .WORDS(MEM_WORDS)
  ) mem (
      .clk,
      .mem_req,
      .mem_we,
      .mem_address,
      .mem_wdata,
      .mem_ack,
      .mem_rdata,
      .wait_clocks(mem_wait),
      .b_addr(gmem_addr),
      .b_we(gmem_we),
      .b_wdata(gmem_wdata),
      .b_rdata(gmem_rdata)
  );

  (* keep_hierarchy = "yes" *)
  ks10_sig sig (
      .clk,
      .sample,
      .upc,
      .sp,
      .q,
      .dp,
      .sc,
      .fe,
      .ir,
      .xr,
      .blocks,
      .vma,
      .vma_flags,
      .cycle,
      .mb,
      .flags,
      .apr_enables,
      .apr_flags,
      .pi,
      .writes,
      .ram_address,
      .mem_address(log_mem_address),
      .ram_word,
      .csl,
      .latches(sig_latches),
      .e603,
      .signature,
      .trace_addr,
      .trace_rdata
  );
endmodule
