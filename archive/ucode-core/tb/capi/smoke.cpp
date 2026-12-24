// A C++ caller of the C interface of the microcode-level model
// (spec/capi.toml, emu/ks10-capi). It links libks10_capi.a and calls
// each function at least once. `make check` builds and runs it.
//
// The program is that of emu/ks10-core-uop/tests/record.rs: MOVEI 1,123,
// MOVEM 1,2000, AOS 2000 and HALT at 1000, started with the console
// command ST. The expected values come from the instructions and from
// the definition of the record (docs/microcode-model.md, "The
// instruction record"): 4 records with the PC values 1000 to 1003, then
// no record in the halt loop, and 124 at 2000. A second run of the same
// program with ks10_uop_step: one microcycle for each call, and the
// instruction records at the same microcycles as in the first run. The
// record of the console JRST comes from ks10_uop_start, which runs the
// microcode until the JRST is done (cmds.m80, STINT).

#include <cstdio>
#include <cstdlib>
#include <cstring>

#include "ks10_capi.h"

static int failures = 0;

static void check(bool ok, const char *what) {
    if (!ok) {
        std::printf("FAIL: %s\n", what);
        failures++;
    }
}

int main() {
    check(ks10_uop_master_reset(nullptr) == KS10_NULL, "NULL handle");
    ks10_uop *m = ks10_uop_new(0);
    check(m != nullptr, "ks10_uop_new");
    if (m == nullptr) {
        return 1;
    }
    check(ks10_uop_master_reset(m) == KS10_OK, "master reset");
    const uint64_t program[] = {
        0201040000123ull,  // MOVEI 1,123
        0202040002000ull,  // MOVEM 1,2000
        0350000002000ull,  // AOS 2000
        0254200001003ull,  // HALT 1003
    };
    for (uint32_t k = 0; k < 4; k++) {
        check(ks10_uop_deposit(m, 01000 + k, program[k]) == KS10_OK, "deposit");
    }
    check(ks10_uop_deposit(m, 0, 1ull << 36) == KS10_BAD_ARG, "a word of 37 bits");
    check(ks10_uop_start(m, 01000) == KS10_OK, "start");
    ks10_record r;
    std::memset(&r, 0, sizeof r);
    for (uint64_t k = 0; k < 4; k++) {
        int s = ks10_uop_next_record(m, 100000, &r);
        check(s == KS10_OK, "a record");
        check(r.count == k + 1, "the count");
        check((r.pc & 0777777) == 01000 + k, "the PC");
    }
    check(r.ac[1] == 0123, "AC 1");
    check(r.writes == 1, "one write of AOS");
    check(ks10_uop_next_record(m, 100000, &r) == KS10_LIMIT, "no record in the halt loop");
    uint64_t w = 0;
    check(ks10_uop_examine(m, 02000, &w) == KS10_OK && w == 0124, "examine 2000");
    char text[8];
    check(ks10_uop_stop_text(m, text, sizeof text) == 0, "no stop");
    ks10_uop_free(m);

    // The same program, one microcycle at a time.
    uint64_t cycles[4] = {0, 0, 0, 0};
    m = ks10_uop_new(0);
    check(m != nullptr && ks10_uop_master_reset(m) == KS10_OK, "second model");
    if (m == nullptr) {
        return 1;
    }
    for (uint32_t k = 0; k < 4; k++) {
        ks10_uop_deposit(m, 01000 + k, program[k]);
    }
    ks10_uop *first = ks10_uop_new(0);
    ks10_uop_master_reset(first);
    for (uint32_t k = 0; k < 4; k++) {
        ks10_uop_deposit(first, 01000 + k, program[k]);
    }
    ks10_uop_start(first, 01000);
    for (int k = 0; k < 4; k++) {
        ks10_uop_next_record(first, 100000, &r);
        cycles[k] = r.cycles;
    }
    ks10_uop_free(first);
    check(ks10_uop_start(m, 01000) == KS10_OK, "start of the second run");
    ks10_ucycle u;
    std::memset(&u, 0, sizeof u);
    int got = 0;
    uint64_t last = 0;
    bool step_ok = true;
    while (got < 4 && last < cycles[3]) {
        if (ks10_uop_step(m, &u) != KS10_OK || (last != 0 && u.cycles != last + 1)) {
            step_ok = false;
            break;
        }
        last = u.cycles;
        if (ks10_uop_take_record(m, &r) == KS10_OK) {
            // The console JRST runs in ks10_uop_start; each later record
            // comes at the microcycle that ends its instruction.
            check(r.cycles == cycles[got] && (got == 0 || u.cycles == cycles[got]),
                  "the microcycle of a record");
            got++;
        }
    }
    check(step_ok && got == 4, "four records from the steps");
    check(ks10_uop_take_record(m, &r) == KS10_NONE, "no record twice");
    uint64_t a = 0, d = 0;
    check(ks10_uop_device_writes(m, &a, &d, 1) == 0, "no device writes");
    ks10_uop_free(m);

    // The functions that set state between microcycles, each once. The
    // record of the next microcycle (in the halt loop) shows the flags,
    // the console inputs, the time base, the tick and the 1 ms flag, with
    // the bits of their definitions in spec/capi.toml.
    m = ks10_uop_new(0);
    check(m != nullptr && ks10_uop_master_reset(m) == KS10_OK, "third model");
    if (m == nullptr) {
        return 1;
    }
    check(ks10_uop_set_ram_file(m, 2, 0765432) == KS10_OK, "set the RAM file");
    check(ks10_uop_set_ram_file(m, 02000, 0) == KS10_BAD_ARG, "RAM file address 2000");
    check(ks10_uop_set_alu(m, 16, 5) == KS10_OK, "set Q");
    check(ks10_uop_set_flags(m, 0400000) == KS10_OK, "set Overflow");
    check(ks10_uop_set_console(m, 1u << 4) == KS10_OK, "1 MSEC EN");
    // ucycle_ns 250 ns: 1 + 250/10000 counts of 4.1 MHz for each
    // microcycle; the MSEC counter just before its carry gives a tick.
    check(ks10_uop_set_ucycle_ns(m, 250, 0, 1) == KS10_OK, "ucycle_ns 250");
    check(ks10_uop_set_ucycle_ns(m, 0, 0, 1) == KS10_BAD_ARG, "ucycle_ns 0");
    check(ks10_uop_set_time(m, 1000, 0, 07776, 9999) == KS10_OK, "set the time base");
    check(ks10_uop_set_time(m, 0, 1, 0, 0) == KS10_BAD_ARG, "a remainder of 1/1");
    check(ks10_uop_step(m, &u) == KS10_OK, "a step after the settings");
    check((u.flags & 0400000) != 0, "Overflow in the record");
    check((u.csl & 0177) == (1u << 4), "the console inputs in the record");
    check(u.time_ns == 1250 && u.time_rem == 0 && u.msec == 0 && u.msec_rem == 249,
          "the time base in the record");
    check(u.tick == 1 && (u.latches & 2) != 0, "the tick and the 1 ms flag in the record");
    ks10_uop_free(m);
    ks10_uop_free(nullptr);

    // The functions of the device side (docs/pl-core.md, decision 54),
    // each once, after a master reset. No device requests and no host
    // input waits: BUS_REQ 0 and the watch off. The DZ11 polls each
    // millisecond (ks10_machine::dz11, CHAR_TIME), so a deadline is due.
    // The CTY printed nothing. A script tick gives no input without its
    // prompt. A word of more than 36 bits is no console data word. A path
    // that does not exist does not open, and BT finds no drive 0.
    m = ks10_uop_new(0);
    check(m != nullptr && ks10_uop_master_reset(m) == KS10_OK, "fourth model");
    if (m == nullptr) {
        return 1;
    }
    uint64_t deadline = 0, watch = 1, lines = 1;
    check(ks10_uop_device_deadline(m, &deadline, &watch) == KS10_OK && watch == 0 &&
              deadline != ~0ull,
          "the deadline and the watch");
    check(ks10_uop_bus_requests(m, &lines) == KS10_OK && lines == 0, "no bus requests");
    check(ks10_uop_cty_output(m, text, sizeof text) == 0 && text[0] == 0, "no CTY output");
    check(ks10_uop_script_answer(m, "DSKDMP", "its\r") == KS10_OK, "a script answer");
    check(ks10_uop_script_tick(m) == 0, "no input before the prompt");
    check(ks10_uop_set_console_data(m, 0254000001000ull) == KS10_OK, "the console data word");
    check(ks10_uop_set_console_data(m, 1ull << 36) == KS10_BAD_ARG, "a data word of 37 bits");
    check(ks10_uop_attach_disk(m, 0, "/nonexistent/rp0.dsk") == KS10_FILE, "a missing image");
    check(ks10_uop_boot_disk_load(m, 0) == KS10_BOOT, "BT without a drive");
    check(ks10_uop_step(m, &u) == KS10_OK && u.io_deadline == 0 && u.io_bus_req == 0,
          "a word without an I/O cycle");
    ks10_uop_free(m);

    // A model with a given control RAM: word 0 has J 1234 and DISP and
    // SKIP 70 (no group enabled), the other words are 0. The bits of the
    // fields come from the ITS microcode source (ks10, "MICROCODE
    // FIELDS"): J <0:11>, DISP <57:62>, SKIP <63:68>, with bit 0 of MICRO
    // in bit 107 of the word; bits 107 to 64 are in the first value of a
    // word. The expected value: the next address is J.
    static uint64_t cram[2 * 04000];
    std::memset(cram, 0, sizeof cram);
    cram[0] = 01234ull << 32;                      // J: bits 107 to 96
    cram[1] = (070ull << 45) | (070ull << 39);     // DISP: bits 50 to 45, SKIP: 44 to 39
    check(ks10_uop_new_cram(0, nullptr, 04000) == nullptr, "new_cram: NULL words");
    check(ks10_uop_new_cram(0, cram, 03777) == nullptr, "new_cram: 2047 words");
    m = ks10_uop_new_cram(0, cram, 04000);
    check(m != nullptr, "new_cram");
    if (m == nullptr) {
        return 1;
    }
    check(ks10_uop_step(m, &u) == KS10_OK && u.upc == 01234, "new_cram: the next address is J");
    ks10_uop_free(m);
    if (failures == 0) {
        std::printf("capi: OK\n");
    }
    return failures == 0 ? 0 : 1;
}
