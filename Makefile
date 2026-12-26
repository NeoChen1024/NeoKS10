# Commands of AGENTS.md, section "Build and verification".
# Heavy jobs run with nice -n 19.

PYTHON    ?= python3
CARGO     ?= cargo
VERILATOR ?= verilator
NICE      ?= nice -n 19

.PHONY: FORCE gen check check-gen check-py check-rust check-rtl check-cachesim check-oracle mem-trace perf cosim cosim-core cosim-pl cosim-panel cosim-memprobe ks10-cosim formal mutate synth synth-memprobe synth-core-path synth-core cross references its-boot its-boot-soft its-boot-neoks10 its-checkpoint its-chaosnet its-tcp its-boot-core mips its-build microcode microcode-test diag diag-soft diag-uop diag-core csl verify verify-build verify-jobs oracle oracle-sims oracle-klh10

# The targets that need these give them to cargo themselves. Without this,
# a variable on the command line reaches every recipe, and `cargo test` of
# check-rust also runs the tests of the disk image.
unexport KS10_ITS_DISK KS10_DIAG_DIR KS10_ORACLE KS10_ORACLE_KLH10 KS10_UCODE_V123 KS10_UCODE_V130 KS10_TOPS10_TAPE

BUILD_DIR ?= build
MEMPROBE_RTL = rtl/gen/regmap_pkg.sv rtl/memprobe/memprobe_sync.sv \
               rtl/memprobe/memprobe_pattern.sv rtl/memprobe/memprobe_gen.sv \
               rtl/memprobe/memprobe_hist_bank.sv rtl/memprobe/memprobe_hist.sv \
               rtl/memprobe/memprobe_regs.sv \
               rtl/memprobe/memprobe_core.sv
MEMPROBE_TOP = rtl/memprobe/memprobe_top.sv
# The pipelined core (docs/core.md).
CORE_RTL = rtl/core/pdp10_pkg.sv rtl/gen/pdp10_ops_pkg.sv rtl/core/pdp10_decode.sv \
           rtl/core/pdp10_alu.sv rtl/core/pdp10_divide.sv rtl/core/pdp10_long.sv \
           rtl/core/pdp10_float.sv rtl/core/pdp10_sys.sv \
           rtl/core/pdp10_page.sv rtl/core/pdp10_core.sv rtl/gen/ks10_ecc_pkg.sv \
           rtl/core/pdp10_ram.sv rtl/core/pdp10_mem.sv rtl/core/pdp10_cpu.sv
CORE_PL_RTL = rtl/gen/regmap_pkg.sv rtl/gen/panel_pkg.sv rtl/panel/panel_signals.sv rtl/panel/panel_lamps.sv \
              rtl/core/pdp10_regs.sv rtl/core/pdp10_pl.sv
# The picture of the front panel, without and with the cells of the FPGA.
PANEL_RTL = rtl/gen/panel_pkg.sv rtl/panel/panel_video.sv rtl/panel/panel_tmds.sv rtl/panel/panel_dvi.sv
COSIM_SEEDS ?= 1 2 3 4

# Write the files that come from spec/.
gen:
	$(PYTHON) spec/gen_regmap.py
	$(PYTHON) spec/gen_instructions.py
	$(PYTHON) spec/gen_devices.py
	$(PYTHON) spec/gen_microcode.py --its $(ITS_TREE)
	$(PYTHON) spec/gen_impldef.py
	$(PYTHON) spec/gen_state.py
	$(PYTHON) spec/gen_ecc.py --its $(ITS_TREE)
	$(PYTHON) spec/gen_panel.py
	cd emu && $(CARGO) run -q --locked -p neoks10 -- help --markdown > ../docs/console.md

# Format, lint, unit tests, a check that the generated files are current,
# and a short random differential run against the reference emulator.
check: check-gen check-py check-rust check-rtl check-cachesim check-oracle

# The instruction table is also compared with the ITS sources of the
# submodule 3rdparty/its (microcode, MIDAS, KSDEFS).
ITS_TREE = 3rdparty/its
check-gen:
	$(PYTHON) spec/gen_regmap.py --check
	$(PYTHON) spec/gen_instructions.py --check --its $(ITS_TREE)
	$(PYTHON) spec/gen_devices.py --check --its $(ITS_TREE)
	$(PYTHON) spec/gen_microcode.py --check --its $(ITS_TREE)
	$(PYTHON) spec/gen_impldef.py --check
	$(PYTHON) spec/gen_state.py --check
	$(PYTHON) spec/gen_ecc.py --check --its $(ITS_TREE)
	$(PYTHON) spec/gen_panel.py --check
	cd emu && $(CARGO) run -q --locked -p neoks10 -- help --markdown | diff -u ../docs/console.md -

check-py:
	$(PYTHON) -m unittest discover -s spec

check-rust:
	cd emu && $(CARGO) fmt --check
	cd emu && $(NICE) $(CARGO) clippy --locked --all-targets -- -D warnings
	cd emu && $(NICE) $(CARGO) test --locked

# 2000 random instructions against each reference emulator that `make
# oracle` built (emu/ks10-core-soft/tests/oracle.rs). Without one, the target says
# SKIPPED for it and does not fail.
ORACLE_CASES ?= 2000
check-oracle:
	@vars=""; \
	if [ -x $(ORACLE_SIMH) ]; then vars="$$vars KS10_ORACLE=$(ORACLE_SIMH)"; \
	else echo "check-oracle: SIMH SKIPPED, $(ORACLE_SIMH) is missing (make oracle)"; fi; \
	if [ -x $(ORACLE_KLH10) ]; then vars="$$vars KS10_ORACLE_KLH10=$(ORACLE_KLH10)"; \
	else echo "check-oracle: KLH10 SKIPPED, $(ORACLE_KLH10) is missing (make oracle)"; fi; \
	if [ -n "$$vars" ]; then \
	    cd emu && env $$vars KS10_ORACLE_CASES=$(ORACLE_CASES) \
	        $(NICE) $(CARGO) test -q --locked --release -p ks10-core-soft --test oracle -- --nocapture; \
	fi

check-rtl:
	$(VERILATOR) --lint-only -Wall rtl/gen/regmap_pkg.sv
	$(VERILATOR) --lint-only -Wall rtl/gen/ks10_ecc_pkg.sv
	$(VERILATOR) --lint-only -Wall --top-module memprobe_top \
	    tb/memprobe/lint_stubs.sv $(MEMPROBE_RTL) $(MEMPROBE_TOP)
	for n in 5 6 7; do $(VERILATOR) --lint-only -Wall -Wno-UNUSEDSIGNAL -GSTAGES=$$n \
	    --top-module core_path rtl/core-path/core_path.sv || exit 1; done
	$(VERILATOR) --lint-only -Wall -Wno-UNUSEDSIGNAL -Wno-PINMISSING --top-module pdp10_top \
	    +define+PANEL_STUBS tb/memprobe/lint_stubs.sv $(CORE_RTL) $(CORE_PL_RTL) \
	    $(filter-out rtl/gen/panel_pkg.sv,$(PANEL_RTL)) rtl/panel/panel_hdmi.sv rtl/core/pdp10_top.sv

# The cache model of Part A of docs/mem-path-experiment.md and its tests.
CACHESIM = $(BUILD_DIR)/tb/cachesim/cachesim
$(CACHESIM): tb/cachesim/cachesim.cpp
	mkdir -p $(dir $@)
	$(CXX) -std=c++17 -O2 -Wall -Wextra -Werror -o $@ $<

check-cachesim: $(CACHESIM)
	$(CACHESIM) --test

# Part A of docs/mem-path-experiment.md: the trace of the ITS boot on the
# microcode-level model (a copy of the disk image), and the cache model.
MEM_TRACE_DIR = $(abspath $(BUILD_DIR))/mem-trace
mem-trace: $(CACHESIM)
	@test -n "$(KS10_ITS_DISK)" || { echo "mem-trace: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	cd emu && $(NICE) $(CARGO) build --locked --release -p ks10-core-uop --example mem_trace
	mkdir -p $(MEM_TRACE_DIR)
	$(NICE) emu/target/release/examples/mem_trace "$(KS10_ITS_DISK)" $(MEM_TRACE_DIR)/rp0.dsk $(MEM_TRACE_DIR)/its-boot.trace
	$(NICE) $(CACHESIM) $(MEM_TRACE_DIR)/its-boot.trace

# The performance model of the pipelined core (docs/perf-model.md): the
# workload of `make mips` on ks10-core-soft, and the clocks for each
# instruction of each candidate pipeline. It fails if the decoder of the
# model does not agree with the processor.
PERF_DIR = $(abspath $(BUILD_DIR))/perf
perf:
	@test -n "$(KS10_ITS_DISK)" || { echo "perf: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	cd emu && $(NICE) $(CARGO) build --locked --release -p ks10-perf
	mkdir -p $(PERF_DIR)
	$(NICE) emu/target/release/ks10-perf "$(KS10_ITS_DISK)" $(PERF_DIR)/rp0.dsk > $(PERF_DIR)/report.txt; \
	    rc=$$?; cat $(PERF_DIR)/report.txt; exit $$rc

# Verilator testbenches. Each seed also selects the ratio of the two clocks.
TB_CORE = $(BUILD_DIR)/tb/memprobe/tb_core

$(TB_CORE): $(MEMPROBE_RTL) tb/memprobe/tb_core.cpp tb/gen/regmap.h
	mkdir -p $(BUILD_DIR)/tb/memprobe/obj
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -Wall --top-module memprobe_core \
	    -GBUILD=32\'h5EED0001 -Mdir $(BUILD_DIR)/tb/memprobe/obj -o ../tb_core \
	    -CFLAGS -O1 -CFLAGS -std=c++17 $(MEMPROBE_RTL) tb/memprobe/tb_core.cpp

# tb_hist with the 4 banks of the design, and with 1 bank (a full FIFO).
TB_HIST4 = $(BUILD_DIR)/tb/memprobe/tb_hist4
TB_HIST1 = $(BUILD_DIR)/tb/memprobe/tb_hist1
HIST_SRC = rtl/memprobe/memprobe_hist_bank.sv rtl/memprobe/memprobe_hist.sv tb/memprobe/tb_hist.cpp

$(TB_HIST4): $(HIST_SRC)
	mkdir -p $(BUILD_DIR)/tb/memprobe/obj_hist4
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -Wall --top-module memprobe_hist -GBANKS_LOG2=2 \
	    -Mdir $(BUILD_DIR)/tb/memprobe/obj_hist4 -o ../tb_hist4 -CFLAGS -O1 -CFLAGS -std=c++17 $(HIST_SRC)

$(TB_HIST1): $(HIST_SRC)
	mkdir -p $(BUILD_DIR)/tb/memprobe/obj_hist1
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -Wall --top-module memprobe_hist -GBANKS_LOG2=0 \
	    -Mdir $(BUILD_DIR)/tb/memprobe/obj_hist1 -o ../tb_hist1 -CFLAGS -O1 -CFLAGS -std=c++17 $(HIST_SRC)

# The pipelined core with random programs: ks10-cosim runs the testbench and
# compares each instruction with ks10-core-soft (docs/core.md).
TB_PDP10 = $(BUILD_DIR)/tb/core/tb_core
CORE_RECORDS ?= 300000
$(TB_PDP10): $(CORE_RTL) tb/core/tb_core.cpp tb/core/axi_memory.h
	mkdir -p $(BUILD_DIR)/tb/core/obj
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -Wall -Wno-UNUSEDSIGNAL --assert \
	    --top-module pdp10_cpu -Mdir $(BUILD_DIR)/tb/core/obj -o ../tb_core \
	    -CFLAGS -O2 -CFLAGS -std=c++17 -CFLAGS -I$(CURDIR)/tb/core $(CORE_RTL) tb/core/tb_core.cpp

# The same core with a cache of 64 words, so that lines go and come often.
TB_PDP10_SMALL = $(BUILD_DIR)/tb/core/tb_small
$(TB_PDP10_SMALL): $(CORE_RTL) tb/core/tb_core.cpp tb/core/axi_memory.h
	mkdir -p $(BUILD_DIR)/tb/core/obj2
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -Wall -Wno-UNUSEDSIGNAL --assert \
	    -GSET_BITS=2 --top-module pdp10_cpu -Mdir $(BUILD_DIR)/tb/core/obj2 -o ../tb_small \
	    -CFLAGS -O2 -CFLAGS -std=c++17 -CFLAGS -I$(CURDIR)/tb/core $(CORE_RTL) tb/core/tb_core.cpp

# The same core with form 1 of the waits (docs/core.md, "Waits and bypasses").
TB_PDP10_FORM1 = $(BUILD_DIR)/tb/core/tb_form1
$(TB_PDP10_FORM1): $(CORE_RTL) tb/core/tb_core.cpp tb/core/axi_memory.h
	mkdir -p $(BUILD_DIR)/tb/core/obj1
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -Wall -Wno-UNUSEDSIGNAL --assert \
	    -GBYPASS=0 -GAHEAD=0 -GSET_BITS=2 --top-module pdp10_cpu -Mdir $(BUILD_DIR)/tb/core/obj1 -o ../tb_form1 \
	    -CFLAGS -O2 -CFLAGS -std=c++17 -CFLAGS -I$(CURDIR)/tb/core $(CORE_RTL) tb/core/tb_core.cpp

ks10-cosim:
	cd emu && $(NICE) $(CARGO) build --locked --release -p ks10-cosim

# The core with its registers, for the program of the PS.
TB_PDP10_PL = $(BUILD_DIR)/tb/core/tb_pl
$(TB_PDP10_PL): $(CORE_RTL) $(CORE_PL_RTL) tb/core/tb_pl.cpp tb/core/axi_memory.h tb/gen/regmap.h
	mkdir -p $(BUILD_DIR)/tb/core/objp
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -O3 -Wall -Wno-UNUSEDSIGNAL --assert \
	    --top-module pdp10_pl -Mdir $(BUILD_DIR)/tb/core/objp -o ../tb_pl \
	    -CFLAGS -O2 -CFLAGS -std=c++17 -CFLAGS -I$(CURDIR)/tb/gen -CFLAGS -I$(CURDIR)/tb/core \
	    $(CORE_RTL) $(CORE_PL_RTL) tb/core/tb_pl.cpp

cosim-core: $(TB_PDP10) $(TB_PDP10_SMALL) $(TB_PDP10_FORM1) ks10-cosim
	@pids=; for s in $(COSIM_SEEDS); do \
	    $(NICE) emu/target/release/ks10-cosim $(TB_PDP10) --seed $$s --records $(CORE_RECORDS) & pids="$$pids $$!"; \
	    $(NICE) emu/target/release/ks10-cosim $(TB_PDP10_SMALL) --no-clocks --seed 1$$s --records $(CORE_RECORDS) & pids="$$pids $$!"; \
	done; \
	$(NICE) emu/target/release/ks10-cosim $(TB_PDP10_FORM1) --no-clocks --records $(CORE_RECORDS) & pids="$$pids $$!"; \
	fail=0; for p in $$pids; do wait $$p || fail=1; done; exit $$fail

# The testbenches of rtl/memprobe with each seed.
cosim: cosim-core cosim-pl cosim-panel cosim-memprobe

# Short programs through the registers, with the driver of the PS.
cosim-pl: $(TB_PDP10_PL)
	cd emu && KS10_PL_MODEL=$(abspath $(TB_PDP10_PL)) $(NICE) $(CARGO) test -q --locked --release -p ks10-core-pl --test small

# The picture of the front panel in the PL, against that of emu/ks10-panel.
TB_PANEL = $(BUILD_DIR)/tb/panel/tb_panel
$(TB_PANEL): $(PANEL_RTL) rtl/panel/panel_lamps.sv tb/panel/panel_sim.sv tb/panel/tb_panel.cpp \
             rtl/gen/panel_map.hex rtl/gen/panel_tiles.hex
	mkdir -p $(BUILD_DIR)/tb/panel/obj
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -O3 -Wall --top-module panel_sim \
	    -GMAP_FILE='"$(CURDIR)/rtl/gen/panel_map.hex"' -GTILES_FILE='"$(CURDIR)/rtl/gen/panel_tiles.hex"' \
	    -Mdir $(BUILD_DIR)/tb/panel/obj -o ../tb_panel -CFLAGS -O2 -CFLAGS -std=c++17 \
	    $(PANEL_RTL) rtl/panel/panel_lamps.sv tb/panel/panel_sim.sv tb/panel/tb_panel.cpp

cosim-panel: $(TB_PANEL)
	cd emu && KS10_PANEL_MODEL=$(abspath $(TB_PANEL)) $(NICE) $(CARGO) test -q --locked --release -p ks10-panel --test pl

cosim-memprobe: $(TB_CORE) $(TB_HIST4) $(TB_HIST1)
	for s in $(COSIM_SEEDS); do \
	    $(NICE) $(TB_HIST4) --banks 4 --seed $$s || exit 1; \
	    $(NICE) $(TB_HIST1) --banks 1 --seed $$s || exit 1; \
	    $(NICE) $(TB_CORE) --pattern tests/memprobe-pattern.txt --seed $$s || exit 1; \
	done

# SymbiYosys tasks: proof and reachability, each with a limit of 600 s
# (the timeout option of the .sby file). A timeout is not a pass. All modules
# run; the exit status is 1 if a task of any module did not pass.
# MODULE selects one of: gen regs. Without MODULE, all run. The file is
# tb/memprobe/<MODULE>.sby.
FORMAL_MODULES = gen regs pdp10_mem pdp10_regs
formal:
	@mkdir -p $(CURDIR)/$(BUILD_DIR)/formal
	@fail=0; for m in $(or $(MODULE),$(FORMAL_MODULES)); do \
	    log=$(CURDIR)/$(BUILD_DIR)/formal/$$m.log; \
	    (cd $$(dirname tb/*/$$m.sby) && $(NICE) sby -f --prefix $(CURDIR)/$(BUILD_DIR)/formal/$$m $$m.sby) \
	        > $$log 2>&1; rc=$$?; \
	    grep -E "DONE \(" $$log | sed "s/^/$$m: /"; \
	    if [ $$rc -ne 0 ]; then echo "$$m: sby exit status $$rc, see $$log"; fail=1; fi; \
	done; exit $$fail

# Mutation test of one module of rtl/memprobe, rtl/core or rtl/panel: make mutate
# MODULE=memprobe_gen. MATCH=<regex> mutates only the lines that match it
# (the code of a new behaviour).
MUTANTS ?= 20
mutate: ks10-cosim
	$(PYTHON) tb/mutate.py --module $(MODULE) --count $(MUTANTS) $(if $(MATCH),--match '$(MATCH)')

# Vivado builds of rtl/memprobe. The design is checked at 100 MHz; the other
# clocks of the HP side (SYNTH_CLOCKS="50 150") are optional: if one does not
# meet timing, record it, do not change the design for it. Set VIVADO if
# vivado is not in PATH. Read build/fpga/memprobe-<MHz>/timing.rpt after it.
SYNTH_CLOCKS ?= 100
synth: synth-memprobe

synth-memprobe:
	@for c in $(SYNTH_CLOCKS); do \
	    echo "memprobe $$c MHz:"; \
	    CLK_MHZ=$$c OUT=$(CURDIR)/$(BUILD_DIR)/fpga/memprobe-$$c sh fpga/memprobe/build.sh || exit 1; \
	done

# The timing experiment of the pipelined core (docs/core.md): one build for
# each number of stages and each clock period in ns. It is a measurement: a
# build that misses the period is not an error.
CORE_STAGES ?= 5 6 7
CORE_PERIODS ?= 8 10
synth-core-path:
	@for p in $(CORE_PERIODS); do for n in $(CORE_STAGES); do \
	    STAGES=$$n PERIOD=$$p OUT=$(CURDIR)/$(BUILD_DIR)/fpga/core-path-$$n-1-$$p sh fpga/core-path/build.sh || exit 1; \
	done; done

# The pipelined core alone, with block RAM in place of the cache, for each
# period of CORE_PERIODS. It is a measurement, as synth-core-path.
synth-core:
	@for p in $(CORE_PERIODS); do \
	    PERIOD=$$p OUT=$(CURDIR)/$(BUILD_DIR)/fpga/core-$$p sh fpga/core/build.sh || exit 1; \
	done

# The programs of emu/ for the board: a static armv7 musl binary in
# emu/target/armv7-unknown-linux-musleabihf/release/. The linker is in
# emu/.cargo/config.toml. Also the lint and the unit tests for that target,
# the tests under qemu-arm (32-bit ABI, code only for ARM).
CROSS_TARGET = armv7-unknown-linux-musleabihf
QEMU_ARM ?= qemu-arm
# The board has no window system, so it does not get neoks10-panel.
CROSS_PACKAGES = --workspace --exclude neoks10-panel
cross:
	cd emu && $(NICE) $(CARGO) clippy --locked $(CROSS_PACKAGES) --all-targets --target $(CROSS_TARGET) -- -D warnings
	cd emu && CARGO_TARGET_ARMV7_UNKNOWN_LINUX_MUSLEABIHF_RUNNER=$(QEMU_ARM) \
	    $(NICE) $(CARGO) test --locked $(CROSS_PACKAGES) --target $(CROSS_TARGET)
	cd emu && $(NICE) $(CARGO) build --locked $(CROSS_PACKAGES) --release --target $(CROSS_TARGET)

# Boot ITS from the disk image of the ITS build (pdp10-ks): KS10_ITS_DISK
# names its rp0.dsk; dskdmp.tape and minsys.tape are in the same
# directory. The image is a third-party file, so the target uses copies
# in the build output.
# 1. The tests of emu/ks10-core-soft that need the image (boot, idle loop,
#    device work between events, tapes).
# 2. neoks10 runs tests/its-boot/boot.script with a record; a replay of
#    the record on a fresh copy must give the same CTY output.
ITS_BOOT_DIR = $(abspath $(BUILD_DIR))/its-boot
NEOKS10 = $(CURDIR)/emu/target/release/neoks10
its-boot: its-boot-soft its-boot-neoks10 its-checkpoint its-chaosnet its-tcp its-boot-core its-boot-pl

its-boot-soft:
	@test -n "$(KS10_ITS_DISK)" || { echo "its-boot: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	cd emu && KS10_ITS_DISK="$(abspath $(KS10_ITS_DISK))" $(NICE) $(CARGO) test --locked --release -p ks10-core-soft \
	    --test idle --test next_event --test tape

its-boot-neoks10:
	@test -n "$(KS10_ITS_DISK)" || { echo "its-boot: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	cd emu && $(NICE) $(CARGO) build --locked --release -p neoks10
	rm -rf $(ITS_BOOT_DIR) && mkdir -p $(ITS_BOOT_DIR)
	cp tests/its-boot/its.toml tests/its-boot/boot.script $(ITS_BOOT_DIR)/
	cp "$(KS10_ITS_DISK)" $(ITS_BOOT_DIR)/rp0.start
	cd $(ITS_BOOT_DIR) && for cpu in soft uop; do \
	    cp rp0.start rp0.dsk && \
	    $(NICE) $(NEOKS10) run its.toml --cpu $$cpu --no-control --script boot.script \
	        --record $$cpu.rec < /dev/null > $$cpu.out && \
	    grep -q "FREE BLOCKS" $$cpu.out && \
	    cp rp0.start rp0.dsk && \
	    $(NICE) $(NEOKS10) run --no-control --replay $$cpu.rec < /dev/null > $$cpu-replay.out && \
	    cmp $$cpu.out $$cpu-replay.out || { echo "its-boot: --cpu $$cpu failed" >&2; exit 1; }; \
	done
	rm -f $(ITS_BOOT_DIR)/rp0.start $(ITS_BOOT_DIR)/rp0.dsk
	@echo "its-boot: ITS booted on soft and uop, listed SYS;, and each replay gave the same output"

# Checkpoints of both processors (docs/emulator.md, "Checkpoints"):
# tests/its-boot/checkpoint.sh saves one on each processor when ITS is up,
# loads each on both processors, and replays each of these runs.
ITS_CKPT_DIR = $(abspath $(BUILD_DIR))/its-checkpoint
its-checkpoint:
	@test -n "$(KS10_ITS_DISK)" || { echo "its-checkpoint: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	cd emu && $(NICE) $(CARGO) build --locked --release -p neoks10
	$(NICE) sh tests/its-boot/checkpoint.sh $(NEOKS10) "$(abspath $(KS10_ITS_DISK))" $(ITS_CKPT_DIR)

# Two machines with ITS on one Chaosnet (docs/emulator.md, "Chaosnet").
ITS_CHAOS_DIR = $(abspath $(BUILD_DIR))/its-chaosnet
its-chaosnet:
	@test -n "$(KS10_ITS_DISK)" || { echo "its-chaosnet: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	cd emu && $(NICE) $(CARGO) build --locked --release -p neoks10
	$(NICE) sh tests/its-boot/chaosnet.sh $(NEOKS10) "$(abspath $(KS10_ITS_DISK))" $(ITS_CHAOS_DIR)

# ITS and programs of the host connect to each other (docs/emulator.md, "TCP/IP").
ITS_TCP_DIR = $(abspath $(BUILD_DIR))/its-tcp
its-tcp:
	@test -n "$(KS10_ITS_DISK)" || { echo "its-tcp: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	cd emu && $(NICE) $(CARGO) build --locked --release -p neoks10
	$(NICE) python3 tests/its-boot/tcp.py $(NEOKS10) "$(abspath $(KS10_ITS_DISK))" $(ITS_TCP_DIR)

# The boot, a login and MIDAS on the pipelined core in simulation, against
# ks10-core-soft (docs/core.md, "The comparison"). The parts run in parallel.
ITS_CORE_DIR = $(abspath $(BUILD_DIR))/its-core
ITS_CORE_PARTS ?= 8
its-boot-core: $(TB_PDP10) ks10-cosim
	@test -n "$(KS10_ITS_DISK)" || { echo "its-boot-core: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	rm -rf $(ITS_CORE_DIR) && mkdir -p $(ITS_CORE_DIR)
	$(NICE) emu/target/release/ks10-cosim $(TB_PDP10) --its "$(abspath $(KS10_ITS_DISK))" $(ITS_CORE_DIR) $(ITS_CORE_PARTS)

# The speed of a processor: neoks10 runs the fixed workload of
# tests/mips/mips.script three times on fresh copies of the disk image of
# the ITS build, and prints the statistics of each run (`run --stats`).
# The number of instructions is the same in each run. MIPS_CPU is the
# --cpu of neoks10 (soft or uop). No nice: the times are the result.
MIPS_DIR = $(abspath $(BUILD_DIR))/mips
MIPS_CPU ?= soft
mips:
	@test -n "$(KS10_ITS_DISK)" || { echo "mips: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	cd emu && $(NICE) $(CARGO) build --locked --release -p neoks10
	rm -rf $(MIPS_DIR) && mkdir -p $(MIPS_DIR)
	cp tests/mips/its.toml tests/mips/mips.script $(MIPS_DIR)/
	for k in 1 2 3; do \
	    cp "$(KS10_ITS_DISK)" $(MIPS_DIR)/rp0.dsk && \
	    (cd $(MIPS_DIR) && $(NEOKS10) run its.toml --cpu $(MIPS_CPU) --no-control --script mips.script --stats \
	        < /dev/null > run$$k.out 2> run$$k.err) && \
	    grep -q ":KILL" $(MIPS_DIR)/run$$k.out && grep "^neoks10:" $(MIPS_DIR)/run$$k.err || exit 1; \
	done
	rm -f $(MIPS_DIR)/rp0.dsk

# The ITS build on neoks10 with the soft core: build/pdp10-ks/build.tcl
# of the ITS tree with its/build/neoks10/build.tcl for the emulator. The
# work directory has a copy of build/ of the ITS tree and the input tapes
# of the ITS build, which are in the directory of KS10_ITS_DISK (the
# tapes of the SIMH build: minsys, minsrc, salv, dskdmp, sources). The
# result is out/neoks10/rp0.dsk and output.tape there, the log is
# build.log. ITS_BUILD_CPU and ITS_BUILD_PACE are the --cpu and --pace of
# neoks10. ITS_BUILD_MIPS is the --mips of --cpu soft, ITS_BUILD_UCYCLE_NS
# the --ucycle-ns of --cpu uop. ITS_BUILD_WAIT is the wait before each text (instructions of
# quiet output, or host for 0.1 s of host time). ITS_BUILD_TYPIST=no types
# with the delays of build/build.tcl instead of the rules of neoks10.
ITS_BUILD_DIR = $(abspath $(BUILD_DIR))/its-build
ITS_BUILD_TAPES = minsys minsrc salv dskdmp sources
ITS_BUILD_CPU ?= soft
ITS_BUILD_PACE ?= fast
ITS_BUILD_TYPIST ?= yes
ITS_BUILD_WAIT ?= 3400000
ITS_BUILD_MIPS ?= 30
ITS_BUILD_UCYCLE_NS ?= 40
its-build:
	@test -n "$(KS10_ITS_DISK)" || { echo "its-build: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	cd emu && $(NICE) $(CARGO) build --locked --release -p neoks10
	rm -rf $(ITS_BUILD_DIR) && mkdir -p $(ITS_BUILD_DIR)/out/neoks10
	cp -r $(ITS_TREE)/build $(ITS_BUILD_DIR)/build
	cp -r its/build/neoks10 $(ITS_BUILD_DIR)/build/
	for t in $(ITS_BUILD_TAPES); do \
	    cp "$(dir $(KS10_ITS_DISK))$$t.tape" $(ITS_BUILD_DIR)/out/neoks10/ || exit 1; \
	done
	cd $(ITS_BUILD_DIR) && EMULATOR=neoks10 NEOKS10=$(NEOKS10) NEOKS10_CPU=$(ITS_BUILD_CPU) NEOKS10_PACE=$(ITS_BUILD_PACE) \
	    NEOKS10_TYPIST=$(ITS_BUILD_TYPIST) NEOKS10_WAIT=$(ITS_BUILD_WAIT) NEOKS10_MIPS=$(ITS_BUILD_MIPS) NEOKS10_UCYCLE_NS=$(ITS_BUILD_UCYCLE_NS) \
	    $(NICE) expect -f build/neoks10/build.tcl > build.log 2>&1 \
	    || { tail -n 30 build.log; echo "its-build: failed, see $(ITS_BUILD_DIR)/build.log" >&2; exit 1; }
	grep -q "MAIN BUILD SCRIPT DONE" $(ITS_BUILD_DIR)/build.log
	@echo "its-build: done, $(ITS_BUILD_DIR)/out/neoks10/rp0.dsk"

# The microcode of the ITS build (emu/ks10-core-uop). KS10_ITS_DISK names rp0.dsk
# of the ITS build; output.tape, the dump tape of the build, is in the same
# directory. itstar (the submodule tools/itstar of 3rdparty/its, pinned
# there) extracts the listing KSHACK; MCR 262 into the build output.
# spec/micro.py compares its assembly with the listing, line by line. The
# test emu/ks10-core-uop/tests/ram_file.rs reads the RAM file from the disk as
# the 8080 does and compares it with the assembly (ucode.rs), and
# its_boot.rs boots ITS from the disk on the model. tests/deadline.rs runs
# the protocol of the PS for the device stops of the core on the ITS boot
# to IN OPERATION (archive/ucode-core/docs/pl-core.md, decision 54). The listing is
# extracted again only if output.tape is newer.
MICROCODE_DIR = $(abspath $(BUILD_DIR))/microcode
MICROCODE_LISTING = $(MICROCODE_DIR)/mcr.262
ITSTAR = $(ITS_TREE)/tools/itstar
ITS_TAPE = $(abspath $(dir $(KS10_ITS_DISK)))/output.tape
microcode: microcode-test

$(MICROCODE_LISTING): $(wildcard $(ITS_TAPE))
	@test -n "$(KS10_ITS_DISK)" || { echo "microcode: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	@test -f "$(ITS_TAPE)" || { echo "microcode: output.tape is not next to $(KS10_ITS_DISK)" >&2; exit 2; }
	@test -f $(ITSTAR)/itstar.c || { echo "microcode: run git -C $(ITS_TREE) submodule update --init tools/itstar" >&2; exit 2; }
	rm -rf $(MICROCODE_DIR)/tape && mkdir -p $(MICROCODE_DIR)/tape
	$(CC) -O2 -o $(MICROCODE_DIR)/itstar $(addprefix $(ITSTAR)/,itstar.c dirlst.c pack.c tapeio.c tm03.c unpack.c zopen.c)
	cd $(MICROCODE_DIR)/tape && $(NICE) ../itstar -xf "$(ITS_TAPE)" > ../itstar.log
	cp $(MICROCODE_DIR)/tape/kshack/mcr.262 $@.new && mv $@.new $@
	rm -rf $(MICROCODE_DIR)/tape

microcode-test: $(if $(KS10_ITS_DISK),$(MICROCODE_LISTING))
	@test -n "$(KS10_ITS_DISK)" || { echo "microcode: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	$(PYTHON) spec/micro.py --its $(ITS_TREE) --compare $(MICROCODE_LISTING)
	cd emu && KS10_ITS_DISK="$(abspath $(KS10_ITS_DISK))" \
	    $(NICE) $(CARGO) test --locked -p ks10-core-uop --test ram_file --test its_boot --test resume -- --nocapture
	cd emu && KS10_ITS_DISK="$(abspath $(KS10_ITS_DISK))" \
	    $(NICE) $(CARGO) test --locked -p ks10-core-uop --test deadline -- --nocapture its_boot

# The DEC KS10 processor diagnostics (docs/verification.md, "Diagnostics").
# The tape comes from `make references`. t10backup of tapeutils (the
# submodule tools/tapeutils of 3rdparty/its, pinned there) extracts the
# files into the build output. The test emu/ks10-core-soft/tests/diag.rs runs the
# programs of the run file SMCPU.CMD. emu/ks10-core-uop/tests/diag.rs runs
# them on the microcode-level model: with the ITS microcode, with the DEC
# microcode V117 of the same tape, with V123 of the microcode tape
# BB-M917A-BK (also from `make references`), and with V130 from its listing
# in the submodule 3rdparty/KS10FPGA (SKIPPED without it). tests/tops10_tape.rs
# boots the TOPS-10 7.04 KS tape BB-X138C-BB with MT, up to the monitor.
# tests/dsxla.rs makes the diagnostic magtape DSXLA from the files of the
# diagnostic tape and runs SMCPU.CMD under its monitor SMMAG.
# tests/deadline.rs runs the protocol of the PS for the device stops of
# the core on DSKEC with V117 and on DSKAI with the ITS microcode
# (archive/ucode-core/docs/pl-core.md, decision 54); its ITS boot runs in `make microcode`.
# The files are extracted again only if the tape is newer than the stamp.
DIAG_DIR = $(abspath $(BUILD_DIR))/diag
DIAG_TAPE = references/trailing-edge/tapes/ks_diag_gs.tap.bz2
DIAG_STAMP = $(DIAG_DIR)/extracted
TAPEUTILS = $(ITS_TREE)/tools/tapeutils
diag: diag-soft diag-uop diag-core

$(DIAG_STAMP): $(wildcard $(DIAG_TAPE))
	@test -f $(DIAG_TAPE) || { echo "diag: $(DIAG_TAPE) is missing; run make references" >&2; exit 2; }
	@test -f $(TAPEUTILS)/t10backup.c || { echo "diag: run git -C $(ITS_TREE) submodule update --init tools/tapeutils" >&2; exit 2; }
	rm -rf $(DIAG_DIR) && mkdir -p $(DIAG_DIR)/files
	$(CC) -O2 -o $(DIAG_DIR)/t10backup $(TAPEUTILS)/t10backup.c $(TAPEUTILS)/tapeio.c
	bunzip2 -c $(DIAG_TAPE) > $(DIAG_DIR)/ks_diag_gs.tap
	cd $(DIAG_DIR)/files && ../t10backup -x -f ../ks_diag_gs.tap '*' > ../t10backup.log
	touch $@

diag-soft: $(DIAG_STAMP)
	cd emu && KS10_DIAG_DIR=$(DIAG_DIR)/files $(NICE) $(CARGO) test --locked --release -p ks10-core-soft \
	    --test diag -- --nocapture

# The same work on the core with its registers, with the driver of the PS
# (emu/ks10-core-pl/tests/its_boot.rs). Then neoks10 runs the start of the boot on
# it with a record, and the replay on the software processor must give the same
# state.
ITS_PL_DIR = $(abspath $(BUILD_DIR))/its-pl
ITS_PL_PARTS ?= 8
its-boot-pl: $(TB_PDP10_PL)
	@test -n "$(KS10_ITS_DISK)" || { echo "its-boot-pl: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	cd emu && KS10_PL_MODEL=$(abspath $(TB_PDP10_PL)) KS10_ITS_DISK="$(abspath $(KS10_ITS_DISK))" \
	    KS10_PL_PARTS=$(ITS_PL_PARTS) $(NICE) $(CARGO) test --locked --release -p ks10-core-pl --test its_boot -- --nocapture
	cd emu && $(NICE) $(CARGO) build --locked --release -p neoks10
	rm -rf $(ITS_PL_DIR) && mkdir -p $(ITS_PL_DIR)
	cp tests/its-boot/its.toml tests/its-boot/pl.script $(ITS_PL_DIR)/
	cd $(ITS_PL_DIR) && cp "$(abspath $(KS10_ITS_DISK))" rp0.dsk && \
	    $(NICE) $(NEOKS10) run its.toml --cpu pl --pl-model $(abspath $(TB_PDP10_PL)) --no-control --stats \
	        --script pl.script --record pl.rec < /dev/null > pl.out 2> pl.err && \
	    cp "$(abspath $(KS10_ITS_DISK))" rp0.dsk && \
	    $(NICE) $(NEOKS10) run --no-control --replay pl.rec --cpu soft --stats < /dev/null > soft.out 2> soft.err && \
	    cmp pl.out soft.out && grep '^neoks10: state' pl.err > pl.state && grep '^neoks10: state' soft.err > soft.state && \
	    cmp pl.state soft.state
	rm -f $(ITS_PL_DIR)/rp0.dsk
	@echo "its-boot-pl: the replay on soft gave the same output and the same state"

# The DEC diagnostics without paging on the pipelined core, up to
# DIAG_PASSES passes of each program (docs/core.md, "The comparison").
DIAG_PASSES ?= 2
diag-core: $(TB_PDP10) ks10-cosim $(DIAG_STAMP)
	KS10_DIAG_DIR=$(DIAG_DIR)/files $(NICE) emu/target/release/ks10-cosim $(TB_PDP10) --diag $(DIAG_PASSES)

UCODE_V123_TAPE = references/trailing-edge/tapes/bb-m917a-bk_t1020_ks_mcrd_v123.tap.bz2
UCODE_V123_DIR = $(DIAG_DIR)/v123
UCODE_V123_STAMP = $(UCODE_V123_DIR)/extracted
$(UCODE_V123_STAMP): $(wildcard $(UCODE_V123_TAPE)) $(DIAG_STAMP)
	@test -f $(UCODE_V123_TAPE) || { echo "diag: $(UCODE_V123_TAPE) is missing; run make references" >&2; exit 2; }
	rm -rf $(UCODE_V123_DIR) && mkdir -p $(UCODE_V123_DIR)/files
	bunzip2 -c $(UCODE_V123_TAPE) > $(UCODE_V123_DIR)/v123.tap
	cd $(UCODE_V123_DIR)/files && $(DIAG_DIR)/t10backup -x -f ../v123.tap '*' > ../t10backup.log
	touch $@

TOPS10_TAPE_BZ2 = references/trailing-edge/tapes/tops10_ks_bootable_bb-x138c-bb_704.tap.bz2
TOPS10_TAPE = $(DIAG_DIR)/tops10/t704.tap
$(TOPS10_TAPE): $(wildcard $(TOPS10_TAPE_BZ2)) $(DIAG_STAMP)
	@test -f $(TOPS10_TAPE_BZ2) || { echo "diag: $(TOPS10_TAPE_BZ2) is missing; run make references" >&2; exit 2; }
	mkdir -p $(dir $@)
	bunzip2 -c $(TOPS10_TAPE_BZ2) > $@

UCODE_V130 ?= $(abspath 3rdparty/KS10FPGA/microcode/V130/ks10.mcr)
diag-uop: $(DIAG_STAMP) $(UCODE_V123_STAMP) $(TOPS10_TAPE)
	cd emu && KS10_DIAG_DIR=$(DIAG_DIR)/files KS10_UCODE_V130=$(UCODE_V130) \
	    KS10_UCODE_V123=$(UCODE_V123_DIR)/files/ks10.ram KS10_TOPS10_TAPE=$(TOPS10_TAPE) \
	    $(NICE) $(CARGO) test --locked --release -p ks10-core-uop \
	    --test diag --test tops10_tape --test dsxla -- --nocapture
	cd emu && KS10_DIAG_DIR=$(DIAG_DIR)/files $(NICE) $(CARGO) test --locked --release -p ks10-core-uop \
	    --test deadline -- --nocapture --skip its_boot

# The DEC 8080 console program for the model of the CSL board
# (emu/ks10-csl, docs/csl-model.md, "The program"): the ROM images
# of version 5.2 and the tape with its listing and sources, both from
# `make references`. The zipfile module of Python unpacks the images;
# t10backup (built for the diagnostics) extracts the tape. The files are
# extracted again only if a source is newer than the stamp.
CSL_DIR = $(abspath $(BUILD_DIR))/csl
CSL_ZIP = references/bitsavers/pdf/dec/pdp10/KS10/firmware/KS10_CSL_V5.2.zip
CSL_TAPE = references/trailing-edge/tapes/ks10_8080_microcode.tap.bz2
CSL_STAMP = $(CSL_DIR)/extracted

$(CSL_STAMP): $(wildcard $(CSL_ZIP) $(CSL_TAPE)) $(DIAG_STAMP)
	@test -f $(CSL_ZIP) && test -f $(CSL_TAPE) || { echo "csl: $(CSL_ZIP) or $(CSL_TAPE) is missing; run make references" >&2; exit 2; }
	rm -rf $(CSL_DIR) && mkdir -p $(CSL_DIR)/rom $(CSL_DIR)/tape
	$(PYTHON) -m zipfile -e $(CSL_ZIP) $(CSL_DIR)/rom
	bunzip2 -c $(CSL_TAPE) > $(CSL_DIR)/ks10_8080_microcode.tap
	cd $(CSL_DIR)/tape && $(DIAG_DIR)/t10backup -x -f ../ks10_8080_microcode.tap '*' > ../t10backup.log
	touch $@

csl: $(CSL_STAMP)
	cd emu && KS10_CSL_DIR=$(CSL_DIR) KS10_ITS_DISK="$(KS10_ITS_DISK)" $(NICE) $(CARGO) test --locked --release -p ks10-csl -- --nocapture

# The rows of AGENTS.md for a change of the software processor or a
# device, and before a merge: check, microcode, diag and its-boot. Run it
# as `make -j verify KS10_ITS_DISK=<rp0.dsk>`. verify-build compiles the
# test programs first, so that the parallel jobs do not wait for the
# build lock of cargo. -k runs the other jobs after a failure; -Otarget
# keeps the output of each job together.
verify: verify-build
	+$(MAKE) -k -Otarget verify-jobs

verify-jobs: check microcode-test diag its-boot

verify-build:
	@test -n "$(KS10_ITS_DISK)" || { echo "verify: KS10_ITS_DISK must name rp0.dsk of the ITS build" >&2; exit 2; }
	cd emu && $(NICE) $(CARGO) test --locked --no-run
	cd emu && $(NICE) $(CARGO) test --locked --release --no-run -p ks10-core-soft -p ks10-core-uop
	cd emu && $(NICE) $(CARGO) build --locked --release -p neoks10 -p ks10-cosim

# The reference emulators with their trace hooks (oracle/). Each source is
# a submodule of 3rdparty/its, which must be at the commit of its pin
# file. The build works on a copy in the build output; the submodules stay
# clean.
ORACLE_DIR = $(abspath $(BUILD_DIR))/oracle
SIMS = $(ITS_TREE)/tools/sims
SIMS_COMMIT = $(shell sed -n 's/^commit //p' oracle/sims.pin)
ORACLE_SIMH = $(ORACLE_DIR)/sims/BIN/pdp10-ks
KLH10_SRC = $(ITS_TREE)/tools/klh10
KLH10_COMMIT = $(shell sed -n 's/^commit //p' oracle/klh10.pin)
ORACLE_KLH10 = $(ORACLE_DIR)/klh10/tmp/bld-ks-its/kn10-ks-its
oracle: oracle-sims oracle-klh10

oracle-sims:
	@test -f $(SIMS)/makefile || { echo "oracle: run git -C $(ITS_TREE) submodule update --init tools/sims" >&2; exit 2; }
	@test "$$(git -C $(SIMS) rev-parse HEAD)" = "$(SIMS_COMMIT)" || { echo "oracle: tools/sims is not at the commit of oracle/sims.pin" >&2; exit 2; }
	rm -rf $(ORACLE_DIR)/sims && mkdir -p $(ORACLE_DIR)/sims
	git -C $(SIMS) archive HEAD | tar -x -C $(ORACLE_DIR)/sims
	cd $(ORACLE_DIR)/sims && patch -p1 < $(CURDIR)/oracle/sims-trace.patch
	$(NICE) $(MAKE) -C $(ORACLE_DIR)/sims pdp10-ks

# The configuration of the ITS tree (its Makefile, target $(KLH10)).
oracle-klh10:
	@test -f $(KLH10_SRC)/configure.ac || { echo "oracle: run git -C $(ITS_TREE) submodule update --init tools/klh10" >&2; exit 2; }
	@test "$$(git -C $(KLH10_SRC) rev-parse HEAD)" = "$(KLH10_COMMIT)" || { echo "oracle: tools/klh10 is not at the commit of oracle/klh10.pin" >&2; exit 2; }
	rm -rf $(ORACLE_DIR)/klh10 && mkdir -p $(ORACLE_DIR)/klh10/tmp
	git -C $(KLH10_SRC) archive HEAD | tar -x -C $(ORACLE_DIR)/klh10
	cd $(ORACLE_DIR)/klh10 && patch -p1 < $(CURDIR)/oracle/klh10-trace.patch
	cd $(ORACLE_DIR)/klh10 && ./autogen.sh
	cd $(ORACLE_DIR)/klh10/tmp && CONFFLAGS_USR="-DKLH10_DEV_DPTM03=0" ../configure
	$(NICE) $(MAKE) -C $(ORACLE_DIR)/klh10/tmp/bld-ks-its

# Third-party files (third-party.lock) into references/, which git ignores.
# bitsavers.org has an rsync server; pdp-10.trailing-edge.com is read with
# curl. The files keep their path of the site. The check fails if a file is
# not the one of the lock file.
TRAILING_EDGE = https://pdp-10.trailing-edge.com/
references:
	@mkdir -p references
	@grep -v '^#' third-party.lock | sed -n 's|^[0-9a-f]*  https://bitsavers.org/||p' \
	    > references/.bitsavers-files
	rsync -a --files-from=references/.bitsavers-files rsync://bitsavers.org/bitsavers/ \
	    references/bitsavers/
	@for p in $$(grep -v '^#' third-party.lock | sed -n 's|^[0-9a-f]*  $(TRAILING_EDGE)||p'); do \
	    f=references/trailing-edge/$$p; \
	    test -f $$f && continue; \
	    mkdir -p $$(dirname $$f) && echo "curl $$p" \
	        && curl -s -f -A "Mozilla/5.0" -o $$f $(TRAILING_EDGE)$$p || exit 1; \
	done
	@grep -v '^#' third-party.lock \
	    | sed -e 's|https://bitsavers.org/|references/bitsavers/|' \
	          -e 's|$(TRAILING_EDGE)|references/trailing-edge/|' \
	    | sha256sum --quiet -c -
	@echo "references: all files match third-party.lock"
