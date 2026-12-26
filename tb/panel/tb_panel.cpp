// The testbench of the front panel in the PL (rtl/panel/). It drives the lamps,
// decodes the TMDS characters as a monitor does, and checks them and the video
// mode.
//
//   tb_panel LAMPS BRIGHTNESS PICTURE
//
// LAMPS is a text file with one line for each lamp: PERIOD ON. The lamp is on
// for the first ON clocks of each PERIOD clocks. The program writes the
// brightness that the picture shows to BRIGHTNESS (one number for each lamp),
// and the last picture to PICTURE, as a PPM file. The test of emu/ks10-panel
// compares both.
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <string>
#include <vector>

#include "Vpanel_sim.h"
#include "Vpanel_sim___024root.h"
#include "verilated.h"

namespace {

// The video mode: CEA-861-D, table 3, 1280x720p at 60 Hz.
constexpr int H_ACTIVE = 1280, H_FRONT = 110, H_SYNC = 40, H_TOTAL = 1650;
constexpr int V_ACTIVE = 720, V_FRONT = 5, V_SYNC = 5, V_TOTAL = 750;

[[noreturn]] void fail(const std::string& text) {
    fprintf(stderr, "tb_panel: %s\n", text.c_str());
    exit(1);
}

void check(bool ok, const std::string& text) {
    if (!ok) fail(text);
}

struct Pixel {
    bool de;
    int c;       // the control bits
    uint8_t d;
};

// The decoder of DVI 1.0, figure 3-6, for one channel. It also encodes the result
// again, by the steps of figure 3-5, and compares.
class Channel {
public:
    Pixel decode(uint32_t q) {
        static constexpr std::array<uint32_t, 4> control = {0b1101010100, 0b0010101011, 0b0101010100, 0b1010101011};
        for (int k = 0; k < 4; k++)
            if (q == control[k]) {
                balance_ = 0;
                started_ = true;
                return {false, k, 0};
            }
        uint32_t m = q & 0xff;
        if (q >> 9 & 1) m ^= 0xff;
        uint8_t d = m & 1;
        for (int k = 1; k < 8; k++) {
            uint32_t b = (m >> k ^ m >> (k - 1)) & 1;
            if (!(q >> 8 & 1)) b ^= 1;
            d |= b << k;
        }
        // The test starts in a line, whose balance is not known.
        if (started_) check(encode(d) == q, "a character is not that of the encoder");
        return {true, 0, d};
    }

private:
    uint32_t encode(uint32_t d) {
        const int n = __builtin_popcount(d);
        const bool by_xnor = n > 4 || (n == 4 && (d & 1) == 0);
        uint32_t m = d & 1;
        for (int k = 1; k < 8; k++) {
            uint32_t b = (m >> (k - 1) ^ d >> k) & 1;
            m |= (by_xnor ? !b : b) << k;
        }
        const uint32_t x = by_xnor ? 0 : 1;  // bit 8
        const int more = 2 * __builtin_popcount(m) - 8;
        const bool inverts = balance_ == 0 || more == 0 ? x == 0 : (balance_ > 0) == (more > 0);
        const uint32_t q = uint32_t(inverts) << 9 | x << 8 | (inverts ? m ^ 0xff : m);
        // The count of the figure is the difference of all ones and zeros.
        balance_ += 2 * __builtin_popcount(q) - 10;
        return q;
    }
    int balance_ = 0;
    bool started_ = false;
};

}  // namespace

int main(int argc, char** argv) {
    check(argc == 4, "usage: tb_panel LAMPS BRIGHTNESS PICTURE");
    std::vector<std::pair<int, int>> lamps;
    std::ifstream in(argv[1]);
    for (int p, n; in >> p >> n;) lamps.push_back({p, n});
    const int count = int(lamps.size());

    Vpanel_sim top;
    top.rst = top.pix_rst = 1;
    top.a = 0;
    std::array<Channel, 3> channels;
    std::vector<uint8_t> rgb(3 * H_ACTIVE * V_ACTIVE);
    std::vector<int> bright(count);

    // The clocks are 100 MHz and 74.25 MHz: in units of 1 / 29.7 ns, the
    // half periods are 148.5 and 200, so 297 and 400 of half a unit.
    int64_t now = 0, next_clk = 297, next_pix = 400;
    uint64_t clk = 0, pix = 0;
    // The position after the last start of a picture: the first pixel.
    int h = -1, v = -1, pictures = 0;
    bool old_de = false, old_hs = false, old_vs = false, started = false;
    uint64_t last_hs = 0, last_vs = 0, hs_rise = 0, vs_rise = 0;
    int lines = 0;

    // The first picture has the brightness before the end of the filter: the
    // time constant is 256 x 181 clocks = 0.46 ms, and a picture has 16.7 ms.
    while (pictures < 2) {
        now = std::min(next_clk, next_pix);
        if (now == next_clk) {
            top.clk = !top.clk;
            next_clk += 297;
            if (!top.clk) {
                for (int k = 0; k < count; k++) {
                    const bool on = int(clk % lamps[k].first) < lamps[k].second;
                    // Lamp 0 is the left bit.
                    const int bit = count - 1 - k;
                    auto& w = top.lamps[bit / 32];
                    w = (w & ~(1u << bit % 32)) | uint32_t(on) << bit % 32;
                }
                clk++;
            }
        }
        if (now != next_pix) {
            top.eval();
            continue;
        }
        next_pix += 400;
        top.pix_clk = !top.pix_clk;
        top.eval();
        if (!top.pix_clk) continue;
        if (++pix == 8) top.rst = top.pix_rst = 0;
        if (pix < 64) continue;

        std::array<Pixel, 3> px;
        for (int k = 0; k < 3; k++) px[k] = channels[k].decode(top.tmds[k]);
        check(px[0].de == px[1].de && px[0].de == px[2].de, "the channels differ in the data enable");
        const bool de = px[0].de;
        const bool hs = de ? old_hs : px[0].c & 1, vs = de ? old_vs : px[0].c >> 1 & 1;
        check(de || (px[1].c == 0 && px[2].c == 0), "control bits in channel 1 or 2");
        if (hs && !old_hs) {
            if (last_hs) check(pix - last_hs == H_TOTAL, "the length of a line");
            last_hs = hs_rise = pix;
        }
        if (!hs && old_hs) check(pix - hs_rise == H_SYNC, "the width of the horizontal sync");
        if (vs && !old_vs) {
            check(pix == hs_rise, "the vertical sync does not start with the horizontal one");
            if (last_vs) check(pix - last_vs == uint64_t(H_TOTAL) * V_TOTAL, "the length of a picture");
            last_vs = vs_rise = pix;
            if (started) {
                check(lines == V_ACTIVE, "the number of lines");
                pictures++;
            }
            started = true;
            lines = 0;
            v = -1;
        }
        if (!vs && old_vs) check(pix - vs_rise == uint64_t(H_TOTAL) * V_SYNC, "the width of the vertical sync");
        if (de && !old_de) {
            h = 0;
            v++;
            // The picture that starts has these values until its end.
            if (v == 0)
                for (int k = 0; k < count; k++) bright[k] = top.rootp->panel_sim__DOT__brightness__DOT__shown[k];
            if (started) {
                lines++;
                const uint64_t first = uint64_t(H_TOTAL) * (V_TOTAL - V_ACTIVE - V_FRONT) + H_TOTAL - H_ACTIVE - H_FRONT;
                check(pix - last_vs == first + uint64_t(H_TOTAL) * v, "the start of a line");
            }
        }
        if (!de && old_de && started) check(h == H_ACTIVE, "the pixels of a line");
        if (de) {
            if (started && v < V_ACTIVE && h < H_ACTIVE)
                for (int k = 0; k < 3; k++) rgb[3 * (v * H_ACTIVE + h) + k] = px[2 - k].d;
            h++;
        }
        old_de = de;
        old_hs = hs;
        old_vs = vs;
    }
    std::ofstream out(argv[2]);
    for (int k = 0; k < count; k++) out << bright[k] << "\n";
    std::ofstream ppm(argv[3], std::ios::binary);
    ppm << "P6\n1280 720\n255\n";
    ppm.write(reinterpret_cast<const char*>(rgb.data()), std::streamsize(rgb.size()));
    return 0;
}
