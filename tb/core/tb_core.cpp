// The testbench of the pipelined core with its memory bridge
// (rtl/core/pdp10_cpu.sv): a memory of 1 Mi words behind an AXI port; the core
// knows that it has only 512 Ki. emu/ks10-cosim runs it as a child process,
// gives it the programs, and compares its records with ks10-core-soft.
//
// The memory gives the worst order that AXI permits: a read takes its words when
// the port accepts the address, and a write changes the memory only at its
// answer.
//
// The protocol is lines of text; each number is hexadecimal:
//
//   m ADDR WORD    write a word of the memory, with its check bits
//                  (docs/memory-word.md)
//   r ADDR         the answer is one line with a word of the memory
//   s K WORD       write the state K: 0 to 7F the ACs of the 8 blocks, 80 and
//                  up the ST_* of rtl/core/pdp10_pkg.sv
//   g N PR PW MAX  run until N records are done, then stop at the next
//                  boundary. PR and PW are the chances of 256 that the memory
//                  makes a read and a write wait, for a random time. If both
//                  are 0, the times are those of the board. The answer is one line for each
//                  record, and then "e CAUSE CLOCKS": CAUSE is i for an
//                  instruction or an interrupt that the logic does not have, r
//                  for the request, t for no stop in MAX clocks or no record in 5000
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
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <deque>
#include <memory>
#include <random>
#include <vector>

#include "Vpdp10_cpu.h"
#include "verilated.h"

namespace {

constexpr uint32_t BASE = 0x10000000;
constexpr uint32_t WORDS = 1u << 20;

class Bench {
public:
    explicit Bench(uint64_t seed) : rng_(seed), mem_(WORDS) {
        // The core must not use the words that the memory does not have.
        for (size_t a = WORDS / 2; a < mem_.size(); a++) mem_[a] = rng_();
        top_.mem_pages = WORDS / 2 / 512;
        top_.base = BASE;
        top_.rst = 1;
        top_.rst_mem = 1;
        clock();
        clock();
        top_.rst = 0;
        top_.rst_mem = 0;
        top_.run = 1;
        settle();
    }

    uint64_t read(uint32_t a) const { return mem_[a % WORDS]; }

    // As the PS: the core is stopped, and its cache must lose the line.
    void write(uint32_t a, uint64_t v) {
        a %= WORDS;
        mem_[a] = v;
        if (changed_.empty() || changed_.back() >> 3 != a >> 3) changed_.push_back(a);
    }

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

    void go(uint64_t n, unsigned pr, unsigned pw, uint64_t max) {
        pr_ = std::min(pr, 224u);
        pw_ = std::min(pw, 224u);
        clear();
        records_ = 0;
        top_.run = n != 0;
        top_.start = 1;
        clock();
        top_.start = 0;
        clocks_ = 0;
        last_ = 0;
        flags_ = state(0x81) >> 23;
        while (!top_.stopped && clocks_ < max && clocks_ - last_ < 5000) {
            clock();
            clocks_++;
            if (records_ >= n) top_.run = 0;
        }
        std::printf("e %c %lx\n", !top_.stopped ? 't' : top_.stop_instr ? 'i' : 'r', clocks_);
        if (!top_.stopped) {
            top_.rst = 1;
            clock();
            top_.rst = 0;
            settle();
            if (top_.stop_instr) std::printf("the reset does not stop the core\n");
        }
    }

private:
    // The bridge ends its work.
    void settle() {
        top_.eval();
        for (int k = 0; !top_.stopped; k++) {
            if (k > 5000) {
                std::printf("the memory bridge does not stop\n");
                std::exit(1);
            }
            clock();
        }
    }

    // Clear the lines that `write` changed, as ranges. If the memory waits at
    // random, sometimes clear all.
    void clear() {
        std::sort(changed_.begin(), changed_.end());
        if (pr_ + pw_ != 0 && rng_() % 64 == 0) {
            clear(rng_() % WORDS, 1024);
        } else {
            for (size_t k = 0; k < changed_.size();) {
                const uint32_t first = changed_[k] >> 3;
                uint32_t n = 1;
                while (++k < changed_.size() && changed_[k] >> 3 <= first + n && n < 1024) n = (changed_[k] >> 3) - first + 1;
                clear(changed_[k - 1] & 7 | first << 3, n);
            }
        }
        changed_.clear();
    }

    void clear(uint32_t a, unsigned lines) {
        top_.clr = 1;
        top_.clr_a = a;
        top_.clr_n = lines;
        clock();
        top_.clr = 0;
        settle();
    }

    bool chance(unsigned p) { return (rng_() & 255) < p; }

    uint32_t word(uint32_t a) {
        if (a < BASE || (a - BASE) >> 3 >= WORDS / 2 || a & 7) {
            std::printf("a bad address on the port: %x\n", a);
            std::exit(1);
        }
        return (a - BASE) >> 3;
    }

    // One clock of the port, with the inputs for this clock.
    void clock() {
        const bool board = pr_ == 0 && pw_ == 0;
        // The first beat of a read comes 19 clocks after its address
        // (docs/mem-path-experiment.md, B1), the answer of a write 12 clocks
        // after it (B2), and one write starts in 2 clocks (M2b).
        top_.clk = 0;
        top_.arready = beats_.empty() && (board || !chance(pr_));
        const bool beat = !beats_.empty() && wait_ == 0 && (board || !chance(pr_));
        top_.rvalid = beat;
        top_.rdata = beat ? beats_.front() : rng_();
        top_.rlast = beat && beats_.size() == 1;
        // An error on the port, with any data.
        top_.rresp = beat && !board && rng_() % 1024 == 0 ? 2 : 0;
        if (top_.rresp) top_.rdata = rng_() & 0x7FFFFFFFFFF;
        top_.awready = board ? now_ % 2 == 0 : !chance(pw_);
        top_.wready = board ? now_ % 2 == 0 : !chance(pw_);
        const bool answer = !aw_.empty() && !w_.empty() && aw_.front().second <= now_;
        top_.bvalid = answer;
        top_.eval();
        const bool ar = top_.arvalid && top_.arready, aw = top_.awvalid && top_.awready, w = top_.wvalid && top_.wready;
        const uint32_t ara = top_.araddr, awa = top_.awaddr;
        const uint64_t wd = top_.wdata;
        if (top_.rec_valid && !top_.rst) record();
        top_.clk = 1;
        top_.eval();
        if (wait_) wait_--;
        if (beat) beats_.pop_front();
        if (ar) {
            const uint32_t a = word(ara);
            for (uint32_t k = 0; k < 8; k++) beats_.push_back(mem_[(a & ~7u) | ((a + k) & 7)]);
            wait_ = board ? 17 : chance(pr_) ? rng_() % 40 : 0;
        }
        if (answer) {
            mem_[aw_.front().first] = w_.front();
            aw_.pop_front();
            w_.pop_front();
        }
        if (aw) aw_.emplace_back(word(awa), now_ + (board ? 11 : chance(pw_) ? rng_() % 60 : 1));
        if (w) w_.push_back(wd);
        now_++;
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
    std::vector<uint32_t> changed_;
    std::deque<uint64_t> beats_;
    std::deque<std::pair<uint32_t, uint64_t>> aw_;  // the word, and the earliest clock of the answer
    std::deque<uint64_t> w_;
    unsigned pr_ = 0, pw_ = 0, wait_ = 0;
    uint64_t now_ = 0, records_ = 0, clocks_ = 0, last_ = 0, flags_ = 0;
    Vpdp10_cpu top_;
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
            b.write(p, q);
        } else if (line[0] == 'r' && n == 1) {
            std::printf("%lx\n", static_cast<unsigned long>(b.read(p)));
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
            for (uint64_t a = 0; a < p; a++) std::printf("%lx\n", static_cast<unsigned long>(b.read(a)));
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
