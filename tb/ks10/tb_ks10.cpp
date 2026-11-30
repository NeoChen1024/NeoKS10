// Verilator co-simulation of the first core (rtl/ks10/ks10_core.sv, steps R1
// and R1b of docs/pl-core.md) with the microcode-level model
// emu/ks10-core-uop, through its C interface (spec/capi.toml, emu/ks10-capi).
//
// The model is the reference. After each microcycle the testbench compares
// each field of ks10_ucycle that step R1 covers with the state of the core.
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
// A stop of the model ("not modelled") or a microcycle of the core outside
// the scope of R1 ends a run, as NOT RUN. It is not a fault of the core,
// but it is not a pass: the summary lists each such run, and the exit
// status is 1. A request of the core for a nonexistent address (512 Ki
// words or more) gets an answer without data; the core must report scope
// bit 2 at the end of that microcycle, else the run differs.
//
// With --load-cram, each run first writes the control RAM of the core
// through the port of the PS, and the model gets the same words
// (ks10_uop_new_cram). The build for it has an empty control RAM
// (CRAM_FILE ""). The microcycles of the load are not microcycles of the
// core: no step runs.
//
// With --fuzz, each run fills the control RAM of both sides with random
// microwords from the seed of the run (random_cram), and runs both from
// power on for at most --limit microcycles. Each run has a random
// ucycle_ns (random_inc) and random counters at the start. The runs of odd
// seeds first set the console inputs TRAP EN and 1 MSEC EN on both sides
// (decision 32 of docs/pl-core.md); their ucycle_ns is mostly 100 000 ns or
// more, so that the core makes a tick at least every 10 microcycles. A
// stop of the model or the end of the scope ends a
// fuzz run: the summary counts these ends by kind, and they are not
// failures. A difference is a failure. The result is the number of
// microcycles compared; with --min-cycles it must reach a minimum.
//
// Usage: tb_ks10 --cases FILE [--seed N] [--quick] [--case TEXT] [--max-wait N]
//                [--coverage CRAM] [--expect-scope MASK] [--load-cram CRAM]
//        tb_ks10 --fuzz SEED [--runs N] [--limit N] [--min-cycles N] [--max-wait N]
//                [--seeds FILE] [--coverage X]
//        tb_ks10 --directed [--limit N]
//        tb_ks10 --wall [--seed N]
//        tb_ks10 --long-words CRAM
//   --quick         only the power-up and every eighth case
//   --case          only the cases whose name contains TEXT
//   --coverage      print the values of the dispatch, skip, special, RAM
//                   file address and DBus fields of the words that ran,
//                   from the control RAM file CRAM (rtl/gen/ks10_cram.mem);
//                   with --fuzz, the microcycles for each value of some
//                   fields of the random words (CRAM is not read)
//   --expect-scope  the check of the scope edge (the cases of
//                   `scope_cases`): each case must end as NOT RUN, with a
//                   bit of the octal MASK in the scope bits of the core;
//                   for bit 1 (I/O) and bit 2 (a nonexistent address), the
//                   model must have the same event in that microcycle
//   --load-cram     load the control RAM file CRAM (the form of
//                   rtl/gen/ks10_cram.mem) through the port before each run
//   --fuzz          random microwords: runs SEED to SEED + N - 1 (--runs,
//                   default 100), each at most --limit microcycles (default
//                   20000); --seeds adds the seeds of a file (one decimal
//                   seed on each line, # for a comment), for example the
//                   seeds of runs that once differed
//   --directed      the directed cases of `directed_cases`: small control
//                   RAMs for words that random words reach seldom; each
//                   must be equal to the limit (default 50 microcycles)
//   --wall          the core alone with TICK_MODE wall clock and off
//                   (`wall_main`): the counters after each clock and the
//                   1 ms flag after each microcycle against values that the
//                   testbench computes with exact integers
//   --long-words    count the words of the control RAM file CRAM that have
//                   the long form (decision 26 of docs/pl-core.md)
// In each run, each microcycle must take CYCLE_CLOCKS clocks without the
// memory clocks, or 2 * CYCLE_CLOCKS for a word of the long form.
// Exit status 0 if each run is equal at each microcycle (with
// --expect-scope: if the power-up is equal and each case ends as
// expected).

#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <map>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

#include "Vks10_core.h"
#include "verilated.h"

#include "../gen/ks10_capi.h"
#include "../gen/ks10_fields.h"

#ifndef KS10_FILL
#error "the build gives KS10_FILL, the parameter FILL of the core"
#endif
#ifndef KS10_CYCLE_CLOCKS
#error "the build gives KS10_CYCLE_CLOCKS, the parameter CYCLE_CLOCKS of the core"
#endif

namespace {

constexpr uint64_t FILL = KS10_FILL;
constexpr uint32_t MEMORY_WORDS = 1u << 19;  // 512 Ki words (ks10_machine::MEMORY_WORDS)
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
// ("not modelled") and the core stays longer in the scope of R1. The
// values that the model does not handle come from emu/ks10-core-uop,
// machine.rs: SPEC code 2 of groups 40 and 20 (`check_spec`), RAMADR 3 and
// 5 (`ram_address`), DISP input 3 of group 10 and DISP/MUL without J bit
// 10 (`next_address`), CALL with RETURN, MULTI SHIFT with MEM, FMWRITE or a
// SPEC group (`step_cycle`). The others are less frequent: they end the
// scope of R1 (APR EN with PAGE EN, DP FUNC with an I/O flag, EXT ADR, APR
// FLAGS with the doorbell). A MULTI SHIFT word counts FE up, so that its
// loop ends. The word at 3777, where a page fail goes, completes no memory
// cycle. The sources of the 2901 function, ACALU, DIVIDE and MULTI PREC
// keep their random values: DP before the clock is Y with D = 0 in each
// word, the lines of E603 are always defined (decision 30 of
// docs/pl-core.md), and RAMADR 1 is always AC + ACN (decision 40). The bias
// only selects the inputs; it is not a part of the comparison.
u128 random_word(Rng& r, bool page_fail_entry) {
    auto bit = [&](uint32_t one_in) { return r.below(one_in) == 0; };
    u128 w = (u128(r.next()) << 64 | r.next()) & ((u128(1) << 108) - 1);
    static const uint64_t ramadr[] = {0, 1, 2, 4, 6, 7};
    uint64_t ra = ramadr[r.below(6)];
    w = set_field(w, FIELD(RAMADR), ra);
    // SPEC: half of the words have no group.
    uint64_t en = bit(2) ? 0 : 1 + r.below(7), low = r.below(8);
    if ((en & 6) && low == 2) low = 1;
    if ((en & 2) && low == 5 && !bit(8)) en &= ~2u;  // APR EN
    if ((en & 2) && low == 3 && !bit(4)) en &= ~2u;  // APR FLAGS
    w = set_field(w, FIELD(SPEC), en << 3 | low);
    // DISP and SKIP: half of the words enable no group (70).
    uint64_t disp = bit(2) ? 070 : r.below(64);
    if (!(disp & 010) && (disp & 7) == 3) disp |= 010;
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
    return w;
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
};

struct CaseFile {
    uint64_t haltlp = 0, pc = 0, code = 0, e = 0;
    std::vector<uint64_t> fills;
    std::vector<Case> cases;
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
        else if (key == "pc") s >> f.pc;
        else if (key == "code") s >> f.code;
        else if (key == "e") s >> f.e;
        else if (key == "fill") {
            uint64_t v;
            s >> v;
            f.fills.push_back(v);
        } else if (key == "case") {
            Case c;
            s >> c.inst;
            for (auto& a : c.ac) s >> a;
            s >> c.mem[0] >> c.mem[1] >> c.flags;
            std::getline(s >> std::ws, c.name);
            if (!s && !s.eof()) {
                std::fprintf(stderr, "FATAL: bad line: %s\n", line.c_str());
                std::exit(2);
            }
            f.cases.push_back(c);
        } else {
            std::fprintf(stderr, "FATAL: unknown line: %s\n", line.c_str());
            std::exit(2);
        }
    }
    return f;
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

enum class End { Pass, Differ, Unmodelled, Scope, Limit };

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
    bool nxm = false;  // the core asked for a nonexistent address in this microcycle
    uint32_t nxm_address = 0;
    unsigned scope_bits = 0;  // the scope bits of the core at the end of the run
    // The scope bits that the events of the model give in the microcycle of
    // the end of the run: bit 1 for an I/O cycle or a device event, bit 2
    // when NXM ERR (bit 6 of the latches) goes from 0 to 1. An expected
    // scope bit 1 or 2 of the core counts only with the same bit here.
    unsigned model_scope = 0;
    uint64_t last_upc = 0;  // the address of the word of the last microcycle
    uint64_t fe_before = 0;  // FE before the last microcycle
    uint64_t compared = 0;  // microcycles compared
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
        if (!m) {
            std::fprintf(stderr, "FATAL: the model cannot be made\n");
            std::exit(2);
        }
        mem.assign(MEMORY_WORDS, (FILL >> 2) & WORD_MASK);
        core->clk = 0;
        core->eval();
        if (!set_ucycle(Inc{})) {
            std::fprintf(stderr, "FATAL: the model takes no ucycle_ns of 40 ns\n");
            std::exit(2);
        }
        if (cram) load(*cram);
        words = cram;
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
        return true;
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
                if (a >= MEMORY_WORDS) {
                    // A nonexistent address: no data, and the core must
                    // report scope bit 2 (step()).
                    nxm = true;
                    nxm_address = a;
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
    bool core_step() {
        nxm = false;
        clock_error.clear();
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
        bool write = false, early_bad = false;
        for (int k = 0; k < 10000 && core->busy; k++) {
            if (core->o_early_load) {
                early++;
                early_bad |= !long_word || core->mem_req || n != KS10_CYCLE_CLOCKS - 1;
            }
            if (!core->mem_req) n++;
            else if (core->mem_we) write = true;
            clock();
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

    // Compare the state of the core with the record of the model.
    bool compare(const ks10_ucycle& u) {
        Vks10_core& c = *core;
        char f[32];
        if (differ("cycles", u.cycles, c.o_cycles, u)) return false;
        if (differ("instructions", u.instructions, c.o_instructions, u)) return false;
        if (differ("upc", u.upc, c.o_upc, u)) return false;
        if (differ("sp", u.sp, c.o_sp, u)) return false;
        // The stack, the 2901 registers and Q through the read ports of the
        // PS, without a clock.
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
        // The core has no I/O bus in R1: its state stays at the power-on
        // value 0, as Bus::default of the model.
        if (differ("bus", u.bus, 0, u)) return false;
        if (differ("writes", u.writes, c.o_writes, u)) return false;
        if (differ("ram_address", u.ram_address, c.o_ram_address, u)) return false;
        if (differ("mem_address", u.mem_address, c.o_mem_address, u)) return false;
        if (differ("ram_word", u.ram_word, c.o_ram_word, u)) return false;
        if (differ("csl", u.csl, c.o_csl, u)) return false;
        if (differ("latches", u.latches, c.o_latches, u)) return false;
        // E603: bits 0 to 4. Each line is defined (decision 30 of
        // docs/pl-core.md); bits 9 to 12 of the record are always 1.
        if (differ("e603", u.e603 & 037, c.o_e603, u)) return false;
        // The time base (decision 36 of docs/pl-core.md).
        if (differ("time_ns", u.time_ns, c.o_time_ns, u)) return false;
        if (differ("time_rem", u.time_rem, c.o_time_rem, u)) return false;
        if (differ("msec", u.msec, c.o_msec, u)) return false;
        if (differ("msec_rem", u.msec_rem, c.o_msec_rem, u)) return false;
        if (differ("tick", u.tick, c.o_tick, u)) return false;
        return true;
    }

    // The log of the bus and the devices: none in the scope of R1. A tick of
    // the time base is not a device event.
    bool in_scope(const ks10_ucycle& u) {
        char text[256];
        if (u.io || u.io_word || u.events || u.bus_req || u.device_writes) {
            std::snprintf(text, sizeof text,
                          "microcycle %" PRIu64 ", upc %04" PRIo64
                          ": the model has I/O or device events (io %" PRIo64 " events %" PRIo64
                          " device writes %" PRIu64 ")",
                          u.cycles, last_upc, u.io, u.events, u.device_writes);
            reason = text;
            kind = "the model has I/O or device events";
            return false;
        }
        if (core->o_scope) {
            static const char* const names[] = {"paging", "I/O", "a nonexistent address",
                                                "the doorbell", "PF DISP with paging"};
            std::snprintf(text, sizeof text,
                          "microcycle %" PRIu64 ", upc %04" PRIo64 ": scope %02o of the core",
                          u.cycles, last_upc, unsigned(core->o_scope));
            reason = text;
            unsigned s = core->o_scope;
            int b = 0;
            while (!(s & 1)) s >>= 1, b++;
            kind = std::string("scope bit ") + std::to_string(b) + ", " + names[b];
            return false;
        }
        return true;
    }

    // One microcycle on both sides.
    End step(ks10_ucycle& u) {
        last_upc = u.upc;
        const bool nxm_before = u.latches & 0100;
        fe_before = core->o_fe;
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
        if (!core_step()) {
            reason = "the core does not end the microcycle";
            return End::Differ;
        }
        if (!clock_error.empty()) {
            reason = "microcycle " + std::to_string(u.cycles) + ", " + clock_error;
            kind = "clocks of the microcycle";
            return End::Differ;
        }
        if (nxm && !(core->o_scope & 04)) {
            char text[160];
            std::snprintf(text, sizeof text,
                          "microcycle %" PRIu64 ", upc %04" PRIo64
                          ": the core asks for the nonexistent address %o without scope bit 2",
                          u.cycles, last_upc, nxm_address);
            reason = text;
            return End::Differ;
        }
        if (!in_scope(u)) {
            scope_bits = core->o_scope;
            model_scope = (u.io || u.io_word || u.events || u.bus_req || u.device_writes ? 02u : 0u) |
                          ((u.latches & 0100) && !nxm_before ? 04u : 0u);
            return End::Scope;
        }
        if (!compare(u)) return End::Differ;
        compared++;
        now = Time{u.time_ns, u.time_rem, u.msec, u.msec_rem};
        if (u.tick) ticks++;
        if (long_word) g_long++;
        cov.runs[last_upc & 07777]++;
        if (words) count_word(u);
        if (u.sp > cov.max_sp) cov.max_sp = u.sp;
        return End::Pass;
    }

    bool halted(const ks10_ucycle& u) const { return u.upc == cf.haltlp && (u.csl & 0200); }

    // Step until `done` (checked before each step), at most `limit` microcycles.
    template <typename F>
    End run_until(ks10_ucycle& u, uint64_t limit, F done) {
        for (uint64_t k = 0; !done(u); k++) {
            if (k >= limit) {
                reason = "no end after " + std::to_string(limit) + " microcycles";
                return End::Limit;
            }
            End e = step(u);
            if (e != End::Pass) return e;
        }
        return End::Pass;
    }

    End power_up(ks10_ucycle& u) {
        std::memset(&u, 0, sizeof u);
        return run_until(u, 100000, [&](const ks10_ucycle& v) { return v.cycles && halted(v); });
    }

    End single(const Case& c) {
        ks10_ucycle u;
        End e = power_up(u);
        if (e != End::Pass) return e;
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

    // A run of --fuzz or --directed from power on: Limit if all
    // microcycles to the limit are equal. `csl` sets the console inputs of
    // both sides before the first microcycle (bits 0 to 6 of
    // ks10_ucycle.csl). Both sides take ucycle_ns `i`, and the counters
    // `start` if it is given. Before microcycle k (from 0), both sides get
    // the MSEC counter just before its carry if `tick_at(k)` is true: the
    // tick comes at the end of microcycle k.
    template <typename T>
    End fuzz(uint64_t limit, uint64_t csl, const Inc& i, const Time* start, T tick_at) {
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
        for (uint64_t k = 0; k < limit; k++) {
            if (tick_at(k) && !set_time(before_tick(now, inc))) return bad("set_time");
            End e = step(u);
            if (e != End::Pass) return e;
            if (words) {
                if (u.latches & 010) cov.combinations["TRAP CYCLE 1 after the microcycle"]++;
                if ((u.latches & 6) == 2) cov.combinations["the 1 ms flag 1 and its copy 0"]++;
            }
        }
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
// without a stop of the model and in the scope of R1, or end the scope
// with an expected scope bit. The microcode functions are those of
// `Machine::step_word`.
// The end of a run outside the scope with one of the scope bits of `mask`:
// a scope bit 1 or 2 of the core counts only if the model has the same event
// in that microcycle (Run::model_scope).
bool scope_end(End e, unsigned bits, unsigned model, unsigned mask) {
    unsigned hit = bits & mask;
    return e == End::Scope && hit && (hit & 06u & ~model) == 0;
}

struct Directed {
    const char* name;
    std::vector<std::pair<uint32_t, u128>> words;
    // 0: equal to the limit; else the run must end outside the scope of
    // R1 with one of these scope bits of the core.
    unsigned expect_scope = 0;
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
};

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
    // to an AC; the run stays in the scope of R1.
    v.push_back({"DBM APR without paging",
                 {{0, Uw(1).f(FIELD(DEST), 3).f(FIELD(FMWRITE), 1).f(FIELD(DBUS), 3)
                          .f(FIELD(DBM), 0).f(FIELD(SCAD), 7).f(FIELD(SCADA), 1).w},
                  {1, Uw(1).f(FIELD(DEST), 3).w}}});
    // PF DISP with PAGING OK reads the page table, which the core of R1
    // does not have: the core must end the scope with bit 4. Word 0 clears
    // NXM ERR and MEMORY CYCLE (SPEC/MEM CLR); words 1 and 2 load VMA with
    // 001000,,001000 (virtual, not an AC); word 3 sets PAGE WRITE, and
    // word 4 writes the page table entry of that VMA; words 5 and 6 load
    // the APR enables with PAGE EN (DEC 23); word 7 takes DBM APR. In each
    // word, F is D (D OR 0) or A (0 OR A).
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
                          .f(FIELD(DBM), 0).f(FIELD(SCAD), 7).f(FIELD(SCADA), 1).w}},
                 020});
    return v;
}

// --directed: each case must be equal to the limit of microcycles.
int directed_main(uint64_t limit, uint32_t max_wait) {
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
        End e = r.fuzz(limit, d.csl, d.inc, d.start ? &d.time : nullptr, [&](uint64_t k) {
            for (uint64_t t : d.ticks_at)
                if (t == k) return true;
            return false;
        });
        compared += r.compared;
        ticks += r.ticks;
        bool ok = d.expect_scope ? scope_end(e, r.scope_bits, r.model_scope, d.expect_scope)
                                 : e == End::Limit;
        if (!ok) {
            failed++;
            std::printf("FAIL [%s] fill %" PRIo64 ": %s%s\n", d.name, FILL,
                        d.expect_scope ? "not the expected end of the scope: " : "",
                        r.reason.c_str());
        }
    }
    std::printf("tb_ks10 directed fill %" PRIo64 " CYCLE_CLOCKS %d: %zu cases, %d fail; %" PRIu64
                " microcycles compared, %" PRIu64 " of the long form, %" PRIu64 " with a tick\n",
                FILL, KS10_CYCLE_CLOCKS, cases.size(), failed, compared, g_long, ticks);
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
        const bool console = seed & 1;
        with_console += console;
        Rng tr(seed ^ 0x2545F4914F6CDD1Dull);
        const Inc i = random_inc(tr, console);
        const Time t = random_time(tr, i);
        End e = r.fuzz(limit, console ? 030 : 0, i, &t, [](uint64_t) { return false; });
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
    if (compared < min_cycles) {
        std::printf("FAIL: %" PRIu64 " microcycles compared, fewer than --min-cycles %" PRIu64 "\n",
                    compared, min_cycles);
        return 1;
    }
    return differed == 0 ? 0 : 1;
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
    bool expect = false;
    unsigned expect_mask = 0;
    const char* load_path = nullptr;
    bool fuzz = false;
    uint64_t fuzz_seed = 1, fuzz_runs = 100, limit = 20000, min_cycles = 0;
    const char* seeds_path = nullptr;
    bool directed = false, wall = false;
    const char* long_path = nullptr;
    for (int i = 1; i < argc; i++) {
        if (!std::strcmp(argv[i], "--cases") && i + 1 < argc) cases_path = argv[++i];
        else if (!std::strcmp(argv[i], "--seed") && i + 1 < argc) seed = std::strtoull(argv[++i], nullptr, 0);
        else if (!std::strcmp(argv[i], "--quick")) quick = true;
        else if (!std::strcmp(argv[i], "--case") && i + 1 < argc) only = argv[++i];
        else if (!std::strcmp(argv[i], "--max-wait") && i + 1 < argc) max_wait = uint32_t(std::strtoul(argv[++i], nullptr, 0));
        else if (!std::strcmp(argv[i], "--coverage") && i + 1 < argc) coverage = argv[++i];
        else if (!std::strcmp(argv[i], "--expect-scope") && i + 1 < argc) {
            expect = true;
            expect_mask = unsigned(std::strtoul(argv[++i], nullptr, 8));
        }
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
        else if (argv[i][0] == '+') continue;  // Verilator arguments
        else {
            std::fprintf(stderr, "usage: tb_ks10 --cases FILE [--seed N] [--quick] [--case TEXT] [--max-wait N] [--coverage CRAM] [--expect-scope MASK] [--load-cram CRAM]\n"
                                 "       tb_ks10 --fuzz SEED [--runs N] [--limit N] [--min-cycles N] [--max-wait N] [--seeds FILE]\n"
                                 "       tb_ks10 --directed [--limit N]\n"
                                 "       tb_ks10 --wall [--seed N]\n"
                                 "       tb_ks10 --long-words CRAM\n");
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
    if (directed) return directed_main(limit == 20000 ? 50 : limit, max_wait);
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
    if (load_path) loaded = read_cram(load_path);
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
    int unexpected = 0;  // --expect-scope: cases that did not end as expected
    // --expect-scope: a case must end outside the scope with a bit of the mask.
    auto expected = [&](const std::string& name, End e, const std::string& why, unsigned bits,
                        unsigned model) {
        runs++;
        if (scope_end(e, bits, model, expect_mask)) {
            passed++;
            std::printf("SCOPE [%s] fill %" PRIo64 ": scope bits %02o, of the model %02o: %s\n",
                        name.c_str(), FILL, bits, model, why.c_str());
        } else {
            unexpected++;
            std::printf("FAIL [%s] fill %" PRIo64 ": not the end outside the scope with scope bits %02o"
                        " (end %d, scope bits %02o, of the model %02o): %s\n",
                        name.c_str(), FILL, expect_mask, int(e), bits, model, why.c_str());
        }
        std::fflush(stdout);
    };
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
            case End::Scope:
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
        if (expect) expected(c.name, e, r.reason, r.scope_bits, r.model_scope);
        else report(c.name, e, r.reason);
        count(r);
    }
    if (expect && runs < 2) {
        std::printf("FAIL: --expect-scope and no case of the case file is selected\n");
        unexpected++;
    }
    for (auto& s : not_run) std::printf("NOT RUN %s\n", s.c_str());
    if (coverage) print_coverage(coverage, cov);
    std::printf("tb_ks10 fill %" PRIo64 " CYCLE_CLOCKS %d seed %" PRIu64 "%s"
                ": %d runs, %d %s, %d differ, %zu not run; %" PRIu64
                " microcycles compared, %" PRIu64 " of the long form, %" PRIu64 " with a tick; memory: %" PRIu64
                " reads, %" PRIu64 " writes, %" PRIu64 " wait clocks\n",
                FILL, KS10_CYCLE_CLOCKS, seed, load_path ? " (control RAM loaded)" : "", runs, passed,
                expect ? "as expected" : "equal at each microcycle", differed + unexpected,
                not_run.size(), microcycles, g_long, ticks, reads, writes, waits);
    // NOT RUN is not a pass (AGENTS.md: a skip is not a pass).
    return differed == 0 && unexpected == 0 && not_run.empty() ? 0 : 1;
}
