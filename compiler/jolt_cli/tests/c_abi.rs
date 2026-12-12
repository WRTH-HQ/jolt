use std::fs;
use std::path::PathBuf;
use std::process::Command;

use jolt_codegen::compile::{self, Options};
use jolt_syntax::project::RuntimeMode;
use jolt_syntax::source::SourceFile;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("jolt-c-abi-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn extern_c_passes_and_returns_structs_by_value() {
    let dir = temp_dir("structs");
    let c_src = dir.join("helper.c");
    let c_obj = dir.join("helper.o");
    let jt_src = dir.join("main.jt");
    let jt_obj = dir.join("main.o");
    let bin = dir.join("app");

    fs::write(
        &c_src,
        r#"
#include <stdint.h>

typedef struct { uint8_t r, g, b, a; } Color;
typedef struct { float x, y; } Vec2;
typedef struct { int64_t a; double b; } Pair;
typedef struct { double x, y, w, h; } Rect;

Color blend_color(Color a, Color b) {
    Color out = {
        (uint8_t)((a.r + b.r) / 2),
        (uint8_t)((a.g + b.g) / 2),
        (uint8_t)((a.b + b.b) / 2),
        (uint8_t)((a.a + b.a) / 2),
    };
    return out;
}

Vec2 add_vec2(Vec2 a, Vec2 b) {
    Vec2 out = { a.x + b.x, a.y + b.y };
    return out;
}

Pair bump_pair(Pair p, int64_t da, double db) {
    Pair out = { p.a + da, p.b + db };
    return out;
}

Rect grow_rect(Rect r, double delta) {
    Rect out = { r.x - delta, r.y - delta, r.w + 2.0 * delta, r.h + 2.0 * delta };
    return out;
}
"#,
    )
    .expect("write helper.c");

    let cc_c = Command::new("cc")
        .args(["-c", "-O2", "-o"])
        .arg(&c_obj)
        .arg(&c_src)
        .output()
        .expect("compile helper.c");
    assert!(
        cc_c.status.success(),
        "cc failed: {}",
        String::from_utf8_lossy(&cc_c.stderr)
    );

    let jolt_code = r#"
type Color = { r: u8; g: u8; b: u8; a: u8 };
type Vec2 = { x: f32; y: f32 };
type Pair = { a: i64; b: number };
type Rect = { x: number; y: number; w: number; h: number };

@extern("C")
declare function blend_color(a: Color, b: Color): Color;

@extern("C")
declare function add_vec2(a: Vec2, b: Vec2): Vec2;

@extern("C")
declare function bump_pair(p: Pair, da: i64, db: number): Pair;

@extern("C")
declare function grow_rect(r: Rect, delta: number): Rect;

function main() {
  const c = unsafe blend_color({ r: 100, g: 50, b: 20, a: 255 }, { r: 200, g: 150, b: 80, a: 255 });
  const v = unsafe add_vec2({ x: 1.5, y: 2.5 }, { x: 3.5, y: 4.5 });
  const p = unsafe bump_pair({ a: 10, b: 2.5 }, 5, 1.5);
  const r = unsafe grow_rect({ x: 10, y: 20, w: 30, h: 40 }, 5);
  if (c.r === 150 && c.g === 100 && c.b === 50 && c.a === 255
      && v.x === 5.0 && v.y === 7.0
      && p.a === 15 && p.b === 4.0
      && r.x === 5 && r.y === 15 && r.w === 40 && r.h === 50) {
    return;
  }
  const fail: i32 = 1;
  unsafe _exit(fail);
}

@extern("C")
declare function _exit(code: i32): void;
"#;
    fs::write(&jt_src, jolt_code).expect("write main.jt");
    let source = SourceFile::new(jt_src.to_string_lossy().into_owned(), jolt_code.to_owned())
        .expect("build SourceFile");
    compile::build_object(
        &source,
        &jt_obj,
        Options {
            optimize: false,
            runtime: RuntimeMode::None,
            ..Options::default()
        },
    )
    .expect("compile main.jt to object");

    let link = Command::new("cc")
        .arg("-o")
        .arg(&bin)
        .arg(&jt_obj)
        .arg(&c_obj)
        .output()
        .expect("link test binary");
    assert!(
        link.status.success(),
        "link failed: {}",
        String::from_utf8_lossy(&link.stderr)
    );

    let run = Command::new(&bin).output().expect("run test binary");
    assert!(
        run.status.success(),
        "c_abi test failed with exit code {:?}",
        run.status.code()
    );
    let _ = fs::remove_dir_all(&dir);
}
