/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// Memory control without paging (step R1 of docs/pl-core.md): VMA and the
// VMA flags, the cycle type, MEM EN and MEM WAIT, MEMORY CYCLE, PXCT, AC REF,
// MB, INT OR ERR and the page fail, and the write strobe of the page table
// ([manual] DPM4, DPM5, DPM6, DPMA). The reference is emu/ks10-core-uop,
// `Machine::step_word`, `Machine::load_vma` and `Machine::int_or_err`. The
// processor has no cache (decision 29 of docs/pl-core.md): no cache
// directory, no CACHE HIT and no cache data in the RAM file.
//
// Words are [35:0], DEC bit k is bit 35-k. The # field is [17:0], # bit k is
// bit 17-k.
//
// Sources. A comment that names a sheet and its chips reads that drawing of
// MP00540 [manual]: M8621-0-DPM4, DPM5 and DPMA rev B,
// and M8621-0-DPM6 rev C.
module ks10_mem #(
    parameter logic P = 1'b0  // the fill is not 0: the state takes all ones
) (
    input  logic        clk,
    input  logic        ce,
    // The DPM clock runs in this microcycle: not a page fail, and not
    // MULTI SHIFT with FE SIGN 0 (decision 32 of docs/pl-core.md).
    input  logic        clock_en,
    input  logic        mem,             // the MEM field
    input  logic [17:0] num,
    input  logic [1:0]  spec_en,         // the enables of groups 20 and 10
    input  logic [2:0]  spec_low,
    input  logic        drom_cond_func,
    input  logic        drom_vma,
    input  logic        drom_read,
    input  logic        drom_test,
    input  logic        drom_write,
    input  logic [35:0] dp,              // DP of this word
    input  logic        flag_user,       // the program flags before the clock
    input  logic        flag_pcu,
    input  logic        csl_execute,
    input  logic        interrupt_req,
    input  logic        one_ms_sync,
    input  logic        page_en,         // APR enable 23
    input  logic        fmwrite,
    // The memory read of this word is done: MB takes `rdata`.
    input  logic        mb_load,
    input  logic [35:0] rdata,
    output logic [35:0] vma = {36{P}},
    output logic [8:0]  vma_flags,       // the order of ks10_ucycle.vma_flags
    output logic        vma_previous,
    output logic [3:0]  cycle,           // read, write test, write, cache inhibit
    output logic        memory_cycle = P,
    output logic [35:0] mb = {36{P}},
    output logic [35:0] vma_word,        // DBM input 5
    output logic        ac_ref,
    output logic        int_or_err,
    output logic        nxm_err = P,
    output logic        bad_data_err = P,
    output logic        page_fail,       // this word page-fails
    output logic        mem_wait,
    output logic        force_ramfile,
    output logic        ram_write,       // FMWRITE or RAMFILE WRITE
    output logic        mem_read,        // this word reads main memory
    output logic        mem_write,       // this word writes main memory with DP
    output logic [21:0] address,         // the physical address of the bus cycle
    output logic        page_write,      // the page table write strobe of this word
    output logic        previous_en,
    // Other state, for the co-simulation: INT and 1MS latched, PAGE WRITE
    // EN, VMA SWEEP, PXCT ON, PXCT B09-B12.
    output logic        int_latched = P,
    output logic        one_ms_latched = P,
    output logic        page_write_en = P,
    output logic        vma_sweep = P,
    output logic        pxct_on = P,
    output logic [3:0]  pxct_bits = {4{P}},
    // The edge of the R1 scope: a cycle that needs the page table, an I/O
    // cycle, or a nonexistent address. The model is the reference there.
    output logic        scope_paging,
    output logic        scope_io,
    output logic        scope_nxm
);
  // VMA flags: user, fetch, physical, previous, I/O, WRU, vector, I/O byte,
  // extended.
  logic f_user = P, f_fetch = P, f_physical = P, f_previous = P, f_io = P, f_wru = P;
  logic f_vector = P, f_io_byte = P, f_extended = P;
  logic c_read = P, c_write_test = P, c_write = P, c_cache_inhibit = P;

  function automatic logic nb(input logic [17:0] n, input int k);
    return n[17-k];
  endfunction

  // ---- Before the clock [manual] (DPM5 E118, E8, E30).
  logic spec_mem_wait, spec_mem_clr, set_sweep, spec_prev, mem_en, memory_delay;
  logic io_cycle, stop_main_memory, rpw, bus_cycle, ramfile_write;
  assign spec_mem_wait = spec_en[0] && spec_low == 3'd7;
  assign spec_mem_clr = spec_en[1] && spec_low == 3'd7;
  assign set_sweep = spec_en[1] && spec_low == 3'd4;
  assign spec_prev = spec_en[1] && spec_low == 3'd0;
  assign mem_en = mem & (nb(num, 16) | (nb(num, 17) & drom_cond_func));
  assign mem_wait = mem_en | spec_mem_wait | spec_mem_clr;
  assign memory_delay = (mem_en | spec_mem_wait) & memory_cycle;
  // VMA AC REF [manual] (DPM4 E160, E191, E168): VMA 18-31 are 0.
  assign ac_ref = ~f_physical && vma[17:4] == 14'd0;
  assign io_cycle = f_io | f_wru | f_vector;
  // INT OR ERR [manual] (DPM6 E15, E9).
  assign int_or_err = (memory_cycle & ~f_physical & ~c_write & (int_latched | one_ms_latched))
      | nxm_err | bad_data_err;
  // Without PAGE EN there is no page table entry: no PF ERR. STOP MAIN
  // MEMORY [manual] (DPM5 E47).
  assign stop_main_memory = ac_ref | int_or_err;
  assign page_fail = memory_delay & int_or_err;
  assign rpw = c_read & c_write & ~stop_main_memory;
  assign bus_cycle = memory_delay & ~stop_main_memory;
  assign address = {f_extended ? vma[21:18] : 4'd0, vma[17:0]};
  assign mem_read = bus_cycle & ~io_cycle & c_read;
  assign mem_write = bus_cycle & ~io_cycle & c_write & ~c_read;
  assign force_ramfile = ac_ref & memory_delay & c_read;
  // [manual] DPMA E22, E54: the RAM file takes the DBus at the end of an AC
  // write, and no cache data (decision 29).
  assign ramfile_write = memory_cycle & mem_wait & ac_ref & ~c_read;
  assign ram_write = fmwrite | ramfile_write;
  // MULTI SHIFT with FE SIGN 0 holds the write of the page table, as a page
  // fail does (decision 32).
  assign page_write = page_write_en & clock_en;

  // PREVIOUS EN [manual] (DPMA E62, E63).
  always_comb begin
    logic [2:0] sel;
    logic enabled, pick;
    sel = num[8:6];
    enabled = pxct_on & (sel[0] | pxct_bits[3]);
    case (sel)
      3'd0: pick = 1'b0;
      3'd1: pick = pxct_bits[3];
      3'd2, 3'd3: pick = pxct_bits[2];
      3'd4, 3'd5: pick = pxct_bits[1];
      default: pick = pxct_bits[0];
    endcase
    previous_en = enabled & pick;
  end

  // ---- The new cycle type [manual] (DPM5 E48, E66): #, DP, the DROM, or 0.
  logic [3:0] cycle_new;
  always_comb begin
    case ({nb(num, 12), nb(num, 13)})
      2'd0: cycle_new = {nb(num, 3), nb(num, 4), nb(num, 5), nb(num, 7)};
      2'd1: cycle_new = {dp[35-3], dp[35-4], dp[35-5], dp[35-7]};
      2'd2: cycle_new = {drom_read, drom_test, drom_write, 1'b0};
      default: cycle_new = 4'd0;
    endcase
  end
  logic [3:0] cycle_next;
  assign cycle_next = mem_en ? cycle_new : {c_read, c_write_test, c_write, c_cache_inhibit};

  // ---- The VMA load [manual] (DPM4 E55, E54, E74, E82, E90, E189).
  logic vma_en;
  logic [8:0] flags_load;
  assign vma_en = (mem & (nb(num, 14) | (nb(num, 12) & drom_vma))) | set_sweep;
  always_comb begin
    logic prev;
    prev = previous_en | spec_prev;
    if (nb(num, 13)) begin
      // DP FUNC.
      flags_load = {dp[35], dp[35-2], dp[35-8], dp[35-9], dp[35-10], dp[35-11], dp[35-12],
                    dp[35-13], nb(num, 15)};
    end else begin
      // USER and PCU as they are before the clock of the word (decision 32
      // of docs/pl-core.md; `Machine::load_vma`).
      flags_load = {(~nb(num, 1) & ~csl_execute & flag_user) | (nb(num, 2) & flag_user)
                        | nb(num, 0) | (prev & flag_pcu),
                    nb(num, 2), nb(num, 8), prev, 4'd0, nb(num, 15)};
    end
  end

  always_ff @(posedge clk) begin
    if (mb_load) mb <= rdata;
    if (ce && clock_en) begin
      {c_read, c_write_test, c_write, c_cache_inhibit} <= cycle_next;
      if (mem_wait) begin
        // [manual] DPM5 E5, DPM6 E16; CLEAR MEM CYCLE ends NXM ERR and BAD DATA ERR.
        memory_cycle <= mem_en & ~rpw & (cycle_next[3] | cycle_next[1]);
        nxm_err <= 1'b0;
        bad_data_err <= 1'b0;
        int_latched <= interrupt_req;
        one_ms_latched <= one_ms_sync;
      end
      page_write_en <= spec_en[0] && spec_low == 3'd4;
      if (vma_en) begin
        vma <= dp;
        {f_user, f_fetch, f_physical, f_previous, f_io, f_wru, f_vector, f_io_byte, f_extended}
            <= flags_load;
        vma_sweep <= set_sweep;
      end
      // PXCT EN, with PXCT OFF from group 20 [manual] (DPMA E71).
      if (spec_en[0] && spec_low == 3'd6) begin
        pxct_on <= ~spec_en[1];
        pxct_bits <= dp[35-9:35-12];
      end
    end
  end

  assign vma_flags = {f_extended, f_io_byte, f_vector, f_wru, f_io, f_previous, f_physical, f_fetch,
                      f_user};
  assign vma_previous = f_previous;
  assign cycle = {c_cache_inhibit, c_write, c_write_test, c_read};
  assign vma_word = {f_user, 1'b0, f_fetch, c_read, c_write_test, c_write, 1'b0, c_cache_inhibit,
                     f_physical, f_previous, f_io, f_wru, f_vector, f_io_byte, vma[21:0]};

  // The R1 scope. A virtual cycle with PAGE EN reads the page table in each
  // word that is not an AC reference [manual] (MP00540 M8621-0-DPM9 rev B,
  // E38, E119).
  assign scope_paging = page_en & ~f_physical & memory_cycle & ~ac_ref;
  logic io_next;
  assign io_next = vma_en ? |flags_load[4:2] : io_cycle;
  assign scope_io = (bus_cycle & io_cycle) | (mem_en & ~rpw & cycle_next[3] & io_next);
  assign scope_nxm = bus_cycle & ~io_cycle & address[21:19] != 3'd0;
endmodule
