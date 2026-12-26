#!/usr/bin/env python3
"""Mutation test of a SystemVerilog module (AGENTS.md: make mutate).

Each mutant changes one operator or one constant in one line of the module.
For each mutant, the script builds and runs the Verilator testbench, and runs
the formal tasks of the module if they exist. A mutant is killed if a test
fails. A mutant that does not compile is not counted.

Usage: mutate.py --module NAME [--count N] [--seed S] [--jobs J] [--match REGEX]
  NAME is a file rtl/core/NAME.sv or rtl/panel/NAME.sv. With --match,
  only the lines whose code matches REGEX get mutants (for the code of a new
  behaviour).
  For rtl/core, the test is ks10-cosim with tb/core (seeds 1 to 3); `make
  mutate` builds it. For pdp10_regs and panel_signals, the tests are the proof of
  the registers and emu/ks10-core-pl/tests/small.rs. For the other modules of
  rtl/panel, the test is emu/ks10-panel/tests/pl.rs.

The module without a change must pass the same tests first.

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
import signal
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

CORE_RTL = ["rtl/core/pdp10_pkg.sv", "rtl/gen/pdp10_ops_pkg.sv", "rtl/core/pdp10_decode.sv",
            "rtl/core/pdp10_alu.sv", "rtl/core/pdp10_divide.sv", "rtl/core/pdp10_long.sv",
            "rtl/core/pdp10_float.sv", "rtl/core/pdp10_sys.sv", "rtl/core/pdp10_page.sv",
            "rtl/core/pdp10_core.sv", "rtl/gen/ks10_ecc_pkg.sv", "rtl/core/pdp10_ram.sv", "rtl/core/pdp10_mem.sv",
            "rtl/core/pdp10_cpu.sv"]
PL_RTL = CORE_RTL + ["rtl/gen/regmap_pkg.sv", "rtl/gen/panel_pkg.sv", "rtl/panel/panel_signals.sv",
                     "rtl/panel/panel_lamps.sv", "rtl/core/pdp10_regs.sv", "rtl/core/pdp10_pl.sv"]
PANEL_RTL = ["rtl/gen/panel_pkg.sv", "rtl/panel/panel_video.sv", "rtl/panel/panel_tmds.sv", "rtl/panel/panel_dvi.sv",
             "rtl/panel/panel_lamps.sv", "tb/panel/panel_sim.sv"]
COSIM = ROOT / "emu/target/release/ks10-cosim"
COSIM_SEEDS = (1, 2, 3)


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
    """The exit status and the output of `cmd`. The status is None after `timeout` seconds."""
    # A mutant can loop without an end in a child of a child, so the whole session stops.
    p = subprocess.Popen(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, start_new_session=True)
    try:
        out, _ = p.communicate(timeout=timeout)
        return p.returncode, out
    except subprocess.TimeoutExpired:
        return None, "timeout"
    finally:
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        p.wait()


def test_panel_mutant(module, text, workdir):
    """Return 'killed: reason', 'survived' or 'invalid: reason'. The test of a module of rtl/panel is the picture, against
    that of emu/ks10-panel."""
    tree = Path(workdir)
    for rel in PANEL_RTL + ["tb/panel/tb_panel.cpp", "rtl/gen/panel_map.hex", "rtl/gen/panel_tiles.hex"]:
        (tree / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / rel, tree / rel)
    (tree / f"rtl/panel/{module}.sv").write_text(text)
    rc, out = run(["nice", "-n", "19", "verilator", "--cc", "--exe", "--build", "-j", "2", "-O3", "-Wno-fatal", "--top-module",
                   "panel_sim", f'-GMAP_FILE="{tree}/rtl/gen/panel_map.hex"', f'-GTILES_FILE="{tree}/rtl/gen/panel_tiles.hex"',
                   "-Mdir", "obj", "-o", "../tb_panel", "-CFLAGS", "-O2", "-CFLAGS", "-std=c++17"] + PANEL_RTL
                  + ["tb/panel/tb_panel.cpp"], tree, 600)
    if rc != 0:
        return "invalid: does not compile"
    return driver_test("ks10-panel", "pl", {"KS10_PANEL_MODEL": f"{tree}/tb_panel"})


def driver_test(package, name, env):
    """Run an integration test of emu/ with a model."""
    rc, out = run(["env"] + [f"{k}={v}" for k, v in env.items()] + ["nice", "-n", "19", "cargo", "test", "-q", "--locked",
                   "--release", "-p", package, "--test", name], ROOT / "emu", 120)
    if rc != 0:
        lines = out.splitlines()
        first = next((" ".join(lines[k:k + 2]) for k, l in enumerate(lines) if "panicked" in l), out[-160:])
        return f"killed: {name}.rs: {first.strip()}" if rc is not None else f"killed: {name}.rs timeout"
    return "survived"


def test_regs_mutant(text, workdir, module="rtl/core/pdp10_regs"):
    """As test_panel_mutant, for the registers of the core and the signals of the panel: the proof of the registers, then the
    driver of the PS with short programs."""
    tree = Path(workdir)
    for rel in PL_RTL + ["tb/core/tb_pl.cpp", "tb/core/axi_memory.h", "tb/gen/regmap.h", "tb/core/pdp10_regs.sby",
                         "tb/core/pdp10_regs_formal.sv"]:
        (tree / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / rel, tree / rel)
    (tree / f"{module}.sv").write_text(text)
    rc, out = run(["nice", "-n", "19", "verilator", "--cc", "--exe", "--build", "-j", "2", "-Wno-fatal", "--assert",
                   "--top-module", "pdp10_pl", "-Mdir", "obj", "-o", "../tb_pl", "-CFLAGS", "-O1", "-CFLAGS", "-std=c++17",
                   "-CFLAGS", f"-I{tree}/tb/gen", "-CFLAGS", f"-I{tree}/tb/core"] + PL_RTL + ["tb/core/tb_pl.cpp"], tree, 600)
    if rc != 0:
        return "invalid: does not compile"
    rc, out = run(["nice", "-n", "19", "sby", "-f", "-d", "formal", "pdp10_regs.sby", "prove"], tree / "tb/core", 600)
    if rc is not None and rc != 0:
        return "killed: formal" if "failed assertion" in out else "invalid: formal tools fail"
    return driver_test("ks10-core-pl", "small", {"KS10_PL_MODEL": f"{tree}/tb_pl"})


def test_core_mutant(module, text, workdir):
    """As test_panel_mutant, for a module of rtl/core."""
    if module == "pdp10_regs":
        return test_regs_mutant(text, workdir)
    tree = Path(workdir)
    for rel in CORE_RTL + ["tb/core/tb_core.cpp", "tb/core/axi_memory.h"]:
        (tree / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / rel, tree / rel)
    (tree / f"rtl/core/{module}.sv").write_text(text)
    # Lines come and go often in the small cache. The test of the clocks needs the complete one.
    small = module == "pdp10_mem"
    rc, out = run(["nice", "-n", "19", "verilator", "--cc", "--exe", "--build", "-j", "2", "-Wno-fatal", "--assert"]
                  + ["-GSET_BITS=2"] * small + ["--top-module", "pdp10_cpu", "-Mdir", "obj", "-o", "../tb_core", "-CFLAGS", "-O1",
                   "-CFLAGS", "-std=c++17", "-CFLAGS", f"-I{tree}/tb/core"] + CORE_RTL + ["tb/core/tb_core.cpp"], tree, 600)
    if rc != 0:
        return "invalid: does not compile"
    for s in COSIM_SEEDS:
        rc, out = run([str(COSIM), "./tb_core", "--seed", str(s)] + ["--no-clocks"] * small, tree, 120)
        if rc != 0:
            return f"killed: cosim seed {s}: {out.strip()[-160:]}" if rc is not None else "killed: cosim timeout"
    return "survived"


def main(argv=None):
    ap = argparse.ArgumentParser(description="Mutation test of a module of rtl/core or rtl/panel.")
    ap.add_argument("--module", required=True)
    ap.add_argument("--count", type=int, default=20)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) // 4))
    ap.add_argument("--match", help="mutate only the lines whose code matches this regular expression")
    args = ap.parse_args(argv)

    part = "core" if (ROOT / f"rtl/core/{args.module}.sv").exists() else "panel"
    src = ROOT / f"rtl/{part}/{args.module}.sv"
    if not src.exists():
        print(f"no file {src}", file=sys.stderr)
        return 2
    text = src.read_text()
    cands = candidates(text, args.match)
    rng = random.Random(args.seed)
    chosen = rng.sample(cands, min(args.count, len(cands)))
    where = f" in lines that match {args.match!r}" if args.match else ""
    if args.module in ("pdp10_regs", "panel_signals"):
        tests = "emu/ks10-core-pl/tests/small.rs; formal yes"
    elif part == "panel":
        tests = "emu/ks10-panel/tests/pl.rs; formal no"
    else:
        tests = f"cosim seeds {COSIM_SEEDS}; formal no"
    print(f"{args.module}: {len(cands)} possible mutants{where}, testing {len(chosen)} "
          f"(seed {args.seed}; {tests})")

    def test(mtext):
        with tempfile.TemporaryDirectory(prefix="mutant-") as d:
            if args.module == "panel_signals":
                return test_regs_mutant(mtext, d, "rtl/panel/panel_signals")
            if part == "panel":
                return test_panel_mutant(args.module, mtext, d)
            return test_core_mutant(args.module, mtext, d)

    def one(c):
        mtext, line = apply(text, c)
        return c, line, test(mtext)

    # If the module itself fails, each mutant looks killed.
    result = test(text)
    if not result.startswith("survived"):
        print(f"{args.module}: the tests fail without a change: {result}", file=sys.stderr)
        return 2

    killed = survived = invalid = 0
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as ex:
        for c, line, result in ex.map(one, chosen):
            ln, oi, _ = c
            print(f"  line {ln + 1:4d} {OPERATORS[oi][0]:14s} {result}")
            print(f"            {line.strip()}")
            if result.startswith("killed"):
                killed += 1
            elif result.startswith("invalid"):
                invalid += 1
            else:
                survived += 1
    print(f"{args.module}: killed {killed}, survived {survived}, invalid {invalid}")
    return 0 if killed > 0 else 1


if __name__ == "__main__":
    sys.exit(main())
