/* verilator lint_off PROCASSINIT */  // the power-on state is the initial values (ks10_core.sv)
// Memory control (steps R1, R2c and R2d of docs/pl-core.md): VMA and the
// VMA flags, the cycle type, MEM EN and MEM WAIT, MEMORY CYCLE, PXCT, AC
// REF, MB, INT OR ERR, the page table, the page fail, NXM ERR, the page
// fail dispatch ([manual] DPM4, DPM5, DPM6, DPMA), and the decisions of the
// I/O cycles for ks10_bus and ks10_seq. The reference is
// emu/ks10-core-uop, `Machine::step_word`, `Machine::load_vma`,
// `Machine::write_page_table`, `Machine::page_fails`, `Machine::pf_disp`,
// `Machine::int_or_err` and `Machine::nonexistent_memory`. The processor
// has no cache (decision 29 of docs/pl-core.md): no cache directory, no
// CACHE HIT and no cache data in the RAM file.
//
// The page table (decision 33 of docs/pl-core.md) has two halves of 256
// entries in distributed RAM. An entry is VALID, WRITEABLE, USER and the
// physical page 16-26: bits 13, 12, 11 and 10:0, the form of
// `PageEntry::value`. Each entry is 0 (not valid) at power on, for each
// fill; the master reset does not change the table. VMA 18 selects the
// half, VMA 19-26 the entry. A page write takes the entry of VMA 19-26 in
// the half of VMA 18. With VMA SWEEP it also takes the right half, so a
// sweep with VMA 18 0 writes both halves. While the core is stopped, the
// port of the PS reads and writes the table: index n is entry n mod 256 of
// the left half (n below 256) or of the right half. As
// for the RAM file (ks10_ramfile), the read of the core keeps its address
// (VMA), and the PS reads at its own address.
//
// The page fail and NXM. This module gives the decisions of the word from
// the state before the clock: `pf_d` (the word page-fails) and `nxm_d` (a
// cycle to a word at MEM_WORDS or above). ks10_seq loads them at the step
// (decision 27), and the core uses those registers in the microcycle
// (`page_fail`, `nxm`). The decisions depend only on the state, which does
// not change in a microcycle. A nonexistent word sets NXM ERR and gives a
// page fail in the same word, as `Machine::nonexistent_memory` does: no
// memory request goes out for it. VMA JUST LOADED does not delay a page
// fail (decision 33).
//
// The I/O cycles (step R2d; decision 34 of docs/pl-core.md). `io_read_d`
// and `io_write_d` are decisions of the word for the step: the word
// completes an I/O read (MB takes the answer of the PS, IO_REPLY) or an I/O
// write (the PS takes DP). `io_cmd` is 1 if the word starts a read, WRU or
// vector cycle at its edge; ks10_bus takes it with `ce` and `clock_en`.
// The conditions are those of `Machine::step_word`: an I/O cycle has VMA
// I/O, WRU or VECTOR and goes through BUS CYCLE, so an AC reference or a
// page fail stops it; a write needs WRITE without READ.
//
// Words are [35:0], DEC bit k is bit 35-k. The # field is [17:0], # bit k is
// bit 17-k.
//
// Sources. A comment that names a sheet and its chips reads that drawing of
// MP00540 [manual]: M8621-0-DPM4, DPM5, DPM8, DPM9 and DPMA rev B,
// and M8621-0-DPM6 rev C.
module ks10_mem #(
    parameter logic P = 1'b0,  // the fill is not 0: the state takes all ones
    // The words of main memory: a cycle to a word at MEM_WORDS or above is
    // a nonexistent memory (`Machine::set_memory_words`).
    parameter int   MEM_WORDS = 65536
) (
    input  logic        clk,
    input  logic        ce,
    input  logic        busy,            // a microcycle is in progress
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
    // The memory read of this word is done: MB takes `rdata`, or the
    // answer of the PS to an I/O read (`io_reply`) if `mb_io`.
    input  logic        mb_load,
    input  logic        mb_io,
    input  logic [35:0] rdata,
    input  logic [35:0] io_reply,
    // A nonexistent word in this microcycle, from the step (ks10_seq): a
    // page fail with NXM ERR. `clock_en` has the page fail.
    input  logic        nxm,
    // CTRL.MASTER_RESET while the core is stopped (decision 37).
    input  logic        master_reset,
    // The port of the PS to the page table, while the core is stopped.
    input  logic        pt_we,
    input  logic [8:0]  pt_addr,
    input  logic [13:0] pt_wdata,
    output logic [13:0] pt_rdata,
    output logic [35:0] vma = {36{P}},
    output logic [8:0]  vma_flags,       // the order of ks10_ucycle.vma_flags
    output logic        vma_previous,
    output logic [3:0]  cycle,           // read, write test, write, cache inhibit
    output logic        memory_cycle = P,
    output logic [35:0] mb = {36{P}},
    output logic [35:0] vma_word,        // DBM input 5
    output logic        ac_ref,
    output logic        nxm_err = P,
    output logic        bad_data_err = P,
    // The decisions of the word for the step.
    output logic        pf_d,            // this word page-fails
    output logic        nxm_d,           // this word asks for a nonexistent word
    output logic [3:0]  pf_disp,         // PF DISP 10, 04, 02, 01 (DBM input 0)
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
    // The I/O cycles of the word (step R2d).
    output logic        io_read_d,       // completes an I/O read
    output logic        io_write_d,      // completes an I/O write with DP
    output logic        io_cmd           // starts a read, WRU or vector cycle at the edge
);
  // VMA flags: user, fetch, physical, previous, I/O, WRU, vector, I/O byte,
  // extended.
  logic f_user = P, f_fetch = P, f_physical = P, f_previous = P, f_io = P, f_wru = P;
  logic f_vector = P, f_io_byte = P, f_extended = P;
  logic c_read = P, c_write_test = P, c_write = P, c_cache_inhibit = P;

  function automatic logic nb(input logic [17:0] n, input int k);
    return n[17-k];
  endfunction

  // ---- The page table (decision 33 of docs/pl-core.md) [manual] (DPM6
  // E130 to E192). Each entry is 0 at power on, for each fill.
  (* ram_style = "distributed" *) logic [13:0] pt_left[256] = '{default: 14'd0};
  (* ram_style = "distributed" *) logic [13:0] pt_right[256] = '{default: 14'd0};
  logic [7:0] pt_index, pt_wa;
  logic [13:0] entry, pt_new;
  logic pt_core_we, pt_we_left, pt_we_right;
  assign pt_index = vma[16:9];  // VMA 19-26
  assign entry = vma[17] ? pt_right[pt_index] : pt_left[pt_index];
  assign pt_rdata = pt_addr[8] ? pt_right[pt_addr[7:0]] : pt_left[pt_addr[7:0]];
  // PAGE WRITE [manual] (DPMA E119, E134): DP 18, DP 21, VMA USER and DP
  // 25-35 (`Machine::write_page_table`); DP 22 goes nowhere.
  assign pt_new = busy ? {dp[35-18], dp[35-21], f_user, dp[10:0]} : pt_wdata;
  assign pt_wa = busy ? pt_index : pt_addr[7:0];
  assign pt_core_we = ce & page_write;
  assign pt_we_left = busy ? pt_core_we & ~vma[17] : pt_we & ~pt_addr[8];
  assign pt_we_right = busy ? pt_core_we & (vma[17] | vma_sweep) : pt_we & pt_addr[8];
  always_ff @(posedge clk) begin
    if (pt_we_left) pt_left[pt_wa] <= pt_new;
    if (pt_we_right) pt_right[pt_wa] <= pt_new;
  end
  logic e_valid, e_writeable, e_user;
  logic [10:0] e_page;
  assign {e_valid, e_writeable, e_user, e_page} = entry;

  // ---- Before the clock [manual] (DPM5 E118, E8, E30).
  logic spec_mem_wait, spec_mem_clr, set_sweep, spec_prev, mem_en, memory_delay;
  logic io_cycle, stop_main_memory, rpw, bus_cycle, ramfile_write, int_or_err;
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
  // PAGED REF [manual] (DPM9 E38, E119): a virtual cycle with PAGE EN that
  // is not an AC reference reads the page table. PF ERR EN [manual] (DPM6
  // E116, E124, E41): with PAGING OK, an entry that is not valid, a USER
  // that differs from VMA USER, or a write test of a page that is not
  // writeable (`Machine::page_fails`).
  logic paged, page_err, pf_err;
  assign paged = page_en & ~f_physical & memory_cycle & ~ac_ref;
  assign page_err = ~e_valid | (e_user != f_user) | (~e_writeable & c_write_test);
  assign pf_err = paged & ~int_or_err & page_err;
  // STOP MAIN MEMORY [manual] (DPM5 E47): AC REF or PAGE FAIL (DPM6 E54).
  assign stop_main_memory = ac_ref | pf_err | int_or_err;
  assign rpw = c_read & c_write & ~stop_main_memory;
  assign bus_cycle = memory_delay & ~stop_main_memory;
  // The physical address [manual] (DPM8, DPM9 E153 to E179): the page of
  // the entry and VMA 27-35 for a paged reference, else VMA 18-35, with VMA
  // 14-17 if VMA EXTENDED.
  assign address = paged ? {2'd0, e_page, vma[8:0]} : {f_extended ? vma[21:18] : 4'd0, vma[17:0]};
  // A cycle to a word at MEM_WORDS or above (`Machine::nonexistent_memory`).
  // I/O cycles are no memory cycles.
  logic beyond;
  assign beyond = 32'(address) >= 32'(MEM_WORDS);
  assign nxm_d = bus_cycle & ~io_cycle & beyond;
  // The page fail of the word that completes the cycle [manual] (DPM5 E21,
  // CSL5 E32), or of a nonexistent word.
  assign pf_d = (memory_delay & (pf_err | int_or_err)) | nxm_d;
  assign mem_read = bus_cycle & ~io_cycle & c_read & ~beyond;
  assign mem_write = bus_cycle & ~io_cycle & c_write & ~c_read & ~beyond;
  assign io_read_d = bus_cycle & io_cycle & c_read;
  assign io_write_d = bus_cycle & io_cycle & c_write & ~c_read;
  assign force_ramfile = ac_ref & memory_delay & c_read;
  // [manual] DPMA E22, E54: the RAM file takes the DBus at the end of an AC
  // write, and no cache data (decision 29).
  assign ramfile_write = memory_cycle & mem_wait & ac_ref & ~c_read;
  assign ram_write = fmwrite | ramfile_write;
  // MULTI SHIFT with FE SIGN 0 holds the write of the page table, as a page
  // fail does (decision 32).
  assign page_write = page_write_en & clock_en;

  // PF DISP [manual] (DPM6 E116, E115, E9, E47): PAGING OK enables the
  // 74148 E116; its inputs 3 to 1 are a page that is not valid, USER of the
  // page and of VMA differ, and a write test of a page that is not
  // writeable. Its outputs are active low. NXM ERR gives 1 in PF DISP 04 and
  // BAD DATA ERR 1 in PF DISP 02 (`Machine::pf_disp`).
  always_comb begin
    logic paging_ok;
    logic [2:0] a;
    paging_ok = ~ac_ref & page_en & ~f_physical & ~int_or_err;
    if (paging_ok && !e_valid) a = 3'd4;  // ~3
    else if (paging_ok && e_user != f_user) a = 3'd5;  // ~2
    else if (paging_ok && !e_writeable && c_write_test) a = 3'd6;  // ~1
    else a = 3'd7;
    pf_disp = {~int_or_err, ~a[2] | nxm_err, ~a[1] | bad_data_err, a[0]};
  end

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
    if (mb_load) mb <= mb_io ? io_reply : rdata;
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
    // A nonexistent word: NXM ERR sets in its page fail [manual]
    // (EK-OKS10-TM-002 5.6.5; M8621-0-DPMC rev D, E4, E10).
    if (ce && nxm) nxm_err <= 1'b1;
    // The master reset (decision 37): RESET A gives MEM WAIT, so CLEAR MEM
    // CYCLE clears NXM ERR and BAD DATA ERR; and PAGE WRITE EN goes to 0.
    if (master_reset) begin
      nxm_err <= 1'b0;
      bad_data_err <= 1'b0;
      page_write_en <= 1'b0;
    end
  end

  assign vma_flags = {f_extended, f_io_byte, f_vector, f_wru, f_io, f_previous, f_physical, f_fetch,
                      f_user};
  assign vma_previous = f_previous;
  assign cycle = {c_cache_inhibit, c_write, c_write_test, c_read};
  assign vma_word = {f_user, 1'b0, f_fetch, c_read, c_write_test, c_write, 1'b0, c_cache_inhibit,
                     f_physical, f_previous, f_io, f_wru, f_vector, f_io_byte, vma[21:0]};

  // A read, WRU or vector cycle starts at the edge: a MEM EN word that is
  // not after an RPW cycle, with READ in the new cycle type and an I/O flag
  // in the VMA flags after the edge (`started` and `io_command` of
  // `Machine::step_word`).
  logic io_next;
  assign io_next = vma_en ? |flags_load[4:2] : io_cycle;
  assign io_cmd = mem_en & ~rpw & cycle_next[3] & io_next;
endmodule
