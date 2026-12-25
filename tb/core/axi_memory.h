// The memory of the PS behind the port S_AXI_HP0, for the testbenches of
// rtl/core/.
//
// The memory gives the worst order that AXI permits: a read takes its words when
// the port accepts the address, and a write changes the memory only at its
// answer. The times are those of the board, or random.
#pragma once

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <deque>
#include <random>
#include <utility>

class AxiMemory {
public:
    // `words` words of 64 bits at the byte address `base`.
    AxiMemory(uint64_t* mem, uint32_t words, uint32_t base, uint64_t seed) : rng(seed), mem_(mem), words_(words), base_(base) {}

    // The chances of 256 that the port makes a read and a write wait. If both are
    // 0, the times are those of the board.
    void chances(unsigned read, unsigned write) {
        pr_ = read;
        pw_ = write;
    }

    // The inputs of the design for this clock, before the evaluation.
    template <class Top>
    void drive(Top& top) {
        const bool board = pr_ == 0 && pw_ == 0;
        // The first beat of a read comes 19 clocks after its address
        // (docs/mem-path-experiment.md, B1), the answer of a write 12 clocks
        // after it (B2), and one write starts in 2 clocks (M2b).
        top.arready = beats_.empty() && (board || !chance(pr_));
        beat_ = !beats_.empty() && wait_ == 0 && (board || !chance(pr_));
        top.rvalid = beat_;
        top.rdata = beat_ ? beats_.front() : rng();
        top.rlast = beat_ && beats_.size() == 1;
        // An error on the port, with any data.
        top.rresp = beat_ && !board && rng() % 1024 == 0 ? 2 : 0;
        if (top.rresp) top.rdata = rng() & 0x7FFFFFFFFFF;
        top.awready = board ? now_ % 2 == 0 : !chance(pw_);
        top.wready = board ? now_ % 2 == 0 : !chance(pw_);
        answer_ = !aw_.empty() && !w_.empty() && aw_.front().second <= now_;
        top.bvalid = answer_;
    }

    // What the port takes at the clock edge, after the evaluation.
    template <class Top>
    void take(const Top& top) {
        const bool board = pr_ == 0 && pw_ == 0;
        if (wait_) wait_--;
        if (beat_) beats_.pop_front();
        if (top.arvalid && top.arready) {
            const uint32_t a = word(top.araddr);
            for (uint32_t k = 0; k < 8; k++) beats_.push_back(mem_[(a & ~7u) | ((a + k) & 7)]);
            wait_ = board ? 17 : chance(pr_) ? rng() % 40 : 0;
        }
        if (answer_) {
            mem_[aw_.front().first] = w_.front();
            aw_.pop_front();
            w_.pop_front();
        }
        if (top.awvalid && top.awready) aw_.emplace_back(word(top.awaddr), now_ + (board ? 11 : chance(pw_) ? rng() % 60 : 1));
        if (top.wvalid && top.wready) w_.push_back(top.wdata);
        now_++;
    }

    // Each store is in the memory, and no read is in progress.
    template <class Top>
    bool quiet(const Top& top) const {
        return beats_.empty() && aw_.empty() && w_.empty() && !top.arvalid && !top.awvalid && !top.wvalid;
    }

    std::mt19937_64 rng;

private:
    bool chance(unsigned p) { return (rng() & 255) < p; }

    uint32_t word(uint32_t a) const {
        if (a < base_ || (a - base_) >> 3 >= words_ || a & 7) {
            std::printf("a bad address on the port: %x\n", a);
            std::exit(1);
        }
        return (a - base_) >> 3;
    }

    uint64_t* mem_;
    uint32_t words_, base_;
    std::deque<uint64_t> beats_;
    std::deque<std::pair<uint32_t, uint64_t>> aw_;  // the word, and the earliest clock of the answer
    std::deque<uint64_t> w_;
    unsigned pr_ = 0, pw_ = 0, wait_ = 0;
    uint64_t now_ = 0;
    bool beat_ = false, answer_ = false;
};
