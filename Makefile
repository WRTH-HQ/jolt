JOLT ?= build/jolt
BOOTSTRAP_STD := $(abspath $(dir $(JOLT))../lib/std)
ifeq ($(origin JOLT_STD_DIR), undefined)
  ifneq ($(wildcard $(BOOTSTRAP_STD)/os.jt),)
    STD_DIR := $(BOOTSTRAP_STD)
  else
    STD_DIR := $(CURDIR)/lib/std
  endif
else
  STD_DIR := $(JOLT_STD_DIR)
endif
STD_ENV := JOLT_STD_DIR=$(STD_DIR)
CUR_STD_ENV := JOLT_STD_DIR=$(CURDIR)/lib/std
LLVM_LIBDIR ?= $(shell llvm-config-21 --libdir 2>/dev/null || echo /usr/lib/llvm-21/lib)
LLVM_LINK_ARGS := --link-arg -L$(LLVM_LIBDIR) --link-arg -lLLVM-21 --link-arg -Wl,-rpath,$(LLVM_LIBDIR)

.PHONY: all build core compiler bootstrap test fuzz sync-std sync-version vsix clean

all: build

compiler/syntax/stdSources.jt: lib/std/core/array.jt lib/std/core/collection.jt
	python3 scripts/sync_std.py

core:
	@mkdir -p build
	$(STD_ENV) $(JOLT) build --release --runtime none --emit obj lib/core/mod.jt -o build/jolt_core.o
	rm -f build/libjolt_core.a
	ar rcs build/libjolt_core.a build/jolt_core.o
	$(STD_ENV) $(JOLT) build --release --runtime none --emit bc lib/core/mod.jt -o build/libjolt_core.bc

compiler: core compiler/syntax/stdSources.jt
	$(STD_ENV) $(JOLT) build --release --runtime-lib build/libjolt_core.a $(LLVM_LINK_ARGS) $(CURDIR)/compiler/cli/main.jt -o build/jolt.next
	mv build/jolt.next build/jolt

build: compiler

bootstrap:
	@mkdir -p build/bootstrap
	$(CUR_STD_ENV) $(JOLT) build --release --runtime none --emit obj lib/core/mod.jt -o build/bootstrap/core_s2.o
	rm -f build/bootstrap/libjolt_core_s2.a
	ar rcs build/bootstrap/libjolt_core_s2.a build/bootstrap/core_s2.o
	$(CUR_STD_ENV) $(JOLT) build --release --runtime none --emit bc lib/core/mod.jt -o build/bootstrap/libjolt_core_s2.bc
	$(CUR_STD_ENV) $(JOLT) build --release --no-cache --runtime-lib build/bootstrap/libjolt_core_s2.a $(LLVM_LINK_ARGS) compiler/cli/main.jt -o build/bootstrap/jolt_s2
	$(CUR_STD_ENV) build/bootstrap/jolt_s2 build --release --runtime none --emit obj lib/core/mod.jt -o build/bootstrap/core_s3.o
	rm -f build/bootstrap/libjolt_core_s3.a
	ar rcs build/bootstrap/libjolt_core_s3.a build/bootstrap/core_s3.o
	$(CUR_STD_ENV) build/bootstrap/jolt_s2 build --release --runtime none --emit bc lib/core/mod.jt -o build/bootstrap/libjolt_core_s3.bc
	$(CUR_STD_ENV) build/bootstrap/jolt_s2 build --release --no-cache --runtime-lib build/bootstrap/libjolt_core_s3.a $(LLVM_LINK_ARGS) compiler/cli/main.jt -o build/bootstrap/jolt_s3
	cmp build/bootstrap/core_s2.o build/bootstrap/core_s3.o
	cmp build/bootstrap/libjolt_core_s2.bc build/bootstrap/libjolt_core_s3.bc
	cmp build/bootstrap/jolt_s2 build/bootstrap/jolt_s3
	@echo "Bootstrap fixed point verified (Stage 2 == Stage 3 byte-for-byte)."

test:
	python3 scripts/sync_version.py --check
	python3 scripts/test.py $(JOLT) build/libjolt_core.a

fuzz:
	python3 scripts/fuzz.py --jolt $(JOLT) --count $${FUZZ_COUNT:-150} --seed $${FUZZ_SEED:-42}

sync-std:
	python3 scripts/sync_std.py

sync-version:
	python3 scripts/sync_version.py

vsix:
	python3 scripts/package_vscode.py

clean:
	rm -rf build
