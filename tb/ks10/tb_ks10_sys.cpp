// Verilator testbench of the system of steps R1c to R2f
// (rtl/ks10/ks10_sys.sv, docs/pl-core.md): the register block, the core,
// the guest memory and the signature, without the PS7. An AXI3 master in
// the testbench takes the place of M_AXI_GP0. Its VALID and READY delays and the idle clocks
// between requests come from the seed.
//
// Each request must get its answer within 64 clocks (docs/pl-interface.md
// of the board repository, rule 3: a request without an answer stops the
// PS), with RRESP and BRESP OKAY, RID and BID of the request, and RLAST on
// the last beat; else the testbench prints FATAL and exits with 1.
//
// Usage: tb_ks10_sys --selftest [--seed N] --cases FILE
//        tb_ks10_sys --serve [--seed N]
//   --selftest  directed checks of the register block (the list at
//               `selftest`); FILE is the case file of `make cosim`, for
//               HALTLP, the 2901 register A/PC and the address of the code
//   --serve     the protocol of plio::sim::PipeRegs on standard input and
//               output: "r OFF", "R OFF N", "w OFF VAL", "c N", "q"; offsets,
//               values and N in hexadecimal. "c N" reads STATUS until
//               RUNNING is 0, the interrupt is 1 or N clocks have passed, and
//               answers the last value of STATUS (docs/pl-core.md, decision
//               56). ks10-pl --sim drives it.
// The build gives KS10_FILL and KS10_CYCLE_CLOCKS, the parameters of the
// design.

#include <algorithm>
#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <functional>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>

#include "Vks10_sys.h"
#include "verilated.h"

#include "../gen/ks10_fields.h"
#include "../gen/regmap.h"

#ifndef KS10_FILL
#error "the build gives KS10_FILL, the parameter FILL of the design"
#endif
#ifndef KS10_CYCLE_CLOCKS
#error "the build gives KS10_CYCLE_CLOCKS, the parameter CYCLE_CLOCKS of the design"
#endif

namespace {

constexpr uint64_t FILL = KS10_FILL;
constexpr uint64_t WORD_MASK = (1ull << 36) - 1;

#define FATAL(...)                                \
    do {                                          \
        std::fprintf(stderr, "FATAL: ");          \
        std::fprintf(stderr, __VA_ARGS__);        \
        std::fprintf(stderr, "\n");               \
        std::exit(1);                             \
    } while (0)
#define CHECK(c, ...) \
    do {              \
        if (!(c)) FATAL(__VA_ARGS__); \
    } while (0)
#define R(name) KS10_##name##_OFFSET
#define FIELD(reg, f) ((v >> KS10_##reg##_##f##_LSB) & (KS10_##reg##_##f##_MASK >> KS10_##reg##_##f##_LSB))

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

// The AXI3 master of M_AXI_GP0: one request at a time, as the PS issues
// them through the UIO mapping.
struct Master {
    VerilatedContext ctx;
    Vks10_sys* d;
    Rng rng;
    uint64_t n = 0;  // clocks
    // The clock of the last AR handshake, and of the last W handshake (the
    // value of `n` in that clock; the block takes it at the edge that ends
    // that clock).
    uint64_t ar_clock = 0, w_clock = 0;
    bool random_ready;
    // Called in the clock of the handshake of each write response.
    std::function<void()> on_b;

    Master(uint64_t seed, bool random) : d(new Vks10_sys(&ctx)), rng(seed), random_ready(random) {
        d->clk = 0;
        d->rst = 1;
        d->eval();
        for (int k = 0; k < 4; k++) clock();
        d->rst = 0;
        clock();
    }
    ~Master() {
        d->final();
        delete d;
    }

    void clock() {
        d->clk = 1;
        d->eval();
        ctx.timeInc(5);
        d->clk = 0;
        d->eval();
        ctx.timeInc(5);
        n++;
    }

    // Clocks before a VALID or with READY low: 0 most of the time.
    unsigned delay() { return random_ready && rng.below(4) == 0 ? rng.below(4) : 0; }

    void gap() {
        unsigned g = random_ready ? rng.below(3) : 0;
        for (unsigned k = 0; k < g; k++) clock();
    }

    std::vector<uint32_t> read(uint32_t off, unsigned beats) {
        CHECK(beats >= 1 && beats <= 16, "read of %u beats", beats);
        gap();
        for (unsigned k = delay(); k > 0; k--) clock();
        uint16_t id = uint16_t(rng.below(4096));
        d->araddr = off;
        d->arlen = beats - 1;
        d->arid = id;
        d->arvalid = 1;
        d->rready = 0;
        uint64_t start = n;
        for (;;) {
            d->eval();
            bool hs = d->arready;
            if (hs) ar_clock = n;
            clock();
            if (hs) break;
            CHECK(n - start < 64, "no answer to the read address %05x", off);
        }
        d->arvalid = 0;
        std::vector<uint32_t> out;
        start = n;
        while (out.size() < beats) {
            d->rready = delay() == 0;
            d->eval();
            if (d->rvalid && d->rready) {
                CHECK(d->rresp == 0, "RRESP %u at %05x", unsigned(d->rresp), off);
                CHECK(d->rid == id, "RID %03x, ARID %03x", unsigned(d->rid), unsigned(id));
                CHECK(bool(d->rlast) == (out.size() + 1 == beats), "RLAST at beat %zu of %u",
                      out.size(), beats);
                out.push_back(d->rdata);
                start = n;
            }
            clock();
            CHECK(n - start < 64, "no answer to the read of %05x, beat %zu", off, out.size());
        }
        d->rready = 0;
        d->eval();
        return out;
    }

    void write(uint32_t off, const std::vector<uint32_t>& v, uint8_t strb = 0xF) {
        CHECK(!v.empty() && v.size() <= 16, "write of %zu beats", v.size());
        gap();
        for (unsigned k = delay(); k > 0; k--) clock();
        uint16_t id = uint16_t(rng.below(4096));
        d->awaddr = off;
        d->awlen = unsigned(v.size()) - 1;
        d->awid = id;
        d->awvalid = 1;
        uint64_t start = n;
        for (;;) {
            d->eval();
            bool hs = d->awready;
            clock();
            if (hs) break;
            CHECK(n - start < 64, "no answer to the write address %05x", off);
        }
        d->awvalid = 0;
        for (size_t k = 0; k < v.size();) {
            d->wvalid = delay() == 0;
            d->wdata = v[k];
            d->wstrb = strb;
            d->wlast = k + 1 == v.size();
            d->eval();
            bool hs = d->wvalid && d->wready;
            if (hs) w_clock = n;
            clock();
            if (hs) {
                k++;
                start = n;
            }
            CHECK(n - start < 64, "no answer to the write data of %05x", off);
        }
        d->wvalid = 0;
        start = n;
        for (;;) {
            d->bready = delay() == 0;
            d->eval();
            bool hs = d->bvalid && d->bready;
            if (hs) {
                CHECK(d->bresp == 0, "BRESP %u at %05x", unsigned(d->bresp), off);
                CHECK(d->bid == id, "BID %03x, AWID %03x", unsigned(d->bid), unsigned(id));
                if (on_b) on_b();
            }
            clock();
            if (hs) break;
            CHECK(n - start < 64, "no write response at %05x", off);
        }
        d->bready = 0;
        d->eval();
    }

    uint32_t rd(uint32_t off) { return read(off, 1)[0]; }
    void wr(uint32_t off, uint32_t v) { write(off, {v}); }
};

// ---- The selftest -----------------------------------------------------------------------

struct CaseFile {
    uint64_t haltlp = 0, pc = 0, code = 0;
};

CaseFile read_cases(const char* path) {
    std::ifstream in(path);
    if (!in) FATAL("cannot read %s", path);
    CaseFile f;
    std::string line, key;
    while (std::getline(in, line)) {
        std::istringstream s(line);
        s >> key >> std::oct;
        if (key == "haltlp") s >> f.haltlp;
        else if (key == "pc") s >> f.pc;
        else if (key == "code") s >> f.code;
    }
    CHECK(f.haltlp && f.code, "%s has no haltlp or code", path);
    return f;
}

struct Selftest {
    Master& m;
    int checks = 0;

    void expect(bool c, const char* what) {
        checks++;
        if (!c) FATAL("selftest: %s", what);
    }
    uint32_t status() { return m.rd(R(STATUS)); }
    uint64_t rd64(uint32_t lo) {
        uint64_t l = m.rd(lo);
        return l | uint64_t(m.rd(lo + 4)) << 32;
    }
    uint32_t cause() {
        uint32_t v = status();
        return FIELD(STATUS, CAUSE);
    }
    // Poll STATUS until RUNNING is 0.
    uint32_t wait_stop() {
        for (int k = 0; k < 100000; k++) {
            uint32_t v = status();
            if (!(v & KS10_STATUS_RUNNING_MASK)) return v;
        }
        FATAL("selftest: the core does not stop");
    }
    void wr_word(uint32_t base, uint32_t n, uint64_t w) {
        m.write(base + 8 * n, {uint32_t(w), uint32_t(w >> 32)});
    }
    uint64_t rd_word(uint32_t base, uint32_t n) {
        auto v = m.read(base + 8 * n, 2);
        return (uint64_t(v[1] & 0xF) << 32) | v[0];
    }

    // Clocks with `rst` 1. While the PL reset is 1, the block takes no read
    // address, write address or write beat.
    void reset_clocks(int n) {
        m.d->rst = 1;
        for (int k = 0; k < n; k++) {
            m.d->eval();
            expect(!m.d->arready && !m.d->awready && !m.d->wready,
                   "no AR, AW or W handshake during a PL reset");
            m.clock();
        }
        m.d->rst = 0;
        m.d->eval();
    }
    // Clocks until `ready()`, at most 64.
    template <typename F>
    void until(F ready, const char* what) {
        for (int k = 0;; k++) {
            m.d->eval();
            if (ready()) return;
            expect(k < 64, what);
            m.clock();
        }
    }

    // The PL reset does not lose a request (the master of M_AXI_GP0 does not
    // reset with the PL; ks10_regs.sv): a request made during the reset waits
    // for its end, and a request in progress gets its answer.
    void reset_checks() {
        auto* d = m.d;
        // A read address during the reset.
        d->araddr = R(ID);
        d->arlen = 0;
        d->arid = 0x5A5;
        d->arvalid = 1;
        d->rready = 1;
        reset_clocks(6);
        until([&] { return bool(d->arready); }, "a read address of the reset is taken after it");
        m.clock();
        d->arvalid = 0;
        until([&] { return bool(d->rvalid); }, "the answer of a read address of the reset");
        expect(d->rdata == KS10_ID_VALUE && d->rid == 0x5A5 && d->rlast && d->rresp == 0,
               "the answer of a read address of the reset");
        m.clock();
        // A write address during the reset (no read address).
        d->rready = 0;
        d->awaddr = R(RUN_LIMIT);
        d->awlen = 0;
        d->awid = 0x1E7;
        d->awvalid = 1;
        reset_clocks(5);
        until([&] { return bool(d->awready); }, "a write address of the reset is taken after it");
        m.clock();
        d->awvalid = 0;
        d->wdata = 0;
        d->wstrb = 0xF;
        d->wlast = 1;
        d->wvalid = 1;
        until([&] { return bool(d->wready); }, "the write beat of a write address of the reset");
        m.clock();
        d->wvalid = 0;
        d->bready = 1;
        until([&] { return bool(d->bvalid); }, "the answer of a write address of the reset");
        expect(d->bid == 0x1E7 && d->bresp == 0, "the answer of a write address of the reset");
        m.clock();
        d->bready = 0;
        // A reset between the read address and its answer.
        d->rready = 0;
        d->araddr = R(VERSION);
        d->arid = 0x0C3;
        d->arvalid = 1;
        until([&] { return bool(d->arready); }, "a read address");
        m.clock();
        d->arvalid = 0;
        reset_clocks(3);
        until([&] { return bool(d->rvalid); }, "the answer of a read across a reset");
        expect(d->rdata == KS10_VERSION_VALUE && d->rid == 0x0C3 && d->rlast,
               "the answer of a read across a reset");
        d->rready = 1;
        m.clock();
        d->rready = 0;
        // A reset between the write address and the write beat: the beat
        // waits, then takes effect.
        auto write_until_b = [&](uint32_t off, uint32_t val, uint16_t id, int reset_before_w,
                                 int reset_before_b) {
            d->awaddr = off;
            d->awlen = 0;
            d->awid = id;
            d->awvalid = 1;
            until([&] { return bool(d->awready); }, "a write address");
            m.clock();
            d->awvalid = 0;
            d->wdata = val;
            d->wstrb = 0xF;
            d->wlast = 1;
            d->wvalid = 1;
            reset_clocks(reset_before_w);
            until([&] { return bool(d->wready); }, "a write beat after a reset");
            m.clock();
            d->wvalid = 0;
            reset_clocks(reset_before_b);
            until([&] { return bool(d->bvalid); }, "the write response across a reset");
            expect(d->bid == id && d->bresp == 0, "the write response across a reset");
            d->bready = 1;
            m.clock();
            d->bready = 0;
            d->eval();
        };
        write_until_b(R(IRQ_EN), 1, 0x3C1, 4, 0);
        expect(m.rd(R(IRQ_EN)) == 1, "a write beat after a reset takes effect");
        // A reset between the write beat and the write response. The reset
        // clears IRQ_EN (its reset value is 0).
        write_until_b(R(IRQ_EN), 0, 0x2B4, 0, 3);
        expect(m.rd(R(IRQ_EN)) == 0, "IRQ_EN after a reset");
    }

    // FRESH falls at the first accepted write of the state (spec/regmap.toml,
    // STATUS.FRESH): for each port into the core, from a new power on. The
    // first word of a memory word only goes to the staging register.
    void fresh_ports(uint64_t seed) {
        struct Port {
            const char* name;
            uint32_t off;
            std::vector<uint32_t> staged, last;
        };
        const std::vector<Port> ports = {
            {"RAM_FILE", KS10_RAM_FILE_OFFSET + 8 * 01000, {1}, {0}},
            {"ALU_REGS", KS10_ALU_REGS_OFFSET + 8 * 3, {1}, {0}},
            {"GUEST", KS10_GUEST_OFFSET + 8 * 0177777, {1}, {0}},
            {"PAGE_TABLE", KS10_PAGE_TABLE_OFFSET + 4 * 0777, {}, {0}},
            {"CTRL.MASTER_RESET", R(CTRL), {}, {KS10_CTRL_MASTER_RESET_MASK}},
            {"FLAGS", R(FLAGS), {}, {0}},
            {"CSL", R(CSL), {}, {0}},
            {"CRAM", KS10_CRAM_OFFSET + 16 * 03777, {0, 0, 0}, {0}},
            {"CTRL.TICK", R(CTRL), {}, {KS10_CTRL_TICK_MASK}},
            {"TICK_MODE", R(TICK_MODE), {}, {KS10_TICK_MODE_MODE_DEVICE}},
            {"INC_Q", R(INC_Q), {}, {KS10_INC_Q_RESET}},
            {"TIME_HI", R(MSEC), {0, 0, 0, 0}, {0}},
        };
        for (const Port& p : ports) {
            Master x(seed, true);
            std::string what = std::string("FRESH after the first word of ") + p.name;
            if (!p.staged.empty()) {
                x.write(p.off, p.staged);
                expect(x.rd(R(STATUS)) & KS10_STATUS_FRESH_MASK, what.c_str());
            }
            x.write(p.off + 4 * uint32_t(p.staged.size()), p.last);
            what = std::string("FRESH falls at the first write of ") + p.name;
            expect(!(x.rd(R(STATUS)) & KS10_STATUS_FRESH_MASK), what.c_str());
        }
        std::printf("tb_ks10_sys selftest: FRESH falls at the first write of each of %zu ports, "
                    "%d checks in all\n", ports.size(), checks);
    }

    // The clocks of a run (docs/pl-core.md, "Step R1c", "The run control"):
    // a run of N microcycles has 1 clock before the first microcycle, and
    // 1 clock after each microcycle, in which the next one starts or the run
    // ends. A STEP is a run of 1 microcycle. So from the same power on, N
    // microcycles in one run take N - 1 clocks fewer than N steps, whatever
    // the clocks of each microcycle are.
    void run_clocks_rule(uint64_t seed) {
        const uint32_t n = 640;  // the power-up, with its memory cycles
        auto stop = [&](Master& x) {
            for (int k = 0; k < 100000; k++)
                if (!(x.rd(R(STATUS)) & KS10_STATUS_RUNNING_MASK)) return;
            FATAL("selftest: the core does not stop");
        };
        auto rd64 = [](Master& x, uint32_t lo) {
            uint64_t l = x.rd(lo);
            return l | uint64_t(x.rd(lo + 4)) << 32;
        };
        Master a(seed, true);
        a.wr(R(RUN_LIMIT), n);
        a.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        stop(a);
        expect(rd64(a, R(MICROCYCLES_LO)) == n, "a run of RUN_LIMIT microcycles");
        uint64_t run = rd64(a, R(RUN_CLOCKS_LO));
        Master b(seed, true);
        for (uint32_t k = 0; k < n; k++) {
            b.wr(R(CTRL), KS10_CTRL_STEP_MASK);
            stop(b);
        }
        expect(rd64(b, R(MICROCYCLES_LO)) == n, "steps of one microcycle");
        uint64_t steps = rd64(b, R(RUN_CLOCKS_LO));
        expect(a.rd(R(SIGNATURE)) == b.rd(R(SIGNATURE)), "the same microcycles in one run and in steps");
        if (run + n - 1 != steps)
            FATAL("selftest: %u microcycles: RUN_CLOCKS %" PRIu64 " in one run, %" PRIu64
                  " in steps; the rule gives %" PRIu64 " in one run",
                  n, run, steps, steps - (n - 1));
        checks++;
        std::printf("tb_ks10_sys selftest: %u microcycles from power on: RUN_CLOCKS %" PRIu64
                    " in one run, %" PRIu64 " in steps\n", n, run, steps);
    }

    // The I/O stops of step R2d (spec/regmap.toml, note "I/O cycles"). An
    // IORDI 1,763100 (the status register of adapter 3, ITS) in place of the
    // JRST . stops a run with CAUSE IO_READ and IO_WAIT; IO_REQUEST has the
    // address 3,,763100 and no WRITE. CTRL.RUN and CTRL.STEP are lost while
    // the core waits. The answer of IO_REPLY goes to AC 1 (the RAM file of
    // the current block, 0), and the run goes on to the JRST . after it:
    // CAUSE LIMIT. An IOWRI 1,763100 in place of that JRST ., with a JRST .
    // after it, stops with CAUSE IO_WRITE, IO_REQUEST has WRITE, and
    // IO_DATA has AC 1. A write of IO_REPLY_HI while no
    // cycle waits is lost and sets BAD_WRITE. In steps, the microcycle of
    // the read stops with CAUSE IO_READ, and its answer ends the step with
    // CAUSE STEP. Each I/O cycle of the ITS microcode then waits in IOWAIT
    // for I/O LATCH: the answers set it.
    void io_stops(const CaseFile& cf, uint64_t pc) {
        uint32_t v;
        const uint64_t word = 0123456701234ull;
        auto reply = [&](uint64_t w, bool latch) {
            m.write(R(IO_REPLY_LO), {uint32_t(w), uint32_t(w >> 32 & 0xF) | (latch ? 1u << 4 : 0u)});
        };
        // The instruction at code + n, in place of the JRST . there, and a
        // JRST . after it.
        auto at_code = [&](uint32_t n, uint64_t inst) {
            const uint32_t a = uint32_t(cf.code) + n;
            wr_word(KS10_GUEST_OFFSET, a + 1, (0254ull << 27) | (a + 1));
            wr_word(KS10_GUEST_OFFSET, a, inst);
        };
        m.write(KS10_ALU_REGS_OFFSET + 8 * uint32_t(cf.pc), {uint32_t(pc), uint32_t(pc >> 32)});
        at_code(0, (0710ull << 27) | (1ull << 23) | 0763100);
        m.wr(R(RUN_LIMIT), 20000);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_IO_READ, "IORDI: CAUSE IO_READ");
        expect(FIELD(STATUS, IO_WAIT) == 1, "IORDI: IO_WAIT");
        expect(!FIELD(STATUS, DEV_WAIT), "IORDI: no device wait");
        expect(m.d->irq, "IORDI: the interrupt of the stop");
        v = m.rd(R(IO_REQUEST));
        expect(FIELD(IO_REQUEST, ADDRESS) == 03763100, "IORDI: the address 3,,763100");
        expect(!FIELD(IO_REQUEST, WRITE) && !FIELD(IO_REQUEST, WRU) && !FIELD(IO_REQUEST, VECTOR),
               "IORDI: a read");
        const uint64_t c0 = rd64(R(MICROCYCLES_LO));
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        m.wr(R(CTRL), KS10_CTRL_STEP_MASK);
        v = status();
        expect(!(v & KS10_STATUS_RUNNING_MASK) && FIELD(STATUS, BAD_WRITE) && FIELD(STATUS, IO_WAIT) &&
                   rd64(R(MICROCYCLES_LO)) == c0,
               "IORDI: RUN and STEP are lost while the core waits");
        reply(word, true);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT && !FIELD(STATUS, IO_WAIT),
               "IORDI: the answer, then CAUSE LIMIT");
        expect(rd_word(KS10_RAM_FILE_OFFSET, 1) == word, "IORDI: AC 1 has the answer");
        reply(0, false);
        v = status();
        expect(FIELD(STATUS, BAD_WRITE) == 1 && !(v & KS10_STATUS_RUNNING_MASK),
               "IO_REPLY_HI without a wait is lost and sets BAD_WRITE");
        // IOWRI 1,763100.
        at_code(1, (0714ull << 27) | (1ull << 23) | 0763100);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_IO_WRITE && FIELD(STATUS, IO_WAIT),
               "IOWRI: CAUSE IO_WRITE");
        v = m.rd(R(IO_REQUEST));
        expect(FIELD(IO_REQUEST, ADDRESS) == 03763100 && FIELD(IO_REQUEST, WRITE), "IOWRI: the request");
        expect(rd_word(R(IO_DATA_LO), 0) == word, "IOWRI: IO_DATA is AC 1");
        reply(0, true);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT, "IOWRI: the answer, then CAUSE LIMIT");
        // IORDI in steps.
        at_code(2, (0710ull << 27) | (2ull << 23) | 0763100);
        int k = 0;
        for (; k < 2000; k++) {
            m.wr(R(CTRL), KS10_CTRL_STEP_MASK);
            v = wait_stop();
            if (FIELD(STATUS, CAUSE) != KS10_STATUS_CAUSE_STEP) break;
        }
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_IO_READ, "IORDI in steps: CAUSE IO_READ");
        v = m.rd(R(S_BUS));
        expect(FIELD(S_BUS, BUS) == 4, "IORDI in steps: the read is pending, I/O LATCH 0");
        reply(word ^ 0777, true);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_STEP && !FIELD(STATUS, IO_WAIT),
               "IORDI in steps: the answer ends the step");
        v = m.rd(R(S_BUS));
        expect(FIELD(S_BUS, BUS) == 5, "IORDI in steps: the answer sets I/O LATCH");
        m.wr(R(RUN_LIMIT), 20000);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT, "IORDI in steps: then CAUSE LIMIT");
        expect(rd_word(KS10_RAM_FILE_OFFSET, 2) == (word ^ 0777), "IORDI in steps: AC 2 has the answer");
    }

    // CTRL.MASTER_RESET in an I/O stop (decision 37 of docs/pl-core.md;
    // spec/regmap.toml, CTRL.MASTER_RESET and STATUS.CAUSE). In the
    // wait of an IORDI 1,763100 the reset is accepted: it ends the wait
    // (IO_WAIT 0) and clears the bus state (S_BUS 0), CAUSE stays IO_READ,
    // and a later IO_REPLY_HI is lost. A run then goes to the halt loop.
    // In the wait of an IOWRI 1,763100 the microcycle is in progress: the
    // reset is lost and sets BAD_WRITE, and the answer continues the run.
    // The IORDI takes the place of the JRST . at code + 3 that the run of
    // `io_stops` ends in; the IOWRI runs from the halt loop at the code.
    void reset_in_wait(const CaseFile& cf, uint64_t pc) {
        uint32_t v;
        const uint32_t a = uint32_t(cf.code);
        // The instruction at code + n and a JRST . after it, then a run.
        auto run_at_code = [&](uint32_t n, uint64_t inst) {
            wr_word(KS10_GUEST_OFFSET, a + n + 1, (0254ull << 27) | (a + n + 1));
            wr_word(KS10_GUEST_OFFSET, a + n, inst);
            m.wr(R(RUN_LIMIT), 20000);
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            return wait_stop();
        };
        v = run_at_code(3, (0710ull << 27) | (1ull << 23) | 0763100);
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_IO_READ && FIELD(STATUS, IO_WAIT) &&
                   !FIELD(STATUS, BAD_WRITE),
               "the master reset in a read: the stop");
        v = m.rd(R(S_BUS));
        expect(FIELD(S_BUS, BUS) & 4, "the master reset in a read: the read is pending");
        m.wr(R(CTRL), KS10_CTRL_MASTER_RESET_MASK);
        v = status();
        expect(!FIELD(STATUS, IO_WAIT) && !FIELD(STATUS, BAD_WRITE) && !(v & KS10_STATUS_RUNNING_MASK) &&
                   FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_IO_READ,
               "the master reset in a read: accepted, the wait ends, CAUSE stays");
        v = m.rd(R(S_BUS));
        expect(FIELD(S_BUS, BUS) == 0, "the master reset in a read: the bus state 0");
        v = m.rd(R(S_UPC));
        expect(FIELD(S_UPC, UPC) == 0, "the master reset in a read: upc 0");
        m.write(R(IO_REPLY_LO), {0u, 0u});
        v = status();
        expect(FIELD(STATUS, BAD_WRITE) && !(v & KS10_STATUS_RUNNING_MASK),
               "the master reset in a read: IO_REPLY_HI after it is lost");
        wr_word(KS10_GUEST_OFFSET, 0, WORD_MASK);
        m.wr(R(RUN_LIMIT), 100000);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_HALT && !FIELD(STATUS, BAD_WRITE),
               "the master reset in a read: then a run to the halt loop");
        m.write(KS10_ALU_REGS_OFFSET + 8 * uint32_t(cf.pc), {uint32_t(pc), uint32_t(pc >> 32)});
        m.wr(R(CSL), 3);
        v = run_at_code(0, (0714ull << 27) | (1ull << 23) | 0763100);
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_IO_WRITE && FIELD(STATUS, IO_WAIT),
               "the master reset in a write: the stop");
        const uint32_t upc = m.rd(R(S_UPC));
        m.wr(R(CTRL), KS10_CTRL_MASTER_RESET_MASK);
        v = status();
        expect(FIELD(STATUS, BAD_WRITE) && FIELD(STATUS, IO_WAIT) &&
                   FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_IO_WRITE && m.rd(R(S_UPC)) == upc,
               "the master reset in a write: lost");
        m.write(R(IO_REPLY_LO), {0u, 1u << 4});
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT, "the master reset in a write: then CAUSE LIMIT");
    }

    // CTRL.HALT_NOW and CTRL.STOP while an I/O cycle waits (spec/regmap.toml,
    // CTRL.STOP and CTRL.HALT_NOW): the request waits, and the answer
    // continues the run with it. HALT_NOW stops the run at once after the
    // answer to a read, and at the end of the microcycle of a write. STOP
    // stops it at the end of the instruction. Neither changes the wait or
    // sets BAD_WRITE. A master reset in the wait ends the wait and the
    // requests; a run then goes to the halt loop. Each case is an IORDI or
    // IOWRI 1,763100 in place of the JRST . that the last run ends in
    // (code + 1 after `reset_in_wait`), with a JRST . after it.
    void ctrl_in_wait(const CaseFile& cf) {
        uint32_t v;
        uint32_t a = uint32_t(cf.code) + 1;
        const uint64_t word = 0765432107654ull;
        const uint64_t iordi = (0710ull << 27) | (1ull << 23) | 0763100;
        const uint64_t iowri = (0714ull << 27) | (1ull << 23) | 0763100;
        // The instruction at a, a JRST . after it, and a run to its I/O stop.
        auto start = [&](uint64_t inst, uint32_t cause, const char* what) {
            wr_word(KS10_GUEST_OFFSET, a + 1, (0254ull << 27) | (a + 1));
            wr_word(KS10_GUEST_OFFSET, a, inst);
            a++;
            m.wr(R(RUN_LIMIT), 20000);
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            v = wait_stop();
            if (FIELD(STATUS, CAUSE) != cause) std::printf("%s: CAUSE %u\n", what, unsigned(FIELD(STATUS, CAUSE)));
            expect(FIELD(STATUS, CAUSE) == cause && FIELD(STATUS, IO_WAIT) && !FIELD(STATUS, BAD_WRITE), what);
        };
        // The write of CTRL in the wait: no change of the wait.
        auto in_wait = [&](uint32_t bits, uint32_t cause, const char* what) {
            m.wr(R(CTRL), bits);
            v = status();
            expect(!(v & KS10_STATUS_RUNNING_MASK) && FIELD(STATUS, IO_WAIT) && !FIELD(STATUS, BAD_WRITE) &&
                       FIELD(STATUS, CAUSE) == cause,
                   what);
        };
        auto reply = [&](uint64_t w, bool latch) {
            m.write(R(IO_REPLY_LO), {uint32_t(w), uint32_t(w >> 32 & 0xF) | (latch ? 1u << 4 : 0u)});
            return wait_stop();
        };
        // HALT_NOW in a read wait: CAUSE OPERATOR after the answer, with no
        // further microcycle. A run then completes the read.
        start(iordi, KS10_STATUS_CAUSE_IO_READ, "HALT_NOW in a read wait: the stop");
        uint64_t c0 = rd64(R(MICROCYCLES_LO)), i0 = rd64(R(INSTRUCTIONS_LO));
        in_wait(KS10_CTRL_HALT_NOW_MASK, KS10_STATUS_CAUSE_IO_READ, "HALT_NOW in a read wait: the wait stays");
        v = reply(word, true);
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR && !FIELD(STATUS, IO_WAIT) &&
                   rd64(R(MICROCYCLES_LO)) == c0,
               "HALT_NOW in a read wait: CAUSE OPERATOR at once after the answer");
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT && rd_word(KS10_RAM_FILE_OFFSET, 1) == word &&
                   rd64(R(INSTRUCTIONS_LO)) > i0,
               "HALT_NOW in a read wait: then the run completes the read");
        // STOP in a read wait: CAUSE OPERATOR at the end of the IORDI.
        start(iordi, KS10_STATUS_CAUSE_IO_READ, "STOP in a read wait: the stop");
        i0 = rd64(R(INSTRUCTIONS_LO));
        in_wait(KS10_CTRL_STOP_MASK, KS10_STATUS_CAUSE_IO_READ, "STOP in a read wait: the wait stays");
        v = reply(word ^ 0777, true);
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR && rd64(R(INSTRUCTIONS_LO)) == i0 + 1 &&
                   rd_word(KS10_RAM_FILE_OFFSET, 1) == (word ^ 0777),
               "STOP in a read wait: CAUSE OPERATOR at the end of the instruction");
        // HALT_NOW in a write wait: CAUSE OPERATOR at the end of the
        // microcycle of the write.
        start(iowri, KS10_STATUS_CAUSE_IO_WRITE, "HALT_NOW in a write wait: the stop");
        c0 = rd64(R(MICROCYCLES_LO));
        in_wait(KS10_CTRL_HALT_NOW_MASK, KS10_STATUS_CAUSE_IO_WRITE, "HALT_NOW in a write wait: the wait stays");
        v = reply(0, true);
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR && !FIELD(STATUS, IO_WAIT) &&
                   rd64(R(MICROCYCLES_LO)) == c0 + 1,
               "HALT_NOW in a write wait: CAUSE OPERATOR at the end of the microcycle");
        // STOP in a write wait: CAUSE OPERATOR at the end of the IOWRI.
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT, "HALT_NOW in a write wait: then CAUSE LIMIT");
        start(iowri, KS10_STATUS_CAUSE_IO_WRITE, "STOP in a write wait: the stop");
        i0 = rd64(R(INSTRUCTIONS_LO));
        in_wait(KS10_CTRL_STOP_MASK, KS10_STATUS_CAUSE_IO_WRITE, "STOP in a write wait: the wait stays");
        v = reply(0, true);
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR && rd64(R(INSTRUCTIONS_LO)) == i0 + 1,
               "STOP in a write wait: CAUSE OPERATOR at the end of the instruction");
        // HALT_NOW and STOP, then the master reset, in a read wait: the wait
        // ends, and a run goes to the halt loop with CAUSE HALT.
        start(iordi, KS10_STATUS_CAUSE_IO_READ, "the master reset after HALT_NOW: the stop");
        in_wait(KS10_CTRL_HALT_NOW_MASK | KS10_CTRL_STOP_MASK, KS10_STATUS_CAUSE_IO_READ,
                "the master reset after HALT_NOW: the wait stays");
        m.wr(R(CTRL), KS10_CTRL_MASTER_RESET_MASK);
        v = status();
        expect(!FIELD(STATUS, IO_WAIT) && !FIELD(STATUS, BAD_WRITE), "the master reset after HALT_NOW: the wait ends");
        wr_word(KS10_GUEST_OFFSET, 0, WORD_MASK);
        m.wr(R(RUN_LIMIT), 100000);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_HALT,
               "the master reset after HALT_NOW: then a run to the halt loop");
    }

    // A vector cycle (step R2d): microwords through the port of CRAM, from
    // the word of the next microcycle on, as in tb_ks10 --directed
    // (`io_cases`): SPEC/MEM CLR and MEM WAIT, LOAD PI with DP 0 (PI
    // CURRENT 1), the left half of 2901 register 15 with VMA PHYSICAL, READ
    // and VECTOR and adapter 3, its right half 0, and a MEM word with DP
    // FUNC and VMA EXTENDED that starts the cycle. The run stops with CAUSE
    // VECTOR; IO_REQUEST has VECTOR, the level 1 and the address 3,,0. An
    // answer without the latch continues the run to CAUSE LIMIT.
    void vector_cycle() {
        vector_words();
        m.wr(R(RUN_LIMIT), 100);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        uint32_t v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_VECTOR && FIELD(STATUS, IO_WAIT),
               "a vector cycle: CAUSE VECTOR");
        v = m.rd(R(IO_REQUEST));
        expect(FIELD(IO_REQUEST, VECTOR) && !FIELD(IO_REQUEST, WRU) && !FIELD(IO_REQUEST, WRITE) &&
                   FIELD(IO_REQUEST, LEVEL) == 1 && FIELD(IO_REQUEST, ADDRESS) == 03000000,
               "a vector cycle: the request");
        m.write(R(IO_REPLY_LO), {0u, 0u});
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT, "a vector cycle: then CAUSE LIMIT");
    }

    // The microwords of the vector cycle, from the word of the next
    // microcycle on. The sixth microcycle starts the cycle; the seventh
    // word jumps to itself.
    void vector_words() {
        using u128 = unsigned __int128;
        auto set = [](u128 w, int first, int last, uint64_t val) {
            int n = last - first + 1;
            u128 mask = ((u128(1) << n) - 1) << (107 - last);
            return (w & ~mask) | ((u128(val) << (107 - last)) & mask);
        };
#define F(name) KS10_U_##name##_FIRST, KS10_U_##name##_LAST
        auto word = [&](uint32_t j) {
            u128 w = 0;
            w = set(w, F(J), j);
            w = set(w, F(DISP), 070);
            w = set(w, F(SKIP), 070);
            return set(w, F(DEST), 3);
        };
        auto half = [&](bool left, uint64_t n, uint32_t j) {
            u128 w = word(j);
            w = set(w, F(AD), 037);
            w = set(w, F(RSRC), 7);
            w = set(w, F(DEST), 1);
            w = set(w, F(B), 015);
            w = set(w, F(CLKL), left);
            w = set(w, F(CLKR), !left);
            w = set(w, F(DBUS), 3);
            w = set(w, F(DBM), 7);
            return set(w, F(NUM), n);
        };
        u128 pi0 = word(03766);
        pi0 = set(pi0, F(AD), 061);
        pi0 = set(pi0, F(RSRC), 1);
        pi0 = set(pi0, F(A), 3);
        pi0 = set(pi0, F(B), 3);
        pi0 = set(pi0, F(SPEC), 043);
        u128 start = word(03771);
        start = set(start, F(AD), 034);
        start = set(start, F(RSRC), 4);
        start = set(start, F(A), 015);
        start = set(start, F(MEM), 1);
        start = set(start, F(DP_FUNC), 1);
        start = set(start, F(LDVMA), 1);
        start = set(start, F(WAIT), 1);
        start = set(start, F(EXT_ADR), 1);
        uint32_t v = m.rd(R(S_UPC));
        const uint32_t a = FIELD(S_UPC, UPC) & 03777;
        const std::pair<uint32_t, u128> words[] = {
            {a, set(word(03764), F(SPEC), 027)},
            {03764, set(set(word(03765), F(MEM), 1), F(WAIT), 1)},
            {03765, pi0},
            {03766, half(true, 041043, 03767)},
            {03767, half(false, 0, 03770)},
            {03770, start},
            {03771, word(03771)}};
#undef F
        for (auto& [k, w] : words)
            m.write(KS10_CRAM_OFFSET + 16 * k, {uint32_t(w), uint32_t(w >> 32), uint32_t(w >> 64),
                                                 uint32_t(w >> 96) & 0xFFFu});
    }

    // CTRL.HALT_NOW at each clock of a run with an I/O stop (spec/regmap.toml,
    // CTRL.HALT_NOW): from power on, the microwords of `vector_words`, a run,
    // and HALT_NOW k clocks after the write of RUN, for each k from 0 to 4
    // clocks after the stop. The master has no random delays, so each k
    // puts the write beat into one clock of the run: in a microcycle, in the
    // clock after one, in the clock of the stop for the vector cycle, or in
    // the wait. If the run stops first with CAUSE VECTOR, the answer must
    // end it with CAUSE OPERATOR and no further microcycle; else it stops
    // with CAUSE OPERATOR before the vector cycle.
    void halt_now_at_io_stop(uint64_t seed) {
        uint32_t clocks = 0;
        {
            Master t(seed, false);
            Selftest s{t};
            s.vector_words();
            t.wr(R(IRQ_EN), 1);
            t.wr(R(RUN_LIMIT), 100);
            t.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            for (; !t.d->irq; clocks++) {
                if (clocks > 1000) FATAL("selftest: the run to the vector cycle does not stop");
                t.clock();
            }
            uint32_t v = s.status();
            s.expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_VECTOR, "HALT_NOW at each clock: the stop");
            checks += s.checks;
        }
        uint32_t before = 0, held = 0;
        for (uint32_t k = 0; k <= clocks + 4; k++) {
            Master t(seed, false);
            Selftest s{t};
            s.vector_words();
            t.wr(R(RUN_LIMIT), 100);
            t.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            for (uint32_t j = 0; j < k; j++) t.clock();
            t.wr(R(CTRL), KS10_CTRL_HALT_NOW_MASK);
            uint32_t v = s.wait_stop();
            if (FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR && !FIELD(STATUS, IO_WAIT)) {
                before++;
            } else {
                s.expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_VECTOR && FIELD(STATUS, IO_WAIT) &&
                             !FIELD(STATUS, BAD_WRITE),
                         "HALT_NOW at each clock: the stop for the vector cycle");
                const uint64_t c0 = s.rd64(R(MICROCYCLES_LO));
                t.write(R(IO_REPLY_LO), {0u, 0u});
                v = s.wait_stop();
                if (FIELD(STATUS, CAUSE) != KS10_STATUS_CAUSE_OPERATOR || FIELD(STATUS, IO_WAIT) ||
                    s.rd64(R(MICROCYCLES_LO)) != c0)
                    FATAL("selftest: HALT_NOW %u clocks after RUN (the stop after %u clocks): CAUSE %u "
                          "after the answer, not OPERATOR at once",
                          k, clocks, unsigned(FIELD(STATUS, CAUSE)));
                held++;
            }
            checks += s.checks + 1;
        }
        std::printf("tb_ks10_sys selftest fill %" PRIo64 " CYCLE_CLOCKS %d: HALT_NOW at %u clocks of a "
                    "run: %u stop the run before the vector cycle, %u after its answer\n",
                    FILL, KS10_CYCLE_CLOCKS, before + held, before, held);
    }

    // ---- The device side (step R2e; decisions 41 to 49 of docs/pl-core.md) ----------------

    uint64_t stop_time() { return rd64(R(STOP_TIME_LO)); }
    uint64_t microcycles() { return rd64(R(MICROCYCLES_LO)); }
    uint64_t instructions() { return rd64(R(INSTRUCTIONS_LO)); }
    void set_deadline(uint64_t d) { m.write(R(DEADLINE_LO), {uint32_t(d), uint32_t(d >> 32)}); }
    void dev_reply(bool int10) { m.wr(R(DEV_REPLY), int10 ? KS10_DEV_REPLY_INT10_MASK : 0u); }
    // The newest entry of TRACE (word 3: SIGNATURE after its microcycle).
    std::vector<uint32_t> newest() { return m.read(KS10_TRACE_OFFSET + 4 * (4096 - 4), 4); }

    // The registers of the device side (spec/regmap.toml, version 6):
    // DEADLINE all ones, BUS_REQ, CTY_WATCH and STOP_TIME 0 at power on;
    // DEADLINE, BUS_REQ and CTY_WATCH again after a PL reset. A write of
    // DEADLINE_LO alone goes to the staging register. They are not state
    // of the core: FRESH stays 1.
    void dev_regs() {
        expect(rd64(R(DEADLINE_LO)) == ~0ull && m.rd(R(BUS_REQ)) == 0 && m.rd(R(CTY_WATCH)) == 0 &&
                   stop_time() == 0,
               "DEADLINE all ones, BUS_REQ, CTY_WATCH and STOP_TIME 0 at power on");
        m.wr(R(BUS_REQ), 0xFFFFFFFFu);
        m.wr(R(CTY_WATCH), 0xFFFFFFFFu);
        expect(m.rd(R(BUS_REQ)) == KS10_BUS_REQ_MASK, "BUS_REQ keeps LINES");
        expect(m.rd(R(CTY_WATCH)) == KS10_CTY_WATCH_MASK, "CTY_WATCH keeps ADDRESS and ENABLE");
        m.wr(R(DEADLINE_LO), 0x12345678u);
        expect(rd64(R(DEADLINE_LO)) == ~0ull, "a write of DEADLINE_LO alone goes to the staging register");
        m.wr(R(DEADLINE_HI), 0x9ABCDEF0u);
        expect(rd64(R(DEADLINE_LO)) == 0x9ABCDEF012345678ull, "DEADLINE_HI stores both halves");
        expect(status() == KS10_STATUS_RESET, "the device registers: FRESH stays 1, no BAD_WRITE");
        reset_clocks(3);
        expect(rd64(R(DEADLINE_LO)) == ~0ull && m.rd(R(BUS_REQ)) == 0 && m.rd(R(CTY_WATCH)) == 0,
               "DEADLINE all ones, BUS_REQ and CTY_WATCH 0 after a PL reset");
    }

    // The ports of the state in a wait (decision 48): each write is lost,
    // and the value stays. The words are the complements of the values.
    void state_ports_lost(const std::string& wait) {
        struct Port {
            const char* name;
            uint32_t off;
            unsigned words;
        };
        const Port ports[] = {
            {"CSL", R(CSL), 1},
            {"FLAGS", R(FLAGS), 1},
            {"RUN_LIMIT", R(RUN_LIMIT), 1},
            {"MEM_WAIT", R(MEM_WAIT), 1},
            {"ALU_REGS", KS10_ALU_REGS_OFFSET + 8 * 3, 2},
            {"RAM_FILE", KS10_RAM_FILE_OFFSET + 8 * 01000, 2},
            {"CRAM", KS10_CRAM_OFFSET + 16 * 03777, 4},
            {"PAGE_TABLE", KS10_PAGE_TABLE_OFFSET + 4 * 0777, 1},
        };
        for (const Port& p : ports) {
            auto before = m.read(p.off, p.words);
            std::vector<uint32_t> w(before);
            for (uint32_t& x : w) x = ~x;
            m.write(p.off, w);
            uint32_t v = status();
            const std::string what = std::string(p.name) + " in " + wait + " is lost";
            expect(FIELD(STATUS, BAD_WRITE) && m.read(p.off, p.words) == before, what.c_str());
        }
    }

    // The writes of the PS in a read wait and in a write wait (decision 48;
    // spec/regmap.toml, note "Writes in a wait"), from the halt loop: an
    // IORDI or IOWRI 1,763100 at code + 40 and on, each with a JRST . after
    // it. In a read wait, GUEST, BUS_REQ, DEADLINE, CTY_WATCH and IRQ_EN
    // are accepted; CTRL.TICK, DEV_REPLY and the ports of the state are
    // lost with BAD_WRITE. In a write wait, GUEST, DEV_REPLY, CTRL.TICK,
    // CTRL.RUN, CTRL.STEP and the ports of the state are lost, and BUS_REQ,
    // DEADLINE and CTY_WATCH are accepted. The microcycle of the write is
    // in progress, so the ports of the state are compared after the answer;
    // ALU_REGS is not among them, because the microcode of the IOWRI
    // writes the 2901 registers. The registers of the time base are lost in
    // both waits, and the staging registers keep their values (step R2f).
    // STOP_TIME is the device time of the word: 40 ns for each microcycle
    // before it, the increments of TICK_MODE DEVICE after the configuration
    // (decision 62). Returns the address of the JRST . that the last run
    // ends in.
    uint32_t io_wait_writes(const CaseFile& cf) {
        uint32_t v;
        uint32_t a = uint32_t(cf.code) + 040;
        const uint32_t g = uint32_t(cf.code) + 0100;  // a guest word for the checks
        const uint64_t iordi = (0710ull << 27) | (1ull << 23) | 0763100;
        const uint64_t iowri = (0714ull << 27) | (1ull << 23) | 0763100;
        bool first = true;
        auto start = [&](uint64_t inst, uint32_t cause, const char* what) {
            wr_word(KS10_GUEST_OFFSET, a + 1, (0254ull << 27) | (a + 1));
            wr_word(KS10_GUEST_OFFSET, a, inst);
            if (first) {
                const uint64_t pc = uint64_t(a) << 2;
                m.write(KS10_ALU_REGS_OFFSET + 8 * uint32_t(cf.pc), {uint32_t(pc), uint32_t(pc >> 32)});
                m.wr(R(CSL), 3);
                first = false;
            }
            a++;
            m.wr(R(RUN_LIMIT), 20000);
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == cause && FIELD(STATUS, IO_WAIT) && !FIELD(STATUS, BAD_WRITE) &&
                       !FIELD(STATUS, DEV_WAIT),
                   what);
        };
        auto reply = [&](const char* what) {
            m.write(R(IO_REPLY_LO), {0u, 1u << 4});
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT && !FIELD(STATUS, IO_WAIT), what);
        };
        auto dev_regs_accepted = [&](const char* what) {
            m.wr(R(BUS_REQ), 0x2A);
            m.wr(R(CTY_WATCH), KS10_CTY_WATCH_ENABLE_MASK | g);
            set_deadline(0x0123456789ABCDEFull);
            expect(m.rd(R(BUS_REQ)) == 0x2A && m.rd(R(CTY_WATCH)) == (KS10_CTY_WATCH_ENABLE_MASK | g) &&
                       rd64(R(DEADLINE_LO)) == 0x0123456789ABCDEFull,
                   what);
            m.wr(R(BUS_REQ), 0);
            m.wr(R(CTY_WATCH), 0);
            set_deadline(~0ull);
        };
        time_stage();
        // A read wait: STOP_TIME; CTRL.TICK is lost.
        start(iordi, KS10_STATUS_CAUSE_IO_READ, "CTRL.TICK in a read wait: the stop");
        expect(stop_time() == 40 * (microcycles() - 1), "a read stop: STOP_TIME is the time of the word");
        m.wr(R(CTRL), KS10_CTRL_TICK_MASK);
        v = status();
        expect(FIELD(STATUS, BAD_WRITE) && FIELD(STATUS, IO_WAIT), "CTRL.TICK in a read wait is lost");
        reply("CTRL.TICK in a read wait: the answer, then CAUSE LIMIT");
        // DEV_REPLY in a read wait is lost.
        start(iordi, KS10_STATUS_CAUSE_IO_READ, "DEV_REPLY in a read wait: the stop");
        dev_reply(true);
        v = status();
        expect(FIELD(STATUS, BAD_WRITE) && FIELD(STATUS, IO_WAIT) && !FIELD(STATUS, DEV_WAIT) &&
                   !(v & KS10_STATUS_RUNNING_MASK),
               "DEV_REPLY in a read wait is lost");
        reply("DEV_REPLY in a read wait: the answer, then CAUSE LIMIT");
        // The accepted writes, then the ports of the state.
        start(iordi, KS10_STATUS_CAUSE_IO_READ, "the writes in a read wait: the stop");
        wr_word(KS10_GUEST_OFFSET, g, 0123456012345ull);
        expect(rd_word(KS10_GUEST_OFFSET, g) == 0123456012345ull, "GUEST in a read wait is accepted");
        dev_regs_accepted("BUS_REQ, CTY_WATCH and DEADLINE in a read wait are accepted");
        m.wr(R(IRQ_EN), 0);
        expect(m.rd(R(IRQ_EN)) == 0 && !m.d->irq, "IRQ_EN in a read wait is accepted");
        m.wr(R(IRQ_EN), 1);
        v = status();
        expect(!FIELD(STATUS, BAD_WRITE) && FIELD(STATUS, IO_WAIT) && m.d->irq,
               "the accepted writes in a read wait: no BAD_WRITE");
        state_ports_lost("a read wait");
        time_regs_lost("a read wait");
        reply("the ports in a read wait: the answer, then CAUSE LIMIT");
        staging_kept("a read wait");
        // A write wait: STOP_TIME before the edge; DEV_REPLY and GUEST are
        // lost; BUS_REQ, DEADLINE and CTY_WATCH are accepted.
        start(iowri, KS10_STATUS_CAUSE_IO_WRITE, "the writes in a write wait: the stop");
        expect(stop_time() == 40 * microcycles(), "a write stop: STOP_TIME is the time of the word");
        dev_reply(false);
        v = status();
        expect(FIELD(STATUS, BAD_WRITE) && FIELD(STATUS, IO_WAIT), "DEV_REPLY in a write wait is lost");
        dev_regs_accepted("BUS_REQ, CTY_WATCH and DEADLINE in a write wait are accepted");
        wr_word(KS10_GUEST_OFFSET, g, 0765432076543ull);
        expect(rd_word(KS10_GUEST_OFFSET, g) == 0123456012345ull, "GUEST in a write wait is lost");
        reply("the writes in a write wait: the answer, then CAUSE LIMIT");
        // CTRL.TICK in a write wait is lost.
        start(iowri, KS10_STATUS_CAUSE_IO_WRITE, "CTRL.TICK in a write wait: the stop");
        m.wr(R(CTRL), KS10_CTRL_TICK_MASK);
        v = status();
        expect(FIELD(STATUS, BAD_WRITE) && FIELD(STATUS, IO_WAIT), "CTRL.TICK in a write wait is lost");
        reply("CTRL.TICK in a write wait: the answer, then CAUSE LIMIT");
        // CTRL.RUN, CTRL.STEP and the ports of the state in a write wait.
        struct Port {
            const char* name;
            uint32_t off;
            unsigned words;
        };
        const Port ports[] = {
            {"CSL", R(CSL), 1},
            {"FLAGS", R(FLAGS), 1},
            {"RUN_LIMIT", R(RUN_LIMIT), 1},
            {"MEM_WAIT", R(MEM_WAIT), 1},
            {"RAM_FILE", KS10_RAM_FILE_OFFSET + 8 * 01000, 2},
            {"CRAM", KS10_CRAM_OFFSET + 16 * 03777, 4},
            {"PAGE_TABLE", KS10_PAGE_TABLE_OFFSET + 4 * 0777, 1},
        };
        std::vector<std::vector<uint32_t>> before;
        m.wr(R(RUN_LIMIT), 20000);
        for (const Port& p : ports) before.push_back(m.read(p.off, p.words));
        start(iowri, KS10_STATUS_CAUSE_IO_WRITE, "the ports in a write wait: the stop");
        const uint64_t c0 = microcycles();
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        m.wr(R(CTRL), KS10_CTRL_STEP_MASK);
        v = status();
        expect(FIELD(STATUS, BAD_WRITE) && FIELD(STATUS, IO_WAIT) && !(v & KS10_STATUS_RUNNING_MASK) &&
                   microcycles() == c0,
               "CTRL.RUN and CTRL.STEP in a write wait are lost");
        for (size_t k = 0; k < std::size(ports); k++) {
            std::vector<uint32_t> w(before[k]);
            for (uint32_t& x : w) x = ~x;
            m.write(ports[k].off, w);
        }
        time_regs_lost("a write wait");
        reply("the ports in a write wait: the answer, then CAUSE LIMIT");
        staging_kept("a write wait");
        for (size_t k = 0; k < std::size(ports); k++) {
            const std::string what = std::string(ports[k].name) + " in a write wait is lost";
            expect(m.read(ports[k].off, ports[k].words) == before[k], what.c_str());
        }
        return a;
    }

    // The device stops in a run of the ITS microcode (decisions 41 to 48;
    // spec/regmap.toml, notes "Device stops" and "Writes in a wait"), from
    // the JRST . at a that the last run ended in. Each new instruction
    // takes the place of that JRST ., with a JRST . after it.
    void device_stops(const CaseFile& cf, uint32_t a) {
        uint32_t v;
        const uint32_t g = uint32_t(cf.code) + 0100;
        auto put = [&](uint64_t inst) {
            wr_word(KS10_GUEST_OFFSET, a + 1, (0254ull << 27) | (a + 1));
            wr_word(KS10_GUEST_OFFSET, a, inst);
            a++;
        };
        // The doorbell: WRAPR 012000 sets APR flag 25 (cases.rs, "WRAPR
        // doorbell"); the master reset of `ctrl_in_wait` cleared it. The run
        // stops in DEV_WAIT with CAUSE DOORBELL inside the instruction. A
        // STOP in the wait waits for DEV_REPLY, and then for the SPEC/NICOND
        // word at the end of the WRAPR.
        put((0700ull << 27) | (4ull << 23) | 012000);
        m.wr(R(RUN_LIMIT), 20000);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_DOORBELL && FIELD(STATUS, DEV_WAIT) &&
                   !(v & KS10_STATUS_RUNNING_MASK) && !FIELD(STATUS, IO_WAIT) && !FIELD(STATUS, BAD_WRITE) &&
                   m.d->irq,
               "WRAPR 012000: CAUSE DOORBELL in DEV_WAIT, with the interrupt");
        expect(stop_time() == 40 * (microcycles() - 1), "the doorbell: STOP_TIME is the time of the word");
        expect(newest()[3] == m.rd(R(SIGNATURE)), "the doorbell: the newest entry of TRACE has SIGNATURE");
        uint64_t i0 = instructions(), c0 = microcycles();
        m.wr(R(CTRL), KS10_CTRL_STOP_MASK);
        v = status();
        expect(FIELD(STATUS, DEV_WAIT) && !FIELD(STATUS, BAD_WRITE) &&
                   FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_DOORBELL,
               "STOP in DEV_WAIT: the wait stays");
        dev_reply(false);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR && !FIELD(STATUS, DEV_WAIT) &&
                   instructions() == i0 + 1 && microcycles() > c0,
               "STOP in DEV_WAIT after a doorbell: CAUSE OPERATOR at the end of the WRAPR");
        // CTY_WATCH: MOVEM 1,g with ENABLE and the address g. The run stops
        // with CAUSE CTY at a SPEC/NICOND word; after DEV_REPLY it goes on in
        // the JRST . with no other device stop.
        m.wr(R(CTY_WATCH), KS10_CTY_WATCH_ENABLE_MASK | g);
        put((0202ull << 27) | (1ull << 23) | g);
        i0 = instructions();
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_CTY && FIELD(STATUS, DEV_WAIT) &&
                   instructions() > i0,
               "MOVEM to the word of CTY_WATCH: CAUSE CTY in DEV_WAIT");
        expect(stop_time() == 40 * (microcycles() - 1), "the watch: STOP_TIME is the time of the word");
        dev_reply(false);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT && !FIELD(STATUS, DEV_WAIT),
               "CTY_WATCH: after DEV_REPLY, CAUSE LIMIT");
        m.wr(R(CTY_WATCH), 0);
        // DEADLINE 0 in steps: each SPEC/NICOND word stops in DEV_WAIT, and
        // INSTRUCTIONS counts the word. In the wait, SIGNATURE and TRACE do
        // not have the microcycle; DEV_REPLY ends the step with CAUSE STEP,
        // and then they have it.
        set_deadline(0);
        bool seen = false;
        for (int k = 0; k < 100 && !seen; k++) {
            const uint32_t s0 = m.rd(R(SIGNATURE));
            i0 = instructions();
            c0 = microcycles();
            m.wr(R(CTRL), KS10_CTRL_STEP_MASK);
            v = wait_stop();
            if (FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_STEP) {
                expect(!FIELD(STATUS, DEV_WAIT) && m.rd(R(SIGNATURE)) != s0, "a step: SIGNATURE has the microcycle");
                continue;
            }
            seen = true;
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_DEADLINE && FIELD(STATUS, DEV_WAIT) &&
                       !(v & KS10_STATUS_RUNNING_MASK),
                   "DEADLINE 0 in steps: CAUSE DEADLINE in DEV_WAIT");
            expect(microcycles() == c0 + 1 && instructions() == i0 + 1 && stop_time() == 40 * c0,
                   "DEADLINE in steps: INSTRUCTIONS counts the word; STOP_TIME is its time");
            expect(m.rd(R(SIGNATURE)) == s0 && newest()[3] == s0,
                   "DEADLINE in steps: in DEV_WAIT, SIGNATURE and TRACE do not have the microcycle");
            dev_reply(false);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_STEP && !FIELD(STATUS, DEV_WAIT) &&
                       microcycles() == c0 + 1,
                   "DEADLINE in steps: DEV_REPLY ends the step with CAUSE STEP");
            const uint32_t s1 = m.rd(R(SIGNATURE));
            expect(s1 != s0 && newest()[3] == s1, "DEADLINE in steps: after DEV_REPLY SIGNATURE has the microcycle");
        }
        expect(seen, "DEADLINE 0 in steps: a stop within 100 microcycles");
        // A run with DEADLINE 0 stops at the next SPEC/NICOND word. The end
        // of each wait: HALT_NOW, which waits, then DEV_REPLY: CAUSE
        // OPERATOR at once, with no other microcycle (the reset sequence of
        // decision 48 up to the master reset).
        auto dev_stop_run = [&](const char* what) {
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_DEADLINE && FIELD(STATUS, DEV_WAIT) &&
                       !(v & KS10_STATUS_RUNNING_MASK) && !FIELD(STATUS, IO_WAIT) && !FIELD(STATUS, BAD_WRITE) &&
                       m.d->irq,
                   what);
            expect(stop_time() == 40 * (microcycles() - 1), "DEADLINE: STOP_TIME is the time of the word");
        };
        auto dev_end = [&](const char* what) {
            const uint64_t c = microcycles();
            m.wr(R(CTRL), KS10_CTRL_HALT_NOW_MASK);
            v = status();
            expect(FIELD(STATUS, DEV_WAIT) && !(v & KS10_STATUS_RUNNING_MASK) &&
                       FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_DEADLINE,
                   "HALT_NOW in DEV_WAIT: the wait stays");
            dev_reply(false);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR && !FIELD(STATUS, DEV_WAIT) &&
                       microcycles() == c,
                   what);
        };
        // The accepted writes in DEV_WAIT.
        dev_stop_run("the writes in DEV_WAIT: the stop");
        wr_word(KS10_GUEST_OFFSET, g, 0111222333444ull);
        expect(rd_word(KS10_GUEST_OFFSET, g) == 0111222333444ull, "GUEST in DEV_WAIT is accepted");
        m.wr(R(BUS_REQ), 0x15);
        m.wr(R(CTY_WATCH), KS10_CTY_WATCH_ENABLE_MASK | g);
        set_deadline(0x00000001FFFFFFFFull);
        expect(m.rd(R(BUS_REQ)) == 0x15 && m.rd(R(CTY_WATCH)) == (KS10_CTY_WATCH_ENABLE_MASK | g) &&
                   rd64(R(DEADLINE_LO)) == 0x00000001FFFFFFFFull,
               "BUS_REQ, CTY_WATCH and DEADLINE in DEV_WAIT are accepted");
        m.wr(R(BUS_REQ), 0);
        m.wr(R(CTY_WATCH), 0);
        set_deadline(0);
        m.wr(R(IRQ_EN), 0);
        expect(m.rd(R(IRQ_EN)) == 0 && !m.d->irq, "IRQ_EN in DEV_WAIT is accepted");
        m.wr(R(IRQ_EN), 1);
        m.wr(R(IO_REPLY_LO), 0);
        v = status();
        expect(!FIELD(STATUS, BAD_WRITE) && FIELD(STATUS, DEV_WAIT) && m.d->irq,
               "the accepted writes in DEV_WAIT: no BAD_WRITE");
        dev_end("HALT_NOW, then DEV_REPLY: CAUSE OPERATOR at once");
        // IO_REPLY_HI in DEV_WAIT is lost; then RUN, STEP, MASTER_RESET and
        // the ports of the state, each by its missing effect.
        dev_stop_run("the lost writes in DEV_WAIT: the stop");
        m.write(R(IO_REPLY_LO), {0u, 0u});
        v = status();
        expect(FIELD(STATUS, BAD_WRITE) && FIELD(STATUS, DEV_WAIT) && !(v & KS10_STATUS_RUNNING_MASK),
               "IO_REPLY_HI in DEV_WAIT is lost");
        c0 = microcycles();
        v = m.rd(R(S_UPC));
        const uint32_t upc0 = v;
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        m.wr(R(CTRL), KS10_CTRL_STEP_MASK);
        v = status();
        expect(!(v & KS10_STATUS_RUNNING_MASK) && FIELD(STATUS, DEV_WAIT) && microcycles() == c0,
               "RUN and STEP in DEV_WAIT are lost");
        m.wr(R(CTRL), KS10_CTRL_MASTER_RESET_MASK);
        v = status();
        expect(FIELD(STATUS, DEV_WAIT) && m.rd(R(S_UPC)) == upc0, "MASTER_RESET in DEV_WAIT is lost");
        state_ports_lost("DEV_WAIT");
        time_regs_lost("DEV_WAIT");
        dev_end("the lost writes in DEV_WAIT: HALT_NOW, then DEV_REPLY");
        staging_kept("DEV_WAIT");
        // CTRL.TICK, CTRL.MASTER_RESET and CTRL.RUN, each in a new wait:
        // BAD_WRITE.
        for (uint32_t bit : {KS10_CTRL_TICK_MASK, KS10_CTRL_MASTER_RESET_MASK, KS10_CTRL_RUN_MASK}) {
            dev_stop_run("one lost CTRL bit in DEV_WAIT: the stop");
            m.wr(R(CTRL), bit);
            v = status();
            expect(FIELD(STATUS, BAD_WRITE) && FIELD(STATUS, DEV_WAIT), "a CTRL bit in DEV_WAIT is lost: BAD_WRITE");
            dev_end("one lost CTRL bit in DEV_WAIT: HALT_NOW, then DEV_REPLY");
        }
        // The reset sequence of decision 48: HALT_NOW, DEV_REPLY, RUNNING 0
        // and DEV_WAIT 0, then CTRL.MASTER_RESET. It clears BUS_REQ, and
        // DEADLINE and CTY_WATCH keep their values. The PS then writes them
        // and the power-up runs to the halt loop.
        dev_stop_run("the reset sequence: the stop");
        m.wr(R(BUS_REQ), 0x41);
        m.wr(R(CTY_WATCH), KS10_CTY_WATCH_ENABLE_MASK | g);
        dev_end("the reset sequence: HALT_NOW, then DEV_REPLY");
        m.wr(R(CTRL), KS10_CTRL_MASTER_RESET_MASK);
        v = status();
        expect(!FIELD(STATUS, BAD_WRITE) && !FIELD(STATUS, DEV_WAIT), "the reset sequence: the master reset");
        v = m.rd(R(S_UPC));
        expect(FIELD(S_UPC, UPC) == 0, "the reset sequence: upc 0");
        expect(m.rd(R(BUS_REQ)) == 0 && rd64(R(DEADLINE_LO)) == 0 &&
                   m.rd(R(CTY_WATCH)) == (KS10_CTY_WATCH_ENABLE_MASK | g),
               "the master reset clears BUS_REQ, and keeps DEADLINE and CTY_WATCH");
        set_deadline(~0ull);
        m.wr(R(CTY_WATCH), 0);
        wr_word(KS10_GUEST_OFFSET, 0, WORD_MASK);
        m.wr(R(RUN_LIMIT), 100000);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_HALT, "the reset sequence: then a run to the halt loop");
    }

    // The writes while the core runs (spec/regmap.toml, note "Writes while
    // the core runs"), in a run without a limit in the halt loop: each
    // write of GUEST, BUS_REQ, CTY_WATCH, DEADLINE and the ports of the
    // state is lost with BAD_WRITE, and the value stays. HALT_NOW stops each
    // run, and the next RUN clears BAD_WRITE. A write of DEADLINE_LO in a
    // run does not reach the staging register: a write of DEADLINE_HI
    // after the run stores the staged half of the last accepted write.
    // A write of BUS_REQ between DEADLINE_LO and DEADLINE_HI does not change
    // the staged half.
    void writes_in_run(const CaseFile& cf) {
        struct Port {
            const char* name;
            uint32_t off;
            unsigned words;
        };
        const Port ports[] = {
            {"GUEST", KS10_GUEST_OFFSET + 8 * (uint32_t(cf.code) + 0100), 2},
            {"BUS_REQ", R(BUS_REQ), 1},
            {"CTY_WATCH", R(CTY_WATCH), 1},
            {"DEADLINE", R(DEADLINE_LO), 2},
            {"CSL", R(CSL), 1},
            {"FLAGS", R(FLAGS), 1},
            {"RUN_LIMIT", R(RUN_LIMIT), 1},
            {"MEM_WAIT", R(MEM_WAIT), 1},
            {"ALU_REGS", KS10_ALU_REGS_OFFSET + 8 * 3, 2},
            {"RAM_FILE", KS10_RAM_FILE_OFFSET + 8 * 01000, 2},
            {"CRAM", KS10_CRAM_OFFSET + 16 * 03777, 4},
            {"PAGE_TABLE", KS10_PAGE_TABLE_OFFSET + 4 * 0777, 1},
            {"TICK_MODE", R(TICK_MODE), 1},
            {"INC_Q", R(INC_Q), 1},
            {"INC_RD", R(INC_RD), 1},
            {"INC_A", R(INC_A), 1},
            {"INC_B", R(INC_B), 1},
            {"INC_M", R(INC_M), 1},
        };
        uint32_t v = status();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_HALT && (v & KS10_STATUS_HALT_LOOP_MASK),
               "the writes in a run: from the halt loop");
        m.wr(R(RUN_LIMIT), 0);
        for (const Port& p : ports) {
            auto before = m.read(p.off, p.words);
            std::vector<uint32_t> w(before);
            for (uint32_t& x : w) x = ~x;
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            v = status();
            expect((v & KS10_STATUS_RUNNING_MASK) && !FIELD(STATUS, BAD_WRITE), "the writes in a run: the run");
            m.write(p.off, w);
            v = status();
            const std::string what = std::string(p.name) + " in a run is lost with BAD_WRITE";
            expect(FIELD(STATUS, BAD_WRITE), what.c_str());
            m.wr(R(CTRL), KS10_CTRL_HALT_NOW_MASK);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR && m.read(p.off, p.words) == before,
                   what.c_str());
        }
        // The staged half of DEADLINE: all ones from the last accepted
        // write (`device_stops`).
        m.wr(R(DEADLINE_HI), 0x00000002u);
        expect(rd64(R(DEADLINE_LO)) == 0x00000002FFFFFFFFull,
               "DEADLINE_LO in a run does not reach the staging register");
        m.wr(R(DEADLINE_LO), 0x13572468u);
        m.wr(R(BUS_REQ), 0x33);
        m.wr(R(DEADLINE_HI), 0x00000003u);
        expect(rd64(R(DEADLINE_LO)) == 0x0000000313572468ull && m.rd(R(BUS_REQ)) == 0x33,
               "a write of BUS_REQ does not change the staged half of DEADLINE");
        m.wr(R(BUS_REQ), 0);
        set_deadline(~0ull);
        // The counter registers of the time base, each in a run: lost with
        // BAD_WRITE. The staging registers keep their values, no store comes,
        // and the counters are those of 40 ns for each microcycle from power
        // on.
        for (uint32_t off : {R(MSEC), R(MSEC_REM), R(TIME_REM), R(TIME_LO), R(TIME_HI)}) {
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            v = status();
            expect((v & KS10_STATUS_RUNNING_MASK) && !FIELD(STATUS, BAD_WRITE), "the writes in a run: the run");
            m.wr(off, 0x5A5A5A5Au);
            v = status();
            expect(FIELD(STATUS, BAD_WRITE), "a counter register in a run is lost with BAD_WRITE");
            m.wr(R(CTRL), KS10_CTRL_HALT_NOW_MASK);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR, "a counter register in a run: HALT_NOW");
            expect_40ns("a counter register in a run is lost: the counters");
        }
        staging_kept("a run");
        expect_40ns("the counters after the writes in a run");
    }

    // A SPEC/NICOND word that jumps to itself, at the address of the next
    // microcycle (SPEC/NICOND = 15 [microcode] ks10.47, SPEC/): each
    // microcycle is the end of an instruction, so with DEADLINE 0 each one
    // stops.
    void nicond_word() {
        using u128 = unsigned __int128;
        auto set = [](u128 w, int first, int last, uint64_t val) {
            int n = last - first + 1;
            u128 mask = ((u128(1) << n) - 1) << (107 - last);
            return (w & ~mask) | ((u128(val) << (107 - last)) & mask);
        };
#define F(name) KS10_U_##name##_FIRST, KS10_U_##name##_LAST
        uint32_t v = m.rd(R(S_UPC));
        const uint32_t a = FIELD(S_UPC, UPC) & 03777;
        u128 w = 0;
        w = set(w, F(J), a);
        w = set(w, F(DISP), 070);
        w = set(w, F(SKIP), 070);
        w = set(w, F(DEST), 3);
        w = set(w, F(SPEC), 015);
#undef F
        m.write(KS10_CRAM_OFFSET + 16 * a, {uint32_t(w), uint32_t(w >> 32), uint32_t(w >> 64),
                                             uint32_t(w >> 96) & 0xFFFu});
    }

    // A power on with a master reset (it clears the APR flags, which the
    // fill a5a5a5a5a5 sets), the word of `nicond_word` and DEADLINE 0.
    static void nicond_setup(Master& t, Selftest& s) {
        t.wr(R(CTRL), KS10_CTRL_MASTER_RESET_MASK);
        s.nicond_word();
        s.set_deadline(0);
        t.wr(R(IRQ_EN), 1);
    }

    // INT10 and the sample of the signature (decisions 45 and 49): two
    // runs of two steps from `nicond_setup`. Each step stops with CAUSE
    // DEADLINE in DEV_WAIT, at the time 0 and 40 ns, and INSTRUCTIONS
    // counts it. In the wait, SIGNATURE does not have the microcycle (it is
    // 0 at the first). DEV_REPLY ends the step with CAUSE STEP, and its
    // write response comes in a clock with RUNNING 1 (the interrupt is 0).
    // The first reply of one run has INT10: APR flag 31 sets, and the
    // signatures of the two runs differ from the first microcycle on.
    // Without the sample after the reply, or with a sample before the
    // preset of INT10, they would be equal after the first microcycle.
    void int10_sample(uint64_t seed) {
        uint32_t sig[2][2];
        for (int r = 0; r < 2; r++) {
            Master t(seed, false);
            Selftest s{t};
            nicond_setup(t, s);
            for (uint32_t k = 0; k < 2; k++) {
                t.wr(R(CTRL), KS10_CTRL_STEP_MASK);
                uint32_t v = s.wait_stop();
                s.expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_DEADLINE && FIELD(STATUS, DEV_WAIT) && t.d->irq,
                         "INT10: a SPEC/NICOND word with DEADLINE 0 stops in DEV_WAIT");
                s.expect(s.microcycles() == k + 1 && s.instructions() == k + 1 && s.stop_time() == 40 * k,
                         "INT10: MICROCYCLES, INSTRUCTIONS and STOP_TIME at the stop");
                s.expect(t.rd(R(SIGNATURE)) == (k ? sig[r][0] : 0), "INT10: in DEV_WAIT SIGNATURE does not have the word");
                bool b = false;
                t.on_b = [&] {
                    b = true;
                    s.expect(!t.d->irq, "the write response of DEV_REPLY comes with RUNNING 1");
                };
                s.dev_reply(r == 0 && k == 0);
                t.on_b = nullptr;
                s.expect(b, "the write response of DEV_REPLY");
                v = s.wait_stop();
                s.expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_STEP && !FIELD(STATUS, DEV_WAIT),
                         "INT10: DEV_REPLY ends the step with CAUSE STEP");
                v = t.rd(R(S_APR));
                s.expect(bool(FIELD(S_APR, APR_FLAGS) & 1) == (r == 0), "INT10 sets APR flag 31");
                sig[r][k] = t.rd(R(SIGNATURE));
                // With the fill 0, each record of the run without INT10 is
                // 0, and its signature stays 0.
                s.expect((sig[r][k] != (k ? sig[r][0] : 0) || r == 1) &&
                             s.newest()[3] == sig[r][k],
                         "INT10: after DEV_REPLY, SIGNATURE and TRACE have the word");
            }
            checks += s.checks;
        }
        expect(sig[0][0] != sig[1][0] && sig[0][1] != sig[1][1],
               "INT10 is in the record of the word of the stop");
        std::printf("tb_ks10_sys selftest fill %" PRIo64 " CYCLE_CLOCKS %d: INT10 at DEV_REPLY: signatures "
                    "%08x and %08x after the first word\n",
                    FILL, KS10_CYCLE_CLOCKS, sig[0][0], sig[1][0]);
    }

    // CTRL.HALT_NOW and CTRL.STOP at each clock of a run with a device stop
    // (decision 48): `nicond_setup`, a run, and the write k clocks after
    // the write of RUN, for each k up to 4 clocks after the stop. HALT_NOW
    // stops the run before its first microcycle (CAUSE OPERATOR), or waits:
    // the run stops with CAUSE DEADLINE in DEV_WAIT, and DEV_REPLY ends it
    // at once with CAUSE OPERATOR after 1 microcycle. STOP always waits,
    // and the word is a SPEC/NICOND word: DEV_REPLY ends the run in the
    // same way.
    void dev_ctrl_each_clock(uint64_t seed) {
        uint32_t clocks = 0;
        {
            Master t(seed, false);
            Selftest s{t};
            nicond_setup(t, s);
            t.wr(R(RUN_LIMIT), 100);
            t.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            for (; !t.d->irq; clocks++) {
                if (clocks > 1000) FATAL("selftest: the run to the device stop does not stop");
                t.clock();
            }
            uint32_t v = s.status();
            s.expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_DEADLINE, "HALT_NOW and STOP at each clock: the stop");
            checks += s.checks;
        }
        uint32_t before = 0, held = 0;
        for (uint32_t bit : {KS10_CTRL_HALT_NOW_MASK, KS10_CTRL_STOP_MASK}) {
            for (uint32_t k = 0; k <= clocks + 4; k++) {
                Master t(seed, false);
                Selftest s{t};
                nicond_setup(t, s);
                t.wr(R(RUN_LIMIT), 100);
                t.wr(R(CTRL), KS10_CTRL_RUN_MASK);
                for (uint32_t j = 0; j < k; j++) t.clock();
                t.wr(R(CTRL), bit);
                uint32_t v = s.wait_stop();
                if (bit == KS10_CTRL_HALT_NOW_MASK && FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR &&
                    !FIELD(STATUS, DEV_WAIT) && s.microcycles() == 0) {
                    before++;
                } else {
                    s.expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_DEADLINE && FIELD(STATUS, DEV_WAIT) &&
                                 !FIELD(STATUS, BAD_WRITE) && s.microcycles() == 1,
                             "HALT_NOW and STOP at each clock: the stop in DEV_WAIT");
                    s.dev_reply(false);
                    v = s.wait_stop();
                    if (FIELD(STATUS, CAUSE) != KS10_STATUS_CAUSE_OPERATOR || FIELD(STATUS, DEV_WAIT) ||
                        s.microcycles() != 1)
                        FATAL("selftest: %s %u clocks after RUN (the stop after %u clocks): CAUSE %u after "
                              "DEV_REPLY, not OPERATOR at once",
                              bit == KS10_CTRL_STOP_MASK ? "STOP" : "HALT_NOW", k, clocks,
                              unsigned(FIELD(STATUS, CAUSE)));
                    held++;
                }
                checks += s.checks + 1;
            }
        }
        std::printf("tb_ks10_sys selftest fill %" PRIo64 " CYCLE_CLOCKS %d: HALT_NOW and STOP at %u clocks of a "
                    "run: %u stop the run before the device stop, %u after DEV_REPLY\n",
                    FILL, KS10_CYCLE_CLOCKS, before + held, before, held);
    }

    // DPEB E167 in the record of a vector cycle (decisions 44 and 49): from
    // power on, the words of `vector_words`, 5 steps, then a run to the
    // stop for the vector cycle in the sixth microcycle. X is the request
    // lines that the APR part of E167 does not have after the 5 steps. Two
    // runs for each end of the wait: BUS_REQ = X before the run, or written
    // in the wait. The device part of E167 loads X at the edge of the sixth
    // microcycle, or at the answer or the master reset; the record of the
    // microcycle has X in each case, so the signatures of the two runs are
    // equal. The master reset in the wait gives the sample of the word;
    // after it, BUS_REQ is 0 and E167 has X. The record of the word is the
    // same at the master reset and after the answer (the answer of a vector
    // cycle changes no field of the record), so SIGNATURE after the reset
    // equals the entry of TRACE for the sixth microcycle after the answer.
    // The write response of IO_REPLY_HI comes in a clock with RUNNING 1.
    void e167_sample(uint64_t seed) {
        uint32_t sig[2][2], word6[2] = {0, 0};
        uint32_t x = 0;
        for (int end = 0; end < 2; end++) {
            for (int when = 0; when < 2; when++) {
                Master t(seed, false);
                Selftest s{t};
                s.vector_words();
                t.wr(R(IRQ_EN), 1);
                uint32_t v = 0;
                for (int k = 0; k < 5; k++) {
                    t.wr(R(CTRL), KS10_CTRL_STEP_MASK);
                    v = s.wait_stop();
                    s.expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_STEP, "E167: the 5 steps");
                }
                v = t.rd(R(S_LATCHES));
                x = ~(v >> 8) & 0x7F;
                s.expect(x != 0, "E167: the APR part does not have all lines");
                if (when == 0) t.wr(R(BUS_REQ), x);
                t.wr(R(RUN_LIMIT), 100);
                t.wr(R(CTRL), KS10_CTRL_RUN_MASK);
                v = s.wait_stop();
                s.expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_VECTOR && FIELD(STATUS, IO_WAIT) &&
                             s.microcycles() == 6,
                         "E167: the stop for the vector cycle in the sixth microcycle");
                const uint32_t s5 = t.rd(R(SIGNATURE));
                if (when == 1) t.wr(R(BUS_REQ), x);
                if (end == 0) {
                    t.wr(R(CTRL), KS10_CTRL_MASTER_RESET_MASK);
                    v = s.status();
                    s.expect(!FIELD(STATUS, IO_WAIT) && !FIELD(STATUS, BAD_WRITE),
                             "E167: the master reset ends the wait");
                    s.expect(t.rd(R(SIGNATURE)) != s5 && s.newest()[3] == t.rd(R(SIGNATURE)),
                             "E167: the master reset in the wait gives the sample of the word");
                    v = t.rd(R(S_LATCHES));
                    s.expect(t.rd(R(BUS_REQ)) == 0 && ((v >> 8) & x) == x,
                             "E167: after the master reset, BUS_REQ is 0 and E167 has X");
                } else {
                    bool b = false;
                    t.on_b = [&] {
                        b = true;
                        s.expect(!t.d->irq, "the write response of IO_REPLY_HI comes with RUNNING 1");
                    };
                    t.write(R(IO_REPLY_LO), {0u, 0u});
                    t.on_b = nullptr;
                    s.expect(b, "the write response of IO_REPLY_HI");
                    v = s.wait_stop();
                    s.expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT, "E167: the answer, then CAUSE LIMIT");
                    // Microcycle k is entry 1024 - n + k - 1 of TRACE (n < 1024).
                    const uint64_t n = s.microcycles();
                    s.expect(n < 1024, "E167: the run fits TRACE");
                    word6[when] = t.rd(KS10_TRACE_OFFSET + 4 * (4 * uint32_t(1024 - n + 5) + 3));
                }
                sig[end][when] = t.rd(R(SIGNATURE));
                checks += s.checks;
            }
            expect(sig[end][0] == sig[end][1], end == 0 ? "E167: the same record at the master reset"
                                                        : "E167: the same record at the answer");
        }
        expect(word6[0] == sig[0][0] && word6[1] == sig[0][1],
               "E167: the same record of the word at the master reset and at the answer");
        std::printf("tb_ks10_sys selftest fill %" PRIo64 " CYCLE_CLOCKS %d: E167 %02x from BUS_REQ in the wait: "
                    "the same signature at the master reset and at the answer\n",
                    FILL, KS10_CYCLE_CLOCKS, x);
    }

    // ---- The time base registers (step R2f; decisions 62 to 66 of docs/pl-core.md) ---------
    // The testbench computes each counter itself, with 128-bit integers and
    // the formula of docs/time.md, "Two counters, one event": an event adds
    // Q + R/D ns to TIME and its remainder, and A + B/M counts of 4.1 MHz to
    // the MSEC counter and its remainder, with M = 10000 D and
    // A M + B = 41 (Q D + R). A carry out of the 12 bits is the 1 ms tick.
    using u128 = unsigned __int128;
    struct Inc {
        uint64_t q, r, d, a, b, m;
        bool operator==(const Inc& o) const {
            return q == o.q && r == o.r && d == o.d && a == o.a && b == o.b && m == o.m;
        }
    };
    static Inc inc_of(uint64_t q, uint64_t r, uint64_t d) {
        const u128 m = u128(10000) * d, c = u128(41) * (u128(q) * d + r);
        return {q, r, d, uint64_t(c / m), uint64_t(c % m), uint64_t(m)};
    }
    struct Tb {
        uint64_t ns, ns_rem, msec, msec_rem;
        bool operator==(const Tb& o) const {
            return ns == o.ns && ns_rem == o.ns_rem && msec == o.msec && msec_rem == o.msec_rem;
        }
    };
    // n events. Returns the ticks.
    static uint64_t advance(Tb& t, const Inc& i, uint64_t n) {
        const u128 x = u128(t.ns_rem) + u128(n) * i.r;
        t.ns = uint64_t(u128(t.ns) + u128(n) * i.q + x / i.d);
        t.ns_rem = uint64_t(x % i.d);
        const u128 y = u128(t.msec_rem) + u128(n) * i.b;
        const u128 c = u128(t.msec) + u128(n) * i.a + y / i.m;
        t.msec_rem = uint64_t(y % i.m);
        t.msec = uint64_t(c % 4096);
        return uint64_t(c / 4096);
    }
    // INC_Q to INC_M in one burst.
    Inc rd_inc() {
        auto v = m.read(R(INC_Q), 5);
        return {v[0], v[1] & 0xFFFFu, v[1] >> 16, v[2], v[3], v[4]};
    }
    void wr_inc(const Inc& i) {
        m.write(R(INC_Q), {uint32_t(i.q), uint32_t(i.r | i.d << 16), uint32_t(i.a), uint32_t(i.b), uint32_t(i.m)});
    }
    // The four counters in one burst from MSEC: the read of TIME_LO latches
    // TIME_HI, the next beat.
    Tb rd_tb() {
        auto v = m.read(R(MSEC), 5);
        return {v[3] | uint64_t(v[4]) << 32, v[2], v[0], v[1]};
    }
    // The store: MSEC, MSEC_REM, TIME_REM, TIME_LO, then TIME_HI.
    void wr_tb(const Tb& t) {
        m.write(R(MSEC), {uint32_t(t.msec), uint32_t(t.msec_rem), uint32_t(t.ns_rem), uint32_t(t.ns),
                          uint32_t(t.ns >> 32)});
    }
    void expect_tb(const Tb& want, const std::string& what) {
        const Tb got = rd_tb();
        checks++;
        if (!(got == want))
            FATAL("selftest: %s: TIME %" PRIu64 " rem %" PRIu64 " MSEC %04" PRIo64 " rem %" PRIu64
                  "; expected TIME %" PRIu64 " rem %" PRIu64 " MSEC %04" PRIo64 " rem %" PRIu64,
                  what.c_str(), got.ns, got.ns_rem, got.msec, got.msec_rem, want.ns, want.ns_rem, want.msec,
                  want.msec_rem);
    }
    void expect_inc(const Inc& want, const std::string& what) {
        const Inc got = rd_inc();
        checks++;
        if (!(got == want))
            FATAL("selftest: %s: Q %" PRIu64 " R %" PRIu64 " D %" PRIu64 " A %" PRIu64 " B %" PRIu64 " M %" PRIu64
                  "; expected Q %" PRIu64 " R %" PRIu64 " D %" PRIu64 " A %" PRIu64 " B %" PRIu64 " M %" PRIu64,
                  what.c_str(), got.q, got.r, got.d, got.a, got.b, got.m, want.q, want.r, want.d, want.a, want.b,
                  want.m);
    }
    // The change of the increment of decision 64: the counters of the core
    // with the remainders scaled to the new denominators, rounded down, as
    // TimeBase::set_increment of the model scales them; the increments
    // first, then the counters.
    Tb change_increment(const Inc& to) {
        const Inc from = rd_inc();
        Tb t = rd_tb();
        t.ns_rem = uint64_t(u128(t.ns_rem) * to.d / from.d);
        t.msec_rem = uint64_t(u128(t.msec_rem) * to.m / from.m);
        wr_inc(to);
        wr_tb(t);
        expect_inc(to, "the increments after a change");
        expect_tb(t, "the counters after a change of the increment");
        return t;
    }
    // The 1 ms flag (S_LATCHES bit 1, ks10_ucycle.latches).
    bool one_ms() { return (m.rd(R(S_LATCHES)) >> 1) & 1; }
    // E1 to 0: CTRL.TICK with 1 MSEC EN 0 (decision 66), then 1 MSEC EN.
    void clear_one_ms() {
        m.wr(R(CSL), 0);
        m.wr(R(CTRL), KS10_CTRL_TICK_MASK);
        m.wr(R(CSL), 020);
    }

    // The word at the address of the next microcycle becomes a loop that
    // writes DBM input 2 to RAM file address 1000 (RAMADR 7 with # 1000) and
    // clears the 1 ms flag (SPEC/CLRCLK). Bits 24-33 of the word are bits
    // 2-11 of the MSEC counter before the last microcycle.
    void dbm_loop() {
        auto set = [](u128 w, int first, int last, uint64_t val) {
            int n = last - first + 1;
            u128 mask = ((u128(1) << n) - 1) << (107 - last);
            return (w & ~mask) | ((u128(val) << (107 - last)) & mask);
        };
#define F(name) KS10_U_##name##_FIRST, KS10_U_##name##_LAST
        uint32_t v = m.rd(R(S_UPC));
        const uint32_t a = FIELD(S_UPC, UPC) & 03777;
        u128 w = 0;
        w = set(w, F(J), a);
        w = set(w, F(DISP), 070);
        w = set(w, F(SKIP), 070);
        w = set(w, F(DEST), 3);
        w = set(w, F(FMWRITE), 1);
        w = set(w, F(RAMADR), 7);
        w = set(w, F(NUM), 01000);
        w = set(w, F(DBUS), 3);
        w = set(w, F(DBM), 2);
        w = set(w, F(SPEC), 011);
#undef F
        m.write(KS10_CRAM_OFFSET + 16 * a, {uint32_t(w), uint32_t(w >> 32), uint32_t(w >> 64),
                                             uint32_t(w >> 96) & 0xFFFu});
    }
    // DBM input 2 of the last microcycle of the loop: bits 2-11 of `msec`.
    void expect_dbm(uint64_t msec, const std::string& what) {
        const uint64_t got = rd_word(KS10_RAM_FILE_OFFSET, 01000);
        checks++;
        if ((got >> 2 & 01777) != (msec >> 2) || (got & 0770003) != 0)
            FATAL("selftest: %s: DBM 2 %012" PRIo64 ", MSEC bits 2-11 %04" PRIo64 " expected", what.c_str(), got,
                  msec >> 2);
    }

    // The time base registers from power on (the selftest steps of
    // docs/pl-core.md, "Verification", "The time base registers"): the
    // counters against exact integers at fixed increments that set the
    // high bit of each field, and at one increment from the seed (step 2);
    // the store and the staging (3); a tick from a store (4); CTRL.TICK
    // with 1 MSEC EN 0 (5); wall clock and the pending tick (7); OFF (8);
    // the PL reset and the master reset (9). The core runs the loop of
    // `dbm_loop`.
    void time_regs(uint64_t seed) {
        uint32_t v;
        Rng rng(seed ^ 0x7A11ull);
        Inc inc = inc_of(40, 0, 1);
        expect(m.rd(R(TICK_MODE)) == KS10_TICK_MODE_MODE_DEVICE, "TICK_MODE DEVICE at power on");
        expect_inc(inc, "the increments of 40 ns at power on");
        Tb t{0, 0, 0, 0};
        expect_tb(t, "the counters 0 at power on");
        // The staging registers are 0 after the configuration: a store of
        // TIME_HI alone takes them.
        m.wr(R(TIME_HI), 5);
        expect_tb({5ull << 32, 0, 0, 0}, "a store of TIME_HI alone after the configuration");
        wr_tb(t);
        expect_tb(t, "the counters 0 again");
        dbm_loop();
        m.wr(R(CSL), 020);  // 1 MSEC EN
        // A run of n microcycles of the loop: the counters, and DBM input 2.
        auto run = [&](uint32_t n, const std::string& what) {
            const uint64_t c0 = microcycles();
            m.wr(R(RUN_LIMIT), n);
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT && microcycles() == c0 + n,
                   (what + ": a run of RUN_LIMIT microcycles").c_str());
            Tb before = t;
            advance(before, inc, n - 1);
            const uint64_t ticks = advance(t, inc, n);
            expect_tb(t, what + ": the counters");
            expect_dbm(before.msec, what);
            return ticks;
        };
        auto step = [&](const std::string& what) {
            m.wr(R(CTRL), KS10_CTRL_STEP_MASK);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_STEP, (what + ": CAUSE STEP").c_str());
        };

        // Step 2: 40 ns from power on, across a carry of the 12 bits.
        expect(run(30000, "40 ns from power on") >= 1, "40 ns: the run crosses a carry of the MSEC counter");
        // An increment from the seed with D > 1; its run leaves a TIME_REM
        // that is not 0.
        const uint32_t n1 = 4999;
        Inc seeded;
        do {
            const uint64_t d = 2 + rng.below(65534);
            seeded = inc_of(rng.below(2000), 1 + rng.below(uint32_t(d - 1)), d);
        } while ((u128(n1) * seeded.r) % seeded.d == 0);
        inc = seeded;
        t = change_increment(inc);
        run(n1, "the increment of the seed");
        expect(t.ns_rem != 0, "TIME_REM is not 0 after the run of the seed");
        // 243 + 1/65535 ns: B 652 925 246 has bit 29 of INC_B, and the
        // change scales a TIME_REM that is not 0.
        inc = inc_of(243, 1, 65535);
        expect(inc.b >> 29 == 1, "243 + 1/65535 ns: bit 29 of B");
        t = change_increment(inc);
        run(3001, "243 + 1/65535 ns");
        // 999 024 ns: bit 19 of Q, A 4095; a tick in almost each microcycle.
        inc = inc_of(999024, 0, 1);
        expect(inc.q >> 19 == 1 && inc.a == 4095, "999 024 ns: bit 19 of Q, A 4095");
        t = change_increment(inc);
        expect(run(2000, "999 024 ns") >= 1990, "999 024 ns: a tick in almost each microcycle");
        // 1 + 65534/65535 ns: R 65534, D 65535, M 655 350 000 (bit 29 of
        // INC_M). Then a store of TIME 2^32 - 1000, TIME_REM 65534, MSEC 7777
        // and MSEC_REM M - 1: the run carries into TIME_HI.
        inc = inc_of(1, 65534, 65535);
        expect(inc.m == 655350000 && inc.m >> 29 == 1, "1 + 65534/65535 ns: M 655 350 000");
        t = change_increment(inc);
        t = {(1ull << 32) - 1000, 65534, 07777, inc.m - 1};
        wr_tb(t);
        expect_tb(t, "a store of TIME 2^32 - 1000");
        run(n1, "1 + 65534/65535 ns");
        expect(t.ns >> 32 == 1, "the run carries into TIME_HI");

        // Step 3: the store and the staging. Writes of MSEC to TIME_LO
        // change no counter; TIME_HI stores the four. STOP_TIME and DEADLINE
        // do not change at a store; the next step loads STOP_TIME, and DBM
        // input 2 has the stored MSEC counter. A store of TIME_LO and TIME_HI
        // alone takes the old staged MSEC, MSEC_REM and TIME_REM.
        {
            const uint64_t st0 = stop_time(), dl0 = rd64(R(DEADLINE_LO));
            const Tb s{0xFEDCBA9876543210ull, 0x5A5A, 05252, 0x15555555};
            m.write(R(MSEC), {uint32_t(s.msec), uint32_t(s.msec_rem), uint32_t(s.ns_rem), uint32_t(s.ns)});
            expect_tb(t, "writes of MSEC to TIME_LO without TIME_HI change no counter");
            m.wr(R(TIME_HI), uint32_t(s.ns >> 32));
            t = s;
            expect_tb(t, "TIME_HI stores the four counters");
            expect(stop_time() == st0 && rd64(R(DEADLINE_LO)) == dl0, "a store changes neither STOP_TIME nor DEADLINE");
            step("the step after a store");
            expect(stop_time() == s.ns, "after the step, STOP_TIME is the stored TIME");
            expect_dbm(s.msec, "the step after a store");
            advance(t, inc, 1);
            expect_tb(t, "the step after a store");
            m.write(R(TIME_LO), {0x0BADF00Du, 0x00000001u});
            t = {0x000000010BADF00Dull, s.ns_rem, s.msec, s.msec_rem};
            expect_tb(t, "a store of TIME_LO and TIME_HI alone takes the old staged values");
            // Each _LO read has its own hold register: a read of TIME_LO
            // between the reads of STOP_TIME_LO and STOP_TIME_HI, and of
            // STOP_TIME_LO between those of TIME_LO and TIME_HI.
            const uint32_t sl = m.rd(R(STOP_TIME_LO));
            const uint32_t tl = m.rd(R(TIME_LO));
            expect(sl == uint32_t(s.ns) && tl == uint32_t(t.ns), "the _LO reads of STOP_TIME and TIME");
            expect(m.rd(R(STOP_TIME_HI)) == uint32_t(s.ns >> 32), "STOP_TIME_HI after a read of TIME_LO");
            m.rd(R(STOP_TIME_LO));
            expect(m.rd(R(TIME_HI)) == uint32_t(t.ns >> 32), "TIME_HI after a read of STOP_TIME_LO");
        }

        // Step 4: a tick from a store: MSEC 7777 and MSEC_REM M - 1 with 1
        // MSEC EN 1. The step sets the 1 ms flag at its end, not before.
        t.msec = 07777;
        t.msec_rem = inc.m - 1;
        wr_tb(t);
        expect(!one_ms(), "the 1 ms flag is 0 before the step after the store");
        step("the tick from a store");
        expect(advance(t, inc, 1) == 1, "the step after the store carries");
        expect(one_ms(), "the 1 ms flag after the step after the store");
        expect_dbm(07777, "the tick from a store");
        expect_tb(t, "the tick from a store");
        // Step 5: CTRL.TICK with 1 MSEC EN 0 clears the flag (decision 66);
        // with 1 MSEC EN 1 it sets it.
        m.wr(R(CSL), 0);
        m.wr(R(CTRL), KS10_CTRL_TICK_MASK);
        expect(!one_ms(), "CTRL.TICK with 1 MSEC EN 0 clears the 1 ms flag");
        m.wr(R(CSL), 020);
        m.wr(R(CTRL), KS10_CTRL_TICK_MASK);
        expect(one_ms(), "CTRL.TICK with 1 MSEC EN 1 sets the 1 ms flag");
        clear_one_ms();
        expect(!one_ms(), "CTRL.TICK with 1 MSEC EN 0 clears it again");
        expect_tb(t, "CTRL.TICK changes no counter");

        // Step 7: wall clock while the core is stopped. At 10 ns, TIME
        // advances by 10 in each clock between two reads of TIME_LO: each
        // read takes TIME in the same clock after its AR handshake.
        inc = inc_of(10, 0, 1);
        t = change_increment(inc);
        const uint64_t st0 = stop_time();
        m.wr(R(TICK_MODE), KS10_TICK_MODE_MODE_WALL);
        expect(m.rd(R(TICK_MODE)) == KS10_TICK_MODE_MODE_WALL, "TICK_MODE WALL");
        auto rd_time = [&](uint64_t& h) {
            auto x = m.read(R(TIME_LO), 2);
            h = m.ar_clock;
            return x[0] | uint64_t(x[1]) << 32;
        };
        uint64_t h1, h2;
        const uint64_t t1 = rd_time(h1);
        for (int k = 0; k < 37; k++) m.clock();
        const uint64_t t2 = rd_time(h2);
        expect(h2 > h1 && t2 - t1 == 10 * (h2 - h1), "WALL: TIME advances by 10 ns in each clock");
        expect(stop_time() == st0, "WALL: STOP_TIME does not change while the core is stopped");
        // A store in WALL is accepted; the counters go on from it.
        v = status();
        expect(!FIELD(STATUS, BAD_WRITE), "WALL: no BAD_WRITE before the store");
        const Tb x{(1ull << 40) + 5, 0, 0123, 777};
        wr_tb(x);
        const uint64_t tx = rd_time(h1);
        v = status();
        expect(!FIELD(STATUS, BAD_WRITE) && tx > x.ns && tx - x.ns < 10 * 200 && (tx - x.ns) % 10 == 0,
               "WALL: a store is accepted, and TIME goes on from it");
        // A write of an increment is lost in WALL with BAD_WRITE.
        m.wr(R(INC_Q), 11);
        v = status();
        expect(FIELD(STATUS, BAD_WRITE), "WALL: a write of INC_Q sets BAD_WRITE");
        expect_inc(inc, "WALL: a write of INC_Q is lost");
        // The counters at 1000/3 ns after the clocks of WALL between the beat
        // of TICK_MODE WALL and the beat of TICK_MODE OFF: each write takes
        // effect at the end of the clock after its beat.
        m.wr(R(TICK_MODE), KS10_TICK_MODE_MODE_OFF);
        inc = inc_of(333, 1, 3);
        t = change_increment(inc);
        t = {(1ull << 32) - 7, 2, 04000, 29999};
        wr_tb(t);
        m.wr(R(TICK_MODE), KS10_TICK_MODE_MODE_WALL);
        const uint64_t w1 = m.w_clock;
        for (int k = 0; k < 5000; k++) m.clock();
        m.wr(R(TICK_MODE), KS10_TICK_MODE_MODE_OFF);
        const uint64_t w2 = m.w_clock;
        expect(advance(t, inc, w2 - w1) >= 1, "WALL: the clocks at 1000/3 ns give a tick");
        expect_tb(t, "WALL: the counters after the clocks between the writes of TICK_MODE");
        // The pending tick (decision 65): at 1000/3 ns a carry comes about
        // each 2997 clocks. After 4000 clocks of WALL from MSEC 0, a step in
        // WALL takes the pending tick; a step after a change to DEVICE, or
        // after a store in WALL, does not.
        auto wall_stop = [&](const char* what) {
            clear_one_ms();
            t = rd_tb();
            t.msec = 0;
            t.msec_rem = 0;
            wr_tb(t);
            m.wr(R(TICK_MODE), KS10_TICK_MODE_MODE_WALL);
            for (int k = 0; k < 4000; k++) m.clock();
            expect(!one_ms(), what);
        };
        wall_stop("the pending tick: no flag before the step");
        step("a step in WALL after a stop");
        expect(one_ms(), "a step in WALL after a stop of more than one tick takes the pending tick");
        wall_stop("the pending tick: no flag before the change to DEVICE");
        m.wr(R(TICK_MODE), KS10_TICK_MODE_MODE_DEVICE);
        step("a step after a change from WALL");
        expect(!one_ms(), "a change from WALL loses the pending tick");
        wall_stop("the pending tick: no flag before the store");
        t = rd_tb();
        t.msec = 0;
        t.msec_rem = 0;
        wr_tb(t);
        step("a step after a store in WALL");
        expect(!one_ms(), "a store in WALL loses the pending tick");

        // Step 8: OFF, with TICK_MODE 0 and with 3: no event over 1000
        // clocks and over a run of 100 microcycles, and no tick, from a
        // MSEC counter one event before its carry.
        for (uint32_t off : {0u, 3u}) {
            const std::string what = "TICK_MODE " + std::to_string(off);
            m.wr(R(TICK_MODE), off);
            expect(m.rd(R(TICK_MODE)) == off, (what + " reads back").c_str());
            clear_one_ms();
            t = rd_tb();
            t.msec = 07777;
            t.msec_rem = inc.m - 1;
            wr_tb(t);
            for (int k = 0; k < 1000; k++) m.clock();
            expect_tb(t, what + ": no change over 1000 clocks");
            const uint64_t c0 = microcycles();
            m.wr(R(RUN_LIMIT), 100);
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT && microcycles() == c0 + 100,
                   (what + ": a run of 100 microcycles").c_str());
            expect_tb(t, what + ": no change over a run of 100 microcycles");
            expect(!one_ms(), (what + ": no tick").c_str());
        }
        m.wr(R(TICK_MODE), KS10_TICK_MODE_MODE_DEVICE);
        step("DEVICE again");
        expect(advance(t, inc, 1) == 1 && one_ms(), "DEVICE again: the next event ticks");
        expect_tb(t, "DEVICE again");

        // Step 9: a PL reset and CTRL.MASTER_RESET keep TICK_MODE, the
        // increments, the staging registers and the counters; DEADLINE goes
        // to all ones at the PL reset. TICK_MODE 3 (OFF) keeps the counters.
        m.wr(R(TICK_MODE), 3);
        const Tb p{0x0000000276543210ull, 1, 01111, 22222};
        m.write(R(MSEC), {uint32_t(p.msec), uint32_t(p.msec_rem), uint32_t(p.ns_rem), uint32_t(p.ns)});
        set_deadline(0x123456789ull);
        reset_clocks(5);
        expect(m.rd(R(TICK_MODE)) == 3, "a PL reset keeps TICK_MODE");
        expect_inc(inc, "a PL reset keeps the increments");
        expect_tb(t, "a PL reset keeps the counters");
        expect(rd64(R(DEADLINE_LO)) == ~0ull, "DEADLINE all ones after a PL reset");
        m.wr(R(TIME_HI), uint32_t(p.ns >> 32));
        t = p;
        expect_tb(t, "a PL reset keeps the staging registers");
        const Tb q{0x0000000355555555ull, 2, 02222, 11111};
        m.write(R(MSEC), {uint32_t(q.msec), uint32_t(q.msec_rem), uint32_t(q.ns_rem), uint32_t(q.ns)});
        m.wr(R(CTRL), KS10_CTRL_MASTER_RESET_MASK);
        v = status();
        expect(!FIELD(STATUS, BAD_WRITE) && m.rd(R(TICK_MODE)) == 3, "the master reset keeps TICK_MODE");
        expect_inc(inc, "the master reset keeps the increments");
        expect_tb(t, "the master reset keeps the counters");
        m.wr(R(TIME_HI), uint32_t(q.ns >> 32));
        expect_tb(q, "the master reset keeps the staging registers");
        // A write of INC_Q in the clock of a PL reset is accepted.
        write_beat_in_reset(R(INC_Q), 334);
        expect(m.rd(R(INC_Q)) == 334, "a write of INC_Q in the clock of a PL reset is accepted");
        std::printf("tb_ks10_sys selftest fill %" PRIo64 " CYCLE_CLOCKS %d: the time base registers: %d checks, "
                    "the increment of the seed %" PRIu64 " + %" PRIu64 "/%" PRIu64 " ns\n",
                    FILL, KS10_CYCLE_CLOCKS, checks, seeded.q, seeded.r, seeded.d);
    }

    // A write beat whose effect (the clock after the beat) comes in the
    // first clock of a PL reset of 3 clocks.
    void write_beat_in_reset(uint32_t off, uint32_t val) {
        auto* d = m.d;
        d->awaddr = off;
        d->awlen = 0;
        d->awid = 0x2C5;
        d->awvalid = 1;
        until([&] { return bool(d->awready); }, "a write address");
        m.clock();
        d->awvalid = 0;
        d->wdata = val;
        d->wstrb = 0xF;
        d->wlast = 1;
        d->wvalid = 1;
        until([&] { return bool(d->wready); }, "a write beat");
        m.clock();
        d->wvalid = 0;
        reset_clocks(3);
        until([&] { return bool(d->bvalid); }, "the write response across a reset");
        expect(d->bid == 0x2C5 && d->bresp == 0, "the write response across a reset");
        d->bready = 1;
        m.clock();
        d->bready = 0;
        d->eval();
    }

    // The latch of TIME_HI across a carry of bit 31 (step 7), on a master
    // without random delays: at 10 ns in WALL, a store of TIME 2^32 - 10 j,
    // then a burst of TIME_LO and TIME_HI. TIME_HI must be the high half of
    // the TIME of the read of TIME_LO. For one j, TIME_LO is 2^32 - 10: TIME
    // carries in the next clock, before the beat of TIME_HI.
    void time_hi_latch() {
        change_increment(inc_of(10, 0, 1));
        m.wr(R(TICK_MODE), KS10_TICK_MODE_MODE_WALL);
        int edge = 0, before = 0, after = 0;
        for (uint32_t j = 1; j <= 64; j++) {
            const uint64_t s = (1ull << 32) - 10 * j;
            wr_tb({s, 0, 0, 0});
            auto x = m.read(R(TIME_LO), 2);
            if (x[0] >= uint32_t(s)) {
                expect(x[1] == 0, "TIME_HI 0 for a TIME_LO before the carry of bit 31");
                before++;
                edge += x[0] == 0xFFFFFFF6u;
            } else {
                expect(x[1] == 1, "TIME_HI 1 for a TIME_LO after the carry of bit 31");
                after++;
            }
        }
        expect(edge == 1 && before > 0 && after > 0, "a read of TIME_LO in the last clock before the carry");
        std::printf("tb_ks10_sys selftest fill %" PRIo64 " CYCLE_CLOCKS %d: TIME_HI across a carry of bit 31: "
                    "%d reads before the carry, %d after\n", FILL, KS10_CYCLE_CLOCKS, before, after);
    }

    // Step 6 in the run of the ITS microcode: the 11 registers of the time
    // base are lost in a run and in each wait. The staging registers hold
    // `staged` from `time_stage`; `staging_kept` shows them by a store of
    // TIME_HI alone, and then stores the counters of before again.
    const Tb staged{0x0000000213579BDFull, 0, 01234, 4321};
    void time_stage() {
        m.write(R(MSEC), {uint32_t(staged.msec), uint32_t(staged.msec_rem), uint32_t(staged.ns_rem),
                          uint32_t(staged.ns)});
    }
    void staging_kept(const std::string& what) {
        const Tb c = rd_tb();
        m.wr(R(TIME_HI), uint32_t(staged.ns >> 32));
        expect_tb(staged, what + ": the staging registers keep their values");
        wr_tb(c);
        expect_tb(c, what + ": the counters again");
        time_stage();
    }
    // The writes in a wait: each is lost with BAD_WRITE, TICK_MODE, the
    // increments and the counters keep their values.
    void time_regs_lost(const std::string& wait) {
        const uint32_t mode = m.rd(R(TICK_MODE));
        const Inc inc = rd_inc();
        const Tb c = rd_tb();
        m.wr(R(TICK_MODE), mode ^ 3);
        m.write(R(INC_Q), {uint32_t(~inc.q), uint32_t(~(inc.r | inc.d << 16)), uint32_t(~inc.a), uint32_t(~inc.b),
                           uint32_t(~inc.m)});
        m.write(R(MSEC), {~uint32_t(staged.msec), ~uint32_t(staged.msec_rem), ~uint32_t(staged.ns_rem),
                          ~uint32_t(staged.ns), ~uint32_t(staged.ns >> 32)});
        uint32_t v = status();
        expect(FIELD(STATUS, BAD_WRITE) && m.rd(R(TICK_MODE)) == mode,
               ("TICK_MODE in " + wait + " is lost with BAD_WRITE").c_str());
        expect_inc(inc, "the increments in " + wait + " are lost");
        expect_tb(c, "the counter registers in " + wait + " are lost");
    }
    // The counters in the run of the ITS microcode: device time at 40 ns
    // from power on.
    void expect_40ns(const std::string& what) {
        const uint64_t n = microcycles();
        expect_tb({40 * n, 0, n * 1640 / 10000 % 4096, n * 1640 % 10000}, what);
    }

    void run(const CaseFile& cf) {
        const uint64_t fill_word = (FILL >> 2) & WORD_MASK;
        // Identification.
        expect(m.rd(R(ID)) == KS10_ID_VALUE, "ID");
        expect(m.rd(R(VERSION)) == KS10_VERSION_VALUE, "VERSION");
        uint32_t v = m.rd(R(CAPS));
        expect(FIELD(CAPS, CYCLE_CLOCKS) == KS10_CYCLE_CLOCKS, "CAPS.CYCLE_CLOCKS");
        expect(FIELD(CAPS, MEM_BRAM) == 1 && FIELD(CAPS, CLK_MHZ) == 100 &&
                   FIELD(CAPS, TRACE_LOG2) == 10,
               "CAPS");
        expect(m.rd(R(FILL_LO)) == uint32_t(FILL) && m.rd(R(FILL_HI)) == uint32_t(FILL >> 32),
               "FILL");
        expect(m.rd(R(MEM_WORDS)) == KS10_MEM_WORDS_RESET, "MEM_WORDS");
        // The _HI register of each 64-bit value reads its reset value 0
        // after the configuration, before any read of its _LO register
        // (spec/regmap.toml, note "Values of 64 bits").
        expect(m.rd(R(STOP_TIME_HI)) == 0, "STOP_TIME_HI 0 after the configuration");
        expect(m.rd(R(INSTRUCTIONS_HI)) == 0, "INSTRUCTIONS_HI 0 after the configuration");
        expect(m.rd(R(MICROCYCLES_HI)) == 0, "MICROCYCLES_HI 0 after the configuration");
        expect(m.rd(R(RUN_CLOCKS_HI)) == 0, "RUN_CLOCKS_HI 0 after the configuration");
        expect(m.rd(R(TIME_HI)) == 0, "TIME_HI 0 after the configuration");
        // The time base after the configuration (step 1 of the time base
        // registers): TICK_MODE DEVICE, the increments of 40 ns, which are
        // the reset values of spec/regmap.toml, and the counters 0.
        const Inc i40 = inc_of(40, 0, 1);
        expect(m.rd(R(TICK_MODE)) == KS10_TICK_MODE_RESET && KS10_TICK_MODE_RESET == KS10_TICK_MODE_MODE_DEVICE,
               "TICK_MODE DEVICE after the configuration");
        expect(i40.q == KS10_INC_Q_RESET && (i40.r | i40.d << 16) == KS10_INC_RD_RESET &&
                   i40.a == KS10_INC_A_RESET && i40.b == KS10_INC_B_RESET && i40.m == KS10_INC_M_RESET,
               "the reset values of the increments are those of 40 ns");
        expect_inc(i40, "the increments of 40 ns after the configuration");
        expect_tb({0, 0, 0, 0}, "the counters 0 after the configuration");
        expect(status() == KS10_STATUS_RESET, "STATUS after the configuration (FRESH)");
        reset_checks();
        expect(status() == KS10_STATUS_RESET, "STATUS after a PL reset (FRESH)");
        expect(m.rd(R(TICK_MODE)) == KS10_TICK_MODE_MODE_DEVICE, "TICK_MODE after a PL reset");
        expect_inc(i40, "the increments after a PL reset");
        expect_tb({0, 0, 0, 0}, "the counters after a PL reset");
        expect(rd64(R(MICROCYCLES_LO)) == 0, "MICROCYCLES 0 at power on");
        expect(m.rd(R(SIGNATURE)) == 0, "SIGNATURE 0 at power on");
        dev_regs();
        // Offsets that the block does not name read 0; writes to them do
        // nothing.
        for (uint32_t off : {0x018u, 0x0B4u, 0x12Cu, 0x200u, 0x2FCu, 0x350u, 0x488u, 0x540u,
                             0x7FCu, 0x1000u, 0x3000u, 0x14000u, 0x40000u, 0x7FFFCu}) {
            m.wr(off, 0xFFFFFFFFu);
            expect(m.rd(off) == 0, "an offset that the block does not name reads 0");
        }
        // Read bursts of 1 to 16 beats give the words of single reads.
        std::vector<uint32_t> single;
        for (uint32_t k = 0; k < 16; k++) single.push_back(m.rd(R(ID) + 4 * k));
        for (unsigned b = 1; b <= 16; b++) {
            auto v = m.read(R(ID), b);
            for (unsigned k = 0; k < b; k++) expect(v[k] == single[k], "a read burst");
        }
        // The interrupt: IRQ_EN.STOPPED and not RUNNING. IRQ_EN is not
        // state of the core: FRESH stays 1.
        expect(!m.d->irq, "no interrupt at power on");
        m.wr(R(IRQ_EN), 1);
        m.clock();
        expect(m.d->irq, "the interrupt with IRQ_EN.STOPPED");
        expect(m.rd(R(IRQ_EN)) == 1, "IRQ_EN reads back");
        expect(status() & KS10_STATUS_FRESH_MASK, "FRESH after a write of IRQ_EN");
        // The RAM file: the first write of a port ends FRESH. A write burst
        // of 16 beats writes 8 words.
        wr_word(KS10_RAM_FILE_OFFSET, 01000, 0123456765432ull);
        expect(!(status() & KS10_STATUS_FRESH_MASK), "FRESH falls at the first write of a port");
        expect(rd_word(KS10_RAM_FILE_OFFSET, 01000) == 0123456765432ull, "RAM file word");
        std::vector<uint32_t> burst;
        for (uint32_t k = 0; k < 8; k++) {
            uint64_t w = (0x9ull << 32) | (0x1000u + k);
            burst.push_back(uint32_t(w));
            burst.push_back(uint32_t(w >> 32));
        }
        m.write(KS10_RAM_FILE_OFFSET + 8 * 01001, burst);
        auto rb = m.read(KS10_RAM_FILE_OFFSET + 8 * 01001, 16);
        for (uint32_t k = 0; k < 16; k++) expect(rb[k] == burst[k], "RAM file write burst");
        // The 2901 registers and Q (index 16); index 17 reads 0, and a write
        // there does nothing.
        for (uint32_t i = 0; i <= 16; i++) {
            uint64_t val = (uint64_t(0xA0 + i) << 32) | (0x12345600u + i);
            m.write(KS10_ALU_REGS_OFFSET + 8 * i, {uint32_t(val), uint32_t(val >> 32)});
        }
        for (uint32_t i = 0; i <= 16; i++) {
            auto r = m.read(KS10_ALU_REGS_OFFSET + 8 * i, 2);
            expect(r[0] == 0x12345600u + i && r[1] == 0xA0 + i, "2901 register or Q");
        }
        m.write(KS10_ALU_REGS_OFFSET + 8 * 17, {1, 1});
        expect(m.rd(KS10_ALU_REGS_OFFSET + 8 * 17) == 0, "ALU_REGS index 17");
        // The program flags.
        m.wr(R(FLAGS), 0400000);
        expect(m.rd(R(FLAGS)) == 0400000, "FLAGS");
        m.wr(R(FLAGS), 0);
        // The console register.
        m.wr(R(CSL), 0x15);
        expect((m.rd(R(CSL)) & 0x7F) == 0x15, "CSL");
        m.wr(R(CSL), 0);
        // The guest memory: MEM_WORDS words (64 Ki), the fill word at power
        // on; the first and last words.
        expect(KS10_GUEST_DEPTH == 2 * KS10_MEM_WORDS_RESET, "GUEST has MEM_WORDS words");
        expect(rd_word(KS10_GUEST_OFFSET, 1) == fill_word, "guest word 1 has the fill word");
        expect(rd_word(KS10_GUEST_OFFSET, 0177777) == fill_word, "guest word 177777 has the fill word");
        wr_word(KS10_GUEST_OFFSET, 0177777, 0707070707070ull);
        wr_word(KS10_GUEST_OFFSET, 0177776, 0070707070707ull);
        wr_word(KS10_GUEST_OFFSET, 037777, 0606060606060ull);
        expect(rd_word(KS10_GUEST_OFFSET, 0177777) == 0707070707070ull, "guest word 177777");
        expect(rd_word(KS10_GUEST_OFFSET, 0177776) == 0070707070707ull, "guest word 177776");
        expect(rd_word(KS10_GUEST_OFFSET, 037777) == 0606060606060ull, "guest word 37777");
        // The page table (PAGE_TABLE): each entry is 0 at power on; a write
        // stores bits 13:0 of an entry of either half, and the other bits
        // read 0. A burst reads entries in order.
        {
            auto pt = m.read(KS10_PAGE_TABLE_OFFSET, 16);
            auto pt2 = m.read(KS10_PAGE_TABLE_OFFSET + 4 * 0770, 8);
            bool zero = true;
            for (uint32_t w : pt) zero &= w == 0;
            for (uint32_t w : pt2) zero &= w == 0;
            expect(zero, "the page table is 0 at power on");
            m.wr(KS10_PAGE_TABLE_OFFSET + 4 * 1, 0xFFFFFFFFu);
            m.wr(KS10_PAGE_TABLE_OFFSET + 4 * 0401, 0x2A55u);
            m.write(KS10_PAGE_TABLE_OFFSET + 4 * 0776, {0x1234u, 0x0F0Fu});
            expect(m.rd(KS10_PAGE_TABLE_OFFSET + 4 * 1) == 0x3FFFu, "page table entry 1: bits 13:0");
            expect(m.rd(KS10_PAGE_TABLE_OFFSET + 4 * 0401) == 0x2A55u, "page table entry 401");
            auto b = m.read(KS10_PAGE_TABLE_OFFSET + 4 * 0776, 2);
            expect(b[0] == 0x1234u && b[1] == 0x0F0Fu, "a burst of the page table");
            expect(m.rd(KS10_PAGE_TABLE_OFFSET) == 0 && m.rd(KS10_PAGE_TABLE_OFFSET + 4 * 0400) == 0,
                   "the other entries of the page table stay 0");
            for (uint32_t k : {1u, 0401u, 0776u, 0777u}) m.wr(KS10_PAGE_TABLE_OFFSET + 4 * k, 0);
        }
        // The control RAM: a microword takes effect at its fourth word; the
        // bits outside CRAM_CARRIED read 0. The word is restored.
        const uint32_t cw = KS10_CRAM_OFFSET + 16 * 03777;
        auto orig = m.read(cw, 4);
        m.write(cw, {0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu});
        auto same = m.read(cw, 4);
        expect(same == orig, "a microword without its fourth word does not change");
        m.write(cw, {0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFu});
        auto ones = m.read(cw, 4);
        bool carried_only = ones[3] <= 0xFFF && ones != orig;
        bool some_zero = ones[0] != 0xFFFFFFFFu || ones[1] != 0xFFFFFFFFu ||
                         ones[2] != 0xFFFFFFFFu || ones[3] != 0xFFFu;
        expect(carried_only && some_zero, "a microword of ones reads the bits of CRAM_CARRIED");
        m.write(cw, orig);
        expect(m.read(cw, 4) == orig, "the microword is restored");
        // STEP: one microcycle, CAUSE STEP.
        m.wr(R(CTRL), KS10_CTRL_STEP_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_STEP, "CAUSE STEP");
        expect(rd64(R(MICROCYCLES_LO)) == 1, "STEP gives one microcycle");
        expect(m.d->irq, "the interrupt after the stop");
        // RUN_LIMIT: 5 microcycles, CAUSE LIMIT.
        m.wr(R(RUN_LIMIT), 5);
        expect(m.rd(R(RUN_LIMIT)) == 5, "RUN_LIMIT reads back");
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT, "CAUSE LIMIT");
        expect(rd64(R(MICROCYCLES_LO)) == 6, "RUN_LIMIT 5 gives 5 microcycles");
        // A run without a limit; HALT_NOW stops it, CAUSE OPERATOR. A write of
        // a port while it runs is lost and sets BAD_WRITE.
        m.wr(R(RUN_LIMIT), 0);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        expect(status() & KS10_STATUS_RUNNING_MASK, "RUNNING");
        expect(!m.d->irq, "no interrupt while the core runs");
        wr_word(KS10_GUEST_OFFSET, 0177777, 1);
        m.wr(R(MEM_WAIT), 3);
        m.wr(R(CTRL), KS10_CTRL_HALT_NOW_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR, "HALT_NOW: CAUSE OPERATOR");
        expect(FIELD(STATUS, BAD_WRITE) == 1, "a write while the core runs sets BAD_WRITE");
        expect(rd_word(KS10_GUEST_OFFSET, 0177777) == 0707070707070ull,
               "a write while the core runs is lost");
        expect(m.rd(R(MEM_WAIT)) == 0, "a write of MEM_WAIT while the core runs is lost");
        uint64_t c0 = rd64(R(MICROCYCLES_LO));
        m.wr(R(CTRL), KS10_CTRL_HALT_NOW_MASK);
        expect(rd64(R(MICROCYCLES_LO)) == c0 && cause() == KS10_STATUS_CAUSE_OPERATOR,
               "HALT_NOW of a stopped core changes nothing");
        // An accepted STEP clears BAD_WRITE.
        m.wr(R(CTRL), KS10_CTRL_STEP_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, BAD_WRITE) == 0, "STEP clears BAD_WRITE");
        // CTRL.STOP: the run ends at an instruction boundary or in the halt
        // loop, CAUSE OPERATOR.
        m.wr(R(MEM_WAIT), 2);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        m.wr(R(CTRL), KS10_CTRL_STOP_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR ||
                   FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_HALT,
               "CTRL.STOP: CAUSE OPERATOR (or HALT)");
        // The power-up to the halt loop: CAUSE HALT, HALT_LOOP 1, upc HALTLP.
        m.wr(R(RUN_LIMIT), 100000);
        while (!(status() & KS10_STATUS_HALT_LOOP_MASK)) {
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_HALT ||
                       FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR,
                   "the power-up ends with CAUSE HALT");
        }
        v = m.rd(R(S_UPC));
        expect(FIELD(S_UPC, UPC) == cf.haltlp, "the halt loop is at HALTLP");
        // The halt wrote words 0 and 1 (the halt code and the PC): a write of
        // the PS to them after the last write of the core stays.
        wr_word(KS10_GUEST_OFFSET, 0, 0606060606060ull);
        wr_word(KS10_GUEST_OFFSET, 1, 0505050505050ull);
        for (int k = 0; k < 8; k++) m.clock();
        expect(rd_word(KS10_GUEST_OFFSET, 0) == 0606060606060ull &&
                   rd_word(KS10_GUEST_OFFSET, 1) == 0505050505050ull,
               "a write of the PS after the last write of the core");
        // CTRL.MASTER_RESET from the halt loop (decision 37 of
        // docs/pl-core.md): upc 0, HALT LOOP 0, and RUN, CONTINUE, EXECUTE,
        // 1 MSEC EN and CACHE EN 0; TRAP EN and I/O DATA CYCLE stay. With all
        // ones in word 0, as `console_reset` of the model, the microcode
        // then runs the power-up to the halt loop: CAUSE HALT at HALTLP.
        {
            m.wr(R(CSL), 0x7F);
            m.wr(R(CTRL), KS10_CTRL_MASTER_RESET_MASK);
            v = m.rd(R(S_UPC));
            expect(FIELD(S_UPC, UPC) == 0, "the master reset: upc 0");
            expect(!(status() & KS10_STATUS_HALT_LOOP_MASK), "the master reset clears HALT LOOP");
            expect((m.rd(R(CSL)) & 0x7F) == 0x48, "the master reset: CSL keeps TRAP EN and I/O DATA CYCLE");
            wr_word(KS10_GUEST_OFFSET, 0, WORD_MASK);
            m.wr(R(CSL), 0);
            m.wr(R(RUN_LIMIT), 100000);
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_HALT, "after the master reset: CAUSE HALT");
            v = m.rd(R(S_UPC));
            expect(FIELD(S_UPC, UPC) == cf.haltlp, "after the master reset: the halt loop");
        }
        // The 64-bit values: a read of _HI after _LO gives the latched half.
        uint64_t rc = rd64(R(RUN_CLOCKS_LO));
        expect(rc > 0 && rc < (1ull << 32), "RUN_CLOCKS");
        // The trace: the newest entry has the signature and the address of
        // the last microcycle.
        auto last = m.read(KS10_TRACE_OFFSET + 4 * (4096 - 4), 4);
        expect(last[3] == m.rd(R(SIGNATURE)), "the last entry of the trace has SIGNATURE");
        expect((last[0] & 07777) == cf.haltlp, "the last entry of the trace has upc HALTLP");
        // CTRL.STOP in a loop of JRST ., started with RUN and CONTINUE of the
        // console: the run ends at the end of an instruction with CAUSE
        // OPERATOR, and the next run goes on with the next instruction.
        wr_word(KS10_GUEST_OFFSET, uint32_t(cf.code), (0254ull << 27) | cf.code);
        uint64_t pc = cf.code << 2;
        m.write(KS10_ALU_REGS_OFFSET + 8 * uint32_t(cf.pc), {uint32_t(pc), uint32_t(pc >> 32)});
        m.wr(R(CSL), 3);
        m.wr(R(RUN_LIMIT), 0);
        for (int k = 0; k < 3; k++) {
            uint64_t i0 = rd64(R(INSTRUCTIONS_LO));
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            for (int d = 0; d < 20; d++) m.clock();
            m.wr(R(CTRL), KS10_CTRL_STOP_MASK);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR, "CTRL.STOP: CAUSE OPERATOR");
            expect(rd64(R(INSTRUCTIONS_LO)) > i0, "CTRL.STOP: the loop ran instructions");
            v = m.rd(R(S_UPC));
            expect(FIELD(S_UPC, UPC) != cf.haltlp, "CTRL.STOP: not in the halt loop");
        }
        // HALT_NOW in the loop: CAUSE OPERATOR.
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        m.wr(R(CTRL), KS10_CTRL_HALT_NOW_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_OPERATOR, "HALT_NOW in a loop: CAUSE OPERATOR");
        // A word at MEM_WORDS: MOVE 1,200000 in place of the JRST. The
        // core gives a page fail with NXM ERR and APR flag 27 (step R2c): no
        // stop, and the run goes on in the page fail code of the
        // microcode. Steps to the page fail (upc 7777).
        wr_word(KS10_GUEST_OFFSET, uint32_t(cf.code),
                (0200ull << 27) | (1ull << 23) | KS10_MEM_WORDS_RESET);
        m.wr(R(MEM_WAIT), 0);
        {
            int k = 0;
            for (; k < 200; k++) {
                m.wr(R(CTRL), KS10_CTRL_STEP_MASK);
                v = wait_stop();
                expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_STEP, "MOVE 1,200000: CAUSE STEP");
                v = m.rd(R(S_UPC));
                if (FIELD(S_UPC, UPC) == 07777) break;
            }
            expect(k < 200, "MOVE 1,200000: a page fail");
            v = m.rd(R(S_LATCHES));
            expect(v & (1u << 6), "MOVE 1,200000: NXM ERR");
            v = m.rd(R(S_APR));
            expect(FIELD(S_APR, APR_FLAGS) & 020, "MOVE 1,200000: APR flag 27");
        }
        // The master reset again, and the power-up to the halt loop; then
        // the next run starts without a device wait: JRST . at the code
        // and at the word after it, 5 microcycles, CAUSE LIMIT.
        m.wr(R(CTRL), KS10_CTRL_MASTER_RESET_MASK);
        v = m.rd(R(S_LATCHES));
        expect(!(v & (1u << 6)), "the master reset clears NXM ERR");
        v = m.rd(R(S_APR));
        expect(FIELD(S_APR, APR_FLAGS) == 0, "the master reset clears the APR flags");
        wr_word(KS10_GUEST_OFFSET, 0, WORD_MASK);
        m.wr(R(RUN_LIMIT), 100000);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_HALT, "the second master reset: CAUSE HALT");
        wr_word(KS10_GUEST_OFFSET, uint32_t(cf.code), (0254ull << 27) | cf.code);
        wr_word(KS10_GUEST_OFFSET, uint32_t(cf.code) + 1, (0254ull << 27) | (cf.code + 1));
        m.write(KS10_ALU_REGS_OFFSET + 8 * uint32_t(cf.pc), {uint32_t(pc), uint32_t(pc >> 32)});
        m.wr(R(CSL), 3);
        m.wr(R(RUN_LIMIT), 5);
        m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
        v = wait_stop();
        expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT, "JRST .: CAUSE LIMIT");
        expect(!FIELD(STATUS, DEV_WAIT), "JRST .: no device wait");
        io_stops(cf, pc);
        reset_in_wait(cf, pc);
        ctrl_in_wait(cf);
        device_stops(cf, io_wait_writes(cf));
        writes_in_run(cf);
        vector_cycle();
        std::printf("tb_ks10_sys selftest fill %" PRIo64 " CYCLE_CLOCKS %d: %d checks pass, %" PRIu64
                    " clocks\n",
                    FILL, KS10_CYCLE_CLOCKS, checks, m.n);
    }
};

// ---- The protocol of plio::sim::PipeRegs -------------------------------------------------

int serve(Master& m) {
    std::string line;
    while (std::getline(std::cin, line)) {
        std::istringstream s(line);
        std::string c;
        s >> c >> std::hex;
        if (c == "q") return 0;
        if (c == "c") {
            // The reads of STATUS that the PS makes while it waits for a
            // stop, without a round trip of the pipe for each.
            uint64_t clocks = 0;
            if (!(s >> clocks)) FATAL("serve: bad line: %s", line.c_str());
            const uint64_t n0 = m.n;
            uint32_t v;
            do v = m.rd(R(STATUS));
            while ((v & KS10_STATUS_RUNNING_MASK) && !m.d->irq && m.n - n0 < clocks);
            std::printf("%x\n", v);
            std::fflush(stdout);
            continue;
        }
        uint32_t off = 0, val = 0;
        if (!(s >> off)) FATAL("serve: bad line: %s", line.c_str());
        if (c == "r") {
            std::printf("%x\n", m.rd(off & ~3u));
        } else if (c == "R") {
            if (!(s >> val) || val == 0) FATAL("serve: bad line: %s", line.c_str());
            std::string out;
            char buf[16];
            for (uint32_t k = 0; k < val;) {
                // Bursts do not cross a 4 KiB boundary (AXI).
                uint32_t a = (off & ~3u) + 4 * k;
                uint32_t room = (0x1000 - (a & 0xFFF)) / 4;
                uint32_t beats = std::min({val - k, 16u, room});
                for (uint32_t w : m.read(a, beats)) {
                    std::snprintf(buf, sizeof buf, out.empty() ? "%x" : " %x", w);
                    out += buf;
                }
                k += beats;
            }
            std::printf("%s\n", out.c_str());
        } else if (c == "w") {
            if (!(s >> val)) FATAL("serve: bad line: %s", line.c_str());
            m.wr(off & ~3u, val);
            continue;
        } else {
            FATAL("serve: unknown command: %s", line.c_str());
        }
        std::fflush(stdout);
    }
    return 0;
}

}  // namespace

int main(int argc, char** argv) {
    bool selftest = false, serve_mode = false;
    uint64_t seed = 1;
    const char* cases = nullptr;
    for (int i = 1; i < argc; i++) {
        if (!std::strcmp(argv[i], "--selftest")) selftest = true;
        else if (!std::strcmp(argv[i], "--serve")) serve_mode = true;
        else if (!std::strcmp(argv[i], "--seed") && i + 1 < argc) seed = std::strtoull(argv[++i], nullptr, 0);
        else if (!std::strcmp(argv[i], "--cases") && i + 1 < argc) cases = argv[++i];
        else if (argv[i][0] == '+') continue;  // Verilator arguments
        else {
            std::fprintf(stderr,
                         "usage: tb_ks10_sys --selftest [--seed N] --cases FILE\n"
                         "       tb_ks10_sys --serve [--seed N]\n");
            return 2;
        }
    }
    if (selftest == serve_mode || (selftest && !cases)) {
        std::fprintf(stderr, "tb_ks10_sys: give --selftest with --cases, or --serve\n");
        return 2;
    }
    Master m(seed, true);
    if (serve_mode) return serve(m);
    Selftest t{m};
    t.run(read_cases(cases));
    t.fresh_ports(seed);
    t.run_clocks_rule(seed);
    t.halt_now_at_io_stop(seed);
    t.int10_sample(seed);
    t.dev_ctrl_each_clock(seed);
    t.e167_sample(seed);
    {
        Master x(seed, true);
        Selftest u{x};
        u.time_regs(seed);
    }
    {
        Master x(seed, false);
        Selftest u{x};
        u.time_hi_latch();
    }
    return 0;
}
