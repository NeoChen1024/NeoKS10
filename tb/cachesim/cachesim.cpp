// The cache model of Part A of docs/mem-path-experiment.md.
//
// Input: a trace of the main memory cycles of the processor, as
// emu/ks10-core-uop/examples/mem_trace.rs writes it. Each entry is 8
// bytes, least significant byte first: the word address in bits 0 to 21,
// the kind in bits 22 and 23 (0 read, 1 instruction fetch, 2 write of the
// processor, 3 write of a device), the instruction count in bits 24 to 63.
//
// The model of the PL cache (archive/ucode-core/docs/pl-core.md, "Memory"):
//   - A read of the processor (kinds 0 and 1) that misses loads the line.
//   - A write of the processor is write-through: it updates a line that
//     holds the word and allocates no line.
//   - A write of a device is a write of the PS: the PS invalidates the
//     line that holds the word.
//   - Replacement in a set: least recently used.
//
// Usage: cachesim TRACE     prints the results as text
//        cachesim --test    runs the tests of the model; exit status 1 if
//                           one fails
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <map>
#include <string>
#include <unordered_set>
#include <vector>

namespace {

enum Kind { READ = 0, FETCH = 1, WRITE = 2, DEVICE = 3 };

struct Entry {
    uint64_t count;
    int kind;
    uint32_t addr;
};

Entry decode(uint64_t e) {
    return Entry{e >> 24, static_cast<int>((e >> 22) & 3), static_cast<uint32_t>(e & 0x3FFFFF)};
}

uint64_t encode(uint64_t count, int kind, uint32_t addr) {
    return count << 24 | static_cast<uint64_t>(kind) << 22 | (addr & 0x3FFFFF);
}

class Cache {
public:
    // size and line in words; ways 1 or more.
    Cache(uint32_t size, uint32_t line, uint32_t ways)
        : line_(line), ways_(ways), sets_(size / line / ways),
          tag_(sets_ * ways, ~0u), age_(sets_ * ways, 0) {}

    // A read of the processor. Returns true for a hit.
    bool read(uint32_t addr) {
        uint32_t ln = addr / line_, set = ln % sets_;
        int w = find(set, ln);
        reads_++;
        if (w >= 0) {
            touch(set, w);
            return true;
        }
        misses_++;
        // Fill the least recently used way (an empty way has age 0).
        uint32_t victim = 0;
        for (uint32_t k = 1; k < ways_; k++)
            if (age_[set * ways_ + k] < age_[set * ways_ + victim]) victim = k;
        tag_[set * ways_ + victim] = ln;
        touch(set, victim);
        return false;
    }

    // A write of the processor: write-through, no allocation.
    void write(uint32_t addr) {
        uint32_t ln = addr / line_, set = ln % sets_;
        int w = find(set, ln);
        if (w >= 0) touch(set, w);
    }

    // A write of a device: the line is invalid.
    void invalidate(uint32_t addr) {
        uint32_t ln = addr / line_, set = ln % sets_;
        int w = find(set, ln);
        if (w >= 0) {
            tag_[set * ways_ + w] = ~0u;
            age_[set * ways_ + w] = 0;
        }
    }

    uint64_t reads() const { return reads_; }
    uint64_t misses() const { return misses_; }

private:
    int find(uint32_t set, uint32_t ln) const {
        for (uint32_t k = 0; k < ways_; k++)
            if (tag_[set * ways_ + k] == ln) return static_cast<int>(k);
        return -1;
    }
    void touch(uint32_t set, uint32_t w) { age_[set * ways_ + w] = ++clock_; }

    uint32_t line_, ways_, sets_;
    std::vector<uint32_t> tag_;
    std::vector<uint64_t> age_;
    uint64_t clock_ = 0, reads_ = 0, misses_ = 0;
};

struct Windows {
    // For each window length: the number of windows and the sum and the
    // largest number of different words and pages (512 words).
    struct Stat {
        uint64_t len = 0, n = 0, words_sum = 0, words_max = 0, pages_sum = 0, pages_max = 0;
        uint64_t start = 0;
        std::unordered_set<uint32_t> words, pages;
    };
    std::vector<Stat> s;

    explicit Windows(std::vector<uint64_t> lens) {
        for (uint64_t l : lens) {
            Stat t;
            t.len = l;
            s.push_back(t);
        }
    }
    void close(Stat& t) {
        if (t.words.empty()) return;
        t.n++;
        t.words_sum += t.words.size();
        t.pages_sum += t.pages.size();
        if (t.words.size() > t.words_max) t.words_max = t.words.size();
        if (t.pages.size() > t.pages_max) t.pages_max = t.pages.size();
        t.words.clear();
        t.pages.clear();
    }
    // The references of the processor only.
    void add(const Entry& e) {
        for (Stat& t : s) {
            if (e.count >= t.start + t.len) {
                close(t);
                t.start = e.count - e.count % t.len;
            }
            t.words.insert(e.addr);
            t.pages.insert(e.addr >> 9);
        }
    }
    void finish() {
        for (Stat& t : s) close(t);
    }
};

struct Result {
    uint64_t reads = 0, fetches = 0, writes = 0, device = 0, first = 0, last = 0;
    uint64_t longest_writes = 0;
    std::map<std::string, std::pair<uint64_t, uint64_t>> miss;  // name: (reads, misses)
};

const uint32_t SIZES[] = {4096, 16384, 65536};
const uint32_t LINES[] = {1, 4, 8, 16};
const uint32_t WAYS[] = {1, 2};

std::string name(uint32_t size, uint32_t line, uint32_t ways) {
    return std::to_string(size / 1024) + " Ki words, line " + std::to_string(line) + ", " +
           (ways == 1 ? "direct" : std::to_string(ways) + "-way");
}

Result run(const std::vector<uint64_t>& trace, Windows* win) {
    Result r;
    std::vector<std::pair<std::string, Cache>> caches;
    for (uint32_t s : SIZES)
        for (uint32_t l : LINES)
            for (uint32_t w : WAYS) caches.emplace_back(name(s, l, w), Cache(s, l, w));
    uint64_t run_w = 0;
    bool firstset = false;
    for (uint64_t raw : trace) {
        Entry e = decode(raw);
        if (!firstset) {
            r.first = e.count;
            firstset = true;
        }
        r.last = e.count;
        switch (e.kind) {
        case READ:
        case FETCH:
            (e.kind == READ ? r.reads : r.fetches)++;
            run_w = 0;
            for (auto& c : caches) c.second.read(e.addr);
            break;
        case WRITE:
            r.writes++;
            if (++run_w > r.longest_writes) r.longest_writes = run_w;
            for (auto& c : caches) c.second.write(e.addr);
            break;
        default:
            r.device++;
            for (auto& c : caches) c.second.invalidate(e.addr);
            break;
        }
        if (win != nullptr && e.kind != DEVICE) win->add(e);
    }
    if (win != nullptr) win->finish();
    for (auto& c : caches) r.miss[c.first] = {c.second.reads(), c.second.misses()};
    return r;
}

int failures = 0;

void check(bool ok, const char* what) {
    if (!ok) {
        std::fprintf(stderr, "FAIL: %s\n", what);
        failures++;
    }
}

// Expected values by hand from the rules at the top of this file.
int self_test() {
    // A direct-mapped cache of 8 words, lines of 4 words: 2 sets.
    {
        Cache c(8, 4, 1);
        check(!c.read(0), "first read misses");
        check(c.read(3), "same line hits");
        check(!c.read(8), "word 8 maps to set 0 and evicts line 0");
        check(!c.read(0), "line 0 was evicted");
        check(!c.read(4), "set 1 is empty");
        c.write(20);  // line 5, set 1: no allocation
        check(!c.read(20), "a write allocates nothing");
        c.invalidate(21);
        check(!c.read(22), "a device write invalidates the line");
        check(c.reads() == 7 && c.misses() == 6, "counts");
    }
    // Two ways of 1 word, 1 set: LRU.
    {
        Cache c(2, 1, 2);
        c.read(1);
        c.read(2);
        c.read(1);  // 2 is now the least recently used
        check(!c.read(3), "3 misses");
        check(c.read(1), "1 stays");
        check(!c.read(2), "2 was replaced");
        c.write(1);  // a write hit makes 1 the most recent
        check(!c.read(5), "5 misses");
        check(c.read(1), "the write kept 1");
    }
    // The statistics of a short trace.
    {
        std::vector<uint64_t> t = {
            encode(10, FETCH, 100), encode(10, READ, 200), encode(11, WRITE, 200),
            encode(11, WRITE, 201), encode(12, WRITE, 1000), encode(12, DEVICE, 100),
            encode(1500, FETCH, 100), encode(2100, READ, 600),
        };
        Windows w({1000});
        Result r = run(t, &w);
        check(r.reads == 2 && r.fetches == 2 && r.writes == 3 && r.device == 1, "kinds");
        check(r.longest_writes == 3, "longest run of writes");
        check(r.first == 10 && r.last == 2100, "first and last count");
        // Windows 0-999: words 100 200 201 1000 (pages 0 1); 1000-1999:
        // 100; 2000-2999: 600 (page 1).
        const auto& s = w.s[0];
        check(s.n == 3 && s.words_sum == 6 && s.words_max == 4, "windows of words");
        check(s.pages_sum == 4 && s.pages_max == 2, "windows of pages");
        // 4 Ki words, line 1, direct: 100 misses, 200 misses, 100 misses
        // again (the device write), 600 misses: 4 of 4.
        auto m = r.miss[name(4096, 1, 1)];
        check(m.first == 4 && m.second == 4, "misses with the device write");
    }
    // A read ends a run of writes.
    {
        std::vector<uint64_t> t = {encode(1, WRITE, 1), encode(1, WRITE, 2), encode(2, READ, 3),
                                   encode(2, WRITE, 4)};
        check(run(t, nullptr).longest_writes == 2, "a read ends a run of writes");
    }
    if (failures == 0) std::printf("cachesim: all tests passed\n");
    return failures == 0 ? 0 : 1;
}

}  // namespace

int main(int argc, char** argv) {
    if (argc == 2 && std::strcmp(argv[1], "--test") == 0) return self_test();
    if (argc != 2) {
        std::fprintf(stderr, "usage: cachesim TRACE | --test\n");
        return 2;
    }
    FILE* f = std::fopen(argv[1], "rb");
    if (f == nullptr) {
        std::perror(argv[1]);
        return 1;
    }
    std::vector<uint64_t> trace;
    unsigned char b[8];
    while (std::fread(b, 1, 8, f) == 8) {
        uint64_t v = 0;
        for (int k = 7; k >= 0; k--) v = v << 8 | b[k];
        trace.push_back(v);
    }
    std::fclose(f);
    Windows win({1000, 100000, 10000000});
    Result r = run(trace, &win);
    std::printf("entries %zu, instructions %llu to %llu\n", trace.size(),
                (unsigned long long)r.first, (unsigned long long)r.last);
    std::printf("reads %llu, fetches %llu, writes %llu, device writes %llu\n",
                (unsigned long long)r.reads, (unsigned long long)r.fetches,
                (unsigned long long)r.writes, (unsigned long long)r.device);
    std::printf("longest run of writes without a read: %llu\n",
                (unsigned long long)r.longest_writes);
    for (const auto& s : win.s)
        std::printf("window %llu instructions: %llu windows, words mean %.1f max %llu, pages mean %.1f max %llu\n",
                    (unsigned long long)s.len, (unsigned long long)s.n,
                    s.n ? double(s.words_sum) / s.n : 0.0, (unsigned long long)s.words_max,
                    s.n ? double(s.pages_sum) / s.n : 0.0, (unsigned long long)s.pages_max);
    std::printf("size,line,ways,reads,misses,miss_rate\n");
    for (uint32_t s : SIZES)
        for (uint32_t l : LINES)
            for (uint32_t w : WAYS) {
                auto m = r.miss[name(s, l, w)];
                std::printf("%u,%u,%u,%llu,%llu,%.4f\n", s, l, w, (unsigned long long)m.first,
                            (unsigned long long)m.second, double(m.second) / double(m.first));
            }
    return 0;
}
