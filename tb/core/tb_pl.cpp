// The testbench of the core with its registers (rtl/core/pdp10_pl.sv). The PS
// program runs it as a child process (emu/plio/src/sim.rs has the protocol) and
// drives it as the board.
//
//   tb_pl MEMORY [SEED]
//
// The file MEMORY is the memory of the PS from the byte address BASE on. The PS
// program has a mapping of the same file.
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

#include "Vpdp10_pl.h"
#include "axi_memory.h"
#include "regmap.h"
#include "verilated.h"

namespace {

class Bench {
public:
    Bench(uint64_t* mem, uint32_t words, uint64_t seed) : port_(mem, words, CORE_HP_BASE, seed) {
        top_.rst = 1;
        for (int k = 0; k < 4; k++) clock();
        top_.rst = 0;
        clock();
    }

    uint32_t read(uint32_t a) {
        top_.s_araddr = a;
        top_.s_arid = 5;
        top_.s_arlen = 0;
        top_.s_arvalid = 1;
        wait(top_.s_arready);
        top_.s_arvalid = 0;
        top_.s_rready = 1;
        uint32_t v = 0;
        wait(top_.s_rvalid, [&] { v = top_.s_rdata; });
        top_.s_rready = 0;
        return v;
    }

    void write(uint32_t a, uint32_t v) {
        top_.s_awaddr = a;
        top_.s_awid = 9;
        top_.s_awvalid = 1;
        wait(top_.s_awready);
        top_.s_awvalid = 0;
        top_.s_wdata = v;
        top_.s_wlast = 1;
        top_.s_wvalid = 1;
        wait(top_.s_wready);
        top_.s_wvalid = 0;
        top_.s_bready = 1;
        wait(top_.s_bvalid);
        top_.s_bready = 0;
    }

    // Clock until the interrupt, which the PS program must have on.
    uint32_t run(uint64_t clocks) {
        while (clocks-- && !top_.irq) clock();
        return read(CORE_STATUS_OFFSET);
    }

private:
    // One clock at which `ready` is 1, after the clocks before it.
    template <class F = void (*)()>
    void wait(const uint8_t& ready, F f = [] {}) {
        for (int k = 0; k < 10000; k++) {
            top_.clk = 0;
            port_.drive(top_);
            top_.eval();
            const bool done = ready;
            if (done) f();
            edge();
            if (done) return;
        }
        std::fprintf(stderr, "tb_pl: no answer on the register port\n");
        std::exit(1);
    }

    void clock() {
        top_.clk = 0;
        port_.drive(top_);
        top_.eval();
        edge();
    }

    void edge() {
        port_.take(top_);
        top_.clk = 1;
        top_.eval();
    }

    AxiMemory port_;
    Vpdp10_pl top_;
};

}  // namespace

int main(int argc, char** argv) {
    Verilated::commandArgs(argc, argv);
    const int f = argc > 1 ? open(argv[1], O_RDWR) : -1;
    struct stat st;
    if (f < 0 || fstat(f, &st) != 0) {
        std::fprintf(stderr, "usage: tb_pl MEMORY [SEED]\n");
        return 2;
    }
    void* m = mmap(nullptr, st.st_size, PROT_READ | PROT_WRITE, MAP_SHARED, f, 0);
    if (m == MAP_FAILED) {
        std::perror("tb_pl: mmap");
        return 2;
    }
    Bench b(static_cast<uint64_t*>(m), st.st_size / 8, argc > 2 ? std::strtoull(argv[2], nullptr, 10) : 1);
    char line[256];
    while (std::fgets(line, sizeof line, stdin)) {
        unsigned long p = 0, q = 0;
        const int n = std::sscanf(line + 1, "%lx %lx", &p, &q);
        if (line[0] == 'r' && n == 1) {
            std::printf("%x\n", b.read(p));
        } else if (line[0] == 'R' && n == 2) {
            for (unsigned long k = 0; k < q; k++) std::printf("%x%c", b.read(p + 4 * k), k + 1 == q ? '\n' : ' ');
        } else if (line[0] == 'w' && n == 2) {
            b.write(p, q);
            continue;
        } else if (line[0] == 'c' && n == 1) {
            std::printf("%x\n", b.run(p));
        } else if (line[0] == 'q') {
            return 0;
        } else {
            std::fprintf(stderr, "tb_pl: bad line: %s", line);
            return 2;
        }
        std::fflush(stdout);
    }
    return 0;
}
