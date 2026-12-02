// Verilator co-simulation of the first core (rtl/ks10/ks10_core.sv, steps R1
// to R2e2 of docs/pl-core.md) with the microcode-level model
// emu/ks10-core-uop, through its C interface (spec/capi.toml, emu/ks10-capi).
//
// The model is the reference. After each microcycle the testbench compares
// each field of ks10_ucycle that the core has with the state of the core.
// At the first difference it prints the microcycle, the address of the
// word, the field and both values in octal, and ends that run.
//
// The runs: the power-up sequence to the halt loop, then for each case of
// the case file (written by emu/ks10-core-uop/examples/cosim_cases.rs from
// emu/ks10-core-uop/src/cases.rs) the single instruction of tests/instructions.rs:
// power-up to HALTLP, the ACs, the instruction and its operands, PC in the
// 2901 register A/PC, the MSEC counter just before its carry (a tick of the
// 1 ms timer at the end of the next microcycle), the flags, and CONTINUE
// without RUN; then the microcode runs to the halt loop again. Both sides
// get each of these actions at the same microcycle boundary.
//
// The time base (decision 36 of docs/pl-core.md; docs/time.md): both sides
// run in device time with the same ucycle_ns, 40 ns unless a run sets
// another. The testbench gives the core the increments Q, R, D, A, B and
// M; it computes A, B and M from Q, R and D itself, as the PS does. After
// each microcycle it compares TIME, the MSEC counter, their remainders and
// the tick. A write of the counters goes to the model through
// ks10_uop_set_time and to the core through its port.
//
// The memory of the testbench answers each request after a random number
// of clocks from the seed. The fill of the core is its parameter FILL; the
// build gives the same value as KS10_FILL.
//
// A stop of the model ("not modelled") ends a run, as NOT RUN. It is not a
// fault of the core, but it is not a pass: the summary lists each such
// run, and the exit status is 1. A device read of corrected data (APR
// flag 29, `events` bit 1 of the record) also ends a run as NOT RUN: the
// core has no preset of flag 29 before it is decided (decision 45 of
// docs/pl-core.md).
//
// The device side (step R2e2; decisions 41 to 47 and 54 of
// docs/pl-core.md): the testbench plays the PS with the effects of the
// model. It keeps t0, the device time at the start of the next microcycle,
// and D, W and R: the deadline, the watch of CTY_WATCH and the bus
// requests that it gave the core last (the inputs `deadline`, `watch_*`
// and `bus_req`). They change only at a stop of the core, or at a change
// of the model between microcycles (`set_time`, a deposit, a master reset,
// an input of the script). At an I/O stop it writes R = `io_bus_req` and
// D = `io_deadline` of the record before the answer. After the edge (and
// after the answer of a read, WRU or vector cycle) the core gives a device
// stop: DOORBELL, DEADLINE or CTY. The testbench predicts the stop of each
// microcycle from t0, D, W and the records alone (the stop check): a rise
// of APR flag 25 (the doorbell); a NICOND word with t0 >= D; a NICOND word
// at or after a processor write of the address of W while W is enabled.
// The cause and the microcycle of the core must be those of the
// prediction. At a device stop it writes the device writes of the model
// into its memory, R = `bus_req`, D and W of the model after the word,
// and then answers with `dev_reply` and INT10 = `events` bit 0. In a
// microcycle without a device stop the record must have no device effect
// (the effect check): no event, no device write, and the requests R (or
// `io_bus_req` after an I/O stop). At each stop, STOP_TIME of the core
// must be t0. Between microcycles, when the instruction count changes, the
// script of the CTY of the model runs (`ks10_uop_script_tick`), and an
// input gives a new D and W.
//
// The I/O cycles (step R2d; decisions 6 and 34 of docs/pl-core.md): the
// core stops for each of them, a read, WRU or vector cycle after the edge
// of its microcycle, a write before it. The testbench plays the PS: it
// checks the request of the core (the address, I/O BYTE, WRU, VECTOR, the
// PI level, the data of a write) against the record of the model, waits a
// random number of clocks in which the request must hold, and gives the
// answer of the model (`io_word` and the bit that sets I/O LATCH, or
// whether a controller took the write). The model has the answers from
// ks10_machine::bus. The clocks of these stops are not clocks of the
// microcycle. The comparison of the microcycle comes after the answer.
//
// Main memory has MEM_WORDS words on both sides (spec/regmap.toml): the
// model gets the size through ks10_uop_set_memory_words, the core has it
// as its parameter. A word at MEM_WORDS or above is a nonexistent memory
// (NXM ERR and a page fail) on both sides, so a request of the core for
// such a word is a fault of the core.
//
// The page table (decision 33 of docs/pl-core.md): after each microcycle
// that writes it, and at the end of each run, the testbench compares all
// 512 entries of the core (through its port of the PS) with those of the
// model (ks10_uop_page_table).
//
// With --load-cram, each run first writes the control RAM of the core
// through the port of the PS, and the model gets the same words
// (ks10_uop_new_cram). The build for it has an empty control RAM
// (CRAM_FILE ""). The microcycles of the load are not microcycles of the
// core: no step runs.
//
// With --fuzz, each run fills the control RAM of both sides with random
// microwords from the seed of the run (random_cram), and runs both from
// power on for at most --limit microcycles. In one run of two both sides
// first get random entries of the page table (random_entries). Each run has a random
// ucycle_ns (random_inc) and random counters at the start. The runs of odd
// seeds first set the console inputs TRAP EN and 1 MSEC EN on both sides
// (decision 32 of docs/pl-core.md); their ucycle_ns is mostly 100 000 ns or
// more, so that the core makes a tick at least every 10 microcycles. The
// seeds with bit 1 set the console input I/O DATA CYCLE. A
// stop of the model or the end of the scope ends a
// fuzz run: the summary counts these ends by kind, and they are not
// failures. A difference is a failure. The result is the number of
// microcycles compared; with --min-cycles it must reach a minimum.
//
// Usage: tb_ks10 --cases FILE [--seed N] [--quick] [--case TEXT] [--max-wait N]
//                [--coverage CRAM] [--load-cram CRAM]
//        tb_ks10 --fuzz SEED [--runs N] [--limit N] [--min-cycles N] [--max-wait N]
//                [--seeds FILE] [--coverage X]
//        tb_ks10 --directed [--limit N] [--coverage X]
//        tb_ks10 --wall [--seed N]
//        tb_ks10 --long-words CRAM
//        tb_ks10 --diag IMAGE --cases FILE [--limit N] [--load-cram CRAM] [--passes N]
//        tb_ks10 --its-boot DISK --cases FILE [--limit N]
//   --quick         only the power-up and every eighth case
//   --case          only the cases whose name contains TEXT
//   --coverage      print the values of the dispatch, skip, special, RAM
//                   file address and DBus fields of the words that ran,
//                   from the control RAM file CRAM (rtl/gen/ks10_cram.mem);
//                   with --fuzz, the microcycles for each value of some
//                   fields of the random words (CRAM is not read); with
//                   --directed, the counts of `count_word` and
//                   `count_paging` for each case; each run prints the I/O
//                   counts of `count_io`
//   --load-cram     load the control RAM file CRAM (the form of
//                   rtl/gen/ks10_cram.mem) through the port before each run;
//                   with --diag, for example a DEC microcode
//   --fuzz          random microwords: runs SEED to SEED + N - 1 (--runs,
//                   default 100), each at most --limit microcycles (default
//                   20000); --seeds adds the seeds of a file (one decimal
//                   seed on each line, # for a comment), for example the
//                   seeds of runs that once differed
//   --directed      the directed cases of `directed_cases`, `paging_cases`
//                   and `io_cases`: small control RAMs for words that
//                   random words reach seldom; each must be equal to the
//                   limit (default 50 microcycles)
//   --wall          the core alone with TICK_MODE wall clock and off
//                   (`wall_main`): the counters after each clock and the
//                   1 ms flag after each microcycle against values that the
//                   testbench computes with exact integers
//   --long-words    count the words of the control RAM file CRAM that have
//                   the long form (decision 26 of docs/pl-core.md)
//   --diag          a DEC diagnostic that runs alone, from the image IMAGE
//                   of emu/ks10-core-uop/examples/diag_image.rs (`Run::diag`;
//                   FILE gives HALTLP and the 2901 register A/PC), at most
//                   --limit microcycles (default 50 000 000); with
//                   --load-cram, on that microcode: its HALTLP and the
//                   register of the PC must be those of FILE. An image
//                   with a `subsm` line is a program under SUBSM: the
//                   script of the CTY answers its questions with the
//                   switches of the line, and it passes when the CTY of the
//                   model has "END PASS n." (n the iterations of the image,
//                   or N of --passes) with no error message. An image with
//                   an `end_pc` line ends at the first instruction boundary
//                   with that PC (DSKCG on the ITS microcode, `How::Dskcg`
//                   of ks10_machine::diag)
//   --its-boot      the ITS boot to "IN OPERATION" on the CTY of the model
//                   (`Run::its_boot`), from the disk image DISK, which the
//                   model writes: give it a copy. At most --limit
//                   microcycles (default 400 000 000)
// The runs of --diag and --its-boot end as a difference after 10 000 000
// microcycles without an instruction (STALL_CYCLES of the tests of
// emu/ks10-core-uop), and print the CPU time and the rate of the
// comparison (microcycles in each second).
//
// The build of `make cosim-long` (decision 55 of docs/pl-core.md) gives
// KS10_TB_MEM_WORDS, the MEM_WORDS of the core (-GMEM_WORDS), and
// KS10_TB_PUBLIC: Verilator makes the arrays of the 2901 registers, the
// stack and the page table readable (tb/ks10/cosim_long.vlt), and the
// testbench reads them without an `eval` of their read ports. It still
// compares Q through its port, index 17 and the RAM file port.
// With --load-cram, the loaded word at HALTLP must be the word of FILE
// (`haltlp_check`), or the testbench stops before the first run.
// In each run, each microcycle must take CYCLE_CLOCKS clocks without the
// memory clocks, or 2 * CYCLE_CLOCKS for a word of the long form.
// Exit status 0 if each run is equal at each microcycle.

#include <algorithm>
#include <chrono>
#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <fstream>
#include <map>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

#include "Vks10_core.h"
#include "verilated.h"
#ifdef KS10_TB_PUBLIC
#include "Vks10_core___024root.h"
#endif

#include "../gen/ks10_capi.h"
// regmap.h also has KS10_CRAM_WIDTH, the width of the memory CRAM of the
// register block; the testbench uses the fields of ks10_fields.h.
#include "../gen/regmap.h"
#undef KS10_CRAM_WIDTH
#include "../gen/ks10_fields.h"

#ifndef KS10_FILL
#error "the build gives KS10_FILL, the parameter FILL of the core"
#endif
#ifndef KS10_CYCLE_CLOCKS
#error "the build gives KS10_CYCLE_CLOCKS, the parameter CYCLE_CLOCKS of the core"
#endif

namespace {

constexpr uint64_t FILL = KS10_FILL;
// The words of main memory: MEM_WORDS of spec/regmap.toml, the default of
// the parameter MEM_WORDS of ks10_core, or KS10_TB_MEM_WORDS of the build.
#ifdef KS10_TB_MEM_WORDS
constexpr uint32_t MEM_WORDS = KS10_TB_MEM_WORDS;
#else
constexpr uint32_t MEM_WORDS = KS10_MEM_WORDS_RESET;
#endif
constexpr uint32_t PAGE_ENTRIES = KS10_PAGE_TABLE_DEPTH;
constexpr uint64_t WORD_MASK = (1ull << 36) - 1;

using u128 = unsigned __int128;

// TICK_MODE of the core (ks10_core_pkg).
constexpr uint32_t TICK_OFF = 0, TICK_DEVICE = 1, TICK_WALL = 2;

// The increment of each event of the time base (docs/time.md, "Two
// counters, one event"): ucycle_ns = Q + R/D ns, and A + B/M counts of
// 4.1 MHz for the MSEC counter. One count is 10 000/41 ns, so A + B/M =
// 41 (Q D + R) / (10 000 D) with M = 10 000 D. The testbench computes A, B
// and M here, as the PS does; the model computes its own.
constexpr uint64_t MAX_EVENT_NS = 999024;  // one tick at most in an event
struct Inc {
    uint64_t q = 40, r = 0, d = 1;
    uint64_t units() const { return q * d + r; }  // ucycle_ns in units of 1/D ns
    uint64_t m() const { return 10000 * d; }
    uint64_t a() const { return 41 * units() / m(); }
    uint64_t b() const { return 41 * units() % m(); }
    bool valid() const {
        return d >= 1 && d <= 65535 && r < d && units() >= 1 && units() <= MAX_EVENT_NS * d;
    }
    std::string text() const {
        char t[64];
        if (r == 0) std::snprintf(t, sizeof t, "%" PRIu64 " ns", q);
        else std::snprintf(t, sizeof t, "%" PRIu64 " + %" PRIu64 "/%" PRIu64 " ns", q, r, d);
        return t;
    }
};
Inc inc_of_units(uint64_t units, uint64_t d) { return Inc{units / d, units % d, d}; }

// The four counters: TIME in ns and its remainder (units of 1/D ns), the
// MSEC counter (12 bits) and its remainder (units of 1/M counts).
struct Time {
    uint64_t ns = 0, ns_rem = 0, msec = 0, msec_rem = 0;
};

// The counters just before a carry of the MSEC counter, for any increment:
// the next event ticks. TIME keeps its value.
Time before_tick(const Time& t, const Inc& i) { return Time{t.ns, t.ns_rem, 07777, i.m() - 1}; }

// A control RAM for ks10_uop_new_cram: two values for each microword, bits
// 107 to 64 of the word in the first, bits 63 to 0 in the second.
using Cram = std::vector<uint64_t>;

// A field of a 108-bit microword, with the bits of MICRO (bit 0 at the left
// end is bit 107 of the number).
u128 field_mask(int first, int last) {
    int n = last - first + 1;
    return ((u128(1) << n) - 1) << (107 - last);
}
uint64_t get_field(u128 w, int first, int last) {
    return uint64_t((w >> (107 - last)) & ((u128(1) << (last - first + 1)) - 1));
}
u128 set_field(u128 w, int first, int last, uint64_t v) {
    return (w & ~field_mask(first, last)) | ((u128(v) << (107 - last)) & field_mask(first, last));
}
#define FIELD(name) KS10_U_##name##_FIRST, KS10_U_##name##_LAST

// The long form of decision 26 of docs/pl-core.md, from the fields of the
// word, as the testbench reads the rule there: a source of the 2901
// function uses D, and the D input takes DP before the clock (DBUS 1, or
// DBUS 3 with DBM 0 to 4). Such a word takes 2 * CYCLE_CLOCKS clocks.
// Decision 31 removed the second case of the rule (the RAMADR 7 address).
bool long_form(u128 w) {
    uint64_t lsrc = get_field(w, FIELD(LSRC)), rsrc = get_field(w, FIELD(RSRC));
    uint64_t dbus = get_field(w, FIELD(DBUS)), dbm = get_field(w, FIELD(DBM));
    bool d_used = lsrc >= 5 || rsrc >= 5;
    return d_used && (dbus == 1 || (dbus == 3 && dbm <= 4));
}

// The microcycles of the long form that the runs compared.
uint64_t g_long = 0;

// The I/O cycles of the compared microcycles (step R2d of docs/pl-core.md),
// from the record of the model: the read, WRU and vector cycles with and
// without an answer, and with an answer that sets I/O LATCH; the writes
// that a controller took and those that no controller took; and, from the
// words of a loaded control RAM, the words with SKIP/-IO BUSY by the value
// of the copy of the latch that they read, and with CLR IO BUSY and CLR IO
// LATCH. A run without a loaded control RAM has no copy of the words, so
// it does not count the fields (`fields` 0). The device stops of the core
// (step R2e2) by cause.
struct IoCounts {
    uint64_t reads = 0, reads_answered = 0, reads_latch = 0;
    uint64_t wru = 0, wru_latch = 0, vector = 0, vector_answered = 0, vector_latch = 0;
    uint64_t writes = 0, writes_taken = 0;
    uint64_t skip_0 = 0, skip_1 = 0, clr_busy = 0, clr_latch = 0;
    uint64_t doorbells = 0, deadlines = 0, ctys = 0, int10 = 0, device_writes = 0, new_requests = 0;
    bool fields = false;
    std::string text() const {
        char t[768], f[256];
        if (fields)
            std::snprintf(f, sizeof f,
                          "SKIP/-IO BUSY with the copy 0 %" PRIu64 ", 1 %" PRIu64 "; CLR IO BUSY %" PRIu64
                          ", CLR IO LATCH %" PRIu64,
                          skip_0, skip_1, clr_busy, clr_latch);
        else
            std::snprintf(f, sizeof f, "SKIP/-IO BUSY and CLR not counted (no loaded control RAM)");
        std::snprintf(t, sizeof t,
                      "I/O reads %" PRIu64 " (%" PRIu64 " answered, %" PRIu64 " set the latch), WRU %" PRIu64
                      " (%" PRIu64 " set the latch), vector %" PRIu64 " (%" PRIu64 " answered, %" PRIu64
                      " set the latch), writes %" PRIu64 " (%" PRIu64 " taken); %s; device stops: "
                      "doorbell %" PRIu64 ", deadline %" PRIu64 ", CTY %" PRIu64 " (%" PRIu64
                      " with INT 10, %" PRIu64 " with new requests, %" PRIu64 " device writes)",
                      reads, reads_answered, reads_latch, wru, wru_latch, vector, vector_answered,
                      vector_latch, writes, writes_taken, f, doorbells, deadlines, ctys, int10,
                      new_requests, device_writes);
        return t;
    }
};
IoCounts g_io;

// The control RAM file of `make gen` (rtl/gen/ks10_cram.mem): 2048 lines of
// 27 hex digits.
Cram read_cram(const char* path) {
    std::ifstream in(path);
    if (!in) {
        std::fprintf(stderr, "FATAL: cannot read %s\n", path);
        std::exit(2);
    }
    Cram c;
    std::string line;
    while (std::getline(in, line)) {
        if (line.empty()) continue;
        if (line.size() != 27) {
            std::fprintf(stderr, "FATAL: %s: a line of %zu digits\n", path, line.size());
            std::exit(2);
        }
        c.push_back(std::stoull(line.substr(0, 11), nullptr, 16));
        c.push_back(std::stoull(line.substr(11), nullptr, 16));
    }
    if (c.size() != 2 * KS10_CRAM_WORDS) {
        std::fprintf(stderr, "FATAL: %s: %zu words, not %d\n", path, c.size() / 2, KS10_CRAM_WORDS);
        std::exit(2);
    }
    return c;
}

struct Rng {
    uint64_t s;
    explicit Rng(uint64_t seed) : s(seed * 0x9E3779B97F4A7C15ull + 0x1234567) {}
    uint64_t next() {
        s ^= s >> 12;
        s ^= s << 25;
        s ^= s >> 27;
        return s * 0x2545F4914F6CDD1Dull;
    }
    uint32_t below(uint32_t n) { return n ? uint32_t(next() % n) : 0; }
};

// A random ucycle_ns for a run of --fuzz: half of the values are a whole
// number of ns, the others a fraction with a random D up to 65 535. With
// `large` (the runs with TRAP EN and 1 MSEC EN), 3 runs in 4 take 100 000
// to 999 024 ns, so that the MSEC counter carries at least every 10
// microcycles. The other values are from 1/D ns to 999 024 ns, with about
// as many runs in each power of 2 of the units of 1/D ns.
Inc random_inc(Rng& r, bool large) {
    uint64_t d = r.below(2) ? 1 : 1 + r.below(65535);
    uint64_t lo = 1, hi = MAX_EVENT_NS * d;
    if (large && r.below(4) != 0) {
        lo = 100000 * d;
    } else {
        unsigned bits = 1 + r.below(unsigned(64 - __builtin_clzll(hi)));
        if (bits < 64 && (1ull << bits) - 1 < hi) hi = (1ull << bits) - 1;
    }
    return inc_of_units(lo + r.next() % (hi - lo + 1), d);
}

// Random counters at the start of a run of --fuzz. One run in 8 starts at
// most 2^32 ns before TIME wraps at 2^64 ns.
Time random_time(Rng& r, const Inc& i) {
    Time t;
    t.ns = r.below(8) == 0 ? ~0ull - r.next() % (1ull << 32) : r.next() >> r.below(64);
    t.ns_rem = r.below(uint32_t(i.d));
    t.msec = r.below(4096);
    t.msec_rem = r.next() % i.m();
    return t;
}

// A random control RAM for --fuzz. Each word starts with 108 random bits,
// the bits that the RAM file does not carry included. Then some fields get
// values with a bias, so that the model runs many microcycles before a stop
// ("not modelled").
// The values that the model does not handle come from emu/ks10-core-uop,
// machine.rs: SPEC code 2 of groups 40 and 20 (`check_spec`), RAMADR 3 and
// 5 (`ram_address`), DISP/MUL without J bit 10 (`next_address`), CALL with
// RETURN, MULTI SHIFT with MEM, FMWRITE or a SPEC group (`step_cycle`).
// SPEC/APR FLAGS keeps its frequency: the doorbell is a device stop of the
// core (step R2e2). APR EN is less frequent: with PAGE EN and an I/O flag in VMA the
// model stops. One word in 6 is a word of an I/O cycle (`io_word`). DISP input 3 of group 10 (the
// page fail inputs, 0 since decision 33) keeps its random value. A MULTI
// SHIFT word counts FE up, so that its loop ends. The word at 3777, where a page fail goes, completes no memory
// cycle. The sources of the 2901 function, ACALU, DIVIDE and MULTI PREC
// keep their random values: DP before the clock is Y with D = 0 in each
// word, the lines of E603 are always defined (decision 30 of
// docs/pl-core.md), and RAMADR 1 is always AC + ACN (decision 40). The bias
// only selects the inputs; it is not a part of the comparison.
// The words of an I/O cycle in the random control RAM (step R2d of
// docs/pl-core.md). A random DP rarely gives an I/O cycle that a
// controller answers: without VMA EXTENDED the controller is 0, and the
// model stops on most registers there. So these words build the VMA in
// 2901 register 15 (octal): one loads its left half with the VMA flags and
// the controller, one its right half with a register address; a MEM word
// with DP FUNC loads VMA from it and starts the cycle, and a SPEC/MEM WAIT
// word with DP of that register completes it. The flags have VMA PHYSICAL
// (a virtual I/O cycle with PAGE EN stops the model) and READ or WRITE
// with I/O, WRU or VECTOR; the controller is 0, 1 or 3. The addresses: the
// memory status register 100000, the console register (bit 19), the page
// registers, the status and maintenance registers of an adapter
// (ks10_machine::devregs::uba), the registers of the disk adapter RH11 at
// 776700, a register with no device, and any address. A write of the
// memory status register then has the data 0,,100000, so it forces no
// check bits. Other words take SKIP/-IO BUSY, CLR IO LATCH or CLR IO BUSY,
// or SPEC/LOAD PI from a random register: WRU and vector cycles need a PI
// level in progress. The other fields of these words are 0, but J, DISP,
// SKIP and CALL keep the values of the random word `w`.
constexpr uint64_t IO_REG = 015;
u128 io_word(Rng& r, u128 w) {
    u128 t = 0;
    for (auto [first, last] : {std::pair<int, int>{FIELD(J)}, {FIELD(DISP)}, {FIELD(SKIP)}, {FIELD(CALL)}})
        t = set_field(t, first, last, get_field(w, first, last));
    auto half = [&](bool left, uint64_t n) {
        u128 v = set_field(t, FIELD(AD), 037);  // D OR 0
        v = set_field(v, FIELD(RSRC), 7);
        v = set_field(v, FIELD(DEST), 1);
        v = set_field(v, FIELD(B), IO_REG);
        v = set_field(v, FIELD(CLKL), left);
        v = set_field(v, FIELD(CLKR), !left);
        v = set_field(v, FIELD(DBUS), 3);
        v = set_field(v, FIELD(DBM), 7);
        return set_field(v, FIELD(NUM), n);
    };
    auto dp_of = [&](uint64_t reg) {
        u128 v = set_field(t, FIELD(AD), 034);  // 0 OR A
        v = set_field(v, FIELD(RSRC), 4);
        v = set_field(v, FIELD(A), reg);
        return set_field(v, FIELD(DEST), 3);
    };
    switch (r.below(10)) {
        case 0:
        case 1: {
            // DEC 3 READ, 5 WRITE, 8 PHYSICAL, 10 I/O, 11 WRU, 12 VECTOR, 13
            // I/O BYTE, 14-17 the controller: the bits of the left half.
            static const uint64_t kinds[] = {041200, 041200, 011200, 011200, 041100, 041040};
            static const uint64_t controllers[] = {0, 1, 3, 3};
            return half(true, kinds[r.below(6)] | (r.below(4) ? 0 : 020) | controllers[r.below(4)]);
        }
        case 2:
        case 3: {
            uint64_t a;
            switch (r.below(8)) {
                case 0: a = 0100000; break;
                case 1: a = 0200000 | r.below(0100000); break;
                case 2: a = 0763000 + r.below(64); break;
                case 3: a = 0763100 + r.below(2); break;
                case 4: a = 0776700 + 2 * r.below(16); break;
                case 5: a = 0100; break;
                default: a = r.below(01000000); break;
            }
            return half(false, a);
        }
        case 4:
        case 5: {
            u128 v = dp_of(IO_REG);
            v = set_field(v, FIELD(MEM), 1);
            v = set_field(v, FIELD(DP_FUNC), 1);
            v = set_field(v, FIELD(LDVMA), 1);
            v = set_field(v, FIELD(WAIT), 1);
            return set_field(v, FIELD(EXT_ADR), r.below(2));
        }
        case 6: return set_field(dp_of(IO_REG), FIELD(SPEC), 017);  // MEM WAIT
        case 7: return set_field(t, FIELD(SKIP), 065);  // SKIP/-IO BUSY only
        case 8: return set_field(set_field(t, FIELD(DEST), 3), FIELD(SPEC), 012 + r.below(2));
        default: return set_field(dp_of(r.below(16)), FIELD(SPEC), 043);  // LOAD PI
    }
}

u128 random_word(Rng& r, bool page_fail_entry) {
    auto bit = [&](uint32_t one_in) { return r.below(one_in) == 0; };
    u128 w = (u128(r.next()) << 64 | r.next()) & ((u128(1) << 108) - 1);
    static const uint64_t ramadr[] = {0, 1, 2, 4, 6, 7};
    uint64_t ra = ramadr[r.below(6)];
    w = set_field(w, FIELD(RAMADR), ra);
    // SPEC: half of the words have no group.
    uint64_t en = bit(2) ? 0 : 1 + r.below(7), low = r.below(8);
    if ((en & 6) && low == 2) low = 1;
    if ((en & 2) && low == 5 && !bit(2)) en &= ~2u;  // APR EN
    w = set_field(w, FIELD(SPEC), en << 3 | low);
    // DISP and SKIP: half of the words enable no group (70).
    uint64_t disp = bit(2) ? 070 : r.below(64);
    uint64_t j = get_field(w, FIELD(J));
    if (!(disp & 010) && (disp & 7) == 2) j |= 2;  // DISP/MUL: J bit 10
    w = set_field(w, FIELD(J), j);
    w = set_field(w, FIELD(DISP), disp);
    w = set_field(w, FIELD(SKIP), bit(2) ? 070 : r.below(64));
    bool ret = !(disp & 020) && (disp & 3) == 1;
    w = set_field(w, FIELD(CALL), !ret && bit(8));
    w = set_field(w, FIELD(FMWRITE), bit(4));
    // The word at 3777, where a page fail goes (upc 7777), completes no
    // memory cycle: a page fail there would repeat at once.
    bool mem = !page_fail_entry && bit(4);
    if (page_fail_entry && (en & 1) && low == 7) en &= ~1u;
    w = set_field(w, FIELD(SPEC), en << 3 | low);
    w = set_field(w, FIELD(MEM), mem);
    if (mem) {
        w = set_field(w, FIELD(DP_FUNC), bit(8));
        w = set_field(w, FIELD(EXT_ADR), bit(8));
    }
    w = set_field(w, FIELD(DIVIDE), bit(8));
    w = set_field(w, FIELD(MULTI_PREC), bit(8));
    bool multi_shift = bit(16);
    w = set_field(w, FIELD(MULTI_SHIFT), multi_shift);
    if (multi_shift) {
        // The word runs again while FE SIGN is 1 (`Machine::step_cycle`):
        // FE counts up by S# (1 to 7) to end the loop, as the ITS words do.
        w = set_field(w, FIELD(MEM), 0);
        w = set_field(w, FIELD(FMWRITE), 0);
        w = set_field(w, FIELD(SPEC), get_field(w, FIELD(SPEC)) & 7);
        w = set_field(w, FIELD(LOADFE), 1);
        w = set_field(w, FIELD(SCAD), 4);
        w = set_field(w, FIELD(SCADA), 1);
        w = set_field(w, FIELD(SCADB), 0);
        w = set_field(w, FIELD(S_NUM), 1 + r.below(7));
    }
    // The word at 3777 completes no memory cycle (above).
    if (!page_fail_entry && bit(6)) return io_word(r, w);
    return w;
}

// Random entries of the page table that both sides get through their ports
// before a run of --fuzz, in one run of two: each of the 512 entries in a
// random order. Three in four entries are valid; the page is mostly below
// MEM_WORDS / 512, so that a paged reference reaches memory, else any of
// the 2048 pages.
std::vector<std::pair<uint32_t, uint64_t>> random_entries(Rng& r) {
    std::vector<std::pair<uint32_t, uint64_t>> v;
    if (r.below(2)) return v;
    std::vector<uint32_t> order(PAGE_ENTRIES);
    for (uint32_t k = 0; k < PAGE_ENTRIES; k++) order[k] = k;
    for (uint32_t k = PAGE_ENTRIES - 1; k > 0; k--) std::swap(order[k], order[r.below(k + 1)]);
    for (uint32_t k : order) {
        uint64_t valid = r.below(4) != 0, writeable = r.below(2), user = r.below(2);
        uint64_t page = r.below(4) ? r.below(MEM_WORDS / 512) : r.below(04000);
        v.push_back({k, valid << 13 | writeable << 12 | user << 11 | page});
    }
    return v;
}

Cram random_cram(uint64_t seed) {
    Rng r(seed);
    Cram c;
    for (int a = 0; a < KS10_CRAM_WORDS; a++) {
        u128 w = random_word(r, a == 03777);
        c.push_back(uint64_t(w >> 64));
        c.push_back(uint64_t(w));
    }
    return c;
}

struct Case {
    std::string name;
    uint64_t inst = 0;
    uint64_t ac[16] = {};
    uint64_t mem[2] = {};
    uint64_t flags = 0;
    // The line `reset_case`: the case starts after CTRL.MASTER_RESET and
    // the run to the halt loop (the doorbell case; cases::scope_cases).
    bool reset = false;
};

// A program case (`cases::programs`): words of memory, the start address,
// the flags, the address of its HALT, and the words to compare at the end.
struct Prog {
    std::string name;
    uint64_t start = 0, flags = 0, halt = 0;
    std::vector<std::pair<uint64_t, uint64_t>> words;
    std::vector<uint64_t> check;
};

struct CaseFile {
    uint64_t haltlp = 0, pc = 0, code = 0, e = 0;
    // The word of the microcode of the case file at HALTLP (high and low
    // part, the form of read_cram), if the file gives it.
    bool has_haltlp_word = false;
    uint64_t haltlp_hi = 0, haltlp_lo = 0;
    std::vector<uint64_t> fills;
    std::vector<Case> cases;
    std::vector<Prog> progs;
};

CaseFile read_cases(const char* path) {
    std::ifstream in(path);
    if (!in) {
        std::fprintf(stderr, "FATAL: cannot read %s\n", path);
        std::exit(2);
    }
    CaseFile f;
    std::string line;
    while (std::getline(in, line)) {
        if (line.empty() || line[0] == '#') continue;
        std::istringstream s(line);
        std::string key;
        s >> key;
        s >> std::oct;
        if (key == "haltlp") s >> f.haltlp;
        else if (key == "haltlp_word") {
            std::string hex;
            s >> hex;
            if (hex.size() != 27) {
                std::fprintf(stderr, "FATAL: bad line: %s\n", line.c_str());
                std::exit(2);
            }
            f.haltlp_hi = std::stoull(hex.substr(0, 11), nullptr, 16);
            f.haltlp_lo = std::stoull(hex.substr(11), nullptr, 16);
            f.has_haltlp_word = true;
        } else if (key == "pc") s >> f.pc;
        else if (key == "code") s >> f.code;
        else if (key == "e") s >> f.e;
        else if (key == "fill") {
            uint64_t v;
            s >> v;
            f.fills.push_back(v);
        } else if (key == "case" || key == "reset_case") {
            Case c;
            c.reset = key == "reset_case";
            s >> c.inst;
            for (auto& a : c.ac) s >> a;
            s >> c.mem[0] >> c.mem[1] >> c.flags;
            std::getline(s >> std::ws, c.name);
            if (!s && !s.eof()) {
                std::fprintf(stderr, "FATAL: bad line: %s\n", line.c_str());
                std::exit(2);
            }
            f.cases.push_back(c);
        } else if (key == "prog") {
            Prog p;
            s >> p.start >> p.flags >> p.halt;
            std::getline(s >> std::ws, p.name);
            f.progs.push_back(p);
        } else if ((key == "word" || key == "check") && !f.progs.empty()) {
            uint64_t a, w;
            if (key == "word") {
                s >> a >> w;
                f.progs.back().words.push_back({a, w});
            } else {
                while (s >> a) f.progs.back().check.push_back(a);
            }
        } else {
            std::fprintf(stderr, "FATAL: unknown line: %s\n", line.c_str());
            std::exit(2);
        }
    }
    return f;
}

// With --load-cram: each run starts from the halt loop at HALTLP of the
// case file, and the console starts the program there. The word of the
// loaded control RAM at HALTLP must be the word of the case file. The
// text of the difference, or "" if the words are equal.
std::string haltlp_check(const CaseFile& cf, const Cram& c) {
    char text[320];
    if (!cf.has_haltlp_word) {
        std::snprintf(text, sizeof text, "the case file gives no word at HALTLP %04" PRIo64, cf.haltlp);
        return text;
    }
    const uint64_t hi = c[2 * cf.haltlp], lo = c[2 * cf.haltlp + 1];
    if (hi == cf.haltlp_hi && lo == cf.haltlp_lo) return "";
    std::snprintf(text, sizeof text,
                  "the loaded control RAM has the word %011" PRIx64 "%016" PRIx64 " at HALTLP %04" PRIo64
                  ", the case file the word %011" PRIx64 "%016" PRIx64
                  ": the runs start from the halt loop of the case file",
                  hi, lo, cf.haltlp, cf.haltlp_hi, cf.haltlp_lo);
    return text;
}

// The words of the control RAM that ran, and the deepest stack.
struct Coverage {
    std::vector<uint64_t> runs = std::vector<uint64_t>(4096, 0);
    uint64_t max_sp = 0;
    // --fuzz --coverage: the compared microcycles for each value of some
    // fields of the word that ran, and for some combinations.
    std::map<std::string, std::map<uint64_t, uint64_t>> values;
    std::map<std::string, uint64_t> combinations;
};

uint64_t d_input(uint64_t w) {
    uint64_t sign = (w >> 35) & 1 ? 3ull << 38 : 0;
    return sign | (w << 2);
}

// The most microcycles without an instruction in a run of --diag or
// --its-boot: STALL_CYCLES of emu/ks10-core-uop/tests/diag.rs and
// tests/deadline.rs.
constexpr uint64_t STALL_CYCLES = 10000000;

// An error message in the CTY output (`has_error` of
// emu/ks10-core-uop/tests/diag.rs). The help text of DSKDA has the word
// too: "^E PRINT ERROR PC AND TOTAL ERRORS" (DSKDAM.MAC).
bool has_error(const std::string& out) {
    const std::string help = "PRINT ERROR PC AND TOTAL ERRORS";
    std::string rest;
    size_t from = 0;
    for (size_t p; (p = out.find(help, from)) != std::string::npos; from = p + help.size())
        rest.append(out, from, p - from);
    rest.append(out, from, std::string::npos);
    return rest.find("ERROR") != std::string::npos;
}

// NotRun: the model has a function that the comparison does not cover (a
// memory error of the model, a device read of corrected data).
enum class End { Pass, Differ, Unmodelled, NotRun, Limit };

// The kind of the end of a run, for the counts of --fuzz: the text of a
// stop of the model with each number as "n".
std::string kind_of(const std::string& text) {
    std::string k;
    for (size_t i = 0; i < text.size(); i++) {
        if (text[i] >= '0' && text[i] <= '9') {
            k += 'n';
            while (i + 1 < text.size() && text[i + 1] >= '0' && text[i + 1] <= '9') i++;
        } else {
            k += text[i];
        }
    }
    return k;
}

struct Run {
    const CaseFile& cf;
    std::unique_ptr<VerilatedContext> ctx;
    Rng& rng;
    uint32_t max_wait;
    std::string name;
    std::unique_ptr<Vks10_core> core;
    ks10_uop* m = nullptr;
    std::vector<uint64_t> mem;
    int wait_left = -1;
    bool beyond = false;  // the core asked for a word at MEM_WORDS or above
    uint32_t beyond_address = 0;
    // The device side of the PS (decision 54 of docs/pl-core.md): D, W and
    // R as the core has them (the inputs `deadline`, `watch_*` and
    // `bus_req`), t0 (the device time at the start of the microcycle), a
    // processor write of the watched address since the last device stop of
    // a NICOND word or master reset (`watch_hit`), and the APR flags and
    // the instruction count before the microcycle.
    uint64_t dl = ~0ull, watch = 0, req = 0, t0 = 0;
    bool watch_hit = false;
    uint64_t prev_flags = (FILL != 0) ? 0377 : 0, prev_count = 0;
    // The device stops of the run by cause.
    uint64_t doorbells = 0, deadlines = 0, ctys = 0;
    // The directed cases (`fuzz`): before microcycle k (from 0) the PS
    // writes DEADLINE, CTY_WATCH or the counters of the time base (TIME in
    // ns, remainder 0); at the I/O stop of microcycle k it writes DEADLINE
    // in place of `io_deadline`. These are writes that a PS may make: D is
    // a bound, and the stop check predicts from the values written.
    using At = std::vector<std::pair<uint64_t, uint64_t>>;
    At deadline_at, watch_at, io_deadline_at, time_at;
    uint64_t k_now = ~0ull;
    // A program under SUBSM (--diag) and the ITS boot (--its-boot): the CTY
    // output of the model after each device stop; the run ends when it has
    // the text `cty_want`.
    bool cty_check = false, cty_end = false;
    std::string cty, cty_want;
    // With a value, run_until ends as a difference after so many
    // microcycles without an instruction.
    uint64_t stall_limit = 0;
    // The answer of the PS to the last I/O cycle, as IO_REPLY of the
    // register block holds it: the word of the last read, WRU or vector
    // cycle, and the bit of the last answer.
    uint64_t reply_word = 0;
    bool reply_latch = false;
    // The microcycles (from 0, in `fuzz`) whose read, WRU or vector cycle
    // gets CTRL.MASTER_RESET on both sides in place of the answer of the
    // PS; `hold_wait` is 1 in such a microcycle.
    std::vector<uint64_t> resets_in_wait;
    bool hold_wait = false;
    std::string io_error;  // the request of the core differs from the model
    uint64_t last_upc = 0;  // the address of the word of the last microcycle
    uint64_t fe_before = 0;  // FE before the last microcycle
    uint64_t compared = 0;  // microcycles compared
    // Microcycles compared with a page write, with a page write and VMA
    // SWEEP, and at upc 7777 (the page fail word).
    uint64_t page_writes = 0, sweeps = 0, page_fails = 0;
    uint64_t reads = 0, writes = 0, waits = 0;  // memory requests and their wait clocks
    std::string reason;
    std::string kind;  // the kind of the end, for the counts of --fuzz
    Coverage& cov;
    const Cram* words = nullptr;  // the control RAM that the run loaded
    Inc inc;          // ucycle_ns of both sides
    Time now;         // the counters after the last microcycle or write
    uint64_t ticks = 0;  // microcycles with a tick that the runs compared

    // Each run has its own context and core: a power-on. With `cram`, the
    // control RAM of the core gets these words through the port, and the
    // model is made with them.
    Run(const CaseFile& f, Rng& r, uint32_t w, std::string n, Coverage& c,
        const Cram* cram = nullptr)
        : cf(f), ctx(std::make_unique<VerilatedContext>()), rng(r), max_wait(w), name(std::move(n)),
          cov(c) {
        core = std::make_unique<Vks10_core>(ctx.get());
        m = cram ? ks10_uop_new_cram(FILL, cram->data(), KS10_CRAM_WORDS) : ks10_uop_new(FILL);
        if (!m || ks10_uop_set_memory_words(m, MEM_WORDS) != KS10_OK) {
            std::fprintf(stderr, "FATAL: the model cannot be made\n");
            std::exit(2);
        }
        mem.assign(MEM_WORDS, (FILL >> 2) & WORD_MASK);
        core->clk = 0;
        core->eval();
        if (!set_ucycle(Inc{})) {
            std::fprintf(stderr, "FATAL: the model takes no ucycle_ns of 40 ns\n");
            std::exit(2);
        }
        if (cram) load(*cram);
        words = cram;
        if (!refresh()) {
            std::fprintf(stderr, "FATAL: ks10_uop_device_deadline or ks10_uop_bus_requests failed\n");
            std::exit(2);
        }
    }

    // D, W and R into the inputs of the core: the registers DEADLINE,
    // CTY_WATCH and BUS_REQ of the PS.
    void put_device_side() {
        Vks10_core& k = *core;
        k.deadline = dl;
        k.bus_req = uint32_t(req) & 0177;
        k.watch_en = (watch >> 31) & 1;
        k.watch_addr = uint32_t(watch) & 0x3fffff;
        k.eval();
    }
    // The PS reads D, W and R of the model after a change of the model
    // between microcycles, and writes them.
    bool refresh() {
        uint64_t d = 0, w = 0, r = 0;
        if (ks10_uop_device_deadline(m, &d, &w) != KS10_OK || ks10_uop_bus_requests(m, &r) != KS10_OK)
            return false;
        dl = d;
        watch = w;
        req = r;
        put_device_side();
        return true;
    }

    // ucycle_ns on both sides, in device time: the increments of the core.
    // Only before the first microcycle, while the remainders are 0: the
    // model rounds them to the new denominators, the core does not.
    bool set_ucycle(const Inc& i) {
        if (ks10_uop_set_ucycle_ns(m, i.q, i.r, i.d) != KS10_OK) return false;
        inc = i;
        set_increments(i, TICK_DEVICE);
        return true;
    }
    void set_increments(const Inc& i, uint32_t mode) {
        Vks10_core& k = *core;
        k.tick_mode = mode;
        k.inc_q = uint32_t(i.q);
        k.inc_r = uint32_t(i.r);
        k.inc_d = uint32_t(i.d);
        k.inc_a = uint32_t(i.a());
        k.inc_b = uint32_t(i.b());
        k.inc_m = uint32_t(i.m());
        k.eval();
    }

    // The counters on both sides: the model through the C interface, the
    // core through its port (one clock).
    bool set_time(const Time& t) {
        if (ks10_uop_set_time(m, t.ns, t.ns_rem, t.msec, t.msec_rem) != KS10_OK) return false;
        write_core_time(t);
        now = t;
        return refresh();
    }
    void write_core_time(const Time& t) {
        Vks10_core& k = *core;
        port([&](bool on) {
            k.time_we = on;
            k.time_wdata_ns = on ? t.ns : ~t.ns;
            k.time_wdata_ns_rem = uint32_t(on ? t.ns_rem : ~t.ns_rem) & 0xffff;
            k.time_wdata_msec = uint32_t(on ? t.msec : ~t.msec) & 07777;
            k.time_wdata_msec_rem = uint32_t(on ? t.msec_rem : ~t.msec_rem) & 0x3fffffff;
        });
    }

    // Write the control RAM of the core through the port of the PS: one
    // clock for each word. Without the write strobe, the port has another
    // address and the complement of the word: the core must not take them.
    void load(const Cram& c) {
        Vks10_core& k = *core;
        for (uint32_t a = 0; a < KS10_CRAM_WORDS; a++) {
            port([&](bool on) {
                k.cram_we = on;
                k.cram_addr = on ? a : (a + 1) % KS10_CRAM_WORDS;
                uint64_t hi = c[2 * a], lo = c[2 * a + 1];
                if (!on) hi = ~hi, lo = ~lo;
                k.cram_wdata[0] = uint32_t(lo);
                k.cram_wdata[1] = uint32_t(lo >> 32);
                k.cram_wdata[2] = uint32_t(hi);
                k.cram_wdata[3] = uint32_t(hi >> 32) & 0xfff;
            });
        }
        // The read of port B gives each word one clock after its address,
        // with the bits that the control RAM carries.
        for (uint32_t a = 0; a < KS10_CRAM_WORDS; a++) {
            k.cram_addr = a;
            clock();
            uint64_t lo = uint64_t(k.cram_rdata[1]) << 32 | k.cram_rdata[0];
            uint64_t hi = uint64_t(k.cram_rdata[3]) << 32 | k.cram_rdata[2];
            if (lo != (c[2 * a + 1] & KS10_CRAM_CARRIED_LOW) || hi != (c[2 * a] & KS10_CRAM_CARRIED_HIGH)) {
                std::fprintf(stderr, "FATAL: the read of control RAM word %04o through port B gives "
                             "%011" PRIx64 "%016" PRIx64 "\n", a, hi, lo);
                std::exit(1);
            }
        }
    }
    ~Run() {
        core->final();
        ks10_uop_free(m);
    }

    // One clock, with the memory of the testbench.
    void clock() {
        core->mem_ack = 0;
        if (core->mem_req) {
            if (wait_left < 0) wait_left = int(rng.below(2) ? rng.below(max_wait + 1) : 0);
            if (wait_left == 0) {
                uint32_t a = core->mem_address;
                if (a >= MEM_WORDS) {
                    // A nonexistent word: the core must give a page fail
                    // in place of the request (step()).
                    beyond = true;
                    beyond_address = a;
                    if (!core->mem_we) core->mem_rdata = 0;
                } else if (core->mem_we) {
                    mem[a] = core->mem_wdata & WORD_MASK;
                    writes++;
                } else {
                    core->mem_rdata = mem[a];
                    reads++;
                }
                core->mem_ack = 1;
                wait_left = -1;
            } else {
                wait_left--;
                waits++;
            }
        }
        core->eval();
        core->clk = 1;
        core->eval();
        ctx->timeInc(5);
        core->clk = 0;
        core->mem_ack = 0;
        core->eval();
        ctx->timeInc(5);
    }

    // A write of a port of the PS: one clock with the strobe.
    template <typename F>
    void port(F set) {
        set(true);
        clock();
        set(false);
        core->eval();
    }

    // One microcycle of the core. Port B of the control RAM reads the word
    // at upc in the clock of the step. The clocks of the microcycle without
    // a memory request, plus the last clock of a write, must be
    // CYCLE_CLOCKS, or 2 * CYCLE_CLOCKS for the long form (decision 26).
    bool long_word = false;
    std::string clock_error;

    // The request of the core while it waits for the PS (IO_REQUEST and
    // IO_DATA).
    struct Req {
        bool cmd, wait;
        uint32_t address, byte, wru, vector, level;
        uint64_t data;
        bool operator==(const Req& o) const {
            return cmd == o.cmd && wait == o.wait && address == o.address && byte == o.byte &&
                   wru == o.wru && vector == o.vector && level == o.level && data == o.data;
        }
    };
    Req request() const {
        const Vks10_core& c = *core;
        return Req{bool(c.o_io_cmd), bool(c.o_io_wait), c.o_req_address, c.o_req_byte, c.o_req_wru,
                   c.o_req_vector, c.o_req_level, c.o_io_data & WORD_MASK};
    }
    bool io_differ(const char* field, uint64_t model, uint64_t got, const ks10_ucycle& u) {
        if (model == got) return false;
        char text[256];
        std::snprintf(text, sizeof text,
                      "microcycle %" PRIu64 ", upc %04" PRIo64 ": the I/O request: %s model %" PRIo64
                      " core %" PRIo64,
                      u.cycles, last_upc, field, model, got);
        io_error = text;
        return true;
    }
    // The answer of the PS to an I/O stop, after 0 to 19 clocks in which
    // the request must hold: `io_reply` for one clock. The word changes
    // only for a read, WRU or vector cycle; for a write the register block
    // keeps the word of the last read.
    bool answer(bool read, uint64_t word, bool latch, const ks10_ucycle& u) {
        const Req r0 = request();
        for (uint32_t k = rng.below(4) ? 0 : rng.below(20); k > 0; k--) {
            clock();
            if (!(request() == r0)) {
                io_differ("the request changes while the core waits", 0, 1, u);
                return false;
            }
        }
        Vks10_core& c = *core;
        if (read) reply_word = word & WORD_MASK;
        reply_latch = latch;
        c.io_reply_word = reply_word;
        c.io_reply_latch = latch;
        c.io_reply = 1;
        clock();
        c.io_reply = 0;
        c.eval();
        return true;
    }
    // At each I/O stop (decision 54 of docs/pl-core.md): STOP_TIME of the
    // core is t0, and the PS writes BUS_REQ = `io_bus_req` and DEADLINE =
    // `io_deadline` of the record (the values after the I/O cycles of the
    // word and before its devices); the watch does not change. The answer
    // comes 0 to 19 clocks later (`answer`).
    bool io_stop(const ks10_ucycle& u) {
        if (io_differ("STOP_TIME at the I/O stop", t0, core->o_stop_time, u)) return false;
        req = u.io_bus_req;
        dl = u.io_deadline;
        for (auto& [k, v] : io_deadline_at)
            if (k == k_now) dl = v;
        put_device_side();
        return true;
    }
    // An I/O write of the core against bits 16 to 18 of the record. IO_DATA
    // loads in the first clock of the wait, the clock in which the register
    // block stops the run.
    bool io_write(const ks10_ucycle& u) {
        clock();
        if (!io_stop(u)) return false;
        const Req r = request();
        if (io_differ("the wait for the answer to the write", 1, r.wait, u)) return false;
        if (io_differ("a write (io bit 16)", (u.io >> 16) & 1, 1, u)) return false;
        if (io_differ("the address of the write", u.io_write_address, r.address, u)) return false;
        if (io_differ("I/O BYTE of the write", (u.io >> 17) & 1, r.byte, u)) return false;
        if (io_differ("the data of the write", u.io_data, r.data, u)) return false;
        return answer(false, 0, (u.io >> 18) & 1, u);
    }
    // A read, WRU or vector cycle of the core against bits 0 to 8 of the
    // record; the answer is the word and bit 8. With `hold_wait`, no
    // answer: the core keeps waiting, and `step` gives the master reset.
    bool io_read(const ks10_ucycle& u) {
        if (!io_stop(u)) return false;
        const Req r = request();
        if (io_differ("a read, WRU or vector cycle (io bit 0)", u.io & 1, 1, u)) return false;
        if (io_differ("WRU", (u.io >> 1) & 1, r.wru, u)) return false;
        if (io_differ("VECTOR", (u.io >> 2) & 1, r.vector, u)) return false;
        if (io_differ("I/O BYTE", (u.io >> 3) & 1, r.byte, u)) return false;
        if (io_differ("the PI level", (u.io >> 4) & 7, r.level, u)) return false;
        if (io_differ("the address", u.io_address, r.address, u)) return false;
        if (hold_wait) return true;
        return answer(true, u.io_word, (u.io >> 8) & 1, u);
    }

    bool core_step(const ks10_ucycle& u) {
        beyond = false;
        clock_error.clear();
        io_error.clear();
        core->cram_addr = core->o_upc & (KS10_CRAM_WORDS - 1);
        core->step = 1;
        clock();
        core->step = 0;
        u128 w = u128(uint64_t(core->cram_rdata[3]) << 32 | core->cram_rdata[2]) << 64 |
                 (uint64_t(core->cram_rdata[1]) << 32 | core->cram_rdata[0]);
        long_word = long_form(w);
        // The register of the long form loads once, in clock CYCLE_CLOCKS
        // of the count (`early_load` of ks10_seq), and only in that form.
        int n = 0, early = 0;
        bool write = false, early_bad = false, io_wrote = false;
        for (int k = 0; k < 10000 && core->busy; k++) {
            // An I/O write waits before its edge for the answer of the PS.
            if (core->o_io_wait) {
                if (io_wrote) {
                    io_differ("a second wait for the answer to the write", 0, 1, u);
                    return true;
                }
                io_wrote = true;
                if (!io_write(u)) return true;
                continue;
            }
            if (core->o_early_load) {
                early++;
                early_bad |= !long_word || core->mem_req || n != KS10_CYCLE_CLOCKS - 1;
            }
            // The clocks of an I/O cycle (the read of the answer, the wait
            // for the PS) are not clocks of the microcycle.
            if (!core->mem_req && !core->o_io_hold) n++;
            else if (core->mem_req && core->mem_we) write = true;
            clock();
        }
        if (core->busy) return false;
        if (!io_wrote && ((u.io >> 16) & 1)) {
            io_differ("a write (io bit 16): the core does not wait for the answer", 1, 0, u);
            return true;
        }
        // A read, WRU or vector cycle stops the core after the edge.
        if (core->o_io_cmd) {
            if (!io_read(u)) return true;
        } else if (u.io & 1) {
            io_differ("a read, WRU or vector cycle (io bit 0): the core has no request", 1, 0, u);
            return true;
        }
        if (core->o_io_cmd && !hold_wait) {
            io_differ("the core waits after the answer", 0, 1, u);
            return true;
        }
        early_bad |= core->o_early_load || early != (long_word ? 1 : 0);
        int expect = (long_word ? 2 : 1) * KS10_CYCLE_CLOCKS;
        if (early_bad) {
            char text[160];
            std::snprintf(text, sizeof text, "upc %04" PRIo64 ": the register of the long form loads %d times%s",
                          uint64_t(core->o_upc), early, early == 1 ? ", in another clock" : "");
            clock_error = text;
        } else if (n + write != expect) {
            char text[160];
            std::snprintf(text, sizeof text, "upc %04" PRIo64 ": the microcycle takes %d clocks, not %d%s",
                          uint64_t(core->o_upc), n + int(write), expect,
                          long_word ? " (long form)" : "");
            clock_error = text;
        }
        return !core->busy;
    }

    bool differ(const char* field, uint64_t model, uint64_t got, const ks10_ucycle& u) {
        if (model == got) return false;
        char text[256];
        std::snprintf(text, sizeof text,
                      "microcycle %" PRIu64 ", upc %04" PRIo64 ": %s model %" PRIo64
                      " core %" PRIo64,
                      u.cycles, last_upc, field, model, got);
        reason = text;
        kind = std::string("difference in ") + field;
        return true;
    }

    // Compare the state of the core with the record of the model. With
    // `latch_mask`, only those bits of `latches`.
    bool compare(const ks10_ucycle& u, uint64_t latch_mask = ~0ull) {
        Vks10_core& c = *core;
        char f[32];
        if (differ("cycles", u.cycles, c.o_cycles, u)) return false;
        if (differ("instructions", u.instructions, c.o_instructions, u)) return false;
        if (differ("upc", u.upc, c.o_upc, u)) return false;
        if (differ("sp", u.sp, c.o_sp, u)) return false;
        // The stack, the 2901 registers and Q through the read ports of the
        // PS, without a clock; in the long build the arrays themselves.
#ifdef KS10_TB_PUBLIC
        const auto* rp = c.rootp;
        for (int k = 0; k < 16; k++) {
            std::snprintf(f, sizeof f, "stack[%o]", k);
            if (differ(f, u.stack[k], rp->ks10_core__DOT__i_cra__DOT__stack[k], u)) return false;
        }
        for (int k = 0; k < 16; k++) {
            std::snprintf(f, sizeof f, "r[%o]", k);
            if (differ(f, u.r[k], rp->ks10_core__DOT__i_alu__DOT__r[k], u)) return false;
        }
#else
        for (int k = 0; k < 16; k++) {
            std::snprintf(f, sizeof f, "stack[%o]", k);
            c.dbg_stack_index = k;
            c.eval();
            if (differ(f, u.stack[k], c.dbg_stack_data, u)) return false;
        }
        for (int k = 0; k < 16; k++) {
            std::snprintf(f, sizeof f, "r[%o]", k);
            c.dbg_alu_index = k;
            c.eval();
            if (differ(f, u.r[k], c.dbg_alu_data, u)) return false;
        }
#endif
        if (differ("q", u.q, c.o_q, u)) return false;
        c.dbg_alu_index = 16;
        c.eval();
        if (differ("q (read port)", u.q, c.dbg_alu_data, u)) return false;
        c.dbg_alu_index = 17;
        c.eval();
        if (differ("read port index 17", 0, c.dbg_alu_data, u)) return false;
        // The RAM file through the read port of the PS, at the address of
        // the write of the microcycle.
        if (u.writes & 1) {
            c.ram_addr = uint32_t(u.ram_address);
            c.eval();
            if (differ("RAM file (read port)", u.ram_word, c.ram_rdata_ps, u)) return false;
        }
        if (differ("dp", u.dp, c.o_dp, u)) return false;
        if (differ("sc", u.sc, c.o_sc, u)) return false;
        if (differ("fe", u.fe, c.o_fe, u)) return false;
        if (differ("ir", u.ir, c.o_ir, u)) return false;
        if (differ("xr", u.xr, c.o_xr, u)) return false;
        if (differ("blocks", u.blocks, c.o_blocks, u)) return false;
        if (differ("vma", u.vma, c.o_vma, u)) return false;
        if (differ("vma_flags", u.vma_flags, c.o_vma_flags, u)) return false;
        if (differ("cycle", u.cycle, c.o_cycle, u)) return false;
        if (differ("mb", u.mb, c.o_mb, u)) return false;
        if (differ("flags", u.flags, c.o_flags, u)) return false;
        if (differ("apr_enables", u.apr_enables, c.o_apr_enables, u)) return false;
        if (differ("apr_flags", u.apr_flags, c.o_apr_flags, u)) return false;
        if (differ("pi", u.pi, c.o_pi, u)) return false;
        if (differ("bus", u.bus, c.o_bus, u)) return false;
        if (differ("writes", u.writes, c.o_writes, u)) return false;
        if (differ("ram_address", u.ram_address, c.o_ram_address, u)) return false;
        if (differ("mem_address", u.mem_address, c.o_mem_address, u)) return false;
        if (differ("ram_word", u.ram_word, c.o_ram_word, u)) return false;
        if (differ("csl", u.csl, c.o_csl, u)) return false;
        if (differ("latches", u.latches & latch_mask, c.o_latches & latch_mask, u)) return false;
        // E603: bits 0 to 4. Each line is defined (decision 30 of
        // docs/pl-core.md); bits 9 to 12 of the record are always 1.
        if (differ("e603", u.e603 & 037, c.o_e603, u)) return false;
        // The time base (decision 36 of docs/pl-core.md).
        if (differ("time_ns", u.time_ns, c.o_time_ns, u)) return false;
        if (differ("time_rem", u.time_rem, c.o_time_rem, u)) return false;
        if (differ("msec", u.msec, c.o_msec, u)) return false;
        if (differ("msec_rem", u.msec_rem, c.o_msec_rem, u)) return false;
        if (differ("tick", u.tick, c.o_tick, u)) return false;
        // A page write: all entries of the page table.
        if ((u.writes & 4) && !compare_page_table(u)) return false;
        return true;
    }

    // The entries of the page table of the core, through its port of the
    // PS, against the model. In the long build the arrays of the halves:
    // entry k is entry k mod 400 (octal) of the left half below 400, else
    // of the right half (the index of the port).
    uint64_t page_table_reads = 0;
    bool compare_page_table(const ks10_ucycle& u) {
        Vks10_core& c = *core;
        char f[32];
        for (uint32_t k = 0; k < PAGE_ENTRIES; k++) {
            uint64_t e = 0;
            if (ks10_uop_page_table(m, k, &e) != KS10_OK) {
                reason = "ks10_uop_page_table failed";
                return false;
            }
            std::snprintf(f, sizeof f, "page table [%o]", k);
#ifdef KS10_TB_PUBLIC
            const auto* rp = c.rootp;
            const uint64_t got = (k & 0400) ? rp->ks10_core__DOT__i_mem__DOT__pt_right[k & 0377]
                                            : rp->ks10_core__DOT__i_mem__DOT__pt_left[k & 0377];
            if (differ(f, e, got, u)) return false;
#else
            c.pt_addr = k;
            c.eval();
            if (differ(f, e, c.pt_rdata, u)) return false;
#endif
        }
        page_table_reads++;
        return true;
    }

    // A write of the page table on both sides, through the ports.
    bool set_page_entry(uint32_t k, uint64_t e) {
        if (ks10_uop_set_page_table(m, k, uint32_t(e)) != KS10_OK) return false;
        Vks10_core& c = *core;
        port([&](bool on) {
            c.pt_we = on;
            c.pt_addr = on ? k : (k + 1) % PAGE_ENTRIES;
            c.pt_wdata = uint32_t(on ? e : ~e) & 037777;
        });
        return true;
    }

    // CTRL.MASTER_RESET on both sides (decision 37 of docs/pl-core.md).
    // On a failure, `reason` says which side failed.
    bool master_reset() {
        if (ks10_uop_ctrl_master_reset(m) != KS10_OK) {
            reason = "ks10_uop_ctrl_master_reset failed";
            return false;
        }
        Vks10_core& c = *core;
        port([&](bool on) { c.master_reset = on; });
        // The reset starts the settle time of the core again (decision 22 of
        // docs/pl-core.md): `settled` comes after CYCLE_CLOCKS - 1 clocks,
        // and the first microcycle waits for it, as the register block does.
        int k = 0;
        for (; k < 16 && !c.o_settled; k++) clock();
        if (k != KS10_CYCLE_CLOCKS - 1) {
            reason = "the master reset: settled after " + std::to_string(k) + " clocks";
            return false;
        }
        // The reset clears BUS_REQ, the APR flags and the pending hit of
        // the watch (decisions 44 and 47); the PS then writes BUS_REQ,
        // DEADLINE and CTY_WATCH of its devices (decision 48).
        req = 0;
        put_device_side();
        prev_flags = 0;
        watch_hit = false;
        if (c.o_dev_done || c.o_dev_watch) {
            reason = "the master reset does not clear the flag of the device stop or the pending hit of the watch";
            return false;
        }
        if (!refresh()) {
            reason = "ks10_uop_device_deadline failed";
            return false;
        }
        return true;
    }

    // The device side of the microcycle `u` (decision 54 of docs/pl-core.md),
    // after its I/O stops: the stop check, the service of a device stop, and
    // the effect check.
    enum Cause { NONE, DOORBELL, DEADLINE, CTY };
    static const char* cause_name(Cause c) {
        static const char* const names[] = {"no device stop", "DOORBELL", "DEADLINE", "CTY"};
        return names[c];
    }
    End device_side(const ks10_ucycle& u) {
        Vks10_core& c = *core;
        char text[400];
        if (u.events & 2) {
            std::snprintf(text, sizeof text,
                          "microcycle %" PRIu64 ", upc %04" PRIo64
                          ": the model reads corrected data in a device (APR flag 29, decision 45)",
                          u.cycles, last_upc);
            reason = text;
            kind = "a device read of corrected data";
            return End::NotRun;
        }
        const bool io = u.io & 0200001;
        const bool nicond = u.instructions != prev_count;
        // The prediction from t0, D, W and the records. A master reset in
        // the wait of a read ends the word: it has no device stop.
        if (((watch >> 31) & 1) && (u.writes & 2) && u.mem_address == (watch & 0x3fffff)) watch_hit = true;
        Cause want = NONE, got = NONE;
        if (!hold_wait) {
            if (u.apr_flags & ~prev_flags & 0100) want = DOORBELL;
            else if (nicond && t0 >= dl) want = DEADLINE;
            else if (nicond && watch_hit) want = CTY;
            // The term of the run control (decision 48).
            if (!c.o_io_cmd && !c.o_dev_done) {
                if (c.o_dev_doorbell) got = DOORBELL;
                else if (c.o_nicond && c.o_dev_due) got = DEADLINE;
                else if (c.o_nicond && c.o_dev_watch) got = CTY;
            }
        }
        if (got != want) {
            std::snprintf(text, sizeof text,
                          "microcycle %" PRIu64 ", upc %04" PRIo64
                          ": the stop check: the PS predicts %s, the core gives %s (t0 %" PRIo64
                          ", D %" PRIo64 ", W %" PRIo64 ", NICOND %d, a hit of the watch %d)",
                          u.cycles, last_upc, cause_name(want), cause_name(got), t0, dl, watch,
                          int(nicond), int(watch_hit));
            reason = text;
            kind = "difference in the device stop";
            return End::Differ;
        }
        if (want == NONE) {
            // The effect check.
            const bool effect = u.events || u.device_writes;
            const bool requests = io ? u.bus_req != u.io_bus_req : u.io_bus_req != req || u.bus_req != req;
            if (effect || requests) {
                std::snprintf(text, sizeof text,
                              "microcycle %" PRIu64 ", upc %04" PRIo64
                              ": a device effect of the model at a word where the core did not stop "
                              "(events %" PRIo64 ", device writes %" PRIu64 ", requests %03" PRIo64
                              " before the devices and %03" PRIo64 " after, R %03" PRIo64 ")",
                              u.cycles, last_upc, u.events, u.device_writes, u.io_bus_req, u.bus_req, req);
                reason = text;
                kind = "a device effect without a device stop";
                return End::Differ;
            }
            return End::Pass;
        }
        if (c.o_stop_time != t0) {
            std::snprintf(text, sizeof text,
                          "microcycle %" PRIu64 ", upc %04" PRIo64 ": STOP_TIME at the %s stop: model %" PRIo64
                          " core %" PRIo64,
                          u.cycles, last_upc, cause_name(want), t0, uint64_t(c.o_stop_time));
            reason = text;
            kind = "difference in STOP_TIME";
            return End::Differ;
        }
        // The function of the PS: the device writes to guest memory, BUS_REQ,
        // DEADLINE and CTY_WATCH of the model after the word, then DEV_REPLY
        // with INT10 after 0 to 19 clocks.
        if (u.device_writes) {
            std::vector<uint64_t> a(u.device_writes), w(u.device_writes);
            const size_t n = ks10_uop_device_writes(m, a.data(), w.data(), a.size());
            if (n != u.device_writes) {
                reason = "ks10_uop_device_writes gives another count than the record";
                return End::Differ;
            }
            for (size_t k = 0; k < n; k++) {
                if (a[k] >= MEM_WORDS) {
                    std::snprintf(text, sizeof text, "a device write of the model at %" PRIo64
                                  ", at MEM_WORDS or above", a[k]);
                    reason = text;
                    return End::Differ;
                }
                mem[a[k]] = w[k] & WORD_MASK;
            }
            g_io.device_writes += n;
        }
        g_io.new_requests += u.bus_req != req;
        req = u.bus_req;
        if (ks10_uop_device_deadline(m, &dl, &watch) != KS10_OK) return bad("device_deadline");
        put_device_side();
        for (uint32_t k = rng.below(4) ? 0 : rng.below(20); k > 0; k--) clock();
        c.dev_reply = 1;
        c.dev_reply_int10 = u.events & 1;
        clock();
        c.dev_reply = 0;
        c.dev_reply_int10 = 0;
        c.eval();
        if (!c.o_dev_done || c.busy) {
            std::snprintf(text, sizeof text,
                          "microcycle %" PRIu64 ", upc %04" PRIo64 ": after DEV_REPLY the core %s",
                          u.cycles, last_upc, c.busy ? "runs" : "does not mark the device stop done");
            reason = text;
            kind = "difference in the device stop";
            return End::Differ;
        }
        if (nicond) watch_hit = false;
        switch (want) {
            case DOORBELL: doorbells++, g_io.doorbells++; break;
            case DEADLINE: deadlines++, g_io.deadlines++; break;
            default: ctys++, g_io.ctys++; break;
        }
        g_io.int10 += u.events & 1;
        if (cty_check) read_cty();
        return End::Pass;
    }

    // One microcycle on both sides.
    End step(ks10_ucycle& u) {
        last_upc = u.upc;
        const ks10_ucycle before = u;
        fe_before = core->o_fe;
        t0 = now.ns;
        // The page table entry of VMA 18-26 before the microcycle, for the
        // counts of --coverage.
        uint64_t entry = 0;
        if (words) ks10_uop_page_table(m, uint32_t(before.vma >> 9) & 0777, &entry);
        int s = ks10_uop_step(m, &u);
        if (s == KS10_STOP) {
            char text[256];
            ks10_uop_stop_text(m, text, sizeof text);
            reason = std::string("the model stops: ") + text;
            const char* what = std::strstr(text, ": ");
            kind = "the model stops: " + kind_of(what ? what + 2 : text);
            return End::Unmodelled;
        }
        if (s != KS10_OK) {
            reason = "ks10_uop_step: status " + std::to_string(s);
            return End::Differ;
        }
        if (!core_step(u)) {
            reason = "the core does not end the microcycle";
            return End::Differ;
        }
        if (!io_error.empty()) {
            reason = io_error;
            kind = "difference in the I/O request";
            return End::Differ;
        }
        if (!clock_error.empty()) {
            reason = "microcycle " + std::to_string(u.cycles) + ", " + clock_error;
            kind = "clocks of the microcycle";
            return End::Differ;
        }
        if (beyond) {
            char text[160];
            std::snprintf(text, sizeof text,
                          "microcycle %" PRIu64 ", upc %04" PRIo64
                          ": the core asks for the word %o, at MEM_WORDS or above",
                          u.cycles, last_upc, beyond_address);
            reason = text;
            return End::Differ;
        }
        // The memory of the model has check bits; the core has none before
        // step R3. A write of the memory status register can force check
        // bits, and a later read then gives BAD DATA ERR in the model.
        // (The record before the first microcycle is 0, not the state.)
        if (before.cycles && (u.latches & 0200) && !(before.latches & 0200)) {
            reason = "microcycle " + std::to_string(u.cycles) +
                     ": BAD DATA ERR of the model (the check bits of the memory, step R3)";
            kind = "the model has a memory error";
            return End::NotRun;
        }
        End d = device_side(u);
        if (d != End::Pass) return d;
        // In a wait that a master reset ends, the core has E167 from before
        // the answer: a vector cycle drops the request of its device in the
        // model (decision 44). Its bits 8 to 14 are compared after the
        // reset.
        constexpr uint64_t E167 = 0177ull << 8;
        if (!compare(u, hold_wait ? ~E167 : ~0ull)) return End::Differ;
        compared++;
        prev_flags = u.apr_flags;
        prev_count = u.instructions;
        // CTRL.MASTER_RESET in place of the answer (decision 37 of
        // docs/pl-core.md; spec/regmap.toml, CTRL.MASTER_RESET): it ends
        // the wait of the core, and the device part of E167 takes BUS_REQ
        // (`io_bus_req`). The next microcycle compares the bus state.
        if (hold_wait) {
            hold_wait = false;
            char text[200];
            if (!core->o_io_cmd) {
                std::snprintf(text, sizeof text,
                              "microcycle %" PRIu64 ", upc %04" PRIo64
                              ": no read, WRU or vector cycle waits for the master reset",
                              u.cycles, last_upc);
                reason = text;
                return End::Differ;
            }
            if (!master_reset()) return End::Differ;
            if (core->o_io_cmd) {
                std::snprintf(text, sizeof text,
                              "microcycle %" PRIu64 ", upc %04" PRIo64
                              ": the master reset does not end the wait for the PS",
                              u.cycles, last_upc);
                reason = text;
                kind = "difference in the I/O request";
                return End::Differ;
            }
            if (differ("latches bits 8 to 14 (E167) after the master reset in the wait", u.latches & E167,
                       core->o_latches & E167, u))
                return End::Differ;
            cov.combinations["a master reset in a wait for the PS"]++;
        }
        if (u.writes & 4) {
            page_writes++;
            if (before.latches & (1u << 17)) sweeps++;
        }
        if ((last_upc & 07777) == 07777) page_fails++;
        now = Time{u.time_ns, u.time_rem, u.msec, u.msec_rem};
        // The script of the CTY at an instruction boundary: an input gives a
        // new D and W.
        if (u.instructions != before.instructions) {
            const int t = ks10_uop_script_tick(m);
            if (t < 0) return bad("script_tick");
            if (t == 1) {
                if (ks10_uop_device_deadline(m, &dl, &watch) != KS10_OK) return bad("device_deadline");
                put_device_side();
            }
        }
        if (u.tick) ticks++;
        if (long_word) g_long++;
        count_io(before, u);
        cov.runs[last_upc & 07777]++;
        if (words) {
            count_word(u);
            count_paging(before, u, entry);
        }
        if (u.sp > cov.max_sp) cov.max_sp = u.sp;
        return End::Pass;
    }

    // The CTY output of the model, and whether it has `cty_want`. The
    // search looks only at the new text and the end of the old text.
    void read_cty() {
        char one[1];
        const size_t n = ks10_uop_cty_output(m, one, sizeof one);
        if (n == cty.size()) return;
        const size_t old = cty.size(), w = cty_want.size();
        std::vector<char> t(n + 1);
        ks10_uop_cty_output(m, t.data(), t.size());
        cty.assign(t.data(), n);
        if (!cty_want.empty())
            cty_end |= cty.find(cty_want, old > w ? old - w : 0) != std::string::npos;
    }

    bool halted(const ks10_ucycle& u) const { return u.upc == cf.haltlp && (u.csl & 0200); }

    // Step until `done` (checked before each step), at most `limit` microcycles.
    template <typename F>
    End run_until(ks10_ucycle& u, uint64_t limit, F done) {
        uint64_t last_count = u.instructions, last_k = 0;
        for (uint64_t k = 0; !done(u); k++) {
            if (k >= limit) {
                reason = "no end after " + std::to_string(limit) + " microcycles";
                return End::Limit;
            }
            if (u.instructions != last_count) {
                last_count = u.instructions;
                last_k = k;
            } else if (stall_limit && k - last_k > stall_limit) {
                char text[160];
                std::snprintf(text, sizeof text, "no instruction in %" PRIu64 " microcycles, at upc %04" PRIo64,
                              stall_limit, uint64_t(u.upc));
                reason = text;
                return End::Limit;
            }
            End e = step(u);
            if (e != End::Pass) return e;
        }
        return End::Pass;
    }

    End power_up(ks10_ucycle& u) {
        std::memset(&u, 0, sizeof u);
        const uint64_t limit = 100000;
        End e = run_until(u, limit, [&](const ks10_ucycle& v) { return v.cycles && halted(v); });
        if (e == End::Limit) {
            char text[160];
            std::snprintf(text, sizeof text,
                          "the power-up: the %s did not reach the halt loop at HALTLP %04" PRIo64
                          " of the case file in %" PRIu64 " microcycles",
                          words ? "loaded control RAM" : "microcode", cf.haltlp, limit);
            reason = text;
        }
        return e;
    }

    End single(const Case& c) {
        ks10_ucycle u;
        End e = power_up(u);
        if (e != End::Pass) return e;
        if (c.reset) {
            // CTRL.MASTER_RESET on both, all ones in word 0, and the run of
            // the microcode to the halt loop (`Machine::console_reset`).
            if (!master_reset()) return End::Differ;
            if (ks10_uop_deposit(m, 0, WORD_MASK) != KS10_OK) return bad("deposit");
            mem[0] = WORD_MASK;
            if (!refresh()) return bad("device_deadline");
            const uint64_t c0 = u.cycles;
            e = run_until(u, 100000, [&](const ks10_ucycle& v) { return v.cycles > c0 && halted(v); });
            if (e != End::Pass) return e;
        }
        // The actions of tests/instructions.rs, in the same order on both.
        Vks10_core& k = *core;
        for (uint32_t a = 0; a < 16; a++) {
            if (ks10_uop_set_ram_file(m, a, c.ac[a]) != KS10_OK) return bad("set_ram_file");
            port([&](bool on) {
                k.ram_we = on;
                k.ram_addr = a;
                k.ram_wdata = c.ac[a];
            });
        }
        const uint64_t words[3][2] = {{cf.code, c.inst}, {cf.e, c.mem[0]}, {cf.e + 1, c.mem[1]}};
        for (auto& w : words) {
            if (ks10_uop_deposit(m, uint32_t(w[0]), w[1]) != KS10_OK) return bad("deposit");
            mem[w[0]] = w[1];
        }
        uint64_t pc = d_input(cf.code);
        if (ks10_uop_set_alu(m, uint32_t(cf.pc), pc) != KS10_OK) return bad("set_alu");
        port([&](bool on) {
            k.alu_we = on;
            k.alu_index = uint32_t(cf.pc);
            k.alu_wdata = pc;
        });
        if (!set_time(before_tick(now, inc))) return bad("set_time");
        if (ks10_uop_set_flags(m, c.flags) != KS10_OK) return bad("set_flags");
        port([&](bool on) {
            k.flags_we = on;
            k.flags_wdata = uint32_t(c.flags);
        });
        // The console command SI: CONTINUE without RUN.
        if (ks10_uop_set_console(m, 2) != KS10_OK) return bad("set_console");
        port([&](bool on) {
            k.csl_we = on;
            k.csl_wdata = 2;
        });
        e = run_until(u, 50, [&](const ks10_ucycle& v) { return !(v.csl & 0200); });
        if (e != End::Pass) return e;
        e = run_until(u, 20000, [&](const ks10_ucycle& v) { return halted(v); });
        if (e != End::Pass) return e;
        // Main memory: each processor write is in the records, so the two
        // memories agree. Check the halt code, the PC, the halt status block
        // and the operands.
        std::vector<uint64_t> check = {0, 1, cf.e, cf.e + 1};
        for (uint64_t a = 0500; a < 0520; a++) check.push_back(a);
        for (uint64_t a : check) {
            uint64_t w = 0;
            ks10_uop_examine(m, uint32_t(a), &w);
            if (w != mem[a]) {
                char text[128];
                std::snprintf(text, sizeof text, "memory %o: model %" PRIo64 " core %" PRIo64,
                              unsigned(a), w, mem[a]);
                reason = text;
                return End::Differ;
            }
        }
        if (mem[0] != 2) {
            reason = "halt code " + std::to_string(mem[0]);
            return End::Differ;
        }
        return End::Pass;
    }

    // A program case from power on: the words, the PC, the flags, then the
    // console command ST without the address: CONTINUE and RUN. Its HALT
    // gives halt code 1 and its PC at 1; the check words must be equal.
    End program(const Prog& p) {
        ks10_ucycle u;
        End e = power_up(u);
        if (e != End::Pass) return e;
        Vks10_core& k = *core;
        for (auto& [a, w] : p.words) {
            if (ks10_uop_deposit(m, uint32_t(a), w) != KS10_OK) return bad("deposit");
            mem[a] = w;
        }
        if (!refresh()) return bad("device_deadline");
        uint64_t pc = d_input(p.start);
        if (ks10_uop_set_alu(m, uint32_t(cf.pc), pc) != KS10_OK) return bad("set_alu");
        port([&](bool on) {
            k.alu_we = on;
            k.alu_index = uint32_t(cf.pc);
            k.alu_wdata = pc;
        });
        if (ks10_uop_set_flags(m, p.flags) != KS10_OK) return bad("set_flags");
        port([&](bool on) {
            k.flags_we = on;
            k.flags_wdata = uint32_t(p.flags);
        });
        if (ks10_uop_set_console(m, 3) != KS10_OK) return bad("set_console");
        port([&](bool on) {
            k.csl_we = on;
            k.csl_wdata = 3;
        });
        e = run_until(u, 50, [&](const ks10_ucycle& v) { return !(v.csl & 0200); });
        if (e != End::Pass) return e;
        e = run_until(u, 400000, [&](const ks10_ucycle& v) { return halted(v); });
        if (e != End::Pass) return e;
        if (!compare_page_table(u)) return End::Differ;
        std::vector<uint64_t> check = {0, 1};
        for (auto& [a, w] : p.words) check.push_back(a);
        check.insert(check.end(), p.check.begin(), p.check.end());
        for (uint64_t a : check) {
            uint64_t w = 0;
            ks10_uop_examine(m, uint32_t(a), &w);
            if (w != mem[a]) {
                char text[128];
                std::snprintf(text, sizeof text, "memory %o: model %" PRIo64 " core %" PRIo64,
                              unsigned(a), w, mem[a]);
                reason = text;
                return End::Differ;
            }
        }
        if (mem[0] != 1 || (mem[1] & 0777777) != p.halt) {
            char text[128];
            std::snprintf(text, sizeof text, "halt code %" PRIo64 " PC %" PRIo64 ", not the HALT at %" PRIo64,
                          mem[0], mem[1], p.halt);
            reason = text;
            return End::Differ;
        }
        return End::Pass;
    }

    // A DEC diagnostic that runs alone (--diag): from power on to the halt
    // loop, its words, PC at its start address, and the console inputs
    // RUN, CONTINUE, TRAP EN, 1 MSEC EN and CACHE EN, as the master reset
    // of the 8080 leaves them (`Machine::console_reset`). It passes when
    // its pass count reaches the iterations, with bit 0 clear, as
    // emu/ks10-core-uop/tests/diag.rs counts it; a halt fails.
    //
    // With `subsm`, the program runs under SUBSM (`How::Subsm` of
    // tests/diag.rs): the script of the CTY of the model answers the
    // questions of SUBSM with the switches `lh` and `rh`, as
    // emu/ks10-core-uop/tests/deadline.rs does. It passes when the CTY of
    // the model has "END PASS n." (n = `passes`) with no error message
    // (decision 50 of docs/pl-core.md; `has_error` of tests/diag.rs). With
    // `end_pc`, it passes at the first instruction boundary with that PC
    // (`How::Dskcg`). The CTY output reaches the model only at a device
    // stop of the core, so the testbench reads it there.
    End diag(const std::vector<std::pair<uint64_t, uint64_t>>& words, uint64_t start,
             uint64_t pascnt, uint64_t iterations, uint64_t limit, bool subsm, const std::string& lh,
             const std::string& rh, uint64_t passes, const uint64_t* end_pc) {
        ks10_ucycle u;
        End e = power_up(u);
        if (e != End::Pass) return e;
        stall_limit = STALL_CYCLES;
        Vks10_core& k = *core;
        for (auto& [a, w] : words) {
            if (ks10_uop_deposit(m, uint32_t(a), w) != KS10_OK) return bad("deposit");
            mem[a] = w;
        }
        if (subsm) {
            const std::string l = lh + "\r", r = rh + "\r";
            if (ks10_uop_script_answer(m, "TTY SWITCH CONTROL", "Y\r") != KS10_OK ||
                ks10_uop_script_answer(m, "LH SWITCHES", l.c_str()) != KS10_OK ||
                ks10_uop_script_answer(m, "RH SWITCHES", r.c_str()) != KS10_OK)
                return bad("script_answer");
            cty_check = true;
            cty_want = "END PASS " + std::to_string(passes) + ".";
        }
        if (!refresh()) return bad("device_deadline");
        uint64_t pc = d_input(start);
        if (ks10_uop_set_alu(m, uint32_t(cf.pc), pc) != KS10_OK) return bad("set_alu");
        port([&](bool on) {
            k.alu_we = on;
            k.alu_index = uint32_t(cf.pc);
            k.alu_wdata = pc;
        });
        if (ks10_uop_set_console(m, 073) != KS10_OK) return bad("set_console");
        port([&](bool on) {
            k.csl_we = on;
            k.csl_wdata = 073;
        });
        e = run_until(u, 50, [&](const ks10_ucycle& v) { return !(v.csl & 0200); });
        if (e != End::Pass) return e;
        // The PC of the record at an instruction boundary: the 2901
        // register of the PC holds the word in bits 2 to 37 (`d_input`).
        uint64_t count = u.instructions;
        auto at_end_pc = [&](const ks10_ucycle& v) {
            if (v.instructions == count) return false;
            count = v.instructions;
            return ((v.r[cf.pc] >> 2) & 0777777) == *end_pc;
        };
        auto done = [&](const ks10_ucycle& v) {
            const uint64_t n = mem[pascnt];
            if (halted(v)) return true;
            if (end_pc) return at_end_pc(v);
            return subsm ? cty_end : n >= iterations && !(n >> 35);
        };
        e = run_until(u, limit, done);
        diag_instructions = u.instructions;
        read_cty();
        if (e != End::Pass) return e;
        if (subsm && has_error(cty)) {
            reason = "an error message on the CTY of the model";
            return End::Differ;
        }
        if (halted(u)) {
            char text[128];
            std::snprintf(text, sizeof text, "a halt: code %" PRIo64 " PC %" PRIo64 ", PASCNT %" PRIo64,
                          mem[0], mem[1], mem[pascnt]);
            reason = text;
            return End::Differ;
        }
        if (!compare_page_table(u)) return End::Differ;
        return End::Pass;
    }
    uint64_t diag_instructions = 0;

    // The ITS boot (--its-boot; docs/pl-core.md, "Verification", "The
    // device side"), with the start of its_boot_to_in_operation of
    // emu/ks10-core-uop/tests/deadline.rs, step for step: power on to HALT
    // LOOP; CTRL.MASTER_RESET, all ones in word 0, and the run to HALT
    // LOOP; the disk part of BT on the model (ks10_uop_attach_disk,
    // ks10_uop_boot_disk_load), then a copy of the memory of the model into
    // the memory of the testbench and R, D and W of the model; EXECUTE of
    // JRST 1000 (the console data word) with CONTINUE and I/O DATA CYCLE,
    // to CONTINUE 0 and then to HALT LOOP; then RUN, CONTINUE, TRAP EN, 1
    // MSEC EN and CACHE EN. The script of the CTY answers "DSKDMP" with
    // "its" and then ESC g. It passes when the CTY of the model has "IN
    // OPERATION".
    End its_boot(const char* disk, uint64_t limit) {
        ks10_ucycle u;
        std::memset(&u, 0, sizeof u);
        stall_limit = STALL_CYCLES;
        auto halt_loop = [](const ks10_ucycle& v) { return (v.csl & 0200) != 0; };
        End e = run_until(u, 100000, halt_loop);
        if (e != End::Pass) return e;
        if (!master_reset()) return End::Differ;
        if (ks10_uop_deposit(m, 0, WORD_MASK) != KS10_OK) return bad("deposit");
        mem[0] = WORD_MASK;
        if (!refresh()) return bad("device_deadline");
        // The master reset clears HALT LOOP; the record before it still
        // has the bit, so each wait looks at the records after the action.
        uint64_t c0 = u.cycles;
        e = run_until(u, 100000, [&](const ks10_ucycle& v) { return v.cycles > c0 && halt_loop(v); });
        if (e != End::Pass) return e;
        if (ks10_uop_attach_disk(m, 0, disk) != KS10_OK) return bad("attach_disk");
        if (ks10_uop_boot_disk_load(m, 0) != KS10_OK) return bad("boot_disk_load");
        for (uint32_t a = 0; a < MEM_WORDS; a++)
            if (ks10_uop_examine(m, a, &mem[a]) != KS10_OK) return bad("examine");
        if (!refresh()) return bad("device_deadline");
        if (ks10_uop_set_console_data(m, 0254000001000ull) != KS10_OK) return bad("set_console_data");
        Vks10_core& k = *core;
        auto console = [&](uint64_t bits) {
            if (ks10_uop_set_console(m, bits) != KS10_OK) return false;
            port([&](bool on) {
                k.csl_we = on;
                k.csl_wdata = uint32_t(bits);
            });
            return true;
        };
        // EXECUTE, CONTINUE and I/O DATA CYCLE (bits of ks10_ucycle.csl).
        if (!console(0106)) return bad("set_console");
        c0 = u.cycles;
        e = run_until(u, 100000, [&](const ks10_ucycle& v) { return v.cycles > c0 && !(v.csl & 2); });
        if (e != End::Pass) return e;
        e = run_until(u, 100000, halt_loop);
        if (e != End::Pass) return e;
        // RUN, CONTINUE, TRAP EN, 1 MSEC EN and CACHE EN.
        if (!console(073)) return bad("set_console");
        if (ks10_uop_script_answer(m, "DSKDMP", "its\r") != KS10_OK ||
            ks10_uop_script_answer(m, "\r", "\x1bg") != KS10_OK)
            return bad("script_answer");
        cty_check = true;
        cty_want = "IN OPERATION";
        e = run_until(u, limit, [&](const ks10_ucycle&) { return cty_end; });
        diag_instructions = u.instructions;
        read_cty();
        if (e != End::Pass) return e;
        if (!compare_page_table(u)) return End::Differ;
        return End::Pass;
    }

    // The I/O counts of the microcycle from `b` to `u` (g_io).
    void count_io(const ks10_ucycle& b, const ks10_ucycle& u) {
        IoCounts& n = g_io;
        if (u.io & 1) {
            const bool answered = u.io & 0200, latch = u.io & 0400;
            if (u.io & 2) {
                n.wru++;
                n.wru_latch += latch;
            } else if (u.io & 4) {
                n.vector++;
                n.vector_answered += answered;
                n.vector_latch += latch;
            } else {
                n.reads++;
                n.reads_answered += answered;
                n.reads_latch += latch;
            }
        }
        if (u.io & 0200000) {
            n.writes++;
            n.writes_taken += (u.io >> 18) & 1;
        }
        if (!words) return;
        n.fields = true;
        uint32_t a = uint32_t(last_upc & 03777);
        u128 w = u128((*words)[2 * a]) << 64 | (*words)[2 * a + 1];
        const uint64_t skip = get_field(w, FIELD(SKIP)), spec = get_field(w, FIELD(SPEC));
        // A group is enabled when its bit is 0: SKIP/-IO BUSY is input 5 of
        // group 10 (CRA2).
        if (!(skip & 010) && (skip & 7) == 5) ((b.bus & 2) ? n.skip_1 : n.skip_0)++;
        if ((spec & 010) && (spec & 7) == 3) n.clr_busy++;
        if ((spec & 010) && (spec & 7) == 2) n.clr_latch++;
    }

    // The fields of the loaded word that ran in the last microcycle.
    void count_word(const ks10_ucycle& u) {
        uint32_t a = uint32_t(last_upc & 03777);
        u128 w = u128((*words)[2 * a]) << 64 | (*words)[2 * a + 1];
        auto f = [&](int first, int last) { return get_field(w, first, last); };
        const std::pair<const char*, uint64_t> fields[] = {
            {"DISP", f(FIELD(DISP))}, {"SKIP", f(FIELD(SKIP))}, {"SPEC", f(FIELD(SPEC))},
            {"RAMADR", f(FIELD(RAMADR))}, {"DBUS", f(FIELD(DBUS))}, {"DBM", f(FIELD(DBM))},
            {"DEST", f(FIELD(DEST))}, {"AD", f(FIELD(AD))}, {"RSRC", f(FIELD(RSRC))}};
        for (auto& [n, v] : fields) cov.values[n][v]++;
        uint64_t spec = f(FIELD(SPEC)), dbm = f(FIELD(DBM)), ra = f(FIELD(RAMADR));
        bool uses_d = f(FIELD(LSRC)) >= 5 || f(FIELD(RSRC)) >= 5;
        const std::pair<const char*, bool> combos[] = {
            {"RAMADR 7 with DBM other than 7", ra == 7 && dbm != 7},
            {"SPEC/FLAGS with DBM other than 7", (spec & 040) && (spec & 7) == 6 && dbm != 7},
            {"a source with D and DEST other than 0", uses_d && f(FIELD(DEST)) != 0},
            {"DBM 3 with a byte (SPEC 1 to 5)", dbm == 3 && (spec & 7) >= 1 && (spec & 7) <= 5},
            {"MULTI SHIFT", f(FIELD(MULTI_SHIFT)) != 0},
            {"DIVIDE", f(FIELD(DIVIDE)) != 0},
            {"MULTI PREC", f(FIELD(MULTI_PREC)) != 0},
            {"MEM", f(FIELD(MEM)) != 0},
            {"CALL", f(FIELD(CALL)) != 0},
            {"a page fail (upc 7777)", (last_upc & 07777) == 07777},
            {"a tick", u.tick != 0},
            {"a tick in a SPEC/CLRCLK word", u.tick && (spec & 010) && (spec & 7) == 1},
            {"a tick in a word with a page fail (next upc 7777)",
             u.tick && (u.upc & 07777) == 07777 && (last_upc & 07777) != 07777},
            {"a tick in a MULTI SHIFT word with FE SIGN 0",
             u.tick && f(FIELD(MULTI_SHIFT)) && !(fe_before & 01000)}};
        for (auto& [n, on] : combos)
            if (on) cov.combinations[n]++;
    }

    // The counts of paging and NXM of --coverage for the microcycle from
    // `b` to `u`, with the entry `e` of the page table of VMA 18-26 before
    // it. The kinds follow `Machine::step_word` and `Machine::pf_disp`.
    void count_paging(const ks10_ucycle& b, const ks10_ucycle& u, uint64_t e) {
        // The first microcycle: `b` is not the state at power on.
        if (b.cycles == 0) return;
        uint32_t a = uint32_t(last_upc & 03777);
        u128 w = u128((*words)[2 * a]) << 64 | (*words)[2 * a + 1];
        auto f = [&](int first, int last) { return get_field(w, first, last); };
        const bool physical = b.vma_flags & 4, user = b.vma_flags & 1;
        const bool page_en = (b.apr_enables >> (35 - 23)) & 1;
        const bool ac_ref = !physical && ((b.vma >> 4) & 037777) == 0;
        const bool int_or_err = ((b.cycle & 020) && !physical && !(b.cycle & 4) && (b.latches & 060)) ||
                                (b.latches & 0300);
        const bool paging_ok = !ac_ref && page_en && !physical && !int_or_err;
        const bool nxm_rise = (u.latches & 0100) && !(b.latches & 0100);
        const bool page_fail = (u.upc & 07777) == 07777 && u.sp == ((b.sp + 1) & 017) &&
                               u.stack[u.sp] == b.upc && u.dp == 0;
        auto& c = cov.combinations;
        if (u.writes & 4) {
            c["a page write"]++;
            // VMA SWEEP adds the right half: with VMA 18 0 the write takes
            // both halves, with VMA 18 1 only the right half (decision 33).
            const bool sweep = b.latches & (1u << 17), right = b.vma & (1ull << 17);
            if (sweep && !right) c["a page write with VMA SWEEP and VMA 18 0 (both halves)"]++;
            else if (sweep) c["a page write with VMA SWEEP and VMA 18 1 (the right half)"]++;
            else if (right) c["a page write of the right half"]++;
            else c["a page write of the left half"]++;
        }
        if (nxm_rise) c["a page fail of NXM (NXM ERR rises)"]++;
        else if (page_fail && int_or_err) c["a page fail of INT OR ERR"]++;
        else if (page_fail && page_en && !physical) {
            const bool valid = e & 020000, writeable = e & 010000, e_user = e & 04000;
            if (!valid) c["a page fail with paging, code 12 (entry not valid)"]++;
            else if (e_user != user) c["a page fail with paging, code 13 (USER differs)"]++;
            else if (!writeable && (b.cycle & 2)) c["a page fail with paging, code 10 (write test)"]++;
            else c["a page fail with paging, other"]++;
        }

        if ((u.cycle & 020) && page_en && !physical && !ac_ref) c["MEMORY CYCLE with paging after it"]++;
        if (f(FIELD(DBUS)) == 3 && f(FIELD(DBM)) == 0 && paging_ok) c["DBM 0 (PF DISP) with PAGING OK"]++;
        uint64_t disp = f(FIELD(DISP));
        if (!(disp & 010) && (disp & 7) == 3) c["DISP 03, 23, 43 or 63 (page fail inputs 0)"]++;
    }

    // A run of --fuzz or --directed from power on: Limit if all
    // microcycles to the limit are equal. `csl` sets the console inputs of
    // both sides before the first microcycle (bits 0 to 6 of
    // ks10_ucycle.csl). Both sides take ucycle_ns `i`, and the counters
    // `start` if it is given. Before microcycle k (from 0), both sides get
    // the MSEC counter just before its carry if `tick_at(k)` is true: the
    // tick comes at the end of microcycle k; and CTRL.MASTER_RESET if
    // `reset_at(k)` is true. Before the first microcycle, both sides get
    // the entries `entries` of the page table (index, entry).
    using Entries = std::vector<std::pair<uint32_t, uint64_t>>;
    template <typename T, typename R>
    End fuzz(uint64_t limit, uint64_t csl, const Inc& i, const Time* start, T tick_at,
             const Entries& entries, R reset_at) {
        ks10_ucycle u;
        std::memset(&u, 0, sizeof u);
        Vks10_core& c = *core;
        if (csl) {
            if (ks10_uop_set_console(m, csl) != KS10_OK) return bad("set_console");
            port([&](bool on) {
                c.csl_we = on;
                c.csl_wdata = uint32_t(csl);
            });
        }
        if (!set_ucycle(i)) return bad("set_ucycle_ns");
        if (start && !set_time(*start)) return bad("set_time");
        for (auto& [k, e] : entries)
            if (!set_page_entry(k, e)) return bad("set_page_table");
        if (!entries.empty() && !compare_page_table(u)) return End::Differ;
        for (uint64_t k = 0; k < limit; k++) {
            k_now = k;
            for (auto& [t, v] : time_at)
                if (t == k && !set_time(Time{v, 0, now.msec, now.msec_rem})) return bad("set_time");
            for (auto& [t, v] : deadline_at)
                if (t == k) dl = v, put_device_side();
            for (auto& [t, v] : watch_at)
                if (t == k) watch = v, put_device_side();
            if (tick_at(k) && !set_time(before_tick(now, inc))) return bad("set_time");
            if (reset_at(k)) {
                if (!master_reset()) return End::Differ;
                cov.combinations["a master reset"]++;
            }
            hold_wait = false;
            for (uint64_t t : resets_in_wait) hold_wait |= t == k;
            End e = step(u);
            if (e != End::Pass) return e;
            if (words) {
                if (u.latches & 010) cov.combinations["TRAP CYCLE 1 after the microcycle"]++;
                if ((u.latches & 6) == 2) cov.combinations["the 1 ms flag 1 and its copy 0"]++;
            }
        }
        if (!compare_page_table(u)) return End::Differ;
        kind = "the limit of microcycles";
        return End::Limit;
    }

    End bad(const char* what) {
        reason = std::string("ks10_uop_") + what + " failed";
        return End::Differ;
    }

    // A run of --wall (`wall_main`): the core alone with TICK_MODE `mode`,
    // the increments of `i` and the counters `t0`, for `microcycles`
    // microcycles of the loaded control RAM (SPEC/CLRCLK, J 0) with 1 MSEC
    // EN. Before each microcycle the core stays stopped for a number of
    // clocks from `gaps`. Limit if all clocks are equal. `carries` counts
    // the carries of the MSEC counter, `sets` the microcycles after which
    // the 1 ms flag is 1.
    End wall(const Inc& i, uint32_t mode, const Time& t0, uint64_t microcycles, Rng& gaps,
             uint64_t& clocks, uint64_t& carries, uint64_t& sets) {
        Vks10_core& c = *core;
        port([&](bool on) {
            c.csl_we = on;
            c.csl_wdata = 020;  // 1 MSEC EN
        });
        set_increments(i, mode);
        write_core_time(t0);
        // The counters after n events, in units of 1/D ns and of 1/M counts.
        const u128 d = i.d, mm = i.m(), units = i.units();
        const u128 ns0 = u128(t0.ns) * d + t0.ns_rem, ms0 = u128(t0.msec) * mm + t0.msec_rem;
        auto carries_to = [&](u128 n) { return (ms0 + 41 * units * n) / (4096 * mm); };
        u128 n = 0;
        bool pending = false;  // a carry since the end of the last microcycle
        char text[256];
        auto one_clock = [&]() -> bool {
            const bool end = c.o_ce;  // this clock ends a microcycle
            clock();
            clocks++;
            if (mode == TICK_WALL) {
                n++;
                if (carries_to(n) != carries_to(n - 1)) {
                    carries++;
                    pending = true;
                }
            }
            const u128 tn = ns0 + units * n, tm = ms0 + 41 * units * n;
            const uint64_t want[4] = {uint64_t(tn / d), uint64_t(tn % d), uint64_t(tm / mm % 4096),
                                      uint64_t(tm % mm)};
            const uint64_t got[4] = {c.o_time_ns, c.o_time_rem, c.o_msec, c.o_msec_rem};
            static const char* const names[4] = {"time_ns", "time_rem", "msec", "msec_rem"};
            for (int f = 0; f < 4; f++) {
                if (want[f] != got[f]) {
                    std::snprintf(text, sizeof text,
                                  "clock %" PRIu64 " after the write: %s expected %" PRIo64
                                  " core %" PRIo64,
                                  uint64_t(n), names[f], want[f], got[f]);
                    reason = text;
                    return false;
                }
            }
            if (end) {
                const bool e1 = c.o_latches & 2;
                if (e1 != pending) {
                    std::snprintf(text, sizeof text,
                                  "clock %" PRIu64 " after the write: the 1 ms flag %d after the "
                                  "microcycle, expected %d",
                                  uint64_t(n), int(e1), int(pending));
                    reason = text;
                    return false;
                }
                sets += e1;
                pending = false;
            }
            return true;
        };
        for (uint64_t k = 0; k < microcycles; k++) {
            uint32_t g = gaps.below(10);
            uint32_t idle = g < 7 ? 0 : g < 9 ? 1 + gaps.below(20) : 100 + gaps.below(2900);
            for (uint32_t j = 0; j < idle; j++)
                if (!one_clock()) return End::Differ;
            c.step = 1;
            bool ok = one_clock();
            c.step = 0;
            if (!ok) return End::Differ;
            for (int j = 0; j < 100 && c.busy; j++)
                if (!one_clock()) return End::Differ;
            if (c.busy) {
                reason = "the core does not end the microcycle";
                return End::Differ;
            }
        }
        return End::Limit;
    }
};

// The values of a field (bits msb:lsb of a 108-bit word in hex) in the
// words that ran.
void print_coverage(const char* path, const Coverage& cov) {
    std::ifstream in(path);
    if (!in) {
        std::fprintf(stderr, "FATAL: cannot read %s\n", path);
        std::exit(2);
    }
    std::vector<std::string> words;
    std::string line;
    while (std::getline(in, line))
        if (!line.empty()) words.push_back(line);
    auto field = [&](const std::string& hex, int msb, int lsb) {
        uint64_t v = 0;
        for (int b = msb; b >= lsb; b--) {
            int digit = int(hex.size()) - 1 - b / 4;
            char c = hex[digit];
            int n = c <= '9' ? c - '0' : (c | 040) - 'a' + 10;
            v = v << 1 | ((n >> (b % 4)) & 1);
        }
        return v;
    };
    struct F {
        const char* name;
        int msb, lsb;
    };
#define F_BITS(name) 107 - KS10_U_##name##_FIRST, 107 - KS10_U_##name##_LAST
    const F fields[] = {{"DISP", F_BITS(DISP)},     {"SKIP", F_BITS(SKIP)},
                        {"SPEC", F_BITS(SPEC)},     {"RAMADR", F_BITS(RAMADR)},
                        {"DBUS", F_BITS(DBUS)},     {"DBM", F_BITS(DBM)},
                        {"MULTI SHIFT", F_BITS(MULTI_SHIFT)}};
#undef F_BITS
    size_t ran = 0;
    for (size_t a = 0; a < 4096; a++) ran += cov.runs[a] != 0;
    std::printf("coverage: %zu addresses of the control RAM ran; the deepest stack: sp %" PRIu64
                "; page fail words (upc 7777): %" PRIu64 "\n",
                ran, cov.max_sp, cov.runs[07777]);
    for (const F& f : fields) {
        std::vector<uint64_t> seen(64, 0);
        for (size_t a = 0; a < 4096; a++)
            if (cov.runs[a]) seen[field(words[a & 03777], f.msb, f.lsb)] += cov.runs[a];
        std::printf("coverage: %s", f.name);
        for (int v = 0; v < 64; v++)
            if (seen[v]) std::printf(" %o", v);
        std::printf("\n");
    }
}

// A microword for the directed cases: the fields that are not given are
// 0; DISP and SKIP are 70 (no group enabled), so the next address is J.
struct Uw {
    u128 w = 0;
    explicit Uw(uint64_t j) {
        w = set_field(w, FIELD(J), j);
        w = set_field(w, FIELD(DISP), 070);
        w = set_field(w, FIELD(SKIP), 070);
    }
    Uw& f(int first, int last, uint64_t v) {
        w = set_field(w, first, last, v);
        return *this;
    }
};

// The directed cases of --directed: small control RAMs for words that the
// random words reach seldom. Each must run to the limit of microcycles
// without a stop of the model, with the device stops of `stops`. The
// microcode functions are those of `Machine::step_word`.
// The device stops of a directed run: the number of DOORBELL, DEADLINE and
// CTY stops in octal digits 0, 1 and 2.
constexpr unsigned stops(unsigned doorbell, unsigned deadline, unsigned cty) {
    return doorbell | deadline << 3 | cty << 6;
}

struct Directed {
    const char* name;
    std::vector<std::pair<uint32_t, u128>> words;
    // The device stops of the run (`stops`); 0: none.
    unsigned stops = 0;
    // The console inputs before the first microcycle (bits 0 to 6 of
    // ks10_ucycle.csl).
    uint64_t csl = 0;
    // The microcycles (from 0) at whose end the MSEC counter carries: both
    // sides get the counter just before its carry before that microcycle.
    std::vector<uint64_t> ticks_at = {};
    // ucycle_ns, and the counters at the start if `start` is set.
    Inc inc = {};
    bool start = false;
    Time time = {};
    // The entries of the page table that both sides get through their
    // ports before the first microcycle (index, entry).
    std::vector<std::pair<uint32_t, uint64_t>> entries = {};
    // The microcycles (from 0) before which both sides get
    // CTRL.MASTER_RESET.
    std::vector<uint64_t> resets_at = {};
    // The microcycles (from 0) whose read, WRU or vector cycle gets
    // CTRL.MASTER_RESET on both sides in place of the answer.
    std::vector<uint64_t> resets_in_wait = {};
    // The writes of the PS of `Run::deadline_at` and the others.
    Run::At deadline_at = {}, watch_at = {}, io_deadline_at = {}, time_at = {};
};

// The directed cases of step R2c (decisions 33 and 37 of docs/pl-core.md):
// the page table, the page fail, NXM at MEM_WORDS and the master reset.
// Words that the cases share:
//   - `prefix`, words 0 to 2: SPEC/CLRCLK, SPEC/MEM CLR, and MEM EN with
//     no cycle bits, so that the fill a5a5a5a5a5 (the 1 ms flag, NXM ERR,
//     MEMORY CYCLE, and READ with WRITE, an RPW cycle) gives no INT OR ERR
//     and no RPW cycle in the cycles of the case;
//   - `load(r, n, j)`: 2901 register r takes n in both halves;
//   - `dp_of(r, j)`: DP is register r (0 OR A), DEST 3;
//   - `start(r, j)`: VMA takes register r, with FORCE USER, and a read
//     starts (MEM, LDVMA, READ CYCLE, WAIT); `mem_wait(j)` completes it;
//   - `pf_disp(n, j)`: AC n takes DBM 0, the page fail dispatch.
// A page fail goes to 7777, which runs the word at 3777. The coverage
// counts of `--directed --coverage` show the page fail of each case.
void paging_cases(std::vector<Directed>& v) {
    auto stay = [](uint64_t j) { return Uw(j).f(FIELD(DEST), 3).w; };
    auto load = [](uint64_t r, uint64_t n, uint64_t j) {
        return Uw(j).f(FIELD(AD), 037).f(FIELD(RSRC), 7).f(FIELD(DEST), 1).f(FIELD(B), r)
            .f(FIELD(CLKL), 1).f(FIELD(CLKR), 1).f(FIELD(DBUS), 3).f(FIELD(DBM), 7)
            .f(FIELD(NUM), n).w;
    };
    auto dp_of = [](uint64_t r, uint64_t j) {
        return Uw(j).f(FIELD(AD), 034).f(FIELD(RSRC), 4).f(FIELD(A), r).f(FIELD(DEST), 3);
    };
    auto start = [&](uint64_t r, uint64_t j) {
        return dp_of(r, j).f(FIELD(MEM), 1).f(FIELD(LDVMA), 1).f(FIELD(READ_CYCLE), 1)
            .f(FIELD(WAIT), 1).f(FIELD(FORCE_USER), 1);
    };
    auto mem_wait = [](uint64_t j) { return Uw(j).f(FIELD(DEST), 3).f(FIELD(SPEC), 017).w; };
    auto pf_disp = [](uint64_t n, uint64_t j) {
        return Uw(j).f(FIELD(DEST), 3).f(FIELD(FMWRITE), 1).f(FIELD(RAMADR), 7).f(FIELD(NUM), n)
            .f(FIELD(DBUS), 3).f(FIELD(DBM), 0).w;
    };
    const uint64_t clrclk = 011, mem_clr = 027, apr_en = 025, page_write = 014, sweep = 034;
    using Words = std::vector<std::pair<uint32_t, u128>>;
    auto prefix = [&]() {
        Words w;
        w.push_back({0, Uw(1).f(FIELD(DEST), 3).f(FIELD(SPEC), clrclk).w});
        w.push_back({1, Uw(2).f(FIELD(DEST), 3).f(FIELD(SPEC), mem_clr).w});
        w.push_back({2, Uw(3).f(FIELD(DEST), 3).f(FIELD(MEM), 1).f(FIELD(WAIT), 1).w});
        w.push_back({03777, stay(03777)});
        return w;
    };
    // Words 3 and 4: PAGE EN (APR enable DEC 23) from register 2.
    auto page_en = [&](Words& w) {
        w.push_back({3, load(2, 0010000, 4)});
        w.push_back({4, dp_of(2, 5).f(FIELD(SPEC), apr_en).w});
    };

    // An entry that nothing wrote page-fails (decision 33): at power on each
    // entry is not valid, for each fill. Word 6 loads VMA with
    // 001000,,001000 (entry 1 of the left half) with FORCE EXEC, so that
    // VMA USER is 0 as USER of the entry, and starts a read; word 7, the
    // next word, completes it: VMA was just loaded, and the page fail does
    // not wait (decision 33). Word 3777 takes PF DISP (code 12). A core with
    // the fill in the page table reads a valid entry of page 3777 under the
    // fill a5a5a5a5a5, a nonexistent word.
    {
        Words w = prefix();
        page_en(w);
        w.push_back({5, load(1, 0001000, 6)});
        w.push_back({6, start(1, 7).f(FIELD(FORCE_USER), 0).f(FIELD(FORCE_EXEC), 1).w});
        w.push_back({7, mem_wait(010)});
        w.push_back({010, stay(010)});
        w.push_back({03777, pf_disp(0, 03776)});
        w.push_back({03776, stay(03776)});
        v.push_back({"an entry that nothing wrote page-fails, in the word after the VMA load", w});
    }

    // A page write with VMA SWEEP and VMA 18 0 writes both halves
    // (decision 33). Word 5
    // has SPEC/SWEEP: VMA takes 001000,,001000 with VMA SWEEP, and PAGE
    // WRITE EN sets. Word 6 writes DP 400000 + 40000 + 5 (VALID, WRITEABLE,
    // page 5) to entry 1 of both halves; VMA USER is 0 (SPEC/SWEEP loads
    // VMA with no FORCE USER and USER 0 in the fill 0; the fill a5a5a5a5a5
    // has USER 1). After a page write the testbench compares all entries.
    // Words 7 to 12 set PAGE EN and read 401000 (the right half), without
    // FORCE USER: the entry gives physical page 5, or a page fail of USER.
    // A core that writes only the half of VMA 18 differs at the compare of
    // word 6, and at the read.
    {
        Words w = prefix();
        w.push_back({3, load(1, 0001000, 4)});
        w.push_back({4, load(3, 0440005, 5)});
        w.push_back({5, dp_of(1, 6).f(FIELD(SPEC), sweep).w});
        w.push_back({6, dp_of(3, 7).w});
        w.push_back({7, load(2, 0010000, 010)});
        w.push_back({010, dp_of(2, 011).f(FIELD(SPEC), apr_en).w});
        w.push_back({011, load(1, 0401000, 012)});
        w.push_back({012, start(1, 013).f(FIELD(FORCE_USER), 0).w});
        w.push_back({013, mem_wait(014)});
        w.push_back({014, pf_disp(0, 015)});
        w.push_back({015, stay(015)});
        v.push_back({"a page write with VMA SWEEP writes both halves", w});
    }

    // The port of the PS writes entries (PAGE_TABLE), and a paged read
    // takes its physical address from the entry. Entry 1 of the left half:
    // VALID, WRITEABLE, USER, page 3: VMA 001000 reads word 3000. Entry 1
    // of the right half: VALID, USER, page 4, not writeable: a write test of
    // VMA 401000 page-fails (code 10). Other entries are not valid, and one
    // has USER 0. ACs 0 and 1 take PF DISP after each reference. The
    // testbench compares all entries after the writes of the port.
    {
        Words w = prefix();
        page_en(w);
        w.push_back({5, load(1, 0001000, 6)});
        w.push_back({6, start(1, 7).w});
        w.push_back({7, mem_wait(010)});
        w.push_back({010, pf_disp(0, 011)});
        w.push_back({011, load(1, 0401000, 012)});
        // A write test with paging (WRITE TEST and WRITE CYCLE).
        w.push_back({012, start(1, 013).f(FIELD(READ_CYCLE), 0).f(FIELD(WRITE_TEST), 1)
                              .f(FIELD(WRITE_CYCLE), 1).w});
        w.push_back({013, pf_disp(1, 014)});
        w.push_back({014, mem_wait(015)});
        w.push_back({015, stay(015)});
        v.push_back({"entries from the port of the PS: a paged read and a write test", w});
        v.back().entries = {{1, 034003}, {0401, 024004}, {2, 030007}, {0777, 03777}, {0400, 014001}};
    }

    // NXM at MEM_WORDS (`Machine::nonexistent_memory`): a physical read of
    // word MEM_WORDS - 1 gets the word; a read of word MEM_WORDS sets NXM
    // ERR and APR flag 27 and page-fails. Word 3777 takes PF DISP (code 5).
    {
        Words w = prefix();
        w.push_back({3, load(1, MEM_WORDS - 1, 4)});
        w.push_back({4, start(1, 5).f(FIELD(PHYSICAL), 1).f(FIELD(FORCE_USER), 0).w});
        w.push_back({5, mem_wait(6)});
        w.push_back({6, load(1, MEM_WORDS, 7)});
        w.push_back({7, start(1, 010).f(FIELD(PHYSICAL), 1).f(FIELD(FORCE_USER), 0).w});
        w.push_back({010, mem_wait(011)});
        w.push_back({011, stay(011)});
        w.push_back({03777, pf_disp(2, 03776)});
        w.push_back({03776, stay(03776)});
        v.push_back({"NXM at MEM_WORDS, and the word below it", w});
    }

    // CTRL.MASTER_RESET (decision 37) before microcycle 3. Word 1 sets HALT
    // LOOP (SPEC/CONSOLE), word 2 sets PAGE WRITE EN. The reset sets upc 0
    // and clears PAGE WRITE EN, HALT LOOP, RUN, CONTINUE, EXECUTE, 1 MSEC EN,
    // CACHE EN, the APR flags (all ones with the fill a5a5a5a5a5) and NXM
    // ERR. Microcycle 3 runs word 0, which changes none of them: a core that
    // keeps PAGE WRITE EN writes the page table in it, and the compare after
    // it shows each item that the reset keeps. The console starts with all
    // inputs 1 (TRAP EN and I/O DATA CYCLE stay).
    {
        Words w;
        w.push_back({0, stay(1)});
        w.push_back({1, Uw(2).f(FIELD(DEST), 3).f(FIELD(SPEC), 010).f(FIELD(NUM), 4).w});
        w.push_back({2, Uw(3).f(FIELD(DEST), 3).f(FIELD(SPEC), page_write).w});
        w.push_back({3, stay(3)});
        v.push_back({"the master reset clears PAGE WRITE EN with a page write pending", w, 0, 0177});
        v.back().resets_at = {3};
    }

    // DISP 63 (group 10, input 3): the page fail inputs EU1, FE2, FL2 and
    // FS2 are 0 (decision 33). The model of step R2b stopped here.
    v.push_back({"DISP 63 gives the page fail inputs 0",
                 {{0, stay(1)}, {1, Uw(0100).f(FIELD(DEST), 3).f(FIELD(DISP), 063).w},
                  {0100, stay(0100)}}});
}

// The directed cases of step R2d (decisions 34 and 39 of docs/pl-core.md):
// the I/O cycles. Words that the cases share:
//   - `prefix`, words 0 to 2, as in `paging_cases`: no INT OR ERR and no
//     RPW cycle from the fill a5a5a5a5a5;
//   - `flags(n, j)` and `addr(n, j)`: the left and the right half of 2901
//     register 15 take n (DBM #, one half clock): the VMA flags (DEC 3 READ,
//     5 WRITE, 8 PHYSICAL, 10 I/O, 11 WRU, 12 VECTOR, 14-17 the
//     controller) and the bus address;
//   - `start(j)`: VMA takes register 15 with DP FUNC and VMA EXTENDED, and
//     the cycle of its flags starts (MEM, LDVMA, WAIT);
//   - `wait(j)`: SPEC/MEM WAIT with DP of register 15: it completes the
//     cycle, and a write takes DP;
//   - `skip(j)`: SKIP/-IO BUSY alone: the skip input is NOT I/O LATCH of
//     the copy (CRA2 E98), so the next word is j if the copy is 1, else
//     j + 1;
//   - `clr(code, j)`: SPEC group 10 code 2 (CLR IO LATCH) or 3 (CLR IO BUSY);
//   - `pi0(j)`: SPEC/LOAD PI with DP 0: each PI level is in progress, and
//     PI CURRENT is 1.
// The flags have VMA PHYSICAL: with PAGE EN (the fill a5a5a5a5a5) a
// virtual I/O cycle stops the model. The testbench answers each stop with
// the answer of the model, as the PS does with ks10_machine::bus.
void io_cases(std::vector<Directed>& v) {
    auto stay = [](uint64_t j) { return Uw(j).f(FIELD(DEST), 3).w; };
    auto half = [](bool left, uint64_t n, uint64_t j) {
        return Uw(j).f(FIELD(AD), 037).f(FIELD(RSRC), 7).f(FIELD(DEST), 1).f(FIELD(B), 015)
            .f(FIELD(CLKL), left).f(FIELD(CLKR), !left).f(FIELD(DBUS), 3).f(FIELD(DBM), 7)
            .f(FIELD(NUM), n).w;
    };
    auto flags = [&](uint64_t n, uint64_t j) { return half(true, n, j); };
    auto addr = [&](uint64_t n, uint64_t j) { return half(false, n, j); };
    auto dp15 = [](uint64_t j) {
        return Uw(j).f(FIELD(AD), 034).f(FIELD(RSRC), 4).f(FIELD(A), 015).f(FIELD(DEST), 3);
    };
    auto start = [&](uint64_t j) {
        return dp15(j).f(FIELD(MEM), 1).f(FIELD(DP_FUNC), 1).f(FIELD(LDVMA), 1).f(FIELD(WAIT), 1)
            .f(FIELD(EXT_ADR), 1).w;
    };
    auto wait = [&](uint64_t j) { return dp15(j).f(FIELD(SPEC), 017).w; };
    auto skip = [](uint64_t j) { return Uw(j).f(FIELD(DEST), 3).f(FIELD(SKIP), 065).w; };
    auto clr = [](uint64_t code, uint64_t j) { return Uw(j).f(FIELD(DEST), 3).f(FIELD(SPEC), 010 | code).w; };
    auto pi0 = [](uint64_t j) {
        return Uw(j).f(FIELD(AD), 061).f(FIELD(RSRC), 1).f(FIELD(A), 3).f(FIELD(B), 3).f(FIELD(DEST), 3)
            .f(FIELD(SPEC), 043).w;
    };
    using Words = std::vector<std::pair<uint32_t, u128>>;
    auto prefix = [&]() {
        Words w;
        w.push_back({0, Uw(1).f(FIELD(DEST), 3).f(FIELD(SPEC), 011).w});
        w.push_back({1, Uw(2).f(FIELD(DEST), 3).f(FIELD(SPEC), 027).w});
        w.push_back({2, Uw(3).f(FIELD(DEST), 3).f(FIELD(MEM), 1).f(FIELD(WAIT), 1).w});
        return w;
    };
    const uint64_t read3 = 041203, write3 = 011203, read0 = 041200, write0 = 011200;
    const uint64_t wru = 041103, vector3 = 041043;
    const uint64_t uba_sta = 0763100, uba_page = 0763000, memstat = 0100000, console = 0200000;

    // An answered read sets I/O LATCH at the edge of the word that sends
    // the command, and SKIP/-IO BUSY reads the copy of the latch from the
    // end of the previous microcycle (CRA2 E98). Word 5 starts a read of
    // the status register of adapter 3 (an answer with I/O DATA CYCLE).
    // Word 6 reads the copy from before word 5: 0, a skip to 011. Word 011
    // reads the copy 1: no skip, to 012. Word 012 completes the read: MB
    // takes the answer, and the pending read ends (bus bit 2).
    {
        Words w = prefix();
        w.push_back({3, flags(read3, 4)});
        w.push_back({4, addr(uba_sta, 5)});
        w.push_back({5, start(6)});
        w.push_back({6, skip(010)});
        w.push_back({010, stay(010)});
        w.push_back({011, skip(012)});
        w.push_back({012, wait(014)});
        w.push_back({013, stay(013)});
        w.push_back({014, stay(014)});
        v.push_back({"an answered I/O read sets the latch at the command; SKIP/-IO BUSY reads the copy", w});
    }

    // A read with no answer (3,,100: no device) leaves I/O LATCH at 0, so
    // IOWAIT would go to IOW5: both skips see the copy 0 (to 011, then
    // 013). The read stays pending; the word that completes it would stop
    // the model.
    {
        Words w = prefix();
        w.push_back({3, flags(read3, 4)});
        w.push_back({4, addr(0100, 5)});
        w.push_back({5, start(6)});
        w.push_back({6, skip(010)});
        w.push_back({010, stay(010)});
        w.push_back({011, skip(012)});
        w.push_back({012, stay(012)});
        w.push_back({013, stay(013)});
        v.push_back({"an I/O read with no answer leaves the latch at 0", w});
    }

    // A WRU cycle sends PI CURRENT (level 1 after LOAD PI with DP 0), and
    // its answer (bit 18 + n for each adapter that requests; none here)
    // does not set I/O LATCH: both skips see the copy 0 (to 011, then
    // 013), and word 013 completes the cycle with the word in MB.
    {
        Words w = prefix();
        w.push_back({3, pi0(4)});
        w.push_back({4, flags(wru, 5)});
        w.push_back({5, addr(0, 6)});
        w.push_back({6, start(7)});
        w.push_back({7, skip(010)});
        w.push_back({010, stay(010)});
        w.push_back({011, skip(012)});
        w.push_back({012, stay(012)});
        w.push_back({013, wait(014)});
        w.push_back({014, stay(014)});
        v.push_back({"a WRU cycle sends PI CURRENT and does not set the latch", w});
    }

    // CLR IO BUSY has no effect; CLR IO LATCH clears the latch. An answered
    // read (words 3 to 6) sets the latch. Word 7 has CLR IO BUSY: the latch
    // stays 1, and the skip of word 010 sees the copy 1 (no skip, to 012).
    // Word 012 has CLR IO LATCH, and the skip of word 014 still sees the
    // copy 1 (to 016); word 016 sees 0 (a skip to 021).
    {
        Words w = prefix();
        w.push_back({3, flags(read3, 4)});
        w.push_back({4, addr(uba_sta, 5)});
        w.push_back({5, start(6)});
        w.push_back({6, wait(7)});
        w.push_back({7, clr(3, 010)});
        w.push_back({010, skip(012)});
        w.push_back({011, stay(011)});
        w.push_back({012, clr(2, 014)});
        w.push_back({014, skip(016)});
        w.push_back({015, stay(015)});
        w.push_back({016, skip(020)});
        w.push_back({020, stay(020)});
        w.push_back({021, stay(021)});
        v.push_back({"CLR IO BUSY has no effect, CLR IO LATCH clears the latch", w});
    }

    // A write that a controller takes sets I/O LATCH at the edge of the
    // word that sends the data (a page register of adapter 3); a write that
    // no controller takes (3,,100) leaves it at 0. Word 6 completes the
    // first write with DP of register 15; the skip of word 7 sees the copy
    // 0 (to 011) and that of word 011 the copy 1 (to 012). Word 012 clears
    // the latch, and words 014 to 016 write 3,,100: the skips of 017 and 021
    // see 0 (to 021, then 023).
    {
        Words w = prefix();
        w.push_back({3, flags(write3, 4)});
        w.push_back({4, addr(uba_page, 5)});
        w.push_back({5, start(6)});
        w.push_back({6, wait(7)});
        w.push_back({7, skip(010)});
        w.push_back({010, stay(010)});
        w.push_back({011, skip(012)});
        w.push_back({012, clr(2, 014)});
        w.push_back({013, stay(013)});
        w.push_back({014, addr(0100, 015)});
        w.push_back({015, start(016)});
        w.push_back({016, wait(017)});
        w.push_back({017, skip(020)});
        w.push_back({020, stay(020)});
        w.push_back({021, skip(022)});
        w.push_back({022, stay(022)});
        w.push_back({023, stay(023)});
        v.push_back({"an I/O write sets the latch if a controller takes it", w});
    }

    // The console instruction register (0,,200000, controller 0) answers a
    // read with I/O DATA CYCLE only if the 8080 set bit 1 of register 114:
    // the console input I/O DATA CYCLE (bit 6 of ks10_ucycle.csl). The same
    // words run with it 0 and 1; the second skip sees the copy of the
    // latch (1: to 012, 0: to 013). Words 012 and 013 complete the read
    // with the word of the register.
    for (uint64_t csl : {0ull, 0100ull}) {
        Words w = prefix();
        w.push_back({3, flags(read0, 4)});
        w.push_back({4, addr(console | 01234, 5)});
        w.push_back({5, start(6)});
        w.push_back({6, skip(010)});
        w.push_back({010, stay(010)});
        w.push_back({011, skip(012)});
        w.push_back({012, wait(014)});
        w.push_back({013, wait(014)});
        w.push_back({014, stay(014)});
        v.push_back({csl ? "the console register with I/O DATA CYCLE sets the latch"
                         : "the console register without I/O DATA CYCLE leaves the latch",
                     w, 0, csl});
    }

    // The memory status register (0,,100000) is on the PS (decision 39): a
    // read (answered with I/O DATA CYCLE), a write of 011200,,100000 (DP of
    // register 15: no forced check bits, ECC stays on), and a read again.
    // MB shows each answer. The write sets the latch: the skip of word 013
    // sees the copy 0 (to 015), that of word 015 the copy 1 (to 016).
    {
        Words w = prefix();
        w.push_back({3, flags(read0, 4)});
        w.push_back({4, addr(memstat, 5)});
        w.push_back({5, start(6)});
        w.push_back({6, wait(7)});
        w.push_back({7, clr(2, 010)});
        w.push_back({010, flags(write0, 011)});
        w.push_back({011, start(012)});
        w.push_back({012, wait(013)});
        w.push_back({013, skip(014)});
        w.push_back({014, stay(014)});
        w.push_back({015, skip(016)});
        w.push_back({016, flags(read0, 017)});
        w.push_back({017, start(020)});
        w.push_back({020, wait(021)});
        w.push_back({021, stay(021)});
        w.push_back({022, stay(022)});
        v.push_back({"the memory status register: a read, a write and a read", w});
    }

    // A vector cycle to adapter 3 sends PI CURRENT (level 1). No device
    // requests on the level, so no controller answers and the latch stays
    // 0: both skips see the copy 0 (to 011, then 013).
    {
        Words w = prefix();
        w.push_back({3, pi0(4)});
        w.push_back({4, flags(vector3, 5)});
        w.push_back({5, addr(0, 6)});
        w.push_back({6, start(7)});
        w.push_back({7, skip(010)});
        w.push_back({010, stay(010)});
        w.push_back({011, skip(012)});
        w.push_back({012, stay(012)});
        w.push_back({013, stay(013)});
        v.push_back({"a vector cycle with no answer", w});
    }

    // The PI level of the request is PI CURRENT before the edge (the model
    // sends the command before SPEC/LOAD PI of the word). Word 3 loads PI
    // with DP 0 (level 1). Word 6 starts a WRU cycle and has SPEC/LOAD PI
    // with its DP 041103,,040000: after the edge, level 1 is not in progress
    // (DEC 21 is 1), and PI CURRENT would be 2.
    {
        Words w = prefix();
        w.push_back({3, pi0(4)});
        w.push_back({4, flags(wru, 5)});
        w.push_back({5, addr(040000, 6)});
        w.push_back({6, Uw(7).f(FIELD(AD), 034).f(FIELD(RSRC), 4).f(FIELD(A), 015).f(FIELD(DEST), 3)
                            .f(FIELD(MEM), 1).f(FIELD(DP_FUNC), 1).f(FIELD(LDVMA), 1).f(FIELD(WAIT), 1)
                            .f(FIELD(EXT_ADR), 1).f(FIELD(SPEC), 043).w});
        w.push_back({7, wait(010)});
        w.push_back({010, stay(010)});
        v.push_back({"the PI level of a WRU cycle is PI CURRENT before LOAD PI of the word", w});
    }

    // One word completes a write and starts a read: two stops in one
    // microcycle, the write first (docs/pl-core.md, "Stops inside a
    // microcycle"). Words 3 to 5 start a write of a page register of
    // adapter 3; words 6 and 7 set the flags and the address of a read of
    // its status register; word 010 completes the write with DP of register
    // 15 and starts the read. Word 011 completes the read.
    {
        Words w = prefix();
        w.push_back({3, flags(write3, 4)});
        w.push_back({4, addr(uba_page | 5, 5)});
        w.push_back({5, start(6)});
        w.push_back({6, flags(read3, 7)});
        w.push_back({7, addr(uba_sta, 010)});
        w.push_back({010, start(011)});
        w.push_back({011, wait(012)});
        w.push_back({012, stay(012)});
        v.push_back({"one word completes an I/O write and starts an I/O read", w});
    }

    // A page fail word loads the copy of I/O LATCH, but has no CLR IO LATCH
    // (`Machine::page_fail` calls `bus_clock(false)`). Words 3 to 6 set the
    // latch with an answered read. Words 7 to 011 start a physical read of
    // word MEM_WORDS. Word 012 clears the latch (the copy keeps 1), and
    // word 013 completes the read: NXM gives a page fail, and the copy
    // takes 0. The core of fuzz seed 360 kept the copy there.
    {
        Words w = prefix();
        w.push_back({3, flags(read3, 4)});
        w.push_back({4, addr(uba_sta, 5)});
        w.push_back({5, start(6)});
        w.push_back({6, wait(7)});
        w.push_back({7, flags(041000, 010)});
        w.push_back({010, addr(MEM_WORDS, 011)});
        w.push_back({011, start(012)});
        w.push_back({012, clr(2, 013)});
        w.push_back({013, wait(014)});
        w.push_back({014, stay(014)});
        w.push_back({03777, stay(03777)});
        v.push_back({"a page fail word loads the copy of I/O LATCH", w});
    }

    // The master reset clears the bus state (decision 37): I/O LATCH, its
    // copy and the pending read. Words 3 to 5 start an answered read; word 6
    // copies the latch. The reset comes before microcycle 7, and word 0
    // runs after it.
    {
        Words w = prefix();
        w.push_back({3, flags(read3, 4)});
        w.push_back({4, addr(uba_sta, 5)});
        w.push_back({5, start(6)});
        w.push_back({6, stay(6)});
        v.push_back({"the master reset clears I/O LATCH, its copy and the pending read", w});
        v.back().resets_at = {7};
    }

    // CTRL.MASTER_RESET while a read waits for the answer of the PS
    // (decision 37; spec/regmap.toml, CTRL.MASTER_RESET): it ends the wait
    // and clears the bus state. Words 3 to 6 do an answered read: I/O LATCH
    // 1. Word 7 sets the address 3,,100 (no device), and word 010 starts a
    // read that waits with the latch, its copy and the pending read 1. The
    // master reset comes in place of the answer (microcycle 8); word 0
    // then runs, and the second read of word 010 gets its answer (none).
    {
        Words w = prefix();
        w.push_back({3, flags(read3, 4)});
        w.push_back({4, addr(uba_sta, 5)});
        w.push_back({5, start(6)});
        w.push_back({6, wait(7)});
        w.push_back({7, addr(0100, 010)});
        w.push_back({010, start(011)});
        w.push_back({011, stay(011)});
        v.push_back({"the master reset ends the wait for the answer to a read", w});
        v.back().resets_in_wait = {8};
    }
}

// The directed cases of the device side (step R2e2; decisions 41 to 47 and
// 54 of docs/pl-core.md, "Verification", "The device side"). The words
// that the cases share:
//   - `prefix`, words 0 to 2, as in `io_cases`;
//   - `num(r, n, j)`: 2901 register r takes n in both halves; `rh(r, n, j)`
//     only in the right half;
//   - `dp_of(r, j)`: DP is register r (0 OR A), DEST 3;
//   - `nic(j)`: SPEC/NICOND, an instruction boundary of the model, where its
//     devices run (`instruction_boundary`);
//   - register 15 builds a VMA with its flags, as in `io_cases`: `flags(n,
//     j)` the left half, `addr(n, j)` the right half, `start(j)` loads VMA
//     with DP FUNC and starts the cycle, `wait(r, j)` completes it with DP
//     of register r (SPEC/MEM WAIT), and `done(r, j)` completes it with
//     the MEM field and WAIT, so that the word can have another SPEC;
//   - `apr_flags(r, j)`: SPEC/APR FLAGS with DP of register r.
// APR flag 25 is DEC bit 25 of DP (02000 in the right half). The deadline of
// the model at power on is the 1 ms poll of the DZ11 (1 000 000 ns), so the
// cases that do not move TIME end before it. The writes of DEADLINE,
// CTY_WATCH and TIME are writes that the PS may make (Run::deadline_at).
void device_cases(std::vector<Directed>& v) {
    using Words = std::vector<std::pair<uint32_t, u128>>;
    auto stay = [](uint64_t j) { return Uw(j).f(FIELD(DEST), 3).w; };
    auto nic = [](uint64_t j) { return Uw(j).f(FIELD(DEST), 3).f(FIELD(SPEC), 015).w; };
    auto load = [](uint64_t r, uint64_t n, bool left, uint64_t j) {
        return Uw(j).f(FIELD(AD), 037).f(FIELD(RSRC), 7).f(FIELD(DEST), 1).f(FIELD(B), r)
            .f(FIELD(CLKL), left).f(FIELD(CLKR), 1).f(FIELD(DBUS), 3).f(FIELD(DBM), 7)
            .f(FIELD(NUM), n).w;
    };
    auto num = [&](uint64_t r, uint64_t n, uint64_t j) { return load(r, n, true, j); };
    auto rh = [&](uint64_t r, uint64_t n, uint64_t j) { return load(r, n, false, j); };
    auto dp_of = [](uint64_t r, uint64_t j) {
        return Uw(j).f(FIELD(AD), 034).f(FIELD(RSRC), 4).f(FIELD(A), r).f(FIELD(DEST), 3);
    };
    auto half = [](bool left, uint64_t n, uint64_t j) {
        return Uw(j).f(FIELD(AD), 037).f(FIELD(RSRC), 7).f(FIELD(DEST), 1).f(FIELD(B), 015)
            .f(FIELD(CLKL), left).f(FIELD(CLKR), !left).f(FIELD(DBUS), 3).f(FIELD(DBM), 7)
            .f(FIELD(NUM), n).w;
    };
    auto flags = [&](uint64_t n, uint64_t j) { return half(true, n, j); };
    auto addr = [&](uint64_t n, uint64_t j) { return half(false, n, j); };
    auto start_w = [&](uint64_t j) {
        return dp_of(015, j).f(FIELD(MEM), 1).f(FIELD(DP_FUNC), 1).f(FIELD(LDVMA), 1).f(FIELD(WAIT), 1)
            .f(FIELD(EXT_ADR), 1);
    };
    auto start = [&](uint64_t j) { return start_w(j).w; };
    auto wait = [&](uint64_t r, uint64_t j) { return dp_of(r, j).f(FIELD(SPEC), 017).w; };
    auto done = [&](uint64_t r, uint64_t j) { return dp_of(r, j).f(FIELD(MEM), 1).f(FIELD(WAIT), 1); };
    auto apr_flags = [&](uint64_t r, uint64_t j) { return dp_of(r, j).f(FIELD(SPEC), 023).w; };
    auto prefix = [&]() {
        Words w;
        w.push_back({0, Uw(1).f(FIELD(DEST), 3).f(FIELD(SPEC), 011).w});
        w.push_back({1, Uw(2).f(FIELD(DEST), 3).f(FIELD(SPEC), 027).w});
        w.push_back({2, Uw(3).f(FIELD(DEST), 3).f(FIELD(MEM), 1).f(FIELD(WAIT), 1).w});
        return w;
    };
    // DEC 5 WRITE, 8 PHYSICAL (left half 011000); DEC 3 READ (041000); with
    // DEC 10 I/O and controller 3 (011203, 041203); WRU and vector cycles of
    // adapter 3 (`io_cases`).
    const uint64_t write_phys = 011000, read_phys = 041000, write_virt = 010000;
    const uint64_t write3 = 011203, read3 = 041203, wru = 041103, vector3 = 041043;
    const uint64_t uba_sta = 0763100, dz_csr = 0760010;
    const uint64_t enable = 1ull << 31;

    // The deadline compare at NICOND words (decision 42). Words 3 to 6 are
    // NICOND words; microcycle k starts at 40 k ns. With DEADLINE 161 the
    // word at 160 ns (one ns before) does not stop, and the word at 200
    // ns does; with DEADLINE 160 and 159 the word at 160 ns stops (equal,
    // and after). After the stop, D is the deadline of the model (1 ms).
    {
        Words w = prefix();
        w.push_back({3, nic(4)});
        w.push_back({4, nic(5)});
        w.push_back({5, nic(6)});
        w.push_back({6, nic(6)});
        for (uint64_t d : {161ull, 160ull, 159ull}) {
            v.push_back({d == 161 ? "DEADLINE one ns after the time of a NICOND word"
                         : d == 160 ? "DEADLINE equal to the time of a NICOND word"
                                    : "DEADLINE one ns before the time of a NICOND word",
                         w, stops(0, 1, 0)});
            v.back().deadline_at = {{0, d}};
        }
    }
    // The same at 10/3 ns: microcycle 3 starts at 10 ns, and the remainder
    // of TIME carries at its start (3 1/3, 6 2/3, 10). With DEADLINE 10 it
    // stops; microcycle 2 at 6 ns is not a NICOND word.
    {
        Words w = prefix();
        w.push_back({3, nic(4)});
        w.push_back({4, nic(4)});
        v.push_back({"DEADLINE at a carry of the remainder of TIME", w, stops(0, 1, 0)});
        v.back().inc = Inc{3, 1, 3};
        v.back().deadline_at = {{0, 10}};
    }
    // A word past the deadline that is not a NICOND word does not stop;
    // the next NICOND word does (DEADLINE 0, in the past when written).
    {
        Words w = prefix();
        w.push_back({3, stay(4)});
        w.push_back({4, stay(5)});
        w.push_back({5, nic(6)});
        w.push_back({6, stay(6)});
        v.push_back({"DEADLINE in the past: no stop in a word that is not NICOND", w, stops(0, 1, 0)});
        v.back().deadline_at = {{3, 0}};
    }
    // A DEADLINE that the PS writes at the read stop of a NICOND word counts
    // in the same word: word 5 starts a read of UBASTA with SPEC/NICOND; the
    // PS writes DEADLINE 0 at its read stop, and the device stop comes after
    // the answer (`due_q` loads in each clock).
    {
        Words w = prefix();
        w.push_back({3, flags(read3, 4)});
        w.push_back({4, addr(uba_sta, 5)});
        w.push_back({5, start_w(6).f(FIELD(SPEC), 015).w});
        w.push_back({6, wait(015, 7)});
        w.push_back({7, stay(7)});
        v.push_back({"DEADLINE written at the read stop of a NICOND word", w, stops(0, 1, 0)});
        v.back().io_deadline_at = {{5, 0}};
    }
    // TIME across the deadline of the model (the DZ11 poll at 1 ms), then a
    // NICOND word that starts a read: the read stop, then the device stop
    // with the devices of the model.
    {
        Words w = prefix();
        w.push_back({3, flags(read3, 4)});
        w.push_back({4, addr(uba_sta, 5)});
        w.push_back({5, start_w(6).f(FIELD(SPEC), 015).w});
        w.push_back({6, wait(015, 7)});
        w.push_back({7, nic(010)});
        w.push_back({010, stay(010)});
        v.push_back({"set_time across the DZ11 deadline, then a read, NICOND and the deadline in one word", w,
                     stops(0, 1, 0)});
        v.back().time_at = {{3, 1000040}};
    }
    // STOP_TIME 2^64 - 1 with DEADLINE all ones: the NICOND word at that
    // time stops (no special value); TIME then wraps. The start puts the
    // model past its DZ11 deadline, so DEADLINE all ones comes before the
    // first NICOND word.
    {
        Words w = prefix();
        for (uint32_t a = 3; a < 010; a++) w.push_back({a, nic(a + 1)});
        w.push_back({010, nic(010)});
        v.push_back({"STOP_TIME 2^64 - 1 with DEADLINE all ones", w, stops(0, 1, 0)});
        v.back().start = true;
        v.back().time = Time{~0ull - 5 * 40, 0, 0, 0};
        v.back().deadline_at = {{3, ~0ull}};
    }

    // The watch of CTY_WATCH (decision 47). Words 3 to 6 write word 32
    // (physical) with DP of register 15; the watch has ENABLE and 32.
    auto write_at = [&](uint64_t a) {
        Words w = prefix();
        w.push_back({3, flags(write_phys, 4)});
        w.push_back({4, addr(a, 5)});
        w.push_back({5, start(6)});
        return w;
    };
    // A write of word 32, then a NICOND word two words later: CTY stop.
    {
        Words w = write_at(032);
        w.push_back({6, wait(015, 7)});
        w.push_back({7, stay(010)});
        w.push_back({010, nic(011)});
        w.push_back({011, nic(011)});
        v.push_back({"CTY_WATCH: a write of word 32 before a NICOND word", w, stops(0, 0, 1)});
        v.back().watch_at = {{0, enable | 032}};
    }
    // The NICOND word that completes the write: the stop in that word, and
    // no second stop at the next NICOND word.
    {
        Words w = write_at(032);
        w.push_back({6, done(015, 7).f(FIELD(SPEC), 015).w});
        w.push_back({7, nic(7)});
        v.push_back({"CTY_WATCH: a write of word 32 in a NICOND word", w, stops(0, 0, 1)});
        v.back().watch_at = {{0, enable | 032}};
    }
    // A doorbell stop between the write of word 32 and the NICOND word does
    // not clear the pending hit: the doorbell is never in a NICOND word.
    {
        Words w = write_at(032);
        w.push_back({6, wait(015, 7)});
        w.push_back({7, num(3, 0, 010)});
        w.push_back({010, apr_flags(3, 011)});
        w.push_back({011, num(2, 02000, 012)});
        w.push_back({012, apr_flags(2, 013)});
        w.push_back({013, nic(013)});
        v.push_back({"CTY_WATCH: a doorbell stop between the write of word 32 and the NICOND word", w,
                     stops(1, 0, 1)});
        v.back().watch_at = {{0, enable | 032}};
    }
    // A NICOND word without a stop, then a write of word 32, then a NICOND
    // word: the stop comes at the second NICOND word.
    {
        Words w = prefix();
        w.push_back({3, nic(4)});
        w.push_back({4, flags(write_phys, 5)});
        w.push_back({5, addr(032, 6)});
        w.push_back({6, start(7)});
        w.push_back({7, wait(015, 010)});
        w.push_back({010, nic(010)});
        v.push_back({"CTY_WATCH: a NICOND word, a write of word 32, a NICOND word", w, stops(0, 0, 1)});
        v.back().watch_at = {{0, enable | 032}};
    }
    // A write of another address (33), and a write of word 32 with ENABLE
    // 0: no stop.
    {
        Words w = write_at(033);
        w.push_back({6, wait(015, 7)});
        w.push_back({7, nic(7)});
        v.push_back({"CTY_WATCH: a write of another address", w});
        v.back().watch_at = {{0, enable | 032}};
        Words w2 = write_at(032);
        w2.push_back({6, wait(015, 7)});
        w2.push_back({7, nic(7)});
        v.push_back({"CTY_WATCH: a write of word 32 with ENABLE 0", w2});
        v.back().watch_at = {{0, 032}};
    }
    // A write of CTY_WATCH while a hit is pending does not clear it: the
    // PS turns the watch off after the write of word 32, and the NICOND
    // word stops with CTY.
    {
        Words w = write_at(032);
        w.push_back({6, wait(015, 7)});
        w.push_back({7, stay(010)});
        w.push_back({010, nic(010)});
        v.push_back({"CTY_WATCH: a write of the register while a hit is pending", w, stops(0, 0, 1)});
        v.back().watch_at = {{0, enable | 032}, {7, 0}};
    }
    // The master reset clears a pending hit: no stop at the NICOND words
    // after it.
    {
        Words w = write_at(032);
        w.push_back({6, wait(015, 7)});
        w.push_back({7, stay(7)});
        v.push_back({"CTY_WATCH: the master reset clears a pending hit", w});
        v.back().watch_at = {{0, enable | 032}};
        v.back().resets_at = {7};
    }
    // A write in a page fail word: paging on (APR enable 23, words 3 and
    // 4), and a virtual write of 1032 whose page table entry is 0 (not
    // valid, page 0): the address of the bus cycle is 32, but the word
    // page-fails and writes nothing. No stop.
    {
        Words w = prefix();
        w.push_back({3, num(2, 010000, 4)});
        w.push_back({4, dp_of(2, 5).f(FIELD(SPEC), 025).w});
        w.push_back({5, flags(write_virt, 6)});
        w.push_back({6, addr(001032, 7)});
        w.push_back({7, start(010)});
        w.push_back({010, wait(015, 011)});
        w.push_back({011, nic(011)});
        w.push_back({03777, nic(03777)});
        v.push_back({"CTY_WATCH: a write of address 32 in a page fail word", w});
        v.back().watch_at = {{0, enable | 032}};
    }

    // The doorbell (decision 46). Words 3 and 4 clear the APR flags; word 6
    // sets flag 25 (DOORBELL), word 7 sets it again (no stop: the flag is
    // 1). A master reset comes after the stop: it clears the flag of the
    // device stop (Run::master_reset checks it).
    {
        Words w = prefix();
        w.push_back({3, num(3, 0, 4)});
        w.push_back({4, apr_flags(3, 5)});
        w.push_back({5, num(2, 02000, 6)});
        w.push_back({6, apr_flags(2, 7)});
        w.push_back({7, apr_flags(2, 010)});
        w.push_back({010, stay(010)});
        v.push_back({"the doorbell: APR flag 25 rises, then a load with flag 25 already 1", w, stops(1, 0, 0)});
        v.push_back({"the doorbell, then a master reset", w, stops(2, 0, 0)});
        v.back().resets_at = {7};
    }
    // A page fail word with SPEC/APR FLAGS and DP 25: the DPE/M clock does
    // not run, so the flag does not load and there is no doorbell. Words 5
    // to 7 start a physical read of word MEM_WORDS; word 010 completes it
    // with the MEM field and has SPEC/APR FLAGS: NXM gives a page fail.
    {
        Words w = prefix();
        w.push_back({3, num(3, 0, 4)});
        w.push_back({4, apr_flags(3, 5)});
        w.push_back({5, num(2, 02000, 6)});
        w.push_back({6, flags(read_phys, 7)});
        w.push_back({7, addr(MEM_WORDS, 010)});
        w.push_back({010, start(011)});
        w.push_back({011, done(2, 012).f(FIELD(SPEC), 023).w});
        w.push_back({012, stay(012)});
        w.push_back({03777, stay(03777)});
        v.push_back({"the doorbell: no stop in a page fail word", w});
    }
    // A NICOND word that writes a word that a device write of its stop
    // also writes: the device value wins. Words 3 to 010 write 0 to word
    // 35 (the KLINIK word of the 8080 must be 0) and set up word 33; words
    // 011 to 014 ring the doorbell. Then the PS moves TIME past the time of
    // the service of the CTY (1 ms after the doorbell). Word 017 completes
    // the write of 501 ("A", code 1) to word 33 in a NICOND word: the
    // service prints it and clears word 33 at the deadline stop, with INT
    // 10. Words 020 to 023 read word 33 into MB.
    {
        Words w = prefix();
        w.push_back({3, num(3, 0, 4)});
        w.push_back({4, rh(1, 0, 5)});
        w.push_back({5, num(1, 0, 6)});
        w.push_back({6, rh(1, 0501, 7)});
        w.push_back({7, flags(write_phys, 010)});
        w.push_back({010, addr(035, 011)});
        w.push_back({011, start(012)});
        w.push_back({012, wait(3, 013)});
        w.push_back({013, apr_flags(3, 014)});
        w.push_back({014, num(2, 02000, 015)});
        w.push_back({015, apr_flags(2, 016)});
        w.push_back({016, addr(033, 017)});
        w.push_back({017, start(020)});
        w.push_back({020, done(1, 021).f(FIELD(SPEC), 015).w});
        w.push_back({021, flags(read_phys, 022)});
        w.push_back({022, start(023)});
        w.push_back({023, wait(3, 024)});
        w.push_back({024, stay(024)});
        v.push_back({"a device write of the stop wins over the write of its NICOND word", w, stops(1, 1, 0)});
        v.back().time_at = {{020, 3000000}};
    }

    // BUS_REQ and E167 (decision 44). PI CURRENT 3 (LOAD PI with DP 060000:
    // levels 1 and 2 not in progress). The PS writes UBASTA of adapter 3
    // with PIL 3, then the DZ11 of adapter 3: CSR with MSE, TCR with line 0,
    // and CSR with TIE and MSE. The scanner has TRDY, so the DZ11 requests
    // on BR5, level 3, at the last write stop (`io_bus_req`; E167 loads at
    // this edge). A WRU cycle at level 3 gets the bit of adapter 3. The
    // vector cycle gets 344 and drops the request of the transmitter
    // (`Io::vector`): E167 loads BUS_REQ at the answer.
    auto e167 = [&]() {
        Words w = prefix();
        uint32_t a = 3;
        auto put = [&](u128 word) {
            w.push_back({a, word});
            a++;
        };
        auto io_write = [&](uint64_t address, uint64_t data) {
            put(rh(5, data, a + 1));
            put(addr(address, a + 1));
            put(start(a + 1));
            put(wait(5, a + 1));
        };
        put(num(4, 060000, a + 1));
        put(dp_of(4, a + 1).f(FIELD(SPEC), 043).w);
        put(num(5, 0, a + 1));
        put(flags(write3, a + 1));
        io_write(uba_sta, 3);
        io_write(dz_csr, 040);
        io_write(dz_csr + 4, 1);
        io_write(dz_csr, 040040);
        put(flags(wru, a + 1));
        put(addr(0, a + 1));
        put(start(a + 1));
        put(wait(015, a + 1));
        put(flags(vector3, a + 1));
        put(start(a + 1));  // the vector cycle: microcycle 28
        put(wait(015, a + 1));
        put(stay(a));
        return w;
    };
    v.push_back({"BUS_REQ at a write stop, a WRU stop and a vector stop that drops the request", e167()});
    // The same with CTRL.MASTER_RESET in the wait of the vector cycle
    // (microcycle 28): the device part of E167 takes BUS_REQ at the reset.
    v.push_back({"a master reset in the wait of a vector cycle that dropped a request", e167()});
    v.back().resets_in_wait = {28};
}

std::vector<Directed> directed_cases() {
    std::vector<Directed> v;
    // Words that several cases use. `ones(r, j)` sets 2901 register r to all
    // ones (A XNOR B with A = B); `num(r, n, j)` loads register r with n in
    // both halves (D OR 0, D from DBM #); `stay(j)` changes no state that
    // the cases look at (DEST 3, no load).
    auto ones = [](uint64_t r, uint64_t j) {
        return Uw(j).f(FIELD(AD), 071).f(FIELD(RSRC), 1).f(FIELD(A), r).f(FIELD(B), r)
            .f(FIELD(DEST), 1).f(FIELD(CLKL), 1).f(FIELD(CLKR), 1).w;
    };
    auto num = [](uint64_t r, uint64_t n, uint64_t j) {
        return Uw(j).f(FIELD(AD), 037).f(FIELD(RSRC), 7).f(FIELD(DEST), 1).f(FIELD(B), r)
            .f(FIELD(CLKL), 1).f(FIELD(CLKR), 1).f(FIELD(DBUS), 3).f(FIELD(DBM), 7)
            .f(FIELD(NUM), n).w;
    };
    auto stay = [](uint64_t j) { return Uw(j).f(FIELD(DEST), 3).w; };

    // The byte insertion of DBM while DP does not depend on D: the function
    // is D OR A with A all ones in both halves. DP before the clock is Y
    // with D = 0 (`Alu::early`; decision 30 of docs/pl-core.md). Word 0 sets
    // 2901 register 2 to all ones; word 1 takes DBM 3 with SPEC 3 and S# 0
    // (byte 3 is 0) and writes the DBus to AC 0 of the block: 777777,,777777
    // without DEC 14-20.
    v.push_back({"byte insertion with D OR all ones",
                 {{0, ones(2, 1)},
                  {1, Uw(2).f(FIELD(AD), 035).f(FIELD(RSRC), 5).f(FIELD(A), 2).f(FIELD(DEST), 3)
                          .f(FIELD(FMWRITE), 1).f(FIELD(RAMADR), 0).f(FIELD(DBUS), 3)
                          .f(FIELD(DBM), 3).f(FIELD(SPEC), 3).f(FIELD(SCAD), 7).f(FIELD(SCADA), 1)
                          .f(FIELD(S_NUM), 0).w},
                  {2, stay(2)}}});

    // AND and NOT R AND S with S = 0 (source 7, D and 0) in the half that
    // uses D. The other half takes no D and gives a value that is not 0.
    // DP before the clock is Y with D = 0 in both halves. Word 0 sets 2901
    // register 2 to all ones, word 1 register 3 to 0 (A XOR A). Word 2
    // inserts byte 0 of BYTES (S# 0) and writes the DBus to an AC: the half
    // without D is all ones there.
    const u128 zero3 = Uw(2).f(FIELD(AD), 061).f(FIELD(RSRC), 1).f(FIELD(A), 3).f(FIELD(B), 3)
                           .f(FIELD(DEST), 1).f(FIELD(CLKL), 1).f(FIELD(CLKR), 1).w;
    auto insert = [](uint64_t ad, uint64_t rsrc, uint64_t a, uint64_t b, uint64_t byte) {
        return Uw(3).f(FIELD(AD), ad).f(FIELD(RSRC), rsrc).f(FIELD(A), a).f(FIELD(B), b)
            .f(FIELD(DEST), 3).f(FIELD(FMWRITE), 1).f(FIELD(RAMADR), 0).f(FIELD(DBUS), 3)
            .f(FIELD(DBM), 3).f(FIELD(SPEC), byte).f(FIELD(SCAD), 7).f(FIELD(SCADA), 1)
            .f(FIELD(S_NUM), 0).w;
    };
    v.push_back({"byte insertion with D AND 0 in the left half",
                 {{0, ones(2, 1)}, {1, zero3}, {2, insert(047, 1, 2, 2, 1)}, {3, stay(3)}}});
    v.push_back({"byte insertion with D AND 0 in the right half",
                 {{0, ones(2, 1)}, {1, zero3}, {2, insert(041, 7, 2, 2, 5)}, {3, stay(3)}}});
    v.push_back({"byte insertion with NOT D AND 0 in the left half",
                 {{0, ones(2, 1)}, {1, zero3}, {2, insert(057, 1, 3, 2, 1)}, {3, stay(3)}}});
    v.push_back({"byte insertion with NOT D AND 0 in the right half",
                 {{0, ones(2, 1)}, {1, zero3}, {2, insert(051, 7, 3, 2, 5)}, {3, stay(3)}}});

    // The byte insertion of DBM while DP depends on D (decision 30): the
    // function is D OR A, and A is all ones in one half only, so F depends
    // on D in the other half. This is a loop through D, DBM and the DBus
    // that the hardware does not define. DP before the clock is Y with
    // D = 0, register 4. Word 0 sets register 4 to all ones, and word 1
    // clears one half of it (A XOR A with one CLK). Word 2 (long form)
    // inserts byte 3 of BYTES (DEC 14-20, 0 from S# 0) and writes the DBus
    // to an AC: register 4 without DEC 14-20. The core of step R1 took 0
    // outside the byte there (the byte loop; `dp_ins`).
    for (int left_ones = 1; left_ones >= 0; left_ones--) {
        v.push_back({left_ones ? "byte insertion with D OR A, A ones in the left half"
                               : "byte insertion with D OR A, A ones in the right half",
                     {{0, ones(4, 1)},
                      {1, Uw(2).f(FIELD(AD), 061).f(FIELD(RSRC), 1).f(FIELD(A), 4).f(FIELD(B), 4)
                              .f(FIELD(DEST), 1).f(FIELD(CLKL), !left_ones).f(FIELD(CLKR), left_ones).w},
                      {2, Uw(3).f(FIELD(AD), 035).f(FIELD(RSRC), 5).f(FIELD(A), 4).f(FIELD(DEST), 3)
                              .f(FIELD(FMWRITE), 1).f(FIELD(RAMADR), 0).f(FIELD(DBUS), 3)
                              .f(FIELD(DBM), 3).f(FIELD(SPEC), 3).f(FIELD(SCAD), 7)
                              .f(FIELD(SCADA), 1).f(FIELD(S_NUM), 0).w},
                      {3, stay(3)}}});
    }

    // RAMADR 7 and SPEC/FLAGS take the number field for each value of DBM
    // (decision 31). Word 0 writes all ones (DP of A XNOR B with A = B) at
    // RAM file address 17 (RAMADR 7 with DBM #). Word 1 reads the RAM file
    // at RAMADR 7 with DBM 6 (MB) and # 17, and loads register 5 with it
    // (D OR 0): all ones. Word 2 has SPEC/FLAGS with DBM 6 and # SETOV: it
    // sets OV and no other flag input. The core of step R1 took the address
    // and the flag inputs from the DBM word, here MB: the fill.
    v.push_back({"RAMADR 7 and SPEC/FLAGS with DBM 6 take the number field",
                 {{0, Uw(1).f(FIELD(AD), 071).f(FIELD(RSRC), 1).f(FIELD(A), 3).f(FIELD(B), 3)
                          .f(FIELD(DEST), 3).f(FIELD(FMWRITE), 1).f(FIELD(RAMADR), 7)
                          .f(FIELD(DBUS), 1).f(FIELD(DBM), 7).f(FIELD(NUM), 017).w},
                  {1, Uw(2).f(FIELD(AD), 037).f(FIELD(RSRC), 7).f(FIELD(DEST), 1).f(FIELD(B), 5)
                          .f(FIELD(CLKL), 1).f(FIELD(CLKR), 1).f(FIELD(RAMADR), 7).f(FIELD(DBUS), 2)
                          .f(FIELD(DBM), 6).f(FIELD(NUM), 017).w},
                  {2, Uw(3).f(FIELD(DEST), 3).f(FIELD(SPEC), 046).f(FIELD(DBM), 6)
                          .f(FIELD(SETOV), 1).w},
                  {3, stay(3)}}});

    // RAMADR 1 is AC + ACN for each ACALU (decision 40). Word 0 writes all
    // ones at RAMADR 1 with ACALU 25 and ACN 3. With the fill a5a5a5a5a5,
    // AC is 17, so the address is AC 2 of the block; the function of ACALU
    // 25 would give AC 3.
    v.push_back({"RAMADR 1 with ACALU 25 is AC + ACN",
                 {{0, Uw(1).f(FIELD(AD), 071).f(FIELD(RSRC), 1).f(FIELD(A), 3).f(FIELD(B), 3)
                          .f(FIELD(DEST), 3).f(FIELD(FMWRITE), 1).f(FIELD(RAMADR), 1)
                          .f(FIELD(DBUS), 1).f(FIELD(ACALU), 025).f(FIELD(ACN), 3).w},
                  {1, stay(1)}}});

    // A VMA load takes USER as it is before the clock of the word (decision
    // 32). Word 0 clears USER (SPEC/FLAGS, LD FLAGS with DP 0). Word 1 loads
    // register 1 with DEC 5 in both halves. Word 2 loads VMA from DP
    // (register 1; MEM with LDVMA, no cycle) and the flags (SPEC/FLAGS, LD
    // FLAGS): USER goes to 1, and VMA USER takes the 0 before the clock. No
    // supported microcode has such a word. The core of step R1 took the
    // flags after the clock. VMA PHYSICAL keeps the fill a5a5a5a5a5 (PAGE
    // EN, MEMORY CYCLE) away from the page table; in SPEC/FLAGS, this bit
    // of # sets TRAP 1.
    v.push_back({"VMA USER before the clock of SPEC/FLAGS",
                 {{0, Uw(1).f(FIELD(AD), 061).f(FIELD(RSRC), 1).f(FIELD(A), 3).f(FIELD(B), 3)
                          .f(FIELD(DEST), 3).f(FIELD(SPEC), 046).f(FIELD(LD_FLAGS), 1).w},
                  {1, num(1, 0010000, 2)},
                  {2, Uw(3).f(FIELD(AD), 034).f(FIELD(RSRC), 4).f(FIELD(A), 1).f(FIELD(DEST), 3)
                          .f(FIELD(MEM), 1).f(FIELD(LDVMA), 1).f(FIELD(PHYSICAL), 1)
                          .f(FIELD(SPEC), 046).f(FIELD(LD_FLAGS), 1).w},
                  {3, stay(3)}}});

    // SPEC/NICOND loads TRAP CYCLE from NICOND before the clock (decision
    // 32). The console has TRAP EN. Word 0 clears the APR enables (SPEC/APR
    // EN with DP 0), and word 1 sets TRAP 1 (SPEC/FLAGS with # TRAP1).
    // Word 2 loads register 1 with DEC 4 in both halves: DEC 22 in the
    // right half. Word 3 has SPEC 35, SPEC/APR EN and SPEC/NICOND together,
    // with DP register 1: the APR enable TRAP EN goes to 1, and NICOND goes
    // from 5 (no trap) to 3 (TRAP 1) at the clock. TRAP CYCLE takes 0, the
    // NICOND before the clock. No supported microcode has SPEC 35.
    v.push_back({"TRAP CYCLE from NICOND before the clock of SPEC 35",
                 {{0, Uw(1).f(FIELD(AD), 061).f(FIELD(RSRC), 1).f(FIELD(A), 3).f(FIELD(B), 3)
                          .f(FIELD(DEST), 3).f(FIELD(SPEC), 025).w},
                  {1, Uw(2).f(FIELD(DEST), 3).f(FIELD(SPEC), 046).f(FIELD(TRAP1), 1).w},
                  {2, num(1, 0020000, 3)},
                  {3, Uw(4).f(FIELD(AD), 034).f(FIELD(RSRC), 4).f(FIELD(A), 1).f(FIELD(DEST), 3)
                          .f(FIELD(SPEC), 035).w},
                  {4, stay(4)}},
                 0, 010});

    // MULTI SHIFT with FE SIGN 0 holds PAGE WRITE EN and the write of the
    // page table, as a page fail does (decision 32). Word 0 sets PAGE WRITE
    // EN (SPEC/PAGE WRITE) and loads FE with 0 (SCAD of S# 0). Word 1 has
    // MULTI SHIFT: the DPE/M clock is off, so no page write happens and
    // PAGE WRITE EN stays 1. Word 2 writes the page table.
    v.push_back({"MULTI SHIFT with FE SIGN 0 holds the page write",
                 {{0, Uw(1).f(FIELD(DEST), 3).f(FIELD(SPEC), 014).f(FIELD(LOADFE), 1)
                          .f(FIELD(SCAD), 7).f(FIELD(SCADA), 1).f(FIELD(S_NUM), 0).w},
                  {1, Uw(2).f(FIELD(DEST), 3).f(FIELD(MULTI_SHIFT), 1).w},
                  {2, stay(3)},
                  {3, stay(3)}}});

    // MULTI SHIFT with FE SIGN 0 holds the copy of the 1 ms flag (decision
    // 32). The console has 1 MSEC EN. Word 0 clears the 1 ms flag (SPEC/CLR
    // 1 MSEC) and loads FE with 0; after word 1 the copy is 0 too. A tick of
    // the timer before microcycle 2 sets the flag. Word 2 has MULTI SHIFT:
    // the copy stays 0. Word 3 copies the flag.
    v.push_back({"MULTI SHIFT with FE SIGN 0 holds the copy of the 1 ms flag",
                 {{0, Uw(1).f(FIELD(DEST), 3).f(FIELD(SPEC), 011).f(FIELD(LOADFE), 1)
                          .f(FIELD(SCAD), 7).f(FIELD(SCADA), 1).f(FIELD(S_NUM), 0).w},
                  {1, stay(2)},
                  {2, Uw(3).f(FIELD(DEST), 3).f(FIELD(MULTI_SHIFT), 1).w},
                  {3, stay(3)}},
                 0, 020, {1}});

    // The ticks of the time base (decision 36 of docs/pl-core.md): a carry
    // of the MSEC counter sets the 1 ms flag E1 to 1 MSEC EN at the end of
    // the microcycle, after the copy E3 <- E1 and after CLR 1 MSEC, also in
    // a microcycle in which the DPE/M clock is off. Each case has the
    // console input 1 MSEC EN and a tick that changes E1, so a core without
    // the ticks of the time base differs in each.
    auto clrclk = [](uint64_t j) { return Uw(j).f(FIELD(DEST), 3).f(FIELD(SPEC), 011).w; };
    // DP 0: A XOR B with A = B.
    auto zero = [](uint64_t j) {
        return Uw(j).f(FIELD(AD), 061).f(FIELD(RSRC), 1).f(FIELD(A), 3).f(FIELD(B), 3).f(FIELD(DEST), 3);
    };

    // A tick in a word with SPEC/CLRCLK stays pending: words 0 and 1 clear
    // E1, and the tick comes at the end of word 1. E1 is 1 after word 1, and
    // the copy takes it after word 2. Word 3 clears E1 again.
    v.push_back({"a tick in a SPEC/CLRCLK word stays pending",
                 {{0, clrclk(1)}, {1, clrclk(2)}, {2, stay(3)}, {3, clrclk(3)}},
                 0, 020, {1}});

    // A tick in a word with a page fail. The tick at the end of word 0 sets
    // E1, and word 1 copies it. Word 2 loads VMA with 0 (an AC, so no page
    // table) for a read, and latches the copy of the 1 ms flag; it clears
    // E1. Word 3 waits for the read: the latched flag gives INT OR ERR, so
    // the word page-fails and goes to 3777. The DPE/M clock is off in it
    // (decision 32), and the tick at its end sets E1 all the same
    // (`Machine::time_event`). This is the path of PFTICK in DSKEC.
    v.push_back({"a tick in a word with a page fail",
                 {{0, zero(1).f(FIELD(SPEC), 027).w},  // MEM CLR
                  {1, stay(2)},
                  {2, zero(3).f(FIELD(MEM), 1).f(FIELD(LDVMA), 1).f(FIELD(READ_CYCLE), 1)
                          .f(FIELD(WAIT), 1).f(FIELD(SPEC), 011).w},
                  {3, Uw(4).f(FIELD(DEST), 3).f(FIELD(SPEC), 017).w},  // MEM WAIT
                  {4, stay(4)},
                  {03777, stay(03777)}},
                 0, 020, {0, 3}});

    // A tick in a word with MULTI SHIFT and FE SIGN 0: the DPE/M clock is
    // off, and the tick sets E1. Word 0 clears E1 and loads FE with 0.
    v.push_back({"a tick in a MULTI SHIFT word with FE SIGN 0",
                 {{0, Uw(1).f(FIELD(DEST), 3).f(FIELD(SPEC), 011).f(FIELD(LOADFE), 1)
                          .f(FIELD(SCAD), 7).f(FIELD(SCADA), 1).f(FIELD(S_NUM), 0).w},
                  {1, Uw(2).f(FIELD(DEST), 3).f(FIELD(MULTI_SHIFT), 1).w},
                  {2, stay(3)},
                  {3, stay(3)}},
                 0, 020, {1}});

    // DBM input 2 reads bits 24-33 of the MSEC counter, as RDTIME does
    // (`inout`, RDTIME). At 250 ns a microcycle adds 1 + 250/10000 counts;
    // from 7740 the counter carries after 32 microcycles. The word writes
    // the DBus with DBM 2 to AC 0 in each microcycle, and clears E1.
    v.push_back({"DBM 2 reads the MSEC counter across a tick",
                 {{0, Uw(0).f(FIELD(DEST), 3).f(FIELD(FMWRITE), 1).f(FIELD(RAMADR), 0)
                          .f(FIELD(DBUS), 3).f(FIELD(DBM), 2).f(FIELD(SPEC), 011).w}},
                 0, 020});
    v.back().inc = Inc{250, 0, 1};
    v.back().start = true;
    v.back().time = Time{0, 0, 07740, 0};

    // The largest increment, 999 024 ns: A = 4095, B = 9984, M = 10000. The
    // counter carries in each microcycle but those that start at 0 without
    // a carry of the remainder. The word clears E1 in each microcycle.
    v.push_back({"the largest ucycle_ns 999024 ns", {{0, clrclk(0)}}, 0, 020});
    v.back().inc = Inc{999024, 0, 1};

    // ucycle_ns 10/3 ns: A = 0, B = 410, M = 30000. The remainders start at
    // D - R and M - B, so each carries in the first microcycle at equality;
    // the MSEC counter starts at 7777, so that microcycle ticks. TIME
    // starts 7 ns before it wraps at 2^64 ns.
    v.push_back({"ucycle_ns 10/3 ns at the carries", {{0, clrclk(0)}}, 0, 020});
    v.back().inc = Inc{3, 1, 3};
    v.back().start = true;
    v.back().time = Time{~0ull - 6, 2, 07777, 30000 - 410};

    // The long form (decision 26 of docs/pl-core.md): the D input takes DP
    // before the clock from its register. Word 0 loads 2901 register 1 with
    // 000017,,000017 (DBM #). Word 1 (long) adds D and A with DEST/A, so DP
    // before the clock is A (register 1) and the DBus is DP: register 2 gets
    // twice register 1. Word 2 writes register 2 at RAM file address 17
    // (RAMADR 7 with DBM #). Word 3 reads the RAM file at RAMADR 7 with DBM
    // 4 and # 17, so at address 17 (decision 31), with DEST/A and A
    // register 1, and writes D OR A to register 4: 000037,,000037. The
    // testbench checks the clocks of each microcycle (core_step).
    v.push_back({"long form: D input from DP, and RAMADR 7 with DBM 4",
                 {{0, num(1, 017, 1)},
                  {1, Uw(2).f(FIELD(AD), 005).f(FIELD(RSRC), 5).f(FIELD(DEST), 0).f(FIELD(A), 1)
                          .f(FIELD(B), 2).f(FIELD(CLKL), 1).f(FIELD(CLKR), 1).f(FIELD(DBUS), 1).w},
                  {2, Uw(3).f(FIELD(AD), 034).f(FIELD(RSRC), 4).f(FIELD(A), 2).f(FIELD(DEST), 3)
                          .f(FIELD(FMWRITE), 1).f(FIELD(RAMADR), 7).f(FIELD(DBUS), 1)
                          .f(FIELD(DBM), 7).f(FIELD(NUM), 017).w},
                  {3, Uw(4).f(FIELD(AD), 035).f(FIELD(RSRC), 5).f(FIELD(DEST), 0).f(FIELD(A), 1)
                          .f(FIELD(B), 4).f(FIELD(CLKL), 1).f(FIELD(CLKR), 1).f(FIELD(RAMADR), 7)
                          .f(FIELD(DBUS), 2).f(FIELD(DBM), 4).f(FIELD(NUM), 017).w},
                  {4, stay(4)}}});

    // PF DISP (DBM input 0) without PAGING OK: from power on, the fill 0
    // has PAGE EN 0 and the fill a5a5a5a5a5 VMA PHYSICAL 1. The DBus goes
    // to an AC.
    v.push_back({"DBM APR without paging",
                 {{0, Uw(1).f(FIELD(DEST), 3).f(FIELD(FMWRITE), 1).f(FIELD(DBUS), 3)
                          .f(FIELD(DBM), 0).f(FIELD(SCAD), 7).f(FIELD(SCADA), 1).w},
                  {1, Uw(1).f(FIELD(DEST), 3).w}}});
    // PF DISP with PAGING OK reads the page table (decision 33). Word 0
    // clears NXM ERR and MEMORY CYCLE (SPEC/MEM CLR); words 1 and 2 load
    // VMA with 001000,,001000 (virtual, not an AC); word 3 sets PAGE WRITE,
    // and word 4 writes the page table entry of that VMA; words 5 and 6
    // load the APR enables with PAGE EN (DEC 23); word 7 takes DBM APR. In
    // each word, F is D (D OR 0) or A (0 OR A). The core of step R1 ended
    // the scope here with scope bit 4.
    const uint64_t d_or_0 = 037, zero_or_a = 034, mem_clr = 027, apr_en = 025, page_write = 014;
    v.push_back({"DBM APR with paging",
                 {{0, Uw(1).f(FIELD(DEST), 3).f(FIELD(SPEC), mem_clr).w},
                  {1, Uw(2).f(FIELD(AD), d_or_0).f(FIELD(RSRC), 7).f(FIELD(DEST), 1).f(FIELD(B), 1)
                          .f(FIELD(CLKL), 1).f(FIELD(CLKR), 1).f(FIELD(DBUS), 3).f(FIELD(DBM), 7)
                          .f(FIELD(NUM), 0001000).w},
                  {2, Uw(3).f(FIELD(AD), zero_or_a).f(FIELD(RSRC), 4).f(FIELD(A), 1).f(FIELD(DEST), 3)
                          .f(FIELD(MEM), 1).f(FIELD(LDVMA), 1).w},
                  {3, Uw(4).f(FIELD(DEST), 3).f(FIELD(SPEC), page_write).w},
                  {4, Uw(5).f(FIELD(AD), zero_or_a).f(FIELD(RSRC), 4).f(FIELD(A), 1).f(FIELD(DEST), 3).w},
                  {5, Uw(6).f(FIELD(AD), d_or_0).f(FIELD(RSRC), 7).f(FIELD(DEST), 1).f(FIELD(B), 2)
                          .f(FIELD(CLKL), 1).f(FIELD(CLKR), 1).f(FIELD(DBUS), 3).f(FIELD(DBM), 7)
                          .f(FIELD(NUM), 0010000).w},
                  {6, Uw(7).f(FIELD(AD), zero_or_a).f(FIELD(RSRC), 4).f(FIELD(A), 2).f(FIELD(DEST), 3)
                          .f(FIELD(SPEC), apr_en).w},
                  {7, Uw(7).f(FIELD(DEST), 3).f(FIELD(FMWRITE), 1).f(FIELD(DBUS), 3)
                          .f(FIELD(DBM), 0).f(FIELD(SCAD), 7).f(FIELD(SCADA), 1).w}}});

    paging_cases(v);
    io_cases(v);
    device_cases(v);
    return v;
}

// --directed: each case must be equal to the limit of microcycles.
int directed_main(uint64_t limit, uint32_t max_wait, bool coverage) {
    static const CaseFile none;
    Coverage cov;
    int failed = 0;
    uint64_t compared = 0, ticks = 0;
    std::vector<Directed> cases = directed_cases();
    for (const Directed& d : cases) {
        Cram c(2 * KS10_CRAM_WORDS, 0);
        for (auto& [a, w] : d.words) {
            c[2 * a] = uint64_t(w >> 64);
            c[2 * a + 1] = uint64_t(w);
        }
        Rng waits(1);
        Run r(none, waits, max_wait, d.name, cov, &c);
        r.resets_in_wait = d.resets_in_wait;
        r.deadline_at = d.deadline_at;
        r.watch_at = d.watch_at;
        r.io_deadline_at = d.io_deadline_at;
        r.time_at = d.time_at;
        auto in = [](const std::vector<uint64_t>& at, uint64_t k) {
            for (uint64_t t : at)
                if (t == k) return true;
            return false;
        };
        End e = r.fuzz(
            limit, d.csl, d.inc, d.start ? &d.time : nullptr,
            [&](uint64_t k) { return in(d.ticks_at, k); }, d.entries,
            [&](uint64_t k) { return in(d.resets_at, k); });
        compared += r.compared;
        ticks += r.ticks;
        const unsigned got = stops(unsigned(r.doorbells), unsigned(r.deadlines), unsigned(r.ctys));
        const bool counts = r.doorbells < 8 && r.deadlines < 8 && r.ctys < 8 && got == d.stops;
        if (e != End::Limit) {
            failed++;
            std::printf("FAIL [%s] fill %" PRIo64 ": %s\n", d.name, FILL, r.reason.c_str());
        } else if (!counts) {
            failed++;
            std::printf("FAIL [%s] fill %" PRIo64 ": device stops: %" PRIu64 " DOORBELL, %" PRIu64
                        " DEADLINE, %" PRIu64 " CTY; expected %u, %u, %u\n",
                        d.name, FILL, r.doorbells, r.deadlines, r.ctys, d.stops & 7, (d.stops >> 3) & 7,
                        (d.stops >> 6) & 7);
        }
        if (coverage) {
            std::printf("directed coverage [%s]:", d.name);
            for (auto& [c, n] : cov.combinations) std::printf(" %s: %" PRIu64 ";", c.c_str(), n);
            std::printf("\n");
            cov.combinations.clear();
        }
    }
    std::printf("tb_ks10 directed fill %" PRIo64 " CYCLE_CLOCKS %d: %zu cases, %d fail; %" PRIu64
                " microcycles compared, %" PRIu64 " of the long form, %" PRIu64 " with a tick\n",
                FILL, KS10_CYCLE_CLOCKS, cases.size(), failed, compared, g_long, ticks);
    std::printf("tb_ks10 directed: %s\n", g_io.text().c_str());
    return failed == 0 ? 0 : 1;
}

// The seeds of a file: one decimal seed on each line; # starts a comment.
std::vector<uint64_t> read_seeds(const char* path) {
    std::ifstream in(path);
    if (!in) {
        std::fprintf(stderr, "FATAL: cannot read %s\n", path);
        std::exit(2);
    }
    std::vector<uint64_t> v;
    std::string line;
    while (std::getline(in, line)) {
        line = line.substr(0, line.find('#'));
        std::istringstream s(line);
        uint64_t n;
        if (s >> n) v.push_back(n);
    }
    return v;
}

// --fuzz: the runs, the counts of their ends, and the exit status.
int fuzz_main(const std::vector<uint64_t>& seeds, uint64_t limit, uint64_t min_cycles,
              uint32_t max_wait, bool coverage) {
    static const CaseFile none;
    Coverage cov;
    std::map<std::string, uint64_t> ends;
    uint64_t compared = 0, longest = 0, differed = 0, with_console = 0, ticks = 0;
    for (uint64_t seed : seeds) {
        Cram c = random_cram(seed);
        Rng waits(seed ^ 0x5DEECE66Dull);
        Run r(none, waits, max_wait, "fuzz", cov, &c);
        // Odd seeds: TRAP EN and 1 MSEC EN, and mostly a large ucycle_ns.
        // Seeds with bit 1: the console answers with I/O DATA CYCLE.
        const bool console = seed & 1;
        with_console += console;
        const uint64_t csl = (console ? 030 : 0) | (seed & 2 ? 0100 : 0);
        Rng tr(seed ^ 0x2545F4914F6CDD1Dull);
        const Inc i = random_inc(tr, console);
        const Time t = random_time(tr, i);
        End e = r.fuzz(limit, csl, i, &t, [](uint64_t) { return false; },
                       random_entries(tr), [](uint64_t) { return false; });
        compared += r.compared;
        ticks += r.ticks;
        if (r.compared > longest) longest = r.compared;
        if (e == End::Differ) {
            differed++;
            std::printf("FAIL fuzz seed %" PRIu64 " fill %" PRIo64 " CYCLE_CLOCKS %d ucycle_ns %s: %s\n",
                        seed, FILL, KS10_CYCLE_CLOCKS, i.text().c_str(), r.reason.c_str());
            std::fflush(stdout);
        }
        ends[r.kind.empty() ? r.reason : r.kind]++;
    }
    for (auto& [k, n] : ends) std::printf("fuzz end: %" PRIu64 " x %s\n", n, k.c_str());
    if (coverage) {
        for (auto& [field, counts] : cov.values) {
            std::printf("fuzz coverage: %s", field.c_str());
            for (auto& [v, n] : counts) std::printf(" %" PRIo64 ":%" PRIu64, v, n);
            std::printf("\n");
        }
        for (auto& [c, n] : cov.combinations)
            std::printf("fuzz coverage: %" PRIu64 " microcycles with %s\n", n, c.c_str());
    }
    std::printf("tb_ks10 fuzz fill %" PRIo64 " CYCLE_CLOCKS %d: %zu runs (%" PRIu64
                " with TRAP EN and 1 MSEC EN), %" PRIu64 " differ; %" PRIu64
                " microcycles compared (longest run %" PRIu64 "), %" PRIu64 " of the long form, %" PRIu64
                " with a tick\n",
                FILL, KS10_CYCLE_CLOCKS, seeds.size(), with_console, differed, compared, longest,
                g_long, ticks);
    std::printf("tb_ks10 fuzz: %s\n", g_io.text().c_str());
    if (compared < min_cycles) {
        std::printf("FAIL: %" PRIu64 " microcycles compared, fewer than --min-cycles %" PRIu64 "\n",
                    compared, min_cycles);
        return 1;
    }
    return differed == 0 ? 0 : 1;
}

// The CPU time and the wall time of a long run, and the rate of the
// comparison: the microcycles compared in each second of CPU time.
struct Timer {
    std::clock_t cpu0 = std::clock();
    std::chrono::steady_clock::time_point wall0 = std::chrono::steady_clock::now();
    std::string text(uint64_t compared) const {
        const double cpu = double(std::clock() - cpu0) / CLOCKS_PER_SEC;
        const double wall = std::chrono::duration<double>(std::chrono::steady_clock::now() - wall0).count();
        char t[200];
        std::snprintf(t, sizeof t,
                      "%" PRIu64 " microcycles compared in %.1f s of CPU time (%.1f s of wall time): "
                      "%.0f microcycles/s",
                      compared, cpu, wall, cpu > 0 ? compared / cpu : 0.0);
        return t;
    }
};

// --diag: a DEC diagnostic from the image of examples/diag_image.rs, on
// both sides at each microcycle (`Run::diag`). `passes`: with a value,
// the run of a program under SUBSM ends at "END PASS passes." in place of
// the iterations of the image.
int diag_main(const char* path, const char* cases_path, const char* load_path, uint32_t max_wait,
              uint64_t limit, uint64_t passes) {
    std::ifstream in(path);
    if (!in) {
        std::fprintf(stderr, "FATAL: cannot read %s\n", path);
        return 2;
    }
    std::string line, name, lh, rh;
    uint64_t iterations = 0, start = 0, end_pc = 0;
    bool subsm = false, has_end_pc = false;
    std::vector<std::pair<uint64_t, uint64_t>> words;
    while (std::getline(in, line)) {
        if (line.empty() || line[0] == '#') continue;
        std::istringstream s(line);
        std::string key;
        s >> key >> std::oct;
        if (key == "diag") s >> name >> iterations >> start;
        else if (key == "subsm") {
            s >> lh >> rh;
            subsm = true;
        } else if (key == "end_pc") {
            s >> end_pc;
            has_end_pc = true;
        } else if (key == "word") {
            uint64_t a, w;
            s >> a >> w;
            words.push_back({a, w});
        }
    }
    if (name.empty() || words.empty()) {
        std::fprintf(stderr, "FATAL: %s has no diagnostic\n", path);
        return 2;
    }
    CaseFile cf = read_cases(cases_path);
    Coverage cov;
    Rng rng(1);
    Cram loaded;
    if (load_path) {
        loaded = read_cram(load_path);
        const std::string why = haltlp_check(cf, loaded);
        if (!why.empty()) {
            std::fprintf(stderr, "FATAL: %s: %s\n", load_path, why.c_str());
            return 2;
        }
    }
    Run r(cf, rng, max_wait, name, cov, load_path ? &loaded : nullptr);
    const Timer timer;
    End e = r.diag(words, start, 030047, iterations, limit, subsm, lh, rh, passes ? passes : iterations,
                   has_end_pc ? &end_pc : nullptr);
    const std::string time = timer.text(r.compared);
    const char* what = e == End::Pass ? "pass" : e == End::Differ || e == End::Limit ? "FAIL" : "NOT RUN";
    std::string under = subsm ? " under SUBSM, switches " + lh + " " + rh : "";
    if (subsm && !has_end_pc) under += ", to \"" + r.cty_want + "\"";
    if (has_end_pc) {
        char t[64];
        std::snprintf(t, sizeof t, ", to PC %06" PRIo64, end_pc);
        under += t;
    }
    std::printf("tb_ks10 diag %s%s fill %" PRIo64 " CYCLE_CLOCKS %d%s%s: %s; PASCNT %" PRIo64
                " of %" PRIo64 ", %" PRIu64 " instructions, %" PRIu64 " microcycles compared (%" PRIu64
                " page writes, %" PRIu64 " with VMA SWEEP, %" PRIu64 " page fail words)%s%s\n",
                name.c_str(), under.c_str(), FILL, KS10_CYCLE_CLOCKS, load_path ? ", control RAM " : "",
                load_path ? load_path : "", what, r.mem[030047], iterations, r.diag_instructions, r.compared,
                r.page_writes, r.sweeps, r.page_fails, e == End::Pass ? "" : ": ",
                e == End::Pass ? "" : r.reason.c_str());
    std::printf("tb_ks10 diag %s: %s\n", name.c_str(), g_io.text().c_str());
    std::printf("tb_ks10 diag %s: %s\n", name.c_str(), time.c_str());
    if (subsm) {
        // The end of the CTY output of the model.
        const size_t from = r.cty.size() > 600 ? r.cty.size() - 600 : 0;
        std::string t = r.cty.substr(from);
        t.erase(std::remove(t.begin(), t.end(), '\r'), t.end());
        std::printf("tb_ks10 diag %s: the end of the CTY output of the model:\n%s\n", name.c_str(), t.c_str());
    }
    return e == End::Pass ? 0 : 1;
}

// --its-boot: the ITS boot to IN OPERATION (`Run::its_boot`) from the disk
// image `disk`, which the model writes.
int its_boot_main(const char* disk, const char* cases_path, uint32_t max_wait, uint64_t limit) {
    CaseFile cf = read_cases(cases_path);
    Coverage cov;
    Rng rng(1);
    Run r(cf, rng, max_wait, "ITS boot", cov);
    const Timer timer;
    End e = r.its_boot(disk, limit);
    const std::string time = timer.text(r.compared);
    const char* what = e == End::Pass ? "pass" : e == End::Differ || e == End::Limit ? "FAIL" : "NOT RUN";
    std::printf("tb_ks10 its-boot fill %" PRIo64 " CYCLE_CLOCKS %d MEM_WORDS %o: %s; \"IN OPERATION\" after %" PRIu64
                " instructions, %" PRIu64 " microcycles compared (%" PRIu64 " page writes, %" PRIu64
                " with VMA SWEEP, %" PRIu64 " page fail words)%s%s\n",
                FILL, KS10_CYCLE_CLOCKS, MEM_WORDS, what, r.diag_instructions, r.compared, r.page_writes,
                r.sweeps, r.page_fails, e == End::Pass ? "" : ": ", e == End::Pass ? "" : r.reason.c_str());
    std::printf("tb_ks10 its-boot: %s\n", g_io.text().c_str());
    std::printf("tb_ks10 its-boot: %s\n", time.c_str());
    const size_t from = r.cty.size() > 600 ? r.cty.size() - 600 : 0;
    std::string t = r.cty.substr(from);
    t.erase(std::remove(t.begin(), t.end(), '\r'), t.end());
    std::printf("tb_ks10 its-boot: the end of the CTY output of the model:\n%s\n", t.c_str());
    return e == End::Pass ? 0 : 1;
}

// --wall: the core alone in wall clock and off (`Run::wall`). A run in wall
// clock cannot be repeated on the model, so the reference is the
// arithmetic of docs/time.md with exact integers. The settings: 100 MHz
// (10 ns), 150 MHz (6 + 2/3 ns), the largest increment, a fraction with
// several carries in a microcycle, random settings, and TICK_MODE 0 and
// 3 (off). The MSEC counter starts near its carry.
int wall_main(uint64_t seed, uint32_t max_wait) {
    static const CaseFile none;
    Coverage cov;
    Cram c(2 * KS10_CRAM_WORDS, 0);
    const u128 w = Uw(0).f(FIELD(DEST), 3).f(FIELD(SPEC), 011).w;  // CLR 1 MSEC, J 0
    c[0] = uint64_t(w >> 64);
    c[1] = uint64_t(w);
    struct Setting {
        Inc inc;
        uint32_t mode;
    };
    std::vector<Setting> settings = {{Inc{10, 0, 1}, TICK_WALL},      {Inc{6, 2, 3}, TICK_WALL},
                                     {Inc{999024, 0, 1}, TICK_WALL},  {Inc{400000, 1, 3}, TICK_WALL},
                                     {Inc{999024, 0, 1}, TICK_OFF},   {Inc{10, 0, 1}, 3}};
    Rng r(seed);
    for (int k = 0; k < 4; k++) settings.push_back({random_inc(r, k & 1), TICK_WALL});
    int failed = 0;
    uint64_t clocks = 0, carries = 0, sets = 0;
    for (const Setting& s : settings) {
        Time t0 = random_time(r, s.inc);
        t0.msec = 07777 - r.below(4);
        Rng waits(seed), gaps(seed ^ s.inc.units());
        Run run(none, waits, max_wait, "wall", cov, &c);
        uint64_t n_carries = 0, n_sets = 0;
        End e = run.wall(s.inc, s.mode, t0, 3000, gaps, clocks, n_carries, n_sets);
        carries += n_carries;
        sets += n_sets;
        bool ok = e == End::Limit && (s.mode == TICK_WALL ? n_carries > 0 && n_sets > 0
                                                           : n_carries == 0 && n_sets == 0);
        if (!ok) {
            failed++;
            std::printf("FAIL wall ucycle_ns %s TICK_MODE %u fill %" PRIo64 ": %s (%" PRIu64
                        " carries, %" PRIu64 " settings of the 1 ms flag)\n",
                        s.inc.text().c_str(), s.mode, FILL,
                        e == End::Limit ? "no carry of the MSEC counter" : run.reason.c_str(),
                        n_carries, n_sets);
        } else {
            std::printf("wall ucycle_ns %s TICK_MODE %u: %" PRIu64 " carries of the MSEC counter, "
                        "%" PRIu64 " microcycles with the 1 ms flag set\n",
                        s.inc.text().c_str(), s.mode, n_carries, n_sets);
        }
    }
    std::printf("tb_ks10 wall fill %" PRIo64 " CYCLE_CLOCKS %d seed %" PRIu64 ": %zu runs, %d fail; %" PRIu64
                " clocks compared, %" PRIu64 " carries, %" PRIu64 " microcycles with the 1 ms flag set\n",
                FILL, KS10_CYCLE_CLOCKS, seed, settings.size(), failed, clocks, carries, sets);
    return failed == 0 ? 0 : 1;
}

}  // namespace

int main(int argc, char** argv) {
    const char* cases_path = nullptr;
    uint64_t seed = 1;
    bool quick = false;
    const char* only = nullptr;
    uint32_t max_wait = 4;
    const char* coverage = nullptr;
    const char* load_path = nullptr;
    bool fuzz = false;
    uint64_t fuzz_seed = 1, fuzz_runs = 100, limit = 20000, min_cycles = 0;
    const char* seeds_path = nullptr;
    bool directed = false, wall = false;
    const char* long_path = nullptr;
    const char* diag_path = nullptr;
    const char* its_disk = nullptr;
    uint64_t passes = 0;
    for (int i = 1; i < argc; i++) {
        if (!std::strcmp(argv[i], "--cases") && i + 1 < argc) cases_path = argv[++i];
        else if (!std::strcmp(argv[i], "--seed") && i + 1 < argc) seed = std::strtoull(argv[++i], nullptr, 0);
        else if (!std::strcmp(argv[i], "--quick")) quick = true;
        else if (!std::strcmp(argv[i], "--case") && i + 1 < argc) only = argv[++i];
        else if (!std::strcmp(argv[i], "--max-wait") && i + 1 < argc) max_wait = uint32_t(std::strtoul(argv[++i], nullptr, 0));
        else if (!std::strcmp(argv[i], "--coverage") && i + 1 < argc) coverage = argv[++i];
        else if (!std::strcmp(argv[i], "--load-cram") && i + 1 < argc) load_path = argv[++i];
        else if (!std::strcmp(argv[i], "--fuzz") && i + 1 < argc) {
            fuzz = true;
            fuzz_seed = std::strtoull(argv[++i], nullptr, 0);
        }
        else if (!std::strcmp(argv[i], "--runs") && i + 1 < argc) fuzz_runs = std::strtoull(argv[++i], nullptr, 0);
        else if (!std::strcmp(argv[i], "--limit") && i + 1 < argc) limit = std::strtoull(argv[++i], nullptr, 0);
        else if (!std::strcmp(argv[i], "--min-cycles") && i + 1 < argc) min_cycles = std::strtoull(argv[++i], nullptr, 0);
        else if (!std::strcmp(argv[i], "--seeds") && i + 1 < argc) seeds_path = argv[++i];
        else if (!std::strcmp(argv[i], "--directed")) directed = true;
        else if (!std::strcmp(argv[i], "--wall")) wall = true;
        else if (!std::strcmp(argv[i], "--long-words") && i + 1 < argc) long_path = argv[++i];
        else if (!std::strcmp(argv[i], "--diag") && i + 1 < argc) diag_path = argv[++i];
        else if (!std::strcmp(argv[i], "--passes") && i + 1 < argc) passes = std::strtoull(argv[++i], nullptr, 0);
        else if (!std::strcmp(argv[i], "--its-boot") && i + 1 < argc) its_disk = argv[++i];
        else if (argv[i][0] == '+') continue;  // Verilator arguments
        else {
            std::fprintf(stderr, "usage: tb_ks10 --cases FILE [--seed N] [--quick] [--case TEXT] [--max-wait N] [--coverage CRAM] [--load-cram CRAM]\n"
                                 "       tb_ks10 --fuzz SEED [--runs N] [--limit N] [--min-cycles N] [--max-wait N] [--seeds FILE]\n"
                                 "       tb_ks10 --directed [--limit N] [--coverage X]\n"
                                 "       tb_ks10 --wall [--seed N]\n"
                                 "       tb_ks10 --long-words CRAM\n"
                                 "       tb_ks10 --diag IMAGE --cases FILE [--limit N] [--load-cram CRAM] [--passes N]\n"
                                 "       tb_ks10 --its-boot DISK --cases FILE [--limit N]\n");
            return 2;
        }
    }
    if (long_path) {
        // The words of a control RAM with the long form (decision 26).
        Cram c = read_cram(long_path);
        unsigned used = 0, longs = 0;
        for (int a = 0; a < KS10_CRAM_WORDS; a++) {
            u128 w = u128(c[2 * a]) << 64 | c[2 * a + 1];
            if (w == 0) continue;
            used++;
            if (long_form(w)) longs++;
        }
        std::printf("%s: %u words that are not 0, %u of the long form\n", long_path, used, longs);
        return 0;
    }
    if (diag_path) {
        if (!cases_path) {
            std::fprintf(stderr, "tb_ks10: --diag needs --cases\n");
            return 2;
        }
        return diag_main(diag_path, cases_path, load_path, max_wait, limit == 20000 ? 50000000 : limit, passes);
    }
    if (its_disk) {
        if (!cases_path) {
            std::fprintf(stderr, "tb_ks10: --its-boot needs --cases\n");
            return 2;
        }
        return its_boot_main(its_disk, cases_path, max_wait, limit == 20000 ? 400000000 : limit);
    }
    if (directed) return directed_main(limit == 20000 ? 50 : limit, max_wait, coverage != nullptr);
    if (wall) return wall_main(seed, max_wait);
    if (fuzz) {
        std::vector<uint64_t> seeds;
        for (uint64_t k = 0; k < fuzz_runs; k++) seeds.push_back(fuzz_seed + k);
        if (seeds_path)
            for (uint64_t s : read_seeds(seeds_path)) seeds.push_back(s);
        return fuzz_main(seeds, limit, min_cycles, max_wait, coverage != nullptr);
    }
    if (!cases_path) {
        std::fprintf(stderr, "tb_ks10: --cases is missing\n");
        return 2;
    }
    CaseFile cf = read_cases(cases_path);
    bool known = false;
    for (uint64_t f : cf.fills) known |= f == FILL;
    if (!known) {
        std::fprintf(stderr, "FATAL: the fill %" PRIo64 " of the build is not a fill of the case file\n", FILL);
        return 2;
    }
    Rng rng(seed);
    Coverage cov;
    Cram loaded;
    if (load_path) {
        loaded = read_cram(load_path);
        const std::string why = haltlp_check(cf, loaded);
        if (!why.empty()) {
            std::fprintf(stderr, "FATAL: %s: %s\n", load_path, why.c_str());
            return 2;
        }
    }
    const Cram* cram = load_path ? &loaded : nullptr;

    int runs = 0, passed = 0, differed = 0;
    uint64_t microcycles = 0, reads = 0, writes = 0, waits = 0, ticks = 0;
    auto count = [&](const Run& r) {
        microcycles += r.compared;
        ticks += r.ticks;
        reads += r.reads;
        writes += r.writes;
        waits += r.waits;
    };
    std::vector<std::string> not_run;
    auto report = [&](const std::string& name, End e, const std::string& why) {
        runs++;
        switch (e) {
            case End::Pass: passed++; break;
            case End::Differ:
            case End::Limit:
                differed++;
                std::printf("FAIL [%s] fill %" PRIo64 ": %s\n", name.c_str(), FILL, why.c_str());
                break;
            case End::Unmodelled:
            case End::NotRun:
                not_run.push_back(name + ": " + why);
                break;
        }
        std::fflush(stdout);
    };

    {
        Run r(cf, rng, max_wait, "power-up", cov, cram);
        ks10_ucycle u;
        End e = r.power_up(u);
        report("power-up", e, r.reason);
        count(r);
        if (e == End::Pass)
            std::printf("power-up: %" PRIu64 " microcycles to HALTLP, all equal\n", u.cycles);
    }
    for (size_t i = 0; i < cf.cases.size(); i++) {
        const Case& c = cf.cases[i];
        if (quick && i % 8 != 0) continue;
        if (only && c.name.find(only) == std::string::npos) continue;
        Run r(cf, rng, max_wait, c.name, cov, cram);
        End e = r.single(c);
        report(c.name, e, r.reason);
        count(r);
    }
    for (const Prog& p : cf.progs) {
        if (only && p.name.find(only) == std::string::npos) continue;
        Run r(cf, rng, max_wait, p.name, cov, cram);
        End e = r.program(p);
        report(p.name, e, r.reason);
        count(r);
    }
    for (auto& s : not_run) std::printf("NOT RUN %s\n", s.c_str());
    if (coverage) print_coverage(coverage, cov);
    std::printf("tb_ks10 fill %" PRIo64 " CYCLE_CLOCKS %d seed %" PRIu64 "%s"
                ": %d runs, %d %s, %d differ, %zu not run; %" PRIu64
                " microcycles compared, %" PRIu64 " of the long form, %" PRIu64 " with a tick; memory: %" PRIu64
                " reads, %" PRIu64 " writes, %" PRIu64 " wait clocks\n",
                FILL, KS10_CYCLE_CLOCKS, seed, load_path ? " (control RAM loaded)" : "", runs, passed,
                "equal at each microcycle", differed,
                not_run.size(), microcycles, g_long, ticks, reads, writes, waits);
    std::printf("tb_ks10 fill %" PRIo64 " CYCLE_CLOCKS %d: %s\n", FILL, KS10_CYCLE_CLOCKS,
                g_io.text().c_str());
    // NOT RUN is not a pass (AGENTS.md: a skip is not a pass).
    return differed == 0 && not_run.empty() ? 0 : 1;
}
