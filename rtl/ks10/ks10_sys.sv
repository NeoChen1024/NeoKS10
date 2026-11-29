// The system of step R1c (docs/pl-core.md): the register block on M_AXI_GP0
// (ks10_regs), the R1 core (ks10_core), the guest memory in block RAM
// (ks10_gmem), and the signature and trace (ks10_sig). It is the design
// under the PS7 (ks10_top) and the top of the Verilator model
// (tb/ks10/tb_ks10_sys.cpp).
//
// The instance names are part of the timing constraints of fpga/ks10:
// the core is `core` with `i_seq` in it, the memory `mem`, the register
// block `regs` and the signature `sig`.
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

  logic step, busy, ce, settled, nicond;
  logic mem_req, mem_we, mem_ack;
  logic [21:0] mem_address;
  logic [35:0] mem_wdata, mem_rdata;
  logic cram_we, ram_we, alu_we, flags_we, csl_we, tick;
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
  logic [63:0] cycles, ticks, instructions;
  logic [11:0] upc;
  logic [3:0] sp, writes;
  logic [39:0] q;
  logic [35:0] dp, vma, mb, apr_enables, pi, ram_word;
  logic [9:0] sc, fe, ram_address;
  logic [12:0] ir;
  logic [4:0] xr, cycle, e603, scope;
  logic [5:0] blocks;
  logic [8:0] vma_flags;
  logic [17:0] flags;
  logic [7:0] apr_flags, csl;
  logic [21:0] log_mem_address;
  logic [27:0] latches;
  logic [13:0] gmem_addr;
  logic gmem_we, gmem_nxm, gmem_range;
  logic [35:0] gmem_wdata, gmem_rdata;
  logic [3:0] mem_wait;
  logic [31:0] signature, trace_rdata;
  logic [11:0] trace_addr;

  /* verilator lint_off UNUSEDSIGNAL */
  logic [20:0] regs_dbg;  // for the formal proof of ks10_regs only
  logic [114:0] regs_dbg_axi;
  logic early_load;  // for the co-simulation of the core only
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
      .ticks,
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
      .scope,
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
      .gmem_addr,
      .gmem_we,
      .gmem_wdata,
      .gmem_rdata,
      .mem_wait,
      .gmem_nxm,
      .gmem_range,
      .signature,
      .trace_addr,
      .trace_rdata,
      .dbg(regs_dbg),
      .dbg_axi(regs_dbg_axi)
  );

  (* keep_hierarchy = "yes" *)
  ks10_core #(
      .FILL(FILL),
      .CYCLE_CLOCKS(CYCLE_CLOCKS),
      .CRAM_FILE(CRAM_FILE),
      .DROM_FILE(DROM_FILE)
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
      .dbg_alu_index(alu_index),
      .dbg_alu_data(alu_rdata),
      .dbg_stack_index(stack_index),
      .dbg_stack_data(stack_rdata),
      .flags_we,
      .flags_wdata,
      .csl_we,
      .csl_wdata,
      .tick,
      .o_ce(ce),
      .o_settled(settled),
      .o_nicond(nicond),
      .o_cycles(cycles),
      .o_ticks(ticks),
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
      .o_scope(scope),
      .o_early_load(early_load)
  );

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
      .nxm(gmem_nxm),
      .range(gmem_range),
      .b_addr(gmem_addr),
      .b_we(gmem_we),
      .b_wdata(gmem_wdata),
      .b_rdata(gmem_rdata)
  );

  (* keep_hierarchy = "yes" *)
  ks10_sig sig (
      .clk,
      .ce,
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
      .latches,
      .e603_0(e603[0]),
      .signature,
      .trace_addr,
      .trace_rdata
  );
endmodule
