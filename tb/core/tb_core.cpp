// The testbench of the pipelined core (rtl/core/pdp10_core.sv): a memory of
// 1 Mi words with random latency; the core knows that it has only 512 Ki. emu/ks10-cosim runs it as a child
// process, gives it the programs, and compares its records with
// ks10-core-soft.
//
// The protocol is lines of text; each number is hexadecimal:
//
//   m ADDR WORD    write a word of the memory
//   r ADDR         the answer is one line with a word of the memory
//   s K WORD       write the state K: 0 to 7F the ACs of the 8 blocks, 80 and
//                  up the ST_* of rtl/core/pdp10_pkg.sv
//   g N PF PD MAX  run until N records are done, then stop at the next
//                  boundary. PF and PD are the chances of 256 that a fetch
//                  and a read of data wait. The answer is one line for each
//                  record, and then "e CAUSE CLOCKS": CAUSE is i for an
//                  instruction or an interrupt that the logic does not have, r
//                  for the request, t for no stop in MAX clocks or no record in 2000
//                  clocks. After t, the core has a reset.
//   x              the answer is one line with the 141 values of the state
//   d N            the answer is one line for each of the first N words of the
//                  memory
//   q              end
//
// A record is one pass of an instruction: r PC WORD NEXT FLAGS KINDS E EVAL
// ACN ACVAL CLOCK. CLOCK is the clock of W, from the start of the run. KINDS
// has bit 0 for a write of the memory at E, bit 1 for a write of the AC at E,
// bit 2 for a write of an AC, bit 3 for the last pass, bit 4 for an interrupt
// or a trap in place of the instruction, bit 5 if the AC at E is one of the
// previous block. E is a physical address. A pass before the last
// one has a record only if it changes something.
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <random>
#include <vector>

#include "Vpdp10_core.h"
#include "verilated.h"

namespace {

// One read port: the word at the clock edge of the access, after a random
// number of clocks. Before that, the data is garbage.
struct Port {
    uint64_t word = 0;
    unsigned wait = 0;
};

class Bench {
public:
    explicit Bench(uint64_t seed) : rng_(seed), mem_(1u << 20) {
        // The core must not use the words that the memory does not have.
        for (size_t a = 1u << 19; a < mem_.size(); a++) mem_[a] = garbage();
        top_.mem_pages = 1024;
        top_.rst = 1;
        clock();
        clock();
        top_.rst = 0;
        top_.run = 1;
    }

    std::vector<uint64_t>& memory() { return mem_; }

    void state(unsigned k, uint64_t v) {
        top_.st_we = 1;
        top_.st_a = k;
        top_.st_d = v;
        clock();
        top_.st_we = 0;
    }

    uint64_t state(unsigned k) {
        top_.st_a = k;
        top_.eval();
        return top_.st_q;
    }

    void go(uint64_t n, unsigned pf, unsigned pd, uint64_t max) {
        pf_ = pf;
        pd_ = pd;
        records_ = 0;
        top_.run = n != 0;
        top_.start = 1;
        clock();
        top_.start = 0;
        clocks_ = 0;
        last_ = 0;
        flags_ = state(0x81) >> 23;
        while (!top_.stopped && clocks_ < max && clocks_ - last_ < 2000) {
            clock();
            clocks_++;
            if (records_ >= n) top_.run = 0;
        }
        std::printf("e %c %lx\n", !top_.stopped ? 't' : top_.stop_instr ? 'i' : 'r', clocks_);
        if (!top_.stopped) {
            top_.rst = 1;
            clock();
            top_.rst = 0;
            top_.eval();
            if (!top_.stopped || top_.stop_instr) std::printf("the reset does not stop the core\n");
        }
    }

private:
    uint64_t garbage() { return rng_() & 0xFFFFFFFFFull; }

    void drive(Port& p, uint8_t& ok, QData& d) {
        ok = p.wait == 0;
        d = ok ? p.word : garbage();
    }

    void start(Port& p, uint32_t a, unsigned chance) {
        p.word = mem_[a];
        p.wait = (rng_() & 255) < chance ? 1 + rng_() % 8 : 0;
    }

    void clock() {
        top_.clk = 0;
        drive(fetch_, top_.im_ok, top_.im_d);
        drive(data_, top_.dm_ok, top_.dm_d);
        top_.eval();
        bool im = top_.im_en, dm = top_.dm_en;
        uint32_t ia = top_.im_a, da = top_.dm_a;
        if (top_.rec_valid && !top_.rst) record();
        // The write is first: a read at the same edge gives the new word.
        if (top_.wm_en && !top_.rst) mem_[top_.wm_a] = top_.wm_d;
        top_.clk = 1;
        top_.eval();
        if (fetch_.wait) fetch_.wait--;
        if (data_.wait) data_.wait--;
        if (im) start(fetch_, ia, pf_);
        if (dm) start(data_, da, pd_);
    }

    // The fields of record_t (rtl/core/pdp10_pkg.sv), from the first one.
    void record() {
        int at = 187;
        auto take = [&](int bits) {
            uint64_t v = 0;
            for (at -= bits; bits--;) v = v << 1 | (top_.rec[(at + bits) / 32] >> ((at + bits) % 32) & 1);
            return static_cast<unsigned long>(v);
        };
        unsigned long last = take(1), ev = take(1), pc = take(18), word = take(36), next = take(18), flags = take(13), mem = take(1),
                      e_ac = take(1), prev = take(1), e = take(20), e_val = take(36), ac = take(1), ac_n = take(4), ac_val = take(36);
        records_ += last;
        bool same = flags == flags_;
        flags_ = flags;
        if (!last && !mem && !e_ac && !ac && same) return;
        // An LUUO whose instruction is an LUUO writes at 40 again and again.
        if (last || e != 040) last_ = clocks_;
        std::printf("r %lx %lx %lx %lx %lx %lx %lx %lx %lx %lx\n", pc, word, next, flags, mem | e_ac << 1 | ac << 2 | last << 3 | ev << 4 | prev << 5, e, e_val,
                    ac_n, ac_val, clocks_);
    }

    std::mt19937_64 rng_;
    std::vector<uint64_t> mem_;
    Port fetch_, data_;
    unsigned pf_ = 0, pd_ = 0;
    uint64_t records_ = 0, clocks_ = 0, last_ = 0, flags_ = 0;
    Vpdp10_core top_;
};

}  // namespace

int main(int argc, char** argv) {
    Verilated::commandArgs(argc, argv);
    Bench b(argc > 1 ? std::strtoull(argv[1], nullptr, 10) : 1);
    char line[256];
    while (std::fgets(line, sizeof line, stdin)) {
        unsigned long p = 0, q = 0, r = 0, s = 0;
        int n = std::sscanf(line + 1, "%lx %lx %lx %lx", &p, &q, &r, &s);
        if (line[0] == 'm' && n == 2) {
            b.memory()[p & 0xFFFFF] = q;
        } else if (line[0] == 'r' && n == 1) {
            std::printf("%lx\n", static_cast<unsigned long>(b.memory()[p & 0xFFFFF]));
            std::fflush(stdout);
        } else if (line[0] == 's' && n == 2) {
            b.state(p, q);
        } else if (line[0] == 'g' && n == 4) {
            b.go(p, q, r, s);
            std::fflush(stdout);
        } else if (line[0] == 'x') {
            for (unsigned k = 0; k < 141; k++) std::printf("%lx%c", static_cast<unsigned long>(b.state(k)), k == 140 ? '\n' : ' ');
            std::fflush(stdout);
        } else if (line[0] == 'd' && n == 1) {
            for (uint64_t a = 0; a < p; a++) std::printf("%lx\n", static_cast<unsigned long>(b.memory()[a & 0xFFFFF]));
            std::fflush(stdout);
        } else if (line[0] == 'q') {
            return 0;
        } else {
            std::fprintf(stderr, "tb_core: bad line: %s", line);
            return 2;
        }
    }
    return 0;
}
