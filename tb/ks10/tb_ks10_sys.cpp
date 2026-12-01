// Verilator testbench of the system of steps R1c to R2d
// (rtl/ks10/ks10_sys.sv, docs/pl-core.md): the register block, the core,
// the guest memory and the signature, without the PS7. An AXI3 master in the testbench takes the
// place of M_AXI_GP0. Its VALID and READY delays and the idle clocks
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
//               output: "r OFF", "R OFF N", "w OFF VAL", "q"; offsets and
//               values in hexadecimal. ks10-pl --sim drives it.
// The build gives KS10_FILL and KS10_CYCLE_CLOCKS, the parameters of the
// design.

#include <algorithm>
#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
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
    bool random_ready;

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
        expect(FIELD(STATUS, SCOPE) == 0, "IORDI: no scope bit");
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

    // The time base of the system (decision 36 of docs/pl-core.md): device
    // time with the increments of the parameters of ks10_sys, ucycle_ns
    // 40 ns, from power on. The word at the address of the next microcycle
    // becomes a loop that writes DBM input 2 to RAM file address 1000
    // (RAMADR 7 with # 1000) and clears the 1 ms flag. Bits 24-33 of the
    // word are bits 2-11 of the MSEC counter before the last microcycle:
    // after n - 1 microcycles from power on, (n - 1) * 41 * 40 / 10000
    // counts of 4.1 MHz (docs/time.md). Two runs of 60000 microcycles cross
    // a carry of the 12 bits. No session of ks10-pl sees the time base
    // before the registers of step R2f.
    void time_base() {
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
        w = set(w, F(FMWRITE), 1);
        w = set(w, F(RAMADR), 7);
        w = set(w, F(NUM), 01000);
        w = set(w, F(DBUS), 3);
        w = set(w, F(DBM), 2);
        w = set(w, F(SPEC), 011);
#undef F
        m.write(KS10_CRAM_OFFSET + 16 * a, {uint32_t(w), uint32_t(w >> 32), uint32_t(w >> 64),
                                             uint32_t(w >> 96) & 0xFFFu});
        m.wr(R(CSL), 020);  // 1 MSEC EN
        m.wr(R(RUN_LIMIT), 60000);
        for (int k = 0; k < 2; k++) {
            m.wr(R(CTRL), KS10_CTRL_RUN_MASK);
            v = wait_stop();
            expect(FIELD(STATUS, CAUSE) == KS10_STATUS_CAUSE_LIMIT, "the loop of DBM 2: CAUSE LIMIT");
            const uint64_t n = rd64(R(MICROCYCLES_LO));
            const uint64_t counts = (n - 1) * 41 * 40 / 10000;
            const uint64_t got = rd_word(KS10_RAM_FILE_OFFSET, 01000);
            const uint64_t want = (counts % 4096) >> 2;
            if ((got >> 2 & 01777) != want || (got & 0770003) != 0)
                FATAL("selftest: DBM 2 after %" PRIu64 " microcycles: %012" PRIo64
                      ", MSEC bits 2-11 %04" PRIo64 " expected",
                      n, got, want);
            checks++;
            if (k == 1) expect(counts >= 4096, "the runs cross a carry of the MSEC counter");
        }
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
        expect(status() == KS10_STATUS_RESET, "STATUS after the configuration (FRESH)");
        reset_checks();
        expect(status() == KS10_STATUS_RESET, "STATUS after a PL reset (FRESH)");
        expect(rd64(R(MICROCYCLES_LO)) == 0, "MICROCYCLES 0 at power on");
        expect(m.rd(R(SIGNATURE)) == 0, "SIGNATURE 0 at power on");
        // Offsets that the block does not name read 0; writes to them do
        // nothing.
        for (uint32_t off : {0x018u, 0x0B0u, 0x104u, 0x200u, 0x2FCu, 0x350u, 0x488u, 0x540u,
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
        // the next run starts without the scope bits: JRST . at the code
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
        expect(FIELD(STATUS, SCOPE) == 0, "JRST .: no scope bit");
        io_stops(cf, pc);
        reset_in_wait(cf, pc);
        ctrl_in_wait(cf);
        time_base();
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
    return 0;
}
