// Verilator testbench of the guest memory of steps R1c and R2c
// (rtl/ks10/ks10_gmem.sv, docs/pl-core.md, "Step R1c"). Random requests on port A, as ks10_seq makes
// them (the request stays 1 until the clock of the answer), and random
// reads and writes of port B between them. A reference memory in the
// testbench gives the expected data.
//
// The expected times are those of the description of ks10_gmem in
// docs/pl-core.md: port A answers a read 4 clocks after the clock of the
// request and a write 1 clock after it, each plus the wait clocks. The core
// asks only for words below WORDS (a word at MEM_WORDS or above is a
// nonexistent memory of the core, step R2c), so the requests stay below
// WORDS. Port B
// gives the word of an address one clock after it. Each word has the fill
// word at power on. The time of an answer is the only effect of the wait
// clocks and of the kind of request, so only this test and RUN_CLOCKS see
// it (decision 3 of docs/pl-core.md).
//
// Usage: tb_ks10_gmem [--seed N] [--requests N]
// The build gives FILL_WORD and WORDS, the parameters of the design.

#include <cinttypes>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

#include "Vks10_gmem.h"
#include "verilated.h"

#ifndef FILL_WORD
#error "the build gives FILL_WORD, the parameter FILL_WORD of the design"
#endif
#ifndef WORDS
#error "the build gives WORDS, the parameter WORDS of the design"
#endif

namespace {

constexpr uint64_t WORD_MASK = (1ull << 36) - 1;

struct Rng {
    uint64_t s;
    explicit Rng(uint64_t seed) : s(seed * 0x9E3779B97F4A7C15ull + 0x7654321) {}
    uint64_t next() {
        s ^= s >> 12;
        s ^= s << 25;
        s ^= s >> 27;
        return s * 0x2545F4914F6CDD1Dull;
    }
    uint32_t below(uint32_t n) { return n ? uint32_t(next() % n) : 0; }
};

#define FAIL(...)                                 \
    do {                                          \
        std::printf("FAIL: ");                    \
        std::printf(__VA_ARGS__);                 \
        std::printf("\n");                        \
        std::exit(1);                             \
    } while (0)

struct Bench {
    VerilatedContext ctx;
    Vks10_gmem* d;
    uint64_t n = 0;

    Bench() : d(new Vks10_gmem(&ctx)) {
        d->clk = 0;
        d->mem_req = 0;
        d->b_we = 0;
        d->eval();
    }
    ~Bench() {
        d->final();
        delete d;
    }
    void clock() {
        d->clk = 1;
        d->eval();
        d->clk = 0;
        d->eval();
        n++;
    }
};

}  // namespace

int main(int argc, char** argv) {
    uint64_t seed = 1;
    uint32_t requests = 20000;
    for (int i = 1; i < argc; i++) {
        if (!std::strcmp(argv[i], "--seed") && i + 1 < argc) seed = std::strtoull(argv[++i], nullptr, 0);
        else if (!std::strcmp(argv[i], "--requests") && i + 1 < argc)
            requests = uint32_t(std::strtoul(argv[++i], nullptr, 0));
        else if (argv[i][0] == '+') continue;  // Verilator arguments
        else {
            std::fprintf(stderr, "usage: tb_ks10_gmem [--seed N] [--requests N]\n");
            return 2;
        }
    }
    Rng rng(seed);
    Bench b;
    std::vector<uint64_t> ref(WORDS, FILL_WORD & WORD_MASK);
    uint64_t counts[2] = {0, 0};  // reads, writes

    // Port B at power on: the fill word, first and last word.
    for (uint32_t a : {0u, uint32_t(WORDS) - 1}) {
        b.d->b_addr = a;
        b.clock();
        if (b.d->b_rdata != ref[a]) FAIL("port B word %o at power on: %09" PRIx64, a, uint64_t(b.d->b_rdata));
    }

    for (uint32_t k = 0; k < requests; k++) {
        // Idle clocks with port B accesses between requests. Without a
        // request, port A gives no answer.
        for (uint32_t g = rng.below(4); g > 0; g--) {
            b.d->eval();
            if (b.d->mem_ack) FAIL("seed %" PRIu64 ": an answer without a request", seed);
            uint32_t a = rng.below(WORDS);
            b.d->b_addr = a;
            if (rng.below(2)) {
                uint64_t w = rng.next() & WORD_MASK;
                b.d->b_we = 1;
                b.d->b_wdata = w;
                b.clock();
                b.d->b_we = 0;
                ref[a] = w;
            } else {
                b.clock();
                if (b.d->b_rdata != ref[a])
                    FAIL("seed %" PRIu64 ": port B word %o: %09" PRIx64 ", expected %09" PRIx64, seed, a,
                         uint64_t(b.d->b_rdata), ref[a]);
            }
        }
        // A request of port A. Addresses: mostly anywhere in the memory,
        // and near its end.
        uint32_t addr = rng.below(8) == 0 ? WORDS - 1 - rng.below(4) : rng.below(WORDS);
        bool we = rng.below(2);
        uint32_t wait = rng.below(3) ? 0 : rng.below(16);
        uint64_t wdata = rng.next() & WORD_MASK;
        uint32_t expect = we ? 1 + wait : 4 + wait;
        b.d->wait_clocks = wait;
        b.d->mem_req = 1;
        b.d->mem_we = we;
        b.d->mem_address = addr;
        b.d->mem_wdata = wdata;
        b.d->eval();
        if (b.d->mem_ack) FAIL("seed %" PRIu64 ": an answer in the clock of the request", seed);
        uint32_t clocks = 0;
        for (;;) {
            b.clock();
            clocks++;
            if (b.d->mem_ack) break;
            if (clocks > 64) FAIL("seed %" PRIu64 ": no answer to the request at %o", seed, addr);
        }
        if (clocks != expect)
            FAIL("seed %" PRIu64 ": the %s of word %o with %u wait clocks: the answer %u clocks after the "
                 "request, not %u",
                 seed, we ? "write" : "read", addr, wait, clocks, expect);
        if (!we) {
            uint64_t want = ref[addr];
            if (b.d->mem_rdata != want)
                FAIL("seed %" PRIu64 ": read of word %o: %09" PRIx64 ", expected %09" PRIx64, seed, addr,
                     uint64_t(b.d->mem_rdata), want);
        }
        if (we) ref[addr] = wdata;
        counts[we ? 1 : 0]++;
        // The request stays 1 in the clock of the answer (ks10_seq); the
        // memory takes no request in that clock.
        b.clock();
        b.d->mem_req = 0;
        b.d->eval();
        if (b.d->mem_ack) FAIL("seed %" PRIu64 ": a second answer", seed);
    }
    // All words through port B at the end.
    for (uint32_t a = 0; a < WORDS; a++) {
        b.d->b_addr = a;
        b.clock();
        if (b.d->b_rdata != ref[a])
            FAIL("seed %" PRIu64 ": port B word %o at the end: %09" PRIx64 ", expected %09" PRIx64, seed, a,
                 uint64_t(b.d->b_rdata), ref[a]);
    }
    std::printf("tb_ks10_gmem seed %" PRIu64 ": %u requests (%" PRIu64 " reads, %" PRIu64
                " writes), all answers in time, %" PRIu64 " clocks\n",
                seed, requests, counts[0], counts[1], b.n);
    return 0;
}
