# Commands of AGENTS.md, section "Build and verification".
# Heavy jobs run with nice -n 19.

PYTHON    ?= python3
CARGO     ?= cargo
VERILATOR ?= verilator
NICE      ?= nice -n 19

.PHONY: FORCE gen check check-gen check-py check-rust check-rtl check-capi check-cachesim check-oracle mem-trace cosim cosim-sys cosim-sys-quick cosim-lock-prep cosim-fuzz cosim-diag cosim-long formal mutate synth synth-memprobe synth-ks10 synth-ks10-path cross references its-boot its-boot-soft its-boot-neoks10 its-checkpoint mips its-build microcode microcode-test diag diag-soft diag-uop csl verify verify-build verify-jobs oracle oracle-sims oracle-klh10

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
# The first core (docs/pl-core.md, step R1). The core takes MEM_WORDS from
# the package of the register map.
KS10_RTL = rtl/gen/regmap_pkg.sv rtl/gen/ks10_ucode_pkg.sv rtl/ks10/ks10_core_pkg.sv rtl/ks10/ks10_alu.sv \
           rtl/ks10/ks10_drom.sv rtl/ks10/ks10_cra.sv rtl/ks10/ks10_scad.sv \
           rtl/ks10/ks10_dbus.sv rtl/ks10/ks10_ramfile.sv rtl/ks10/ks10_flags.sv \
           rtl/ks10/ks10_mem.sv rtl/ks10/ks10_time.sv rtl/ks10/ks10_apr.sv rtl/ks10/ks10_bus.sv \
           rtl/ks10/ks10_seq.sv \
           rtl/ks10/ks10_core.sv
# The system of step R1c: the register block, the core, the guest memory and
# the signature (ks10_sys), and the top with the PS7 (ks10_top).
KS10_SYS_RTL = rtl/gen/ks10_sig_pkg.sv $(KS10_RTL) rtl/ks10/ks10_gmem.sv \
               rtl/ks10/ks10_sig.sv rtl/ks10/ks10_regs.sv rtl/ks10/ks10_sys.sv
COSIM_SEEDS ?= 1 2 3 4 5 6

# Write the files that come from spec/.
gen:
	$(PYTHON) spec/gen_regmap.py
	$(PYTHON) spec/gen_instructions.py
	$(PYTHON) spec/gen_devices.py
	$(PYTHON) spec/gen_microcode.py --its $(ITS_TREE)
	$(PYTHON) spec/gen_capi.py
	$(PYTHON) spec/gen_impldef.py
	$(PYTHON) spec/gen_state.py
	$(PYTHON) spec/gen_ecc.py --its $(ITS_TREE)
	cd emu && $(CARGO) run -q --locked -p neoks10 -- help --markdown > ../docs/console.md

# Format, lint, unit tests, a check that the generated files are current,
# and a short random differential run against the reference emulator.
check: check-gen check-py check-rust check-rtl check-capi check-cachesim check-oracle

# The instruction table is also compared with the ITS sources of the
# submodule 3rdparty/its (microcode, MIDAS, KSDEFS).
ITS_TREE = 3rdparty/its
check-gen:
	$(PYTHON) spec/gen_regmap.py --check
	$(PYTHON) spec/gen_instructions.py --check --its $(ITS_TREE)
	$(PYTHON) spec/gen_devices.py --check --its $(ITS_TREE)
	$(PYTHON) spec/gen_microcode.py --check --its $(ITS_TREE)
	$(PYTHON) spec/gen_capi.py --check
	$(PYTHON) spec/gen_impldef.py --check
	$(PYTHON) spec/gen_state.py --check
	$(PYTHON) spec/gen_ecc.py --check --its $(ITS_TREE)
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
	$(VERILATOR) --lint-only -Wall rtl/gen/ks10_ucode_pkg.sv
	$(VERILATOR) --lint-only -Wall -Wno-UNUSEDSIGNAL --top-module ks10_path \
	    rtl/gen/ks10_ucode_pkg.sv rtl/ks10-path/ks10_path.sv
	$(VERILATOR) --lint-only -Wall --top-module memprobe_top \
	    tb/memprobe/lint_stubs.sv $(MEMPROBE_RTL) $(MEMPROBE_TOP)
	$(VERILATOR) --lint-only -Wall --top-module ks10_core $(KS10_RTL)
	$(VERILATOR) --lint-only -Wall --top-module ks10_sys $(KS10_SYS_RTL)
	$(VERILATOR) --lint-only -Wall -Wno-PINMISSING --top-module ks10_top \
	    tb/memprobe/lint_stubs.sv $(KS10_SYS_RTL) rtl/ks10/ks10_top.sv

# A C++ caller of the C interface of the microcode-level model
# (spec/capi.toml): it links the static library of emu/ks10-capi. The
# libraries after it are those that `--print native-static-libs` names.
CAPI_LIB = emu/target/release/libks10_capi.a
CAPI_SMOKE = $(BUILD_DIR)/tb/capi/smoke
# Cargo knows the sources of the library (emu/ks10-capi, the model and
# their dependencies): the recipe always runs, and cargo writes the archive
# only if a source changed. So a target that depends on the archive is
# built again after a change of the model.
$(CAPI_LIB): FORCE
	cd emu && $(NICE) $(CARGO) build -q --locked --release -p ks10-capi

FORCE:

check-capi: $(CAPI_LIB)
	mkdir -p $(BUILD_DIR)/tb/capi
	$(CXX) -std=c++17 -Wall -Wextra -Werror -Itb/gen -o $(CAPI_SMOKE) tb/capi/smoke.cpp \
	    $(CAPI_LIB) -lgcc_s -lutil -lrt -lpthread -lm -ldl
	$(CAPI_SMOKE)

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

# The co-simulation of the first core with the microcode-level model
# (tb/ks10/tb_ks10.cpp): one build for each fill of the tests and each
# value of CYCLE_CLOCKS in KS10_CYCLE_CLOCKS. The case files come from the
# Rust side (emu/ks10-core-uop/examples/cosim_cases.rs); they are build
# output. The model gives values in them (the address of HALTLP), so they
# are written again at each run, and replaced only if they change.
# KS10_NOT_RUN_CASES has the case that must end as NOT RUN (decision 50):
# a run of it must fail.
# The builds tb_ks10_load_* have an empty control RAM (CRAM_FILE ""): the
# testbench loads it through the port of the PS (step R1b).
KS10_FILLS = 0000000000 a5a5a5a5a5
KS10_CYCLE_CLOCKS ?= 1 2 3 4
KS10_SEEDS ?= 1 2 3
KS10_CASES = $(BUILD_DIR)/tb/ks10/cases.txt
KS10_NOT_RUN_CASES = $(BUILD_DIR)/tb/ks10/not-run-cases.txt
TB_KS10 = $(foreach c,$(KS10_CYCLE_CLOCKS),$(foreach f,$(KS10_FILLS),$(BUILD_DIR)/tb/ks10/tb_ks10_c$(c)_f$(f)))
TB_KS10_LOAD = $(foreach c,$(KS10_CYCLE_CLOCKS),$(foreach f,$(KS10_FILLS),$(BUILD_DIR)/tb/ks10/tb_ks10_load_c$(c)_f$(f)))
# The random microwords of `make cosim`: KS10_FUZZ_RUNS runs in each build,
# each to at most KS10_FUZZ_LIMIT microcycles, with the seeds from 1 in the
# builds with an empty control RAM and the next seeds in the others, and
# the seeds of tests/ks10-fuzz-seeds.txt. A build must compare at least
# KS10_FUZZ_MIN microcycles, so that a generator that makes each run stop
# at once fails. `make cosim-fuzz` runs KS10_FUZZ_CAMPAIGN runs from the
# seed KS10_FUZZ_SEED in each build with an empty control RAM.
KS10_FUZZ_RUNS ?= 800
KS10_FUZZ_LIMIT ?= 5000
KS10_FUZZ_MIN ?= 600000
KS10_FUZZ_SEEDS = tests/ks10-fuzz-seeds.txt
KS10_FUZZ_SEED ?= 100001
KS10_FUZZ_CAMPAIGN ?= 20000

$(KS10_CASES) $(KS10_NOT_RUN_CASES): FORCE
	mkdir -p $(dir $@)
	cd emu && $(CARGO) run -q --locked --release -p ks10-core-uop --example cosim_cases \
	    $(if $(filter $(KS10_NOT_RUN_CASES),$@),-- --not-run) > $(abspath $@).new
	if cmp -s $@.new $@; then rm $@.new; else mv $@.new $@; fi

# tb_ks10_c<CYCLE_CLOCKS>_f<FILL in hex> and tb_ks10_load_c<CYCLE_CLOCKS>_f<FILL>
ks10_c = $(word 1,$(subst _f, ,$(1)))
ks10_f = $(word 2,$(subst _f, ,$(1)))
KS10_TB_DEPS = $(KS10_RTL) rtl/gen/ks10_cram.mem rtl/gen/ks10_drom.mem tb/ks10/tb_ks10.cpp \
               tb/gen/ks10_capi.h tb/gen/ks10_fields.h tb/gen/regmap.h $(CAPI_LIB)
# $(1): the name after tb_ks10_, $(2): the stem <CYCLE_CLOCKS>_f<FILL>, $(3):
# more options of Verilator. The make of Verilator does not know the
# library: the rm makes it link again.
define ks10_tb_build
	rm -f $(BUILD_DIR)/tb/ks10/tb_ks10_$(1)
	mkdir -p $(BUILD_DIR)/tb/ks10/obj_$(1)
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -Wall --top-module ks10_core \
	    -GCYCLE_CLOCKS=$(call ks10_c,$(2)) -GFILL=40\'h$(call ks10_f,$(2)) $(3) \
	    -Mdir $(BUILD_DIR)/tb/ks10/obj_$(1) -o ../tb_ks10_$(1) \
	    -CFLAGS -O1 -CFLAGS -std=c++17 -CFLAGS -DKS10_FILL=0x$(call ks10_f,$(2))ull \
	    -CFLAGS -DKS10_CYCLE_CLOCKS=$(call ks10_c,$(2)) \
	    -LDFLAGS "$(abspath $(CAPI_LIB)) -lgcc_s -lutil -lrt -lpthread -lm -ldl" \
	    $(KS10_RTL) tb/ks10/tb_ks10.cpp
endef
$(BUILD_DIR)/tb/ks10/tb_ks10_c%: $(KS10_TB_DEPS)
	$(call ks10_tb_build,c$*,$*,)
$(BUILD_DIR)/tb/ks10/tb_ks10_load_c%: $(KS10_TB_DEPS)
	$(call ks10_tb_build,load_c$*,$*,-GCRAM_FILE='""')

# The Verilator model of the system of step R1c (tb/ks10/tb_ks10_sys.cpp):
# tb_ks10_sys_c<CYCLE_CLOCKS>_f<FILL>, the builds of the bitstreams. ks10-pl
# drives it with --sim through the protocol of plio::sim. Cargo builds the
# program at each run, as the library of the C interface.
KS10_SYS_CLOCKS ?= 2 3 4
# The register BUILD of the Verilator builds; a bitstream has its commit.
KS10_SIM_BUILD = 5eed0001
# The guest memory alone (tb/ks10/tb_ks10_gmem.cpp): the times of its
# answers and its data, with a fill word that is not 0.
TB_KS10_GMEM = $(BUILD_DIR)/tb/ks10/tb_ks10_gmem
KS10_GMEM_FILL = 123456789
$(TB_KS10_GMEM): rtl/ks10/ks10_gmem.sv tb/ks10/tb_ks10_gmem.cpp
	mkdir -p $(BUILD_DIR)/tb/ks10/obj_gmem
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -Wall --top-module ks10_gmem \
	    -GFILL_WORD=36\'h$(KS10_GMEM_FILL) -GWORDS=65536 \
	    -Mdir $(BUILD_DIR)/tb/ks10/obj_gmem -o ../tb_ks10_gmem \
	    -CFLAGS -O1 -CFLAGS -std=c++17 -CFLAGS -DFILL_WORD=0x$(KS10_GMEM_FILL)ull \
	    -CFLAGS -DWORDS=65536 rtl/ks10/ks10_gmem.sv tb/ks10/tb_ks10_gmem.cpp
TB_KS10_SYS = $(foreach c,$(KS10_SYS_CLOCKS),$(foreach f,$(KS10_FILLS),$(BUILD_DIR)/tb/ks10/tb_ks10_sys_c$(c)_f$(f)))
KS10_PL = emu/target/release/ks10-pl
$(KS10_PL): FORCE
	cd emu && $(NICE) $(CARGO) build -q --locked --release -p ks10-pl
$(BUILD_DIR)/tb/ks10/tb_ks10_sys_c%: $(KS10_SYS_RTL) rtl/gen/ks10_cram.mem rtl/gen/ks10_drom.mem \
                                     tb/ks10/tb_ks10_sys.cpp tb/gen/regmap.h tb/gen/ks10_fields.h
	mkdir -p $(BUILD_DIR)/tb/ks10/obj_sys_c$*
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -Wall --top-module ks10_sys \
	    -GCYCLE_CLOCKS=$(call ks10_c,$*) -GFILL=40\'h$(call ks10_f,$*) -GBUILD=32\'h$(KS10_SIM_BUILD) \
	    -Mdir $(BUILD_DIR)/tb/ks10/obj_sys_c$* -o ../tb_ks10_sys_c$* \
	    -CFLAGS -O1 -CFLAGS -std=c++17 -CFLAGS -DKS10_FILL=0x$(call ks10_f,$*)ull \
	    -CFLAGS -DKS10_CYCLE_CLOCKS=$(call ks10_c,$*) $(KS10_SYS_RTL) tb/ks10/tb_ks10_sys.cpp

# A run that ends as NOT RUN fails. The check of that rule: in each build,
# the case of KS10_NOT_RUN_CASES (an I/O read at which the model stops)
# must end as NOT RUN, and the run must fail. The case file has the
# doorbell case and the device programs of step R2e2 as normal cases. The
# builds with an empty control RAM run the cases after a load of
# the ITS microcode through the port, the directed cases, the check of the
# time base in wall clock (--wall) and the random microwords; the random
# microwords also run on the other builds, where the load replaces the ITS
# microcode.
cosim: $(TB_CORE) $(TB_HIST4) $(TB_HIST1) $(TB_KS10) $(TB_KS10_LOAD) $(KS10_CASES) $(KS10_NOT_RUN_CASES) \
       $(TB_KS10_SYS) $(KS10_PL) $(TB_KS10_GMEM)
	for s in $(COSIM_SEEDS); do \
	    $(NICE) $(TB_HIST4) --banks 4 --seed $$s || exit 1; \
	    $(NICE) $(TB_HIST1) --banks 1 --seed $$s || exit 1; \
	    $(NICE) $(TB_CORE) --pattern tests/memprobe-pattern.txt --seed $$s || exit 1; \
	done
	for s in $(KS10_SEEDS); do for t in $(TB_KS10); do \
	    $(NICE) $$t --cases $(KS10_CASES) --seed $$s --coverage rtl/gen/ks10_cram.mem \
	        > $(BUILD_DIR)/tb/ks10/run.log; rc=$$?; \
	    tail -n 40 $(BUILD_DIR)/tb/ks10/run.log; test $$rc -eq 0 || exit 1; \
	done; done
	for t in $(TB_KS10); do \
	    if $(NICE) $$t --cases $(KS10_NOT_RUN_CASES) > $(BUILD_DIR)/tb/ks10/not-run.log; then \
	        echo "cosim: $$t passes runs that end as NOT RUN" >&2; exit 1; \
	    fi; \
	    grep -q "^NOT RUN IORD of controller 0, address 100: the model stops: .*I/O read of controller 0" \
	        $(BUILD_DIR)/tb/ks10/not-run.log || { cat $(BUILD_DIR)/tb/ks10/not-run.log; exit 1; }; \
	done
	for s in $(KS10_SEEDS); do for t in $(TB_KS10_LOAD); do \
	    $(NICE) $$t --cases $(KS10_CASES) --seed $$s --load-cram rtl/gen/ks10_cram.mem \
	        > $(BUILD_DIR)/tb/ks10/run.log; rc=$$?; \
	    tail -n 2 $(BUILD_DIR)/tb/ks10/run.log; test $$rc -eq 0 || { tail -n 40 $(BUILD_DIR)/tb/ks10/run.log; exit 1; }; \
	done; done
	for t in $(TB_KS10_LOAD); do \
	    $(NICE) $$t --directed || exit 1; \
	    $(NICE) $$t --wall > $(BUILD_DIR)/tb/ks10/wall.log || { cat $(BUILD_DIR)/tb/ks10/wall.log; exit 1; }; \
	    tail -n 1 $(BUILD_DIR)/tb/ks10/wall.log; \
	done
	for t in $(TB_KS10_LOAD); do \
	    $(NICE) $$t --fuzz 1 --runs $(KS10_FUZZ_RUNS) --limit $(KS10_FUZZ_LIMIT) \
	        --seeds $(KS10_FUZZ_SEEDS) --min-cycles $(KS10_FUZZ_MIN) || exit 1; \
	done
	for t in $(TB_KS10); do \
	    $(NICE) $$t --fuzz $$(( $(KS10_FUZZ_RUNS) + 1 )) --runs $(KS10_FUZZ_RUNS) \
	        --limit $(KS10_FUZZ_LIMIT) --min-cycles $(KS10_FUZZ_MIN) || exit 1; \
	done
	for s in $(KS10_SEEDS); do $(NICE) $(TB_KS10_GMEM) --seed $$s || exit 1; done
	$(MAKE) --no-print-directory cosim-sys-quick

# The images and the control RAM file of V117 for the lockstep sessions of
# ks10-pl (docs/pl-core.md, decision 56), from the files of `make diag`:
# DSKAA to DSKAH alone, DSKEC and DSKEA under SUBSM with the left half
# switches 0, and for the optional sessions on the board DSKAI under SUBSM
# and DSKDA with the right half 014000 (INHBLT and INHNXM). Without the
# files of `make diag`, the target removes the images, and the lockstep
# sessions print SKIPPED: a skip is not a pass.
KS10_LOCK_DIR = $(BUILD_DIR)/tb/ks10/lockstep
KS10_LOCK_ALONE = DSKAA DSKAB DSKAC DSKAD DSKAE DSKAF DSKAG DSKAH
KS10_LOCK_SUBSM = DSKEC DSKEA
# The lockstep sessions run on the build of the board: 3 clocks, fill 0.
KS10_LOCK_TB = $(BUILD_DIR)/tb/ks10/tb_ks10_sys_c3_f0000000000
# The second increment of the lockstep sessions, in ns (docs/pl-core.md,
# decision 69): ks10-pl lockstep --ucycle-ns changes both sides to it after
# the power-up. The name of its text in cosim-sys says u333.
KS10_LOCK_UCYCLE = 1000/3
cosim-lock-prep: $(KS10_LOCK_TB) $(KS10_PL) $(if $(wildcard $(DIAG_TAPE)),$(DIAG_STAMP))
	mkdir -p $(KS10_LOCK_DIR)
	@rm -f $(KS10_LOCK_DIR)/*.txt $(KS10_LOCK_DIR)/V117.mem; \
	if [ ! -f $(DIAG_DIR)/files/diagnostics..smcpu.cmd ]; then \
	    echo "lockstep: no files of make diag in $(DIAG_DIR)/files"; exit 0; fi; \
	img() { (cd emu && $(CARGO) run -q --locked --release -p ks10-core-uop --example diag_image -- \
	    $(DIAG_DIR)/files "$$@") > $(KS10_LOCK_DIR)/$$1.txt || exit 1; }; \
	for d in $(KS10_LOCK_ALONE); do img $$d; done; \
	for d in $(KS10_LOCK_SUBSM) DSKAI; do img $$d --subsm 000000; done; \
	img DSKDA --subsm 000000 --rh 014000 --iterations 1; \
	(cd emu && $(CARGO) run -q --locked --release -p ks10-core-uop --example cram_mem -- \
	    "$(KS10_DIAG_UCODE_V117)") > $(KS10_LOCK_DIR)/V117.mem || exit 1

# The system of step R1c on its Verilator model, in each build: the
# selftest of the register block (2 seeds), then sessions of ks10-pl
# (docs/pl-core.md, step R1c), each from a new power on: all cases at full
# speed; every eighth case in step mode, also after a load of the control
# RAM and with 5 wait clocks of the memory; and the NOT RUN case, which
# must fail. Each session also runs the doorbell case and the program
# cases (paging, NXM, the I/O programs and the device programs) after
# master resets, and serves the stops of the core with the devices of the
# PS (ks10_machine). Then the lockstep session of DSKAA on the ITS
# microcode on the build of the board (decision 56), at 40 ns and again at
# KS10_LOCK_UCYCLE (decision 69).
SYS_RUN = $(NICE) $(abspath $(KS10_PL)) cases --build $(KS10_SIM_BUILD) --sim
LOCK_RUN = $(NICE) $(abspath $(KS10_PL)) lockstep --build $(KS10_SIM_BUILD) --sim $(KS10_LOCK_TB)
SYS_LOG = $(BUILD_DIR)/tb/ks10/sys.log
cosim-sys-quick: $(TB_KS10_SYS) $(KS10_PL) $(KS10_CASES) cosim-lock-prep
	for t in $(TB_KS10_SYS); do \
	    for s in 1 2; do $(NICE) $$t --selftest --seed $$s --cases $(KS10_CASES) || exit 1; done; \
	    $(SYS_RUN) $$t --passes fast > $(SYS_LOG) || { tail -n 20 $(SYS_LOG); exit 1; }; \
	    tail -n 3 $(SYS_LOG); \
	    $(SYS_RUN) $$t --passes step --quick > $(SYS_LOG) || { tail -n 20 $(SYS_LOG); exit 1; }; \
	    tail -n 3 $(SYS_LOG); \
	    $(SYS_RUN) $$t --quick --load-cram > $(SYS_LOG) || { tail -n 20 $(SYS_LOG); exit 1; }; \
	    tail -n 1 $(SYS_LOG); \
	    $(SYS_RUN) $$t --quick --mem-wait 5 > $(SYS_LOG) || { tail -n 20 $(SYS_LOG); exit 1; }; \
	    tail -n 1 $(SYS_LOG); \
	    if $(SYS_RUN) $$t --passes fast --count 0 --not-run-case > $(SYS_LOG) 2>&1; then \
	        echo "cosim: ks10-pl passes a session that ends as NOT RUN"; exit 1; fi; \
	    grep -q "^NOT RUN \[IORD of controller 0, address 100\]" $(SYS_LOG) || { tail -n 5 $(SYS_LOG); exit 1; }; \
	done
	@if [ -f $(KS10_LOCK_DIR)/DSKAA.txt ]; then \
	    $(LOCK_RUN) $(KS10_LOCK_DIR)/DSKAA.txt > $(SYS_LOG) || { tail -n 20 $(SYS_LOG); exit 1; }; \
	    tail -n 2 $(SYS_LOG); \
	    $(LOCK_RUN) $(KS10_LOCK_DIR)/DSKAA.txt --ucycle-ns $(KS10_LOCK_UCYCLE) > $(SYS_LOG) \
	        || { tail -n 20 $(SYS_LOG); exit 1; }; \
	    tail -n 3 $(SYS_LOG); \
	else echo "cosim-sys-quick: lockstep DSKAA: SKIPPED, no files of make diag"; fi

# The sessions of ks10-pl on the Verilator model of each build of the
# bitstreams: both passes over all cases, with 0 and 5 wait clocks of the
# memory, and after a load of the control RAM; and every eighth case with
# the NOT RUN case, which must end as NOT RUN with exit status 1. Each
# session runs the doorbell case and the program cases after master
# resets. Then the lockstep sessions of decision 56 on the build of the
# board (3 clocks, fill 0): DSKAA to DSKAH on the ITS microcode, DSKAA to
# DSKAH, DSKEC and DSKEA under SUBSM on V117, and DSKEC under SUBSM on V117
# at KS10_LOCK_UCYCLE (decision 69). The output of a session is the
# expected text of the same session on the board (docs/pl-core.md, "Step
# R1c"): build/tb/ks10/sys-c<CYCLE_CLOCKS>_f<FILL>-w<WAIT>.txt, -load.txt
# and -notrun.txt, and sys-lockstep-its.txt, sys-lockstep-v117.txt and
# sys-lockstep-v117-u333.txt. The times of each session are in the .log
# file of the same name.
cosim-sys: $(TB_KS10_SYS) $(KS10_PL) cosim-lock-prep
	for t in $(TB_KS10_SYS); do \
	    b=$${t##*tb_ks10_sys_}; \
	    for w in 0 5; do \
	        o=$(BUILD_DIR)/tb/ks10/sys-$$b-w$$w; \
	        $(SYS_RUN) $$t --mem-wait $$w > $$o.txt 2> $$o.log || { tail -n 20 $$o.txt; exit 1; }; \
	        tail -n 1 $$o.txt; \
	    done; \
	    o=$(BUILD_DIR)/tb/ks10/sys-$$b-load; \
	    $(SYS_RUN) $$t --load-cram > $$o.txt 2> $$o.log || { tail -n 20 $$o.txt; exit 1; }; \
	    tail -n 1 $$o.txt; \
	    o=$(BUILD_DIR)/tb/ks10/sys-$$b-notrun; \
	    if $(SYS_RUN) $$t --quick --not-run-case > $$o.txt 2> $$o.log; then \
	        echo "cosim-sys: ks10-pl passes a session that ends as NOT RUN"; exit 1; fi; \
	    grep -q "^NOT RUN \[IORD of controller 0, address 100\]" $$o.txt || { tail -n 5 $$o.txt; exit 1; }; \
	    tail -n 1 $$o.txt; \
	done
	@d=$(KS10_LOCK_DIR); o=$(BUILD_DIR)/tb/ks10/sys-lockstep; \
	if [ ! -f $$d/DSKAA.txt ]; then \
	    echo "cosim-sys: lockstep sessions: SKIPPED, no files of make diag"; exit 0; fi; \
	$(LOCK_RUN) $(foreach i,$(KS10_LOCK_ALONE),$$d/$(i).txt) > $$o-its.txt 2> $$o-its.log \
	    || { tail -n 20 $$o-its.txt; exit 1; }; \
	tail -n 1 $$o-its.txt; tail -n 1 $$o-its.log; \
	$(LOCK_RUN) $(foreach i,$(KS10_LOCK_ALONE) $(KS10_LOCK_SUBSM),$$d/$(i).txt) --load-cram $$d/V117.mem \
	    > $$o-v117.txt 2> $$o-v117.log || { tail -n 20 $$o-v117.txt; exit 1; }; \
	tail -n 1 $$o-v117.txt; tail -n 1 $$o-v117.log; \
	$(LOCK_RUN) $$d/DSKEC.txt --load-cram $$d/V117.mem --ucycle-ns $(KS10_LOCK_UCYCLE) \
	    > $$o-v117-u333.txt 2> $$o-v117-u333.log || { tail -n 20 $$o-v117-u333.txt; exit 1; }; \
	tail -n 1 $$o-v117-u333.txt; tail -n 1 $$o-v117-u333.log

# A longer run of random microwords (see KS10_FUZZ_CAMPAIGN).
cosim-fuzz: $(TB_KS10_LOAD)
	for t in $(TB_KS10_LOAD); do \
	    $(NICE) $$t --fuzz $(KS10_FUZZ_SEED) --runs $(KS10_FUZZ_CAMPAIGN) \
	        --limit $(KS10_FUZZ_LIMIT) --coverage - || exit 1; \
	done

# SymbiYosys tasks: proof and reachability, each with a limit of 600 s
# (the timeout option of the .sby file). A timeout is not a pass. All modules
# run; the exit status is 1 if a task of any module did not pass.
# MODULE selects one of: gen regs ks10_regs. Without MODULE, all run. The
# file is tb/memprobe/<MODULE>.sby or tb/ks10/<MODULE>.sby.
FORMAL_MODULES = gen regs ks10_regs
formal:
	@mkdir -p $(CURDIR)/$(BUILD_DIR)/formal
	@fail=0; for m in $(or $(MODULE),$(FORMAL_MODULES)); do \
	    log=$(CURDIR)/$(BUILD_DIR)/formal/$$m.log; \
	    dir=tb/memprobe; test -f $$dir/$$m.sby || dir=tb/ks10; \
	    (cd $$dir && $(NICE) sby -f --prefix $(CURDIR)/$(BUILD_DIR)/formal/$$m $$m.sby) \
	        > $$log 2>&1; rc=$$?; \
	    grep -E "DONE \(" $$log | sed "s/^/$$m: /"; \
	    if [ $$rc -ne 0 ]; then echo "$$m: sby exit status $$rc, see $$log"; fail=1; fi; \
	done; exit $$fail

# Mutation test of one module of rtl/memprobe or rtl/ks10: make mutate
# MODULE=memprobe_gen or MODULE=ks10_alu. MATCH=<regex> mutates only the
# lines that match it (the code of a new behaviour). A module of rtl/ks10
# needs the case file and the library of the C interface.
MUTANTS ?= 20
KS10_SYS_MODULES = ks10_regs ks10_gmem ks10_sig ks10_sys
mutate: $(if $(filter ks10_%,$(MODULE)),$(KS10_CASES) $(CAPI_LIB)) \
        $(if $(filter $(KS10_SYS_MODULES),$(MODULE)),$(KS10_PL))
	$(PYTHON) tb/mutate.py --module $(MODULE) --count $(MUTANTS) $(if $(MATCH),--match '$(MATCH)')

# Vivado builds of rtl/memprobe. The design is checked at 100 MHz; the other
# clocks of the HP side (SYNTH_CLOCKS="50 150") are optional: if one does not
# meet timing, record it, do not change the design for it. Set VIVADO if
# vivado is not in PATH. Read build/fpga/memprobe-<MHz>/timing.rpt after it.
SYNTH_CLOCKS ?= 100
synth: synth-memprobe synth-ks10

synth-memprobe:
	@for c in $(SYNTH_CLOCKS); do \
	    echo "memprobe $$c MHz:"; \
	    CLK_MHZ=$$c OUT=$(CURDIR)/$(BUILD_DIR)/fpga/memprobe-$$c sh fpga/memprobe/build.sh || exit 1; \
	done

# Vivado builds of the system of step R1c (fpga/ks10, docs/pl-core.md): one
# build for each value of CYCLE_CLOCKS in KS10_SYNTH_CLOCKS and each fill in
# KS10_SYNTH_FILLS, into build/fpga/ks10-c<CYCLE_CLOCKS>-f<FILL>/. The
# default is the CYCLE_CLOCKS of the board build (decision 25); the other
# values (KS10_SYNTH_CLOCKS="2 4") are measurements. A build that misses
# timing has no bitstream; the loop goes on, and the target fails at the
# end. Read timing.rpt, paths_ps.rpt, exceptions.rpt and state_cells.txt of
# each build.
KS10_SYNTH_CLOCKS ?= 3
KS10_SYNTH_FILLS ?= 0000000000 a5a5a5a5a5
synth-ks10:
	@fail=0; for n in $(KS10_SYNTH_CLOCKS); do for f in $(KS10_SYNTH_FILLS); do \
	    echo "ks10, $$n clocks, fill $$f:"; \
	    CYCLE_CLOCKS=$$n FILL=$$f OUT=$(CURDIR)/$(BUILD_DIR)/fpga/ks10-c$$n-f$$f sh fpga/ks10/build.sh || fail=1; \
	done; done; exit $$fail

# The timing experiment of the microcycle (docs/pl-core.md, step R1a): one
# build for each number of clocks in a microcycle.
PATH_CLOCKS ?= 2 1
synth-ks10-path:
	@for n in $(PATH_CLOCKS); do \
	    echo "ks10-path, $$n clocks:"; \
	    CYCLE_CLOCKS=$$n OUT=$(CURDIR)/$(BUILD_DIR)/fpga/ks10-path-$$n sh fpga/ks10-path/build.sh || exit 1; \
	done

# The programs of emu/ for the board: a static armv7 musl binary in
# emu/target/armv7-unknown-linux-musleabihf/release/. The linker is in
# emu/.cargo/config.toml. Also the lint and the unit tests for that target,
# the tests under qemu-arm (32-bit ABI, code only for ARM).
CROSS_TARGET = armv7-unknown-linux-musleabihf
QEMU_ARM ?= qemu-arm
cross:
	cd emu && $(NICE) $(CARGO) clippy --locked --all-targets --target $(CROSS_TARGET) -- -D warnings
	cd emu && CARGO_TARGET_ARMV7_UNKNOWN_LINUX_MUSLEABIHF_RUNNER=$(QEMU_ARM) \
	    $(NICE) $(CARGO) test --locked --target $(CROSS_TARGET)
	cd emu && $(NICE) $(CARGO) build --locked --release --target $(CROSS_TARGET)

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
its-boot: its-boot-soft its-boot-neoks10 its-checkpoint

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
# to IN OPERATION (docs/pl-core.md, decision 54). The listing is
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
# (docs/pl-core.md, decision 54); its ITS boot runs in `make microcode`.
# The files are extracted again only if the tape is newer than the stamp.
DIAG_DIR = $(abspath $(BUILD_DIR))/diag
DIAG_TAPE = references/trailing-edge/tapes/ks_diag_gs.tap.bz2
DIAG_STAMP = $(DIAG_DIR)/extracted
TAPEUTILS = $(ITS_TREE)/tools/tapeutils
diag: diag-soft diag-uop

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

# DEC diagnostics in the co-simulation (docs/pl-core.md, step R2c): the
# programs that run alone (DSKAA to DSKAH of SMCPU.CMD), each at each
# microcycle against the model, from the images of
# emu/ks10-core-uop/examples/diag_image.rs, with the fill 0 of
# emu/ks10-core-uop/tests/diag.rs: the programs read memory that they do
# not load as 0. KS10_DIAG_COSIM must pass. The programs run on the ITS
# microcode of the build, and on each DEC microcode of
# KS10_DIAG_COSIM_UCODES in the build with an empty control RAM: the
# testbench loads it through the port of the PS (--load-cram), and the
# model gets the same words. The files are those of `make diag-uop`;
# examples/cram_mem.rs writes their control RAM files.
# KS10_DIAG_COSIM_SUBSM runs under SUBSM on the DEC microcodes only, with
# the left half switches 0 of tests/diag.rs (`how_dec`; on ITS it does not
# apply). The testbench serves the device stops of the core with the
# model (step R2e2), and the program must print "END PASS 1." on the CTY
# of the model with no "ERROR".
KS10_DIAG_COSIM ?= DSKAA DSKAB DSKAC DSKAD DSKAE DSKAF DSKAG DSKAH
KS10_DIAG_COSIM_SUBSM ?= DSKEC
KS10_DIAG_COSIM_UCODES ?= V117 V123 V130
KS10_DIAG_UCODE_V117 = $(DIAG_DIR)/files/diagnostics..ks10.ram
KS10_DIAG_UCODE_V123 = $(UCODE_V123_DIR)/files/ks10.ram
KS10_DIAG_UCODE_V130 = $(UCODE_V130)
KS10_DIAG_COSIM_TB = $(BUILD_DIR)/tb/ks10/tb_ks10_c3_f0000000000
KS10_DIAG_COSIM_TB_LOAD = $(BUILD_DIR)/tb/ks10/tb_ks10_load_c3_f0000000000
KS10_DIAG_COSIM_DIR = $(BUILD_DIR)/tb/ks10/diag
cosim-diag: $(DIAG_STAMP) $(if $(filter V123,$(KS10_DIAG_COSIM_UCODES)),$(UCODE_V123_STAMP)) \
	    $(KS10_DIAG_COSIM_TB) $(KS10_DIAG_COSIM_TB_LOAD) $(KS10_CASES)
	mkdir -p $(KS10_DIAG_COSIM_DIR)
	for d in $(KS10_DIAG_COSIM); do \
	    (cd emu && $(CARGO) run -q --locked --release -p ks10-core-uop --example diag_image -- \
	        $(DIAG_DIR)/files $$d) > $(KS10_DIAG_COSIM_DIR)/$$d.txt || exit 1; \
	done
	for d in $(KS10_DIAG_COSIM_SUBSM); do \
	    (cd emu && $(CARGO) run -q --locked --release -p ks10-core-uop --example diag_image -- \
	        $(DIAG_DIR)/files $$d --subsm 000000) > $(KS10_DIAG_COSIM_DIR)/$$d.txt || exit 1; \
	done
	$(foreach v,$(KS10_DIAG_COSIM_UCODES), \
	    test -f "$(KS10_DIAG_UCODE_$(v))" || { echo "cosim-diag: $(v): no file $(KS10_DIAG_UCODE_$(v))" >&2; exit 2; }; \
	    (cd emu && $(CARGO) run -q --locked --release -p ks10-core-uop --example cram_mem -- \
	        "$(KS10_DIAG_UCODE_$(v))") > $(KS10_DIAG_COSIM_DIR)/$(v).mem || exit 1;)
	for u in its $(KS10_DIAG_COSIM_UCODES); do \
	    if [ $$u = its ]; then t="$(KS10_DIAG_COSIM_TB)"; l=""; \
	    else t="$(KS10_DIAG_COSIM_TB_LOAD)"; l="--load-cram $(KS10_DIAG_COSIM_DIR)/$$u.mem"; fi; \
	    for d in $(KS10_DIAG_COSIM); do \
	        $(NICE) $$t --diag $(KS10_DIAG_COSIM_DIR)/$$d.txt --cases $(KS10_CASES) $$l || exit 1; \
	    done; \
	    if [ $$u != its ]; then for d in $(KS10_DIAG_COSIM_SUBSM); do \
	        $(NICE) $$t --diag $(KS10_DIAG_COSIM_DIR)/$$d.txt --cases $(KS10_CASES) $$l || exit 1; \
	    done; fi; \
	done

# The long programs at each microcycle (docs/pl-core.md, decision 55): one
# build of tb_ks10 with 3 clocks, the fill 0, MEM_WORDS 524288 (512 Ki
# words) in the core and in the testbench, -O3, and the arrays of
# tb/ks10/cosim_long.vlt, which the testbench reads without an `eval` of
# their read ports. The jobs are the runs of "Verification" in
# docs/pl-core.md, in that order (the longest first), one process each:
# run them as `make -j8 cosim-long KS10_ITS_DISK=<rp0.dsk>`. The ITS boot
# runs on a copy of the disk image. The SUBSM programs end as
# tests/diag.rs ends them: "END PASS n." with n the iterations of SMCPU.CMD
# (KS10_COSIM_LONG_PASSES=1: "END PASS 1."), and DSKCG on ITS at test 9.
# DSKDA has the right half switches of tests/diag.rs. Each job writes
# build/tb/ks10/long/<job>.log and never stops the others; the target
# prints the result of each job and fails if one fails. Without
# KS10_ITS_DISK or the files of `make diag`, a job prints SKIPPED: a skip
# is not a pass.
KS10_LONG_TB = $(BUILD_DIR)/tb/ks10/tb_ks10_long
KS10_LONG_WORDS = 524288
KS10_LONG_DIR = $(BUILD_DIR)/tb/ks10/long
KS10_LONG_LIMIT = 2000000000
KS10_COSIM_LONG_PASSES ?=
KS10_LONG_SMCPU = DSKAI DSKAJ DSKAK DSKAL DSKAM DSKCA DSKCB DSKCC DSKCD DSKCE DSKCF
KS10_LONG_JOBS = v117-DSKDA its-DSKBA its-boot $(addprefix its-,$(KS10_LONG_SMCPU) DSKCG) \
                 $(addprefix v117-,$(KS10_LONG_SMCPU) DSKCG DSKBA DSKEA)
KS10_LONG_RUNS = $(addprefix cosim-long-,$(KS10_LONG_JOBS))
.PHONY: cosim-long-prep $(KS10_LONG_RUNS)

$(KS10_LONG_TB): $(KS10_TB_DEPS) tb/ks10/cosim_long.vlt
	rm -f $@
	mkdir -p $(BUILD_DIR)/tb/ks10/obj_long
	$(NICE) $(VERILATOR) --cc --exe --build -j 0 -Wall --top-module ks10_core \
	    -GCYCLE_CLOCKS=3 -GFILL=40\'h0000000000 -GMEM_WORDS=$(KS10_LONG_WORDS) \
	    -Mdir $(BUILD_DIR)/tb/ks10/obj_long -o ../tb_ks10_long \
	    -CFLAGS -O3 -CFLAGS -std=c++17 -CFLAGS -DKS10_FILL=0x0000000000ull \
	    -CFLAGS -DKS10_CYCLE_CLOCKS=3 -CFLAGS -DKS10_TB_MEM_WORDS=$(KS10_LONG_WORDS) \
	    -CFLAGS -DKS10_TB_PUBLIC \
	    -LDFLAGS "$(abspath $(CAPI_LIB)) -lgcc_s -lutil -lrt -lpthread -lm -ldl" \
	    tb/ks10/cosim_long.vlt $(KS10_RTL) tb/ks10/tb_ks10.cpp

# The images of the programs and the control RAM file of V117, if the
# files of `make diag` exist.
cosim-long-prep: $(KS10_LONG_TB) $(KS10_CASES) $(if $(wildcard $(DIAG_TAPE)),$(DIAG_STAMP))
	rm -rf $(KS10_LONG_DIR) && mkdir -p $(KS10_LONG_DIR)
	@if [ ! -f $(DIAG_DIR)/files/diagnostics..smcpu.cmd ]; then \
	    echo "cosim-long: no files of make diag in $(DIAG_DIR)/files"; exit 0; fi; \
	img() { (cd emu && $(CARGO) run -q --locked --release -p ks10-core-uop --example diag_image -- \
	    $(DIAG_DIR)/files "$$@") > $(KS10_LONG_DIR)/$$o.txt || exit 1; }; \
	o=v117-DSKDA; img DSKDA --subsm 000000 --rh 010000 --iterations 1; \
	for d in DSKBA $(KS10_LONG_SMCPU) DSKCG; do o=its-$$d; img $$d --its; done; \
	for d in $(KS10_LONG_SMCPU) DSKCG DSKBA DSKEA; do o=v117-$$d; img $$d --subsm 000000; done; \
	(cd emu && $(CARGO) run -q --locked --release -p ks10-core-uop --example cram_mem -- \
	    "$(KS10_DIAG_UCODE_V117)") > $(KS10_LONG_DIR)/V117.mem || exit 1

$(KS10_LONG_RUNS): cosim-long-%: cosim-long-prep
	@j=$*; d=$(KS10_LONG_DIR); log=$$d/$$j.log; \
	if [ $$j = its-boot ]; then \
	    if [ -z "$(KS10_ITS_DISK)" ]; then \
	        echo "cosim-long $$j: SKIPPED, KS10_ITS_DISK is not set" > $$log; echo 0 > $$d/$$j.status; \
	    else \
	        cp "$(KS10_ITS_DISK)" $$d/rp0.dsk; \
	        $(NICE) $(KS10_LONG_TB) --its-boot $$d/rp0.dsk --cases $(KS10_CASES) > $$log 2>&1; \
	        echo $$? > $$d/$$j.status; rm -f $$d/rp0.dsk; \
	    fi; \
	elif [ ! -f $$d/$$j.txt ]; then \
	    echo "cosim-long $$j: SKIPPED, no files of make diag" > $$log; echo 0 > $$d/$$j.status; \
	else \
	    case $$j in v117-*) l="--load-cram $$d/V117.mem";; *) l="";; esac; \
	    $(NICE) $(KS10_LONG_TB) --diag $$d/$$j.txt --cases $(KS10_CASES) $$l --limit $(KS10_LONG_LIMIT) \
	        $(if $(KS10_COSIM_LONG_PASSES),--passes $(KS10_COSIM_LONG_PASSES)) > $$log 2>&1; \
	    echo $$? > $$d/$$j.status; \
	fi; \
	grep -E "^(tb_ks10 [a-z-]+ [^:]*:|cosim-long)" $$log | head -n 1 | sed "/^cosim-long/!s/^/$$j: /"

cosim-long: $(KS10_LONG_RUNS)
	@d=$(KS10_LONG_DIR); fail=0; skip=0; \
	for j in $(KS10_LONG_JOBS); do \
	    grep -E "^(tb_ks10 [a-z-]+ [^:]*:|cosim-long)" $$d/$$j.log | head -n 1 | sed "/^cosim-long/!s/^/$$j: /"; \
	    grep -E "^tb_ks10 .*: [0-9]+ microcycles compared in" $$d/$$j.log | sed "s/^/$$j: /"; \
	    grep -q SKIPPED $$d/$$j.log && skip=$$((skip + 1)); \
	    test "$$(cat $$d/$$j.status 2>/dev/null)" = 0 || { fail=$$((fail + 1)); echo "$$j: FAIL, see $$d/$$j.log"; }; \
	done; \
	echo "cosim-long: $(words $(KS10_LONG_JOBS)) jobs, $$fail fail, $$skip SKIPPED"; \
	test $$fail -eq 0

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
	cd emu && $(NICE) $(CARGO) build --locked --release -p neoks10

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
