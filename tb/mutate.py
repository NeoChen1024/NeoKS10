#!/usr/bin/env python3
"""Mutation test of a SystemVerilog module (AGENTS.md: make mutate).

Each mutant changes one operator or one constant in one line of the module.
For each mutant, the script builds and runs the Verilator testbench, and runs
the formal tasks of the module if they exist. A mutant is killed if a test
fails. A mutant that does not compile is not counted.

Usage: mutate.py --module NAME [--count N] [--seed S] [--jobs J] [--match REGEX]
  NAME is a file rtl/memprobe/NAME.sv (memprobe_*) or rtl/ks10/NAME.sv
  (ks10_*). With --match, only the lines whose code matches REGEX get
  mutants (for the code of a new behaviour).
  The tests of rtl/memprobe are the testbenches of tb/memprobe (tb_hist with
  4 and 1 banks for the histogram modules, then tb_core; seeds 1 to 3) and
  the task "prove_region" (else "prove") of tb/memprobe/NAME.sby if it exists.
  The test of the system modules of rtl/ks10 (ks10_regs, ks10_gmem,
  ks10_sig, ks10_sys; step R1c of docs/pl-core.md) is the Verilator model
  tb/ks10/tb_ks10_sys.cpp, built twice (CYCLE_CLOCKS 2 with the fill
  a5a5a5a5a5, CYCLE_CLOCKS 3 with the fill 0): its selftest (seed 1), then
  a session of emu/target/release/ks10-pl on it (--quick, both passes).
  For ks10_gmem, the testbench of the memory alone (tb/ks10/tb_ks10_gmem.cpp,
  seeds 1 to 3) runs first.
  The test of the other modules of rtl/ks10 is the co-simulation tb/ks10/tb_ks10.cpp, built
  twice: CYCLE_CLOCKS 1 with the fill a5a5a5a5a5, and CYCLE_CLOCKS 3 with
  the fill 0. First all cases of build/tb/ks10/cases.txt (seed 1); for a
  mutant that they do not kill, then the directed cases (--directed), the
  check of the time base in wall clock (--wall) and KS10_FUZZ_RUNS runs of
  random microwords from seed 1 (--fuzz, at most 5000 microcycles each). The report gives both counts: the mutants that
  the cases kill, and those that only the second stage kills. It needs the
  case file and emu/target/release/libks10_capi.a (make mutate makes both).

Exit status: 0 if at least one mutant is killed, 1 if none, 2 on an error.
A surviving mutant needs a look: it is a gap in the tests, or a change that
has no effect.
"""

import argparse
import concurrent.futures
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# (name, pattern, replacement). Each pattern must not match a non-blocking
# assignment "<=".
OPERATORS = [
    ("== to !=", r"==", "!="),
    ("!= to ==", r"!=", "=="),
    ("&& to ||", r"&&", "||"),
    ("|| to &&", r"\|\|", "&&"),
    (">= to >", r">=", ">"),
    ("> to >=", r"(?<![-=>])>(?![=>])", ">="),
    ("+ 1 to + 2", r"\+ 1'b1", "+ 2'd2"),
    ("- 1 to + 1", r"- 1'b1", "+ 1'b1"),
    ("1'b1 to 1'b0", r"1'b1", "1'b0"),
    ("1'b0 to 1'b1", r"1'b0", "1'b1"),
    ("'0 to '1", r"'0(?![0-9])", "'1"),
    ("! removed", r"!(?!=)", ""),
    ("^ to |", r"\^", "|"),
    ("| to &", r"(?<!\|)\|(?!\|)", "&"),
    ("& to |", r"(?<!&)&(?!&)", "|"),
    ("~ removed", r"~", ""),
    ("<< to >>", r"<<", ">>"),
]

TB_RTL = ["rtl/gen/regmap_pkg.sv"] + [f"rtl/memprobe/memprobe_{m}.sv"
                                      for m in ("sync", "pattern", "gen", "hist_bank", "hist", "regs", "core")]
HIST_RTL = ["rtl/memprobe/memprobe_hist_bank.sv", "rtl/memprobe/memprobe_hist.sv"]
COSIM_SEEDS = (1, 2, 3)

# The first core: the files of KS10_RTL in the Makefile, in that order.
KS10_RTL = ["rtl/gen/regmap_pkg.sv", "rtl/gen/ks10_ucode_pkg.sv"] + [f"rtl/ks10/ks10_{m}.sv" for m in (
    "core_pkg", "alu", "drom", "cra", "scad", "dbus", "ramfile", "flags", "mem", "time", "apr", "bus", "seq",
    "core")]
KS10_SYS_MODULES = ("ks10_regs", "ks10_gmem", "ks10_sig", "ks10_sys")
# The files of KS10_SYS_RTL in the Makefile, in that order.
KS10_SYS_RTL = (["rtl/gen/ks10_sig_pkg.sv"] + KS10_RTL
                + [f"rtl/ks10/{m}.sv" for m in KS10_SYS_MODULES])
KS10_SYS_BUILDS = ((2, "a5a5a5a5a5"), (3, "0000000000"))
GMEM_FILL = "123456789"  # KS10_GMEM_FILL of the Makefile
KS10_PL = ROOT / "emu/target/release/ks10-pl"
KS10_CASES = "build/tb/ks10/cases.txt"
CAPI_LIB = ROOT / "emu/target/release/libks10_capi.a"
# (CYCLE_CLOCKS, FILL in hex) of the builds for a mutant.
KS10_BUILDS = ((1, "a5a5a5a5a5"), (3, "0000000000"))
# The runs of random microwords for a mutant that the cases do not kill.
KS10_FUZZ_RUNS = 200


def code_part(line):
    """The part of a line before a comment."""
    i = line.find("//")
    return line if i < 0 else line[:i]


def candidates(text, match=None):
    """All (line number, operator index, column) where an operator applies."""
    out = []
    for ln, line in enumerate(text.splitlines()):
        code = code_part(line)
        if not code.strip() or code.lstrip().startswith(("module", "parameter", "localparam",
                                                         "input", "output", "import", "/*")):
            continue
        if match and not re.search(match, code):
            continue
        for oi, (_, pat, _) in enumerate(OPERATORS):
            for m in re.finditer(pat, code):
                out.append((ln, oi, m.start()))
    return out


def apply(text, cand):
    ln, oi, col = cand
    lines = text.splitlines(keepends=True)
    _, pat, rep = OPERATORS[oi]
    line = lines[ln]
    m = re.compile(pat).match(line, col)
    lines[ln] = line[:col] + m.expand(rep) + line[m.end():]
    return "".join(lines), lines[ln].rstrip()


def run(cmd, cwd, timeout):
    try:
        p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           timeout=timeout, text=True)
        return p.returncode, p.stdout
    except subprocess.TimeoutExpired:
        return None, "timeout"


def first_failure(out):
    return next((l for l in out.splitlines()
                 if l.startswith(("FAIL", "FATAL", "%Error", "NOT RUN"))), out[-200:]).strip()


def test_ks10_mutant(module, text, workdir):
    """The co-simulation of rtl/ks10 for a mutant: 'killed: reason' (by the
    cases), 'killed by random: reason' (only by the directed cases or the
    random microwords), 'survived' or 'invalid: reason'."""
    tree = Path(workdir)
    for rel in KS10_RTL + ["rtl/gen/ks10_cram.mem", "rtl/gen/ks10_drom.mem",
                           "tb/ks10/tb_ks10.cpp", "tb/gen/ks10_capi.h", "tb/gen/ks10_fields.h",
                           "tb/gen/regmap.h",
                           KS10_CASES]:
        (tree / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / rel, tree / rel)
    (tree / f"rtl/ks10/{module}.sv").write_text(text)
    names = []
    for clocks, fill in KS10_BUILDS:
        name = f"tb_ks10_c{clocks}_f{fill}"
        names.append(name)
        rc, out = run(["nice", "-n", "19", "verilator", "--cc", "--exe", "--build", "-j", "2",
                       "-Wno-fatal", "--top-module", "ks10_core", f"-GCYCLE_CLOCKS={clocks}",
                       f"-GFILL=40'h{fill}", "-Mdir", f"obj_{name}", "-o", f"../{name}",
                       "-CFLAGS", "-O1", "-CFLAGS", "-std=c++17",
                       "-CFLAGS", f"-DKS10_FILL=0x{fill}ull",
                       "-CFLAGS", f"-DKS10_CYCLE_CLOCKS={clocks}",
                       "-LDFLAGS", f"{CAPI_LIB} -lgcc_s -lutil -lrt -lpthread -lm -ldl"]
                      + KS10_RTL + ["tb/ks10/tb_ks10.cpp"], tree, 600)
        if rc != 0:
            return "invalid: does not compile"
        rc, out = run([f"./{name}", "--cases", KS10_CASES, "--seed", "1"], tree, 300)
        if rc is None:
            return f"killed: {name} timeout"
        if rc != 0:
            # A run differs, or leaves the scope of R1 (NOT RUN: the model
            # stops, or the core reports a scope bit).
            return f"killed: {name}: {first_failure(out)}"
    for name in names:
        for args in (["--directed"], ["--wall"],
                     ["--fuzz", "1", "--runs", str(KS10_FUZZ_RUNS), "--limit", "5000"]):
            rc, out = run([f"./{name}"] + args, tree, 600)
            if rc is None:
                return f"killed by random: {name} {args[0]} timeout"
            if rc != 0:
                return f"killed by random: {name} {args[0]}: {first_failure(out)}"
    return "survived"


def test_ks10_sys_mutant(module, text, workdir):
    """The Verilator model of the system of step R1c for a mutant of one of
    its modules: 'killed: reason', 'survived' or 'invalid: reason'."""
    tree = Path(workdir)
    for rel in KS10_SYS_RTL + ["rtl/gen/ks10_cram.mem", "rtl/gen/ks10_drom.mem",
                               "tb/ks10/tb_ks10_sys.cpp", "tb/gen/regmap.h", "tb/gen/ks10_fields.h",
                               KS10_CASES]:
        (tree / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / rel, tree / rel)
    (tree / f"rtl/ks10/{module}.sv").write_text(text)
    if module == "ks10_gmem":
        shutil.copy(ROOT / "tb/ks10/tb_ks10_gmem.cpp", tree / "tb/ks10")
        rc, out = run(["nice", "-n", "19", "verilator", "--cc", "--exe", "--build", "-j", "2",
                       "-Wno-fatal", "--top-module", "ks10_gmem", f"-GFILL_WORD=36'h{GMEM_FILL}",
                       "-GWORDS=65536", "-Mdir", "obj_gmem", "-o", "../tb_ks10_gmem", "-CFLAGS", "-O1",
                       "-CFLAGS", "-std=c++17", "-CFLAGS", f"-DFILL_WORD=0x{GMEM_FILL}ull",
                       "-CFLAGS", "-DWORDS=65536", "rtl/ks10/ks10_gmem.sv", "tb/ks10/tb_ks10_gmem.cpp"],
                      tree, 600)
        if rc != 0:
            return "invalid: does not compile"
        for s in COSIM_SEEDS:
            rc, out = run(["./tb_ks10_gmem", "--seed", str(s)], tree, 120)
            if rc != 0:
                first = next((l for l in out.splitlines() if l.startswith("FAIL")), out[-200:])
                return f"killed: tb_ks10_gmem seed {s}: {first.strip()}" if rc is not None \
                    else "killed: tb_ks10_gmem timeout"
    for clocks, fill in KS10_SYS_BUILDS:
        name = f"tb_ks10_sys_c{clocks}_f{fill}"
        rc, out = run(["nice", "-n", "19", "verilator", "--cc", "--exe", "--build", "-j", "2",
                       "-Wno-fatal", "--top-module", "ks10_sys", f"-GCYCLE_CLOCKS={clocks}",
                       f"-GFILL=40'h{fill}", "-GBUILD=32'h5EED0001", "-Mdir", f"obj_{name}",
                       "-o", f"../{name}", "-CFLAGS", "-O1", "-CFLAGS", "-std=c++17",
                       "-CFLAGS", f"-DKS10_FILL=0x{fill}ull",
                       "-CFLAGS", f"-DKS10_CYCLE_CLOCKS={clocks}"]
                      + KS10_SYS_RTL + ["tb/ks10/tb_ks10_sys.cpp"], tree, 600)
        if rc != 0:
            return "invalid: does not compile"
        rc, out = run([f"./{name}", "--selftest", "--seed", "1", "--cases", KS10_CASES], tree, 300)
        if rc != 0:
            return f"killed: {name} selftest: {first_failure(out)}" if rc is not None \
                else f"killed: {name} selftest timeout"
        rc, out = run([str(KS10_PL), "cases", "--sim", f"./{name}", "--quick"], tree, 600)
        if rc != 0:
            first = next((l for l in out.splitlines()
                          if l.startswith(("DIFFER", "NOT RUN", "ks10-pl:", "FATAL"))), out[-200:])
            return f"killed: {name} ks10-pl: {first.strip()}" if rc is not None \
                else f"killed: {name} ks10-pl timeout"
    return "survived"


def test_mutant(module, text, sby, workdir):
    """Return 'killed: reason', 'survived' or 'invalid: reason'."""
    if module in KS10_SYS_MODULES:
        return test_ks10_sys_mutant(module, text, workdir)
    if module.startswith("ks10_"):
        return test_ks10_mutant(module, text, workdir)
    tree = Path(workdir)
    for rel in TB_RTL + ["tb/memprobe/tb_core.cpp", "tb/memprobe/tb_hist.cpp", "tb/gen/regmap.h",
                         "tests/memprobe-pattern.txt"]:
        (tree / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / rel, tree / rel)
    (tree / f"rtl/memprobe/{module}.sv").write_text(text)
    if sby:
        (tree / "tb/memprobe").mkdir(parents=True, exist_ok=True)
        for f in (ROOT / "tb/memprobe").glob(f"{sby.stem}*"):
            shutil.copy(f, tree / "tb/memprobe" / f.name)
        shutil.copy(ROOT / f"tb/memprobe/{sby.stem}_formal.sv", tree / "tb/memprobe")

    if module in ("memprobe_hist", "memprobe_hist_bank"):
        for banks_log2, banks in ((2, 4), (0, 1)):
            rc, out = run(["nice", "-n", "19", "verilator", "--cc", "--exe", "--build", "-j", "2",
                           "-Wno-fatal", "--top-module", "memprobe_hist", f"-GBANKS_LOG2={banks_log2}",
                           "-Mdir", f"obj_hist{banks}", "-o", f"../tb_hist{banks}", "-CFLAGS", "-O1",
                           "-CFLAGS", "-std=c++17"] + HIST_RTL + ["tb/memprobe/tb_hist.cpp"], tree, 600)
            if rc != 0:
                return "invalid: does not compile"
            for s in COSIM_SEEDS:
                rc, out = run([f"./tb_hist{banks}", "--banks", str(banks), "--seed", str(s)], tree, 120)
                if rc != 0:
                    first = next((l for l in out.splitlines() if l.startswith("FAIL")), out[-200:])
                    return (f"killed: tb_hist {banks} banks seed {s}: {first.strip()}" if rc is not None
                            else "killed: tb_hist timeout")

    rc, out = run(["nice", "-n", "19", "verilator", "--cc", "--exe", "--build", "-j", "2",
                   "-Wno-fatal", "--top-module", "memprobe_core", "-GBUILD=32'h5EED0001",
                   "-Mdir", "obj", "-o", "../tb_core", "-CFLAGS", "-O1", "-CFLAGS", "-std=c++17"]
                  + TB_RTL + ["tb/memprobe/tb_core.cpp"], tree, 600)
    if rc != 0:
        return "invalid: does not compile"
    for s in COSIM_SEEDS:
        rc, out = run(["./tb_core", "--pattern", "tests/memprobe-pattern.txt", "--seed", str(s)],
                      tree, 120)
        if rc != 0:
            first = next((l for l in out.splitlines() if l.startswith(("FAIL", "FATAL"))), out[-200:])
            return f"killed: cosim seed {s}: {first.strip()}" if rc is not None else "killed: cosim timeout"
    if sby:
        # A task that ends in seconds: "prove_region" if the file has one, else "prove".
        task = "prove_region" if "\nprove_region\n" in sby.read_text() else "prove"
        rc, out = run(["nice", "-n", "19", "sby", "-f", "-d", "formal", f"{sby.stem}.sby", task],
                      tree / "tb/memprobe", 600)
        if rc is None:
            return "survived (formal timeout)"
        if rc != 0:
            if "ERROR" in out and "Assert failed" not in out and "failed assertion" not in out:
                return "invalid: formal tools fail"
            return "killed: formal"
    return "survived"


def main(argv=None):
    ap = argparse.ArgumentParser(description="Mutation test of a module of rtl/memprobe or rtl/ks10.")
    ap.add_argument("--module", required=True)
    ap.add_argument("--count", type=int, default=20)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 4))
    ap.add_argument("--match", help="mutate only the lines whose code matches this regular expression")
    args = ap.parse_args(argv)

    ks10 = args.module.startswith("ks10_")
    src = ROOT / ("rtl/ks10" if ks10 else "rtl/memprobe") / f"{args.module}.sv"
    if not src.exists():
        print(f"no file {src}", file=sys.stderr)
        return 2
    if args.module in KS10_SYS_MODULES and not KS10_PL.exists():
        print(f"{KS10_PL.relative_to(ROOT)} is missing (make mutate makes it)", file=sys.stderr)
        return 2
    if ks10 and not ((ROOT / KS10_CASES).exists() and CAPI_LIB.exists()):
        print(f"{KS10_CASES} or {CAPI_LIB.relative_to(ROOT)} is missing (make mutate makes them)",
              file=sys.stderr)
        return 2
    text = src.read_text()
    short = args.module.removeprefix("memprobe_")
    sby = None if ks10 else ROOT / f"tb/memprobe/{short}.sby"
    sby = sby if sby and sby.exists() else None

    cands = candidates(text, args.match)
    rng = random.Random(args.seed)
    chosen = rng.sample(cands, min(args.count, len(cands)))
    where = f" in lines that match {args.match!r}" if args.match else ""
    tests = (f"tb_ks10_sys builds {KS10_SYS_BUILDS} and ks10-pl" if args.module in KS10_SYS_MODULES
             else f"tb_ks10 builds {KS10_BUILDS}" if ks10 else
             f"cosim seeds {COSIM_SEEDS}; formal {'yes' if sby else 'no'}")
    print(f"{args.module}: {len(cands)} possible mutants{where}, testing {len(chosen)} "
          f"(seed {args.seed}; {tests})")

    def one(c):
        mtext, line = apply(text, c)
        with tempfile.TemporaryDirectory(prefix="mutant-") as d:
            return c, line, test_mutant(args.module, mtext, sby, d)

    killed = survived = invalid = by_random = 0
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as ex:
        for c, line, result in ex.map(one, chosen):
            ln, oi, _ = c
            print(f"  line {ln + 1:4d} {OPERATORS[oi][0]:14s} {result}")
            print(f"            {line.strip()}")
            if result.startswith("killed"):
                killed += 1
                by_random += result.startswith("killed by random")
            elif result.startswith("invalid"):
                invalid += 1
            else:
                survived += 1
    print(f"{args.module}: killed {killed}, survived {survived}, invalid {invalid}")
    if ks10 and args.module not in KS10_SYS_MODULES:
        print(f"{args.module}: killed by the cases {killed - by_random}, "
              f"only by the directed cases or the random microwords {by_random}")
    return 0 if killed > 0 else 1


if __name__ == "__main__":
    sys.exit(main())
