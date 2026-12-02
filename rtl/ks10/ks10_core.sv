/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// The first core without AXI (docs/pl-core.md, "Parts of the core"), steps
// R1 to R2e2: the data path, the microsequencer, the time base, paging and
// memory control, the I/O cycles with their stops for the PS (ks10_bus),
// and the device stops for the PS, on a memory port of the testbench. The control RAM has the assembled ITS
// microcode at power on (rtl/gen/ks10_cram.mem), and the PS can load other
// microwords (step R1b); the dispatch ROM is rtl/gen/ks10_drom.mem. The
// reference is the microcode-level model emu/ks10-core-uop: tb/ks10 compares
// the two at the end of each microcycle. For each microword that the model
// runs without a stop, the core gives the results of the model (decision 12
// of docs/pl-core.md).
//
// FILL is the fill of the model (`Machine::new`): the 2901 registers, Q and
// the RAM file take it, and the other state that no reset defines takes all
// ones if it is not 0, else 0. The core has no reset: its power-on state is
// the initial value of each register.
//
// The ports of the PS (the control RAM, the RAM file, the 2901 registers,
// the page table, the program flags, the console register, the command
// TICK, the master reset and the counters of the time base) work only
// while `busy` is 0.
//
// The I/O cycles (step R2d, decisions 6 and 34 of docs/pl-core.md): a
// read, WRU or vector cycle sets `o_io_cmd` at the edge of the word that
// starts it, and a word that completes an I/O write waits before its edge
// with `o_io_wait`. Both present the request (`o_req_*`, `o_io_data`). The
// caller must not start a microcycle while `o_io_cmd` is 1. It answers with
// `io_reply` for one clock, with the word and the bit of IO_REPLY in
// `io_reply_word` and `io_reply_latch`; these hold until the next answer. The read ports of the PS (decision 22 of
// docs/pl-core.md) give the 2901 registers and Q, the stack, the RAM file
// and the page table without a clock, and the control RAM and the dispatch ROM one clock
// after the address. A microcycle starts at least one clock after the last
// write of a port (docs/pl-core.md, "Step R1c").
//
// The device stops (step R2e2, decisions 41 to 47 of docs/pl-core.md). After
// the edge of a word, the outputs give the conditions of a device stop:
// `o_dev_doorbell` (the doorbell of the 8080 in the word), `o_dev_due`
// (STOP_TIME >= DEADLINE) and `o_dev_watch` (a processor write of the
// address of CTY_WATCH since the last device stop of a NICOND word), and
// `o_dev_done` once the PS has answered a device stop of the word. The run
// control stops after the edge if
//   !o_io_cmd & !o_dev_done & (o_dev_doorbell | o_nicond & (o_dev_due | o_dev_watch))
// with CAUSE DOORBELL, DEADLINE or CTY in that order (decision 48); after
// an I/O answer, it tests the condition in the clock after the answer.
// The PS does its function and answers with `dev_reply` for one clock, and
// `dev_reply_int10` presets APR flag 31 (INT 10) in that clock. `deadline`,
// `bus_req`, `watch_en` and `watch_addr` are the registers DEADLINE,
// BUS_REQ and CTY_WATCH of the PS; they change only while the core is
// stopped. `o_stop_time` is the device time at the start of the word of a
// stop (decision 43).
//
// Sources. A comment that names a sheet and its chips reads that drawing of
// MP00540 [manual]: M8616-0-CSL5 rev D, M8620-0-DPE5
// and DPEA rev A1.
module ks10_core
  import ks10_ucode_pkg::*;
  import ks10_core_pkg::*;
#(
    parameter logic [39:0] FILL = 40'h0,
    parameter int CYCLE_CLOCKS = 3,
    // The initial contents of the control RAM; "" for a control RAM of 0.
    parameter string CRAM_FILE = "rtl/gen/ks10_cram.mem",
    parameter string DROM_FILE = "rtl/gen/ks10_drom.mem",
    // The words of main memory (MEM_WORDS of spec/regmap.toml): a word at
    // MEM_WORDS or above is a nonexistent memory.
    parameter int MEM_WORDS = int'(ks10_regmap_pkg::MEM_WORDS_RESET)
) (
    input  logic         clk,
    input  logic         step,
    output logic         busy,
    // The memory port of the testbench.
    output logic         mem_req,
    output logic         mem_we,
    output logic [21:0]  mem_address,
    output logic [35:0]  mem_wdata,
    input  logic         mem_ack,
    input  logic [35:0]  mem_rdata,
    // The answer of the PS to an I/O cycle (IO_REPLY): a pulse, the word
    // and the bit that sets I/O LATCH.
    input  logic         io_reply,
    input  logic [35:0]  io_reply_word,
    input  logic         io_reply_latch,
    // The device side of the PS (decisions 41 to 47): DEADLINE (whole ns),
    // BUS_REQ (level n in bit 7 - n), CTY_WATCH, and the answer to a device
    // stop with its bit INT10.
    input  logic [63:0]  deadline,
    input  logic [6:0]   bus_req,
    input  logic         watch_en,
    input  logic [21:0]  watch_addr,
    input  logic         dev_reply,
    input  logic         dev_reply_int10,
    // The ports of the PS.
    input  logic         cram_we,
    input  logic [10:0]  cram_addr,
    input  logic [107:0] cram_wdata,
    output logic [107:0] cram_rdata,
    input  logic [8:0]   drom_raddr,
    output logic [35:0]  drom_rdata,
    input  logic         ram_we,
    input  logic [9:0]   ram_addr,
    input  logic [35:0]  ram_wdata,
    output logic [35:0]  ram_rdata_ps,
    input  logic         alu_we,
    input  logic [4:0]   alu_index,
    input  logic [39:0]  alu_wdata,
    input  logic         pt_we,
    input  logic [8:0]   pt_addr,
    input  logic [13:0]  pt_wdata,
    output logic [13:0]  pt_rdata,
    input  logic [4:0]   dbg_alu_index,
    output logic [39:0]  dbg_alu_data,
    input  logic [3:0]   dbg_stack_index,
    output logic [11:0]  dbg_stack_data,
    // The run control of the register block: the clock enable, the end of
    // the settle time, and SPEC/NICOND of the last microcycle (ks10_seq).
    output logic         o_ce,
    output logic         o_settled,
    output logic         o_nicond,
    input  logic         flags_we,
    input  logic [17:0]  flags_wdata,
    input  logic         csl_we,
    input  logic [6:0]   csl_wdata,
    input  logic         ps_tick,      // the command TICK (`Machine::millisecond`)
    input  logic         master_reset, // CTRL.MASTER_RESET (decision 37)
    // The time base (ks10_time; decision 36 of docs/pl-core.md): TICK_MODE,
    // the increments of each event, and the port of the PS for the counters.
    input  logic [1:0]   tick_mode,
    input  logic [19:0]  inc_q,
    input  logic [15:0]  inc_r,
    input  logic [15:0]  inc_d,
    input  logic [11:0]  inc_a,
    input  logic [29:0]  inc_b,
    input  logic [29:0]  inc_m,
    input  logic         time_we,
    input  logic [63:0]  time_wdata_ns,
    input  logic [15:0]  time_wdata_ns_rem,
    input  logic [11:0]  time_wdata_msec,
    input  logic [29:0]  time_wdata_msec_rem,
    // The state after the last microcycle, in the form of the fields of
    // ks10_ucycle (spec/capi.toml), and the log of that microcycle.
    output logic [63:0]  o_cycles,
    output logic [63:0]  o_instructions,
    output logic [11:0]  o_upc,
    output logic [3:0]   o_sp,
    output logic [39:0]  o_q,
    output logic [35:0]  o_dp = '0,
    output logic [9:0]   o_sc,
    output logic [9:0]   o_fe,
    output logic [12:0]  o_ir,
    output logic [4:0]   o_xr,
    output logic [5:0]   o_blocks,
    output logic [35:0]  o_vma,
    output logic [8:0]   o_vma_flags,
    output logic [4:0]   o_cycle,
    output logic [35:0]  o_mb,
    output logic [17:0]  o_flags,
    output logic [35:0]  o_apr_enables,
    output logic [7:0]   o_apr_flags,
    output logic [35:0]  o_pi,
    output logic [3:0]   o_writes = '0,
    output logic [9:0]   o_ram_address = '0,
    output logic [21:0]  o_mem_address = '0,
    output logic [35:0]  o_ram_word = '0,
    output logic [7:0]   o_csl,
    output logic [27:0]  o_latches,
    output logic [4:0]   o_e603,
    // The counters of the time base, and the tick of the last microcycle
    // (the fields time_ns to tick of ks10_ucycle).
    output logic [63:0]  o_time_ns,
    output logic [15:0]  o_time_rem,
    output logic [11:0]  o_msec,
    output logic [29:0]  o_msec_rem,
    output logic         o_tick = 1'b0,
    // The bus state (ks10_ucycle.bus) and the request of an I/O cycle:
    // a read, WRU or vector cycle waits for the answer (`o_io_cmd`), or a
    // write waits before its edge (`o_io_wait`). `o_io_hold` marks the
    // clocks of a microcycle that the I/O cycles add (the testbench).
    output logic [2:0]   o_bus,
    output logic         o_io_cmd,
    output logic         o_io_wait,
    output logic         o_io_hold,
    output logic [21:0]  o_req_address,
    output logic         o_req_byte,
    output logic         o_req_wru,
    output logic         o_req_vector,
    output logic [2:0]   o_req_level,
    output logic [35:0]  o_io_data,
    // The device stops after the edge of the last word (decisions 41, 42,
    // 46 and 47), and STOP_TIME (decision 43).
    output logic         o_dev_doorbell = 1'b0,
    output logic         o_dev_due,
    output logic         o_dev_watch,
    output logic         o_dev_done,
    output logic [63:0]  o_stop_time,
    // The APR part of DPEB E167 (decision 44), for the record of a word
    // whose read, WRU or vector wait a master reset ends (decision 49).
    output logic [6:0]   o_bus_req_apr,
    // The load of the register of the long form (decision 26), for the
    // check of its clock in the co-simulation (tb/ks10/tb_ks10.cpp).
    output logic         o_early_load
);
  localparam logic P = FILL != 40'h0;

  // ---- The microword.
  logic [107:0] mir;
  logic [5:0] spec;
  logic [2:0] spec_en, spec_low, dest, ramadr, dbm_sel;
  logic [1:0] dbus_sel;
  logic [17:0] num;
  assign spec = u_spec(mir);
  assign spec_en = spec[5:3];
  assign spec_low = spec[2:0];
  assign dest = u_dest(mir);
  assign ramadr = u_ramadr(mir);
  assign dbus_sel = u_dbus(mir);
  assign dbm_sel = u_dbm(mir);
  assign num = u_num(mir);

  logic ir_load, xr_load, ac_blocks, pc_flags, ash_test, exp_test, nicond_word;
  assign ir_load = spec_en[2] && spec_low == 3'd1;
  assign xr_load = spec_en[1] && spec_low == 3'd1;
  assign ac_blocks = spec_en[2] && spec_low == 3'd7;
  assign pc_flags = spec_en[2] && spec_low == 3'd6;
  assign ash_test = spec_en[2] && spec_low == 3'd4;
  assign exp_test = spec_en[2] && spec_low == 3'd5;
  assign nicond_word = spec_en[0] && spec_low == 3'd5;

  // ---- The state of DPEA and DPE5: IR, AC, XR, the AC blocks.
  logic [8:0] ir = {9{P}};
  logic [3:0] ac = {4{P}}, xr = {4{P}};
  logic indirect = P, xr_prev = P;
  logic [2:0] cur_block = {3{P}}, prev_block = {3{P}};

  // ---- The parts.
  logic ce, page_fail, nxm, fe_sign, multi_shift_off, hold, clock_en;
  logic [9:0] sc, fe, scad_e;
  /* verilator lint_off UNUSEDSIGNAL */
  logic [9:0] scad_l;  // SC and FE load it in ks10_scad; bits 00 and 01 go out
  logic [39:0] y0;  // DP before the clock is bits 00-35
  /* verilator lint_on UNUSEDSIGNAL */
  logic [39:0] f, y, d;
  logic carry_out, carry_02, flag_qr_37;
  logic [35:0] dp_e, dp_l, dbus, ram_rdata, dbus_d;
  logic [9:0] ram_address;

  assign fe_sign = fe[9];
  // MULTI SHIFT [manual] (CSL5 E52): with FE SIGN 1 the CRA clock stops; with
  // FE SIGN 0 the DPE/M clock is off.
  assign hold = u_multi_shift(mir) & fe_sign;
  assign multi_shift_off = u_multi_shift(mir) & ~fe_sign;
  // The DPE/M clock runs: not a page fail, and not MULTI SHIFT with FE SIGN
  // 0. One rule for both (decision 32 of docs/pl-core.md): the 2901 unit,
  // E603, SC, FE, the program flags, the APR state with the copy of the
  // 1 ms flag, INTERRUPT REQ and the bus requests, and the memory control
  // with PAGE WRITE EN and the write of the page table hold.
  assign clock_en = ~page_fail & ~multi_shift_off;

  logic [35:0] dw;
  logic [3:0] j_low, j_high, rom_a, rom_b;
  logic a_eq_j;
  logic [8:0] ir_next;
  assign ir_next = ce && !page_fail && ir_load ? dbus[35:27] : ir;
  ks10_drom #(
      .DROM_FILE(DROM_FILE),
      .IR_INIT  ({9{P}})
  ) i_drom (
      .clk,
      .ce,
      .ir_next,
      .ac,
      .dw,
      .j_low,
      .j_high,
      .a_eq_j,
      .rom_a,
      .rom_b,
      .drom_raddr,
      .drom_rdata
  );

  // E603 and the 2901 registers.
  logic [4:0] e603;
  ks10_alu #(
      .FILL(FILL)
  ) i_alu (
      .clk,
      .ce,
      .clock_en,
      .ad(u_ad(mir)),
      .rsrc(u_rsrc(mir)),
      .dest,
      .a(u_a(mir)),
      .b(u_b(mir)),
      .cry38(u_cry38(mir)),
      .inhibit_18(spec_en[2] && spec_low == 3'd0),
      .clkl(u_clkl(mir)),
      .clkr(u_clkr(mir)),
      .shstyle(spec_low),
      .multi_prec(u_multi_prec(mir)),
      .divide(u_divide(mir)),
      .d,
      .busy,
      .port_we(alu_we),
      .port_index(alu_index),
      .port_data(alu_wdata),
      .dbg_index(dbg_alu_index),
      .dbg_data(dbg_alu_data),
      .f,
      .y,
      .y0,
      .carry_out,
      .carry_02,
      .flag_qr_37,
      .q_out(o_q),
      .e603_out(e603)
  );

  // DP before the clock: Y with D = 0 (`Alu::early`; decisions 5 and 30 of
  // docs/pl-core.md).
  assign dp_e = y0[37:2];
  assign dp_l = y[37:2];
  assign d = d_input(dbus_d);

  // ---- The long form (decision 26 of docs/pl-core.md). The D input of the
  // 2901 unit takes DP before the clock, and SCAD of it, from a register
  // (`dp_q`). A word that needs it there has the long form: 2 *
  // CYCLE_CLOCKS clocks, and the register loads after the first
  // CYCLE_CLOCKS (ks10_seq, `early_load`). So no path has the sum of the
  // 2901 unit with D = 0 and the sum with D in series. A word needs the
  // register if a source of the 2901 function uses D and the D input takes
  // DP or a DBM input of it (DBUS 1, or DBUS 3 with DBM 0 to 4: SCAD,
  // BYTES, EXP, the byte insertion, DP SWAP). The RAMADR 7 address takes
  // the number field (decision 31), so it needs no register. The decision
  // takes the fields of the word only, so a few words take the long form
  // without the need.
  logic long_word, early_load, d_used, dbm_dp;
  logic [35:0] dp_q = '0;
  logic [9:0] scad_q = '0;
  assign dbm_dp = dbm_sel <= 3'd4;
  assign d_used = u_lsrc(mir) >= 3'd5 || u_rsrc(mir) >= 3'd5;
  assign long_word = d_used && (dbus_sel == 2'd1 || (dbus_sel == 2'd3 && dbm_dp));
  always_ff @(posedge clk) begin
    if (early_load) begin
      dp_q <= dp_e;
      scad_q <= scad_e;
    end
  end
  assign o_early_load = early_load;

  ks10_scad #(
      .SC_INIT({10{P}}),
      .FE_INIT({10{P}})
  ) i_scad (
      .clk,
      .ce,
      .clock_en,
      .num,
      .load_sc(u_loadsc(mir)),
      .load_fe(u_loadfe(mir)),
      .dp_e,
      .dp_l,
      .scad_e,
      .scad_l,
      .sc,
      .fe
  );

  // Program flags.
  logic [17:0] flags;
  logic jfcl_skip, flag_user, flag_pcu, flag_fpd, trap1, trap2;
  ks10_flags #(
      .FLAGS_INIT({18{P}})
  ) i_flags (
      .clk,
      .ce,
      .clock_en,
      .pc_flags,
      .ash_test,
      .exp_test,
      .num,
      .ac,
      .y,
      .carry_out,
      .scad_00_01(scad_l[9:8]),
      .port_we(flags_we),
      .port_data(flags_wdata),
      .flags,
      .jfcl_skip,
      .user(flag_user),
      .pcu(flag_pcu),
      .fpd(flag_fpd),
      .trap1,
      .trap2
  );

  // Memory control.
  logic [35:0] vma, mb, vma_word;
  logic [8:0] vma_flags;
  logic [3:0] cycle;
  logic memory_cycle, vma_previous, ac_ref, nxm_err, bad_data_err, mem_wait;
  logic force_ramfile, ram_write, mem_read, mem_write, page_write, previous_en;
  logic int_latched, one_ms_latched, page_write_en, vma_sweep, pxct_on;
  logic [3:0] pxct_bits, pf_disp;
  logic mb_load, mb_io, pf_d, nxm_d, io_read_d, io_write_d, io_cmd;
  logic interrupt_req, one_ms_sync, page_en, csl_execute;
  ks10_mem #(
      .P(P),
      .MEM_WORDS(MEM_WORDS)
  ) i_mem (
      .clk,
      .ce,
      .busy,
      .clock_en,
      .mem(u_mem(mir)),
      .num,
      .spec_en(spec_en[1:0]),
      .spec_low,
      .drom_cond_func(d_cond_func(dw)),
      .drom_vma(d_vma(dw)),
      .drom_read(d_read(dw)),
      .drom_test(d_test(dw)),
      .drom_write(d_write(dw)),
      .dp(dp_l),
      .flag_user,
      .flag_pcu,
      .csl_execute,
      .interrupt_req,
      .one_ms_sync,
      .page_en,
      .fmwrite(u_fmwrite(mir)),
      .mb_load,
      .mb_io,
      .rdata(mem_rdata),
      .io_reply(io_reply_word),
      .nxm,
      .master_reset,
      .pt_we,
      .pt_addr,
      .pt_wdata,
      .pt_rdata,
      .vma,
      .vma_flags,
      .vma_previous,
      .cycle,
      .memory_cycle,
      .mb,
      .vma_word,
      .ac_ref,
      .nxm_err,
      .bad_data_err,
      .pf_d,
      .nxm_d,
      .pf_disp,
      .mem_wait,
      .force_ramfile,
      .ram_write,
      .mem_read,
      .mem_write,
      .address(mem_address),
      .page_write,
      .previous_en,
      .int_latched,
      .one_ms_latched,
      .page_write_en,
      .vma_sweep,
      .pxct_on,
      .pxct_bits,
      .io_read_d,
      .io_write_d,
      .io_cmd
  );
  assign mem_wdata = dp_l;

  // APR, PI, the console and the 1 ms flag.
  logic [35:0] apr_enables, pi;
  logic [7:0] apr_flags;
  logic [6:0] bus_requests, csl;
  logic one_ms, trap_cycle, halt_loop, doorbell;
  logic [2:0] nicond, pi_new;
  logic [17:0] apr_right;
  logic [9:0] msec_count;
  logic [9:0] msec_count_d;
  logic time_tick;
  // Outside the set STATE of the timing exceptions (fpga/ks10/build.tcl):
  // in wall clock its counters load in each clock.
  ks10_time i_time (
      .clk,
      .ce,
      .mode(tick_mode),
      .inc_q,
      .inc_r,
      .inc_d,
      .inc_a,
      .inc_b,
      .inc_m,
      .we(time_we),
      .wdata_ns(time_wdata_ns),
      .wdata_ns_rem(time_wdata_ns_rem),
      .wdata_msec(time_wdata_msec),
      .wdata_msec_rem(time_wdata_msec_rem),
      .time_ns(o_time_ns),
      .time_rem(o_time_rem),
      .msec(o_msec),
      .msec_rem(o_msec_rem),
      .msec_count_d,
      .tick(time_tick)
  );
  ks10_apr #(
      .P(P)
  ) i_apr (
      .clk,
      .ce,
      .clock_en,
      .spec_en,
      .spec_low,
      .num,
      .dp(dp_l),
      .nxm_err,
      .bad_data_err,
      .nxm(ce & nxm),
      .pf_disp,
      .master_reset,
      .mem_wait,
      .trap1,
      .trap2,
      .csl_we,
      .csl_wdata,
      .ps_tick,
      .tick(time_tick),
      .msec_count_d,
      .time_we,
      .bus_req,
      .wait_load(o_io_cmd & (io_reply | master_reset)),
      .int10(dev_reply & dev_reply_int10),
      .apr_enables,
      .apr_flags,
      .pi,
      .interrupt_req,
      .bus_requests,
      .bus_requests_apr(o_bus_req_apr),
      .one_ms,
      .one_ms_sync,
      .trap_cycle,
      .csl,
      .halt_loop,
      .nicond,
      .pi_new,
      .apr_right,
      .msec_count,
      .page_en,
      .doorbell
  );
  assign csl_execute = csl[2];

  // The RAM file.
  ks10_ramfile #(
      .FILL_WORD(FILL[37:2])
  ) i_ramfile (
      .clk,
      .ce,
      .we(ram_write & ~page_fail),
      .wdata(dbus),
      .ramadr,
      .acn(u_acn(mir)),
      .num(num[9:0]),
      .ac,
      .xr,
      .xr_prev,
      .cur_block,
      .prev_block,
      .ac_ref,
      .vma_previous,
      .vma_ram(vma[9:0]),
      .busy,
      .port_we(ram_we),
      .port_address(ram_addr),
      .port_data(ram_wdata),
      .port_rdata(ram_rdata_ps),
      .address(ram_address),
      .rdata(ram_rdata)
  );

  // The DBus. Input 0 has the flags, PI NEW, 1 in DEC 22-25 and VMA 26-35
  // [manual] (M8620-0-DPE3 and DPE4 rev B).
  logic [35:0] pc_flags_word;
  assign pc_flags_word = {flags, 1'b0, pi_new, 4'b1111, vma[9:0]};
  ks10_dbus i_dbus (
      .dbus_sel,
      .dbm_sel,
      .spec_low,
      .force_ramfile,
      .num,
      .dp_e,
      .scad_e,
      .dp_q,
      .scad_q,
      .ram_word(ram_rdata),
      .pc_flags_word,
      .apr_right,
      .msec_count,
      .vma_word,
      .mb,
      .dbus,
      .dbus_d
  );

  // The I/O bus: I/O LATCH, its copy and the request (step R2d).
  logic io_latch_skip, iq, iwq, io_wait;
  ks10_bus i_bus (
      .clk,
      .ce,
      .page_fail,
      .clock_en,
      .clr_latch(spec_en[0] && spec_low == 3'd2),
      .cmd(io_cmd),
      .io_read(iq),
      .io_write(iwq),
      .io_wait,
      .dp(dp_l),
      .pi,
      .vma(vma[21:0]),
      .vma_flags(vma_flags[8:5]),
      .master_reset,
      .reply(io_reply),
      .reply_latch(io_reply_latch),
      .io_latch_skip,
      .bus(o_bus),
      .cmd_wait(o_io_cmd),
      .req_address(o_req_address),
      .req_byte(o_req_byte),
      .req_wru(o_req_wru),
      .req_vector(o_req_vector),
      .req_level(o_req_level),
      .io_data(o_io_data)
  );
  assign o_io_wait = io_wait;

  // The microsequencer.
  logic [11:0] upc;
  logic [3:0] sp;
  ks10_cra #(
      .CRAM_FILE(CRAM_FILE)
  ) i_cra (
      .clk,
      .ce,
      .busy,
      .settled(o_settled),
      .cram_we,
      .cram_addr,
      .cram_wdata,
      .cram_rdata,
      .dbg_stack_index,
      .dbg_stack_data,
      .page_fail,
      .master_reset,
      .hold,
      .f,
      .y,
      .carry_out,
      .carry_02,
      .scad_00(scad_l[9]),
      .jfcl_skip,
      .drom_txxx(dw[35-9]),
      .j_low,
      .j_high,
      .a_eq_j,
      .rom_a,
      .rom_b,
      .flag_user,
      .flag_fpd,
      .flag_pcu,
      .ir,
      .ac,
      .xr,
      .indirect,
      .interrupt_req,
      .trap_cycle,
      .sc_sign(sc[9]),
      .csl_execute,
      .csl_cont(csl[1]),
      .io_latch_skip,
      .one_ms_sync,
      .memory_cycle,
      .nicond,
      .flag_qr_37,
      .mir,
      .upc,
      .sp
  );

  (* keep_hierarchy = "yes" *)
  ks10_seq #(
      .CYCLE_CLOCKS(CYCLE_CLOCKS)
  ) i_seq (
      .clk,
      .step,
      .mem_read,
      .mem_write,
      .mem_ack,
      .io_read(io_read_d),
      .io_write(io_write_d),
      .io_reply,
      .nicond(nicond_word & ~page_fail),
      .long_word,
      .pf_d,
      .nxm_d,
      .master_reset,
      .time_ns(o_time_ns),
      .deadline,
      .dev_reply,
      .ce,
      .early_load,
      .busy,
      .settled(o_settled),
      .nicond_q(o_nicond),
      .mem_req,
      .mem_we,
      .mb_load,
      .mb_io,
      .iq,
      .iwq,
      .io_wait,
      .io_hold(o_io_hold),
      .page_fail,
      .nxm,
      .cycles(o_cycles),
      .instructions(o_instructions),
      .stop_time(o_stop_time),
      .due_q(o_dev_due),
      .dev_done(o_dev_done)
  );

  // ---- The loads of DPEA and DPE5 at the end of the microcycle.
  always_ff @(posedge clk) begin
    if (ce && !page_fail) begin
      if (ir_load) begin
        ir <= dbus[35:27];
        ac <= dbus[26:23];
      end
      if (xr_load) begin
        indirect <= dbus[22];
        xr <= dbus[21:18];
        xr_prev <= previous_en;
      end
      // AC BLOCKS EN: DP 06-08 and DP 09-11 [manual] (DPE5 E308).
      if (ac_blocks) begin
        cur_block <= dp_l[29:27];
        prev_block <= dp_l[26:24];
      end
    end
  end

  // ---- The watch of CTY_WATCH (decision 47). A hit is a processor write
  // of a word that completes a write cycle at the address of the watch:
  // `mem_write` of ks10_mem has no page fail, no NXM and no I/O cycle, and
  // it has the write of an RPW cycle. A hit sets the pending bit at the
  // edge of its word. The answer to the device stop of a NICOND word
  // (DEADLINE or CTY; a doorbell is never in a NICOND word) and the master
  // reset clear it. A write of CTY_WATCH does not change it.
  logic watch_pending = 1'b0;
  always_ff @(posedge clk) begin
    if (ce && mem_write && watch_en && mem_address == watch_addr) watch_pending <= 1'b1;
    if ((dev_reply && o_nicond) || master_reset) watch_pending <= 1'b0;
  end
  assign o_dev_watch = watch_pending;

  // ---- The log of the microcycle (CycleLog of the model). A page fail
  // writes nothing and gives DP 0. Bit 3 of the writes, the cache
  // directory, is 0: the processor has no cache (decision 29 of
  // docs/pl-core.md).
  always_ff @(posedge clk) begin
    if (ce) begin
      o_dp <= page_fail ? 36'h0 : dp_l;
      o_writes <= page_fail ? 4'd0 : {1'b0, page_write, mem_write, ram_write};
      o_ram_address <= ram_write && !page_fail ? ram_address : 10'd0;
      o_ram_word <= ram_write && !page_fail ? dbus : 36'h0;
      o_mem_address <= mem_write && !page_fail ? mem_address : 22'd0;
      o_dev_doorbell <= doorbell;
      o_tick <= time_tick;
    end
  end

  assign o_ce = ce;
  assign o_upc = upc;
  assign o_sp = sp;
  assign o_sc = sc;
  assign o_fe = fe;
  assign o_ir = {ir, ac};
  assign o_xr = {indirect, xr};
  assign o_blocks = {prev_block, cur_block};
  assign o_vma = vma;
  assign o_vma_flags = vma_flags;
  assign o_cycle = {memory_cycle, cycle};
  assign o_mb = mb;
  assign o_flags = flags;
  assign o_apr_enables = apr_enables;
  assign o_apr_flags = apr_flags;
  assign o_pi = pi;
  assign o_csl = {halt_loop, csl};
  assign o_latches = {pxct_bits, 3'd0, pxct_on, 1'b0, xr_prev, vma_sweep, page_write_en, 1'b0,
                      bus_requests, bad_data_err, nxm_err, one_ms_latched, int_latched, trap_cycle,
                      one_ms_sync, one_ms, interrupt_req};
  assign o_e603 = e603;
endmodule
