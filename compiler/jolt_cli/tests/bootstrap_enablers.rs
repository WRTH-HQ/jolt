//! End-to-end checks for Stage-0 self-hosting enablers:
//! `@extern("C")` function exports, module-level `Atomic<T>` globals,
//! `Pointer.null`/`fromAddress`/`fnOf`/`address`/`isNull`/`sub`/`call`,
//! `--emit obj` library compilation, and linking against native C libraries.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{self, Command};

fn temp_dir(label: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("jolt-bootstrap-{}-{label}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn jolt_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_jolt"))
}

#[test]
fn extern_c_library_object_and_pointer_call_roundtrip() {
    let dir = temp_dir("lib");
    let lib_src = dir.join("mylib.jt");
    fs::write(
        &lib_src,
        r#"import { Atomic, Pointer } from "std/mem";

const CALL_COUNT: Atomic<u64> = new Atomic<u64>(0);

@extern("C")
export function mylib_add(a: i32, b: i32): i32 {
  CALL_COUNT.add(1);
  return a + b;
}

@extern("C")
export function mylib_calls(): u64 {
  return CALL_COUNT.load();
}

@extern("C")
export function mylib_invoke(cb: Pointer<u8>, x: i32, y: i32): i32 {
  if (cb.isNull()) {
    return -1;
  }
  return unsafe cb.call<i32>(x, y);
}

@extern("C")
export function mylib_addr_roundtrip(v: usize): usize {
  const p = unsafe Pointer.fromAddress<u8>(v);
  const shifted = unsafe p.add(8).sub(8);
  return shifted.address();
}
"#,
    )
    .expect("write mylib.jt");

    let lib_obj = dir.join("mylib.o");
    let build_obj = Command::new(jolt_bin())
        .args([
            "build",
            "--emit",
            "obj",
            "--runtime",
            "none",
            lib_src.to_str().unwrap(),
            "-o",
            lib_obj.to_str().unwrap(),
        ])
        .output()
        .expect("build library object");
    assert!(
        build_obj.status.success(),
        "emit obj failed:\n{}",
        String::from_utf8_lossy(&build_obj.stderr)
    );

    let archive = dir.join("libmylib.a");
    let ar = Command::new("ar")
        .args(["rcs", archive.to_str().unwrap(), lib_obj.to_str().unwrap()])
        .output()
        .expect("archive mylib.o");
    assert!(ar.status.success(), "ar failed");

    let app_src = dir.join("app.jt");
    fs::write(
        &app_src,
        r#"import { Pointer } from "std/mem";

@extern("C")
declare function mylib_add(a: i32, b: i32): i32;

@extern("C")
declare function mylib_calls(): u64;

@extern("C")
declare function mylib_invoke(cb: Pointer<u8>, x: i32, y: i32): i32;

@extern("C")
declare function mylib_addr_roundtrip(v: usize): usize;

@extern("C")
function local_mul(a: i32, b: i32): i32 {
  return a * b;
}

function main() {
  const sum = unsafe mylib_add(19, 23);
  const nilRes = unsafe mylib_invoke(Pointer.null<u8>(), 2, 3);
  const mulPtr = unsafe Pointer.fnOf(local_mul);
  const prod = unsafe mylib_invoke(mulPtr, 6, 7);
  const addr = unsafe mylib_addr_roundtrip(4096);
  const calls = unsafe mylib_calls();
  console.log(sum, nilRes, prod, addr, calls);
}
"#,
    )
    .expect("write app.jt");

    let app_bin = dir.join("app");
    let build_app = Command::new(jolt_bin())
        .args([
            "build",
            app_src.to_str().unwrap(),
            "-L",
            dir.to_str().unwrap(),
            "-l",
            "mylib",
            "-o",
            app_bin.to_str().unwrap(),
        ])
        .output()
        .expect("build app");
    assert!(
        build_app.status.success(),
        "build app failed:\n{}",
        String::from_utf8_lossy(&build_app.stderr)
    );

    let ran = Command::new(&app_bin)
        .env("JOLT_CHECK_MEMORY", "1")
        .output()
        .expect("run app");
    assert!(
        ran.status.success(),
        "run failed: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "42 -1 42 4096 1\n");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn links_and_calls_llvm_18_c_api_directly() {
    if !PathBuf::from("/usr/lib/llvm-18/lib/libLLVM-18.so").exists() {
        return;
    }
    let dir = temp_dir("llvm");
    let src = dir.join("llvm_probe.jt");
    fs::write(
        &src,
        r#"import { TextEncoder } from "std/io";
import { Pointer } from "std/mem";

@extern("C")
declare function LLVMContextCreate(): Pointer<u8>;

@extern("C")
declare function LLVMContextDispose(ctx: Pointer<u8>): void;

@extern("C")
declare function LLVMModuleCreateWithNameInContext(name: Pointer<u8>, ctx: Pointer<u8>): Pointer<u8>;

@extern("C")
declare function LLVMDisposeModule(module: Pointer<u8>): void;

@extern("C")
declare function LLVMPrintModuleToString(module: Pointer<u8>): Pointer<u8>;

@extern("C")
declare function LLVMDisposeMessage(msg: Pointer<u8>): void;

function cstr(text: string): Bytes {
  const bytes = TextEncoder.encode(text);
  bytes.push(0);
  return bytes;
}

function main() {
  const name = cstr("probe");
  unsafe {
    const ctx = LLVMContextCreate();
    const module = LLVMModuleCreateWithNameInContext(name.pointer(), ctx);
    const ir = LLVMPrintModuleToString(module);
    const nonEmpty = !ir.isNull() && ir[0] !== 0;
    LLVMDisposeMessage(ir);
    LLVMDisposeModule(module);
    LLVMContextDispose(ctx);
    console.log(nonEmpty);
  }
}
"#,
    )
    .expect("write llvm_probe.jt");

    let bin = dir.join("llvm_probe");
    let built = Command::new(jolt_bin())
        .args([
            "build",
            src.to_str().unwrap(),
            "-L/usr/lib/llvm-18/lib",
            "-lLLVM-18",
            "--link-arg",
            "-Wl,-rpath,/usr/lib/llvm-18/lib",
            "-o",
            bin.to_str().unwrap(),
        ])
        .output()
        .expect("build llvm_probe");
    assert!(
        built.status.success(),
        "build llvm_probe failed:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let ran = Command::new(&bin)
        .env("JOLT_CHECK_MEMORY", "1")
        .output()
        .expect("run llvm_probe");
    assert!(
        ran.status.success(),
        "run llvm_probe failed: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true\n");

    let _ = fs::remove_dir_all(&dir);
}
