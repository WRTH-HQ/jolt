JOLT ?= build/jolt
LLVM_LIBDIR ?= $(shell llvm-config-18 --libdir 2>/dev/null || echo /usr/lib/llvm-18/lib)
LLVM_LINK_ARGS := --link-arg -L$(LLVM_LIBDIR) --link-arg -lLLVM-18 --link-arg -Wl,-rpath,$(LLVM_LIBDIR)

.PHONY: all build core compiler bootstrap test sync-std clean

all: build

core:
	@mkdir -p build
	$(JOLT) build --release --runtime none --emit obj lib/core/mod.jt -o build/jolt_core.o
	rm -f build/libjolt_core.a
	ar rcs build/libjolt_core.a build/jolt_core.o
	$(JOLT) build --release --runtime none --emit bc lib/core/mod.jt -o build/libjolt_core.bc

compiler: core
	$(JOLT) build --release --runtime-lib build/libjolt_core.a $(LLVM_LINK_ARGS) compiler/cli/main.jt -o build/jolt.next
	mv build/jolt.next build/jolt

build: compiler

bootstrap:
	@mkdir -p build/bootstrap
	$(JOLT) build --release --runtime none --emit obj lib/core/mod.jt -o build/bootstrap/core_s2.o
	rm -f build/bootstrap/libjolt_core_s2.a
	ar rcs build/bootstrap/libjolt_core_s2.a build/bootstrap/core_s2.o
	$(JOLT) build --release --runtime none --emit bc lib/core/mod.jt -o build/bootstrap/libjolt_core_s2.bc
	$(JOLT) build --release --no-cache --runtime-lib build/bootstrap/libjolt_core_s2.a $(LLVM_LINK_ARGS) compiler/cli/main.jt -o build/bootstrap/jolt_s2
	build/bootstrap/jolt_s2 build --release --runtime none --emit obj lib/core/mod.jt -o build/bootstrap/core_s3.o
	rm -f build/bootstrap/libjolt_core_s3.a
	ar rcs build/bootstrap/libjolt_core_s3.a build/bootstrap/core_s3.o
	build/bootstrap/jolt_s2 build --release --runtime none --emit bc lib/core/mod.jt -o build/bootstrap/libjolt_core_s3.bc
	build/bootstrap/jolt_s2 build --release --no-cache --runtime-lib build/bootstrap/libjolt_core_s3.a $(LLVM_LINK_ARGS) compiler/cli/main.jt -o build/bootstrap/jolt_s3
	cmp build/bootstrap/core_s2.o build/bootstrap/core_s3.o
	cmp build/bootstrap/libjolt_core_s2.bc build/bootstrap/libjolt_core_s3.bc
	cmp build/bootstrap/jolt_s2 build/bootstrap/jolt_s3
	@echo "Bootstrap fixed point verified (Stage 2 == Stage 3 byte-for-byte)."

test:
	python3 scripts/test.py $(JOLT) build/libjolt_core.a

sync-std:
	python3 scripts/sync_std.py

clean:
	rm -rf build
