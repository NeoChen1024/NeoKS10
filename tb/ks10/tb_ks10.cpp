// Verilator co-simulation of the first core (rtl/ks10/ks10_core.sv, step R1
// of docs/pl-core.md) with the microcode-level model emu/ks10-core-uop,
// through its C interface (spec/capi.toml, emu/ks10-capi).
//
// The model is the reference. After each microcycle the testbench compares
// each field of ks10_ucycle that step R1 covers with the state of the core.
// At the first difference it prints the microcycle, the address of the
// word, the field and both values in octal, and ends that run.
//
// The runs: the power-up sequence to the halt loop, then for each case of
// the case file (written by emu/ks10-core-uop/examples/cosim_cases.rs from
// tests/common/cases.rs) the single instruction of tests/instructions.rs:
// power-up to HALTLP, the ACs, the instruction and its operands, PC in the
// 2901 register A/PC, a tick of the 1 ms timer, the flags, and CONTINUE
// without RUN; then the microcode runs to the halt loop again. Both sides
// get each of these actions at the same microcycle boundary.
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
// Usage: tb_ks10 --cases FILE [--seed N] [--quick] [--case TEXT] [--max-wait N]
//                [--coverage CRAM] [--expect-scope MASK]
//   --quick         only the power-up and every eighth case
//   --case          only the cases whose name contains TEXT
//   --coverage      print the values of the dispatch, skip, special, RAM
//                   file address and DBus fields of the words that ran,
//                   from the control RAM file CRAM (rtl/gen/ks10_cram.mem)
//   --expect-scope  the check of the scope edge (the cases of
//                   `scope_cases`): each case must end as NOT RUN, with a
//                   bit of the octal MASK in the scope bits of the core
// Exit status 0 if each run is equal at each microcycle (with
// --expect-scope: if the power-up is equal and each case ends as
// expected).

#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

#include "Vks10_core.h"
#include "verilated.h"

#include "../gen/ks10_capi.h"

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
};

uint64_t d_input(uint64_t w) {
    uint64_t sign = (w >> 35) & 1 ? 3ull << 38 : 0;
    return sign | (w << 2);
}

enum class End { Pass, Differ, Unmodelled, Scope, Limit };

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
    uint64_t last_upc = 0;  // the address of the word of the last microcycle
    uint64_t compared = 0;  // microcycles compared
    uint64_t reads = 0, writes = 0, waits = 0;  // memory requests and their wait clocks
    std::string reason;
    Coverage& cov;

    // Each run has its own context and core: a power-on.
    Run(const CaseFile& f, Rng& r, uint32_t w, std::string n, Coverage& c)
        : cf(f), ctx(std::make_unique<VerilatedContext>()), rng(r), max_wait(w), name(std::move(n)),
          cov(c) {
        core = std::make_unique<Vks10_core>(ctx.get());
        m = ks10_uop_new(FILL);
        mem.assign(MEMORY_WORDS, (FILL >> 2) & WORD_MASK);
        core->clk = 0;
        core->eval();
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

    bool core_step() {
        nxm = false;
        core->step = 1;
        clock();
        core->step = 0;
        for (int k = 0; k < 10000 && core->busy; k++) clock();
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
        return true;
    }

    // Compare the state of the core with the record of the model.
    bool compare(const ks10_ucycle& u) {
        Vks10_core& c = *core;
        char f[32];
        if (differ("cycles", u.cycles, c.o_cycles, u)) return false;
        if (differ("ticks", u.ticks, c.o_ticks, u)) return false;
        if (differ("instructions", u.instructions, c.o_instructions, u)) return false;
        if (differ("upc", u.upc, c.o_upc, u)) return false;
        if (differ("sp", u.sp, c.o_sp, u)) return false;
        for (int k = 0; k < 16; k++) {
            std::snprintf(f, sizeof f, "stack[%o]", k);
            if (differ(f, u.stack[k], c.o_stack[k], u)) return false;
        }
        for (int k = 0; k < 16; k++) {
            std::snprintf(f, sizeof f, "r[%o]", k);
            if (differ(f, u.r[k], c.o_r[k], u)) return false;
        }
        if (differ("q", u.q, c.o_q, u)) return false;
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
        // E603: bit 0 always, bits 1 to 4 where the model defines them.
        uint64_t defined = 1 | ((u.e603 >> 8) & 036);
        if (differ("e603", u.e603 & defined, c.o_e603 & defined, u)) return false;
        return true;
    }

    // The log of the bus and the devices: none in the scope of R1.
    bool in_scope(const ks10_ucycle& u) {
        char text[256];
        if (u.io || u.io_word || u.events || u.bus_req || u.device_writes) {
            std::snprintf(text, sizeof text,
                          "microcycle %" PRIu64 ", upc %04" PRIo64
                          ": the model has I/O or device events (io %" PRIo64 " events %" PRIo64
                          " device writes %" PRIu64 ")",
                          u.cycles, last_upc, u.io, u.events, u.device_writes);
            reason = text;
            return false;
        }
        if (core->o_scope) {
            std::snprintf(text, sizeof text,
                          "microcycle %" PRIu64 ", upc %04" PRIo64 ": scope %02o of the core",
                          u.cycles, last_upc, unsigned(core->o_scope));
            reason = text;
            return false;
        }
        return true;
    }

    // One microcycle on both sides.
    End step(ks10_ucycle& u) {
        last_upc = u.upc;
        int s = ks10_uop_step(m, &u);
        if (s == KS10_STOP) {
            char text[256];
            ks10_uop_stop_text(m, text, sizeof text);
            reason = std::string("the model stops: ") + text;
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
            return End::Scope;
        }
        if (!compare(u)) return End::Differ;
        compared++;
        cov.runs[last_upc & 07777]++;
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
                k.ram_waddr = a;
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
        if (ks10_uop_millisecond(m) != KS10_OK) return bad("millisecond");
        port([&](bool on) { k.tick = on; });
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

    End bad(const char* what) {
        reason = std::string("ks10_uop_") + what + " failed";
        return End::Differ;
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
    const F fields[] = {{"DISP", 50, 45}, {"SKIP", 44, 39}, {"SPEC", 56, 51}, {"RAMADR", 71, 69},
                        {"DBUS", 67, 66}, {"DBM", 65, 63}, {"MULTI SHIFT", 28, 28}};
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
        else if (argv[i][0] == '+') continue;  // Verilator arguments
        else {
            std::fprintf(stderr, "usage: tb_ks10 --cases FILE [--seed N] [--quick] [--case TEXT] [--max-wait N] [--coverage CRAM] [--expect-scope MASK]\n");
            return 2;
        }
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

    int runs = 0, passed = 0, differed = 0;
    uint64_t microcycles = 0, reads = 0, writes = 0, waits = 0;
    auto count = [&](const Run& r) {
        microcycles += r.compared;
        reads += r.reads;
        writes += r.writes;
        waits += r.waits;
    };
    std::vector<std::string> not_run;
    int unexpected = 0;  // --expect-scope: cases that did not end as expected
    // --expect-scope: a case must end outside the scope with a bit of the mask.
    auto expected = [&](const std::string& name, End e, const std::string& why, unsigned bits) {
        runs++;
        if (e == End::Scope && (bits & expect_mask)) {
            passed++;
            std::printf("SCOPE [%s] fill %" PRIo64 ": scope bits %02o: %s\n", name.c_str(), FILL,
                        bits, why.c_str());
        } else {
            unexpected++;
            std::printf("FAIL [%s] fill %" PRIo64 ": not the end outside the scope with scope bits %02o"
                        " (end %d, scope bits %02o): %s\n",
                        name.c_str(), FILL, expect_mask, int(e), bits, why.c_str());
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
        Run r(cf, rng, max_wait, "power-up", cov);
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
        Run r(cf, rng, max_wait, c.name, cov);
        End e = r.single(c);
        if (expect) expected(c.name, e, r.reason, r.scope_bits);
        else report(c.name, e, r.reason);
        count(r);
    }
    if (expect && runs < 2) {
        std::printf("FAIL: --expect-scope and no case of the case file is selected\n");
        unexpected++;
    }
    for (auto& s : not_run) std::printf("NOT RUN %s\n", s.c_str());
    if (coverage) print_coverage(coverage, cov);
    std::printf("tb_ks10 fill %" PRIo64 " CYCLE_CLOCKS %d seed %" PRIu64
                ": %d runs, %d %s, %d differ, %zu not run; %" PRIu64
                " microcycles compared; memory: %" PRIu64 " reads, %" PRIu64 " writes, %" PRIu64
                " wait clocks\n",
                FILL, KS10_CYCLE_CLOCKS, seed, runs, passed,
                expect ? "as expected" : "equal at each microcycle", differed + unexpected,
                not_run.size(), microcycles, reads, writes, waits);
    // NOT RUN is not a pass (AGENTS.md: a skip is not a pass).
    return differed == 0 && unexpected == 0 && not_run.empty() ? 0 : 1;
}
