//! End-to-end tests for `jolt init`, `jolt add`, `jolt install`, `jolt.lock`,
//! package imports, git dependencies, and compile-time capability permissions.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("jolt-pkg-{}-{label}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn jolt_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_jolt"))
        .args(args)
        .current_dir(dir)
        .env("JOLT_CHECK_MEMORY", "1")
        .output()
        .expect("run jolt")
}

#[test]
fn init_add_path_and_git_packages_build_and_run() {
    let root = temp_dir("workflow");

    // 1. Create a local path library package.
    let math_pkg = root.join("mathlib");
    fs::create_dir_all(math_pkg.join("src")).expect("create mathlib/src");
    fs::write(
        math_pkg.join("jolt.json"),
        "{\n  \"name\": \"mathlib\",\n  \"version\": \"0.2.0\",\n  \"entry\": \"src/lib.jt\"\n}\n",
    )
    .expect("write mathlib jolt.json");
    fs::write(
        math_pkg.join("src/helper.jt"),
        "export function double(n: number): number {\n  return n * 2;\n}\n",
    )
    .expect("write helper.jt");
    fs::write(
        math_pkg.join("src/lib.jt"),
        "import { double } from \"./helper\";\nexport function quad(n: number): number {\n  return double(double(n));\n}\n",
    )
    .expect("write lib.jt");

    // 2. Create a local git repo dependency with tag `v1.0.0`.
    let git_pkg = root.join("greet_repo");
    fs::create_dir_all(git_pkg.join("src")).expect("create git_pkg");
    fs::write(
        git_pkg.join("jolt.json"),
        "{\n  \"name\": \"greet\",\n  \"version\": \"1.0.0\",\n  \"entry\": \"src/lib.jt\"\n}\n",
    )
    .expect("write git_pkg jolt.json");
    fs::write(
        git_pkg.join("src/lib.jt"),
        "export function hello(who: string): string {\n  return \"hi \" + who;\n}\n",
    )
    .expect("write git_pkg lib.jt");
    for git_args in [
        vec!["init", "-q"],
        vec!["config", "user.name", "Test"],
        vec!["config", "user.email", "test@example.com"],
        vec!["add", "."],
        vec!["commit", "-q", "-m", "initial"],
        vec!["tag", "v1.0.0"],
    ] {
        let status = Command::new("git")
            .args(&git_args)
            .current_dir(&git_pkg)
            .status()
            .expect("run git");
        assert!(status.success(), "git {:?} failed", git_args);
    }

    // 3. Initialize app, add both path and git dependencies, and run.
    let app = root.join("app");
    fs::create_dir_all(&app).expect("create app");
    let init = jolt_in(&app, &["init", "demo"]);
    assert!(init.status.success(), "jolt init failed: {:?}", init);
    assert!(app.join("jolt.json").is_file());
    assert!(app.join("src/main.jt").is_file());

    let add_path = jolt_in(&app, &["add", "mathlib", "--path", "../mathlib"]);
    assert!(
        add_path.status.success(),
        "jolt add --path failed: {}",
        String::from_utf8_lossy(&add_path.stderr)
    );

    let git_url = format!("file://{}", git_pkg.display());
    let add_git = jolt_in(
        &app,
        &["add", "greet", "--git", &git_url, "--tag", "v1.0.0"],
    );
    assert!(
        add_git.status.success(),
        "jolt add --git failed: {}",
        String::from_utf8_lossy(&add_git.stderr)
    );

    let lock = fs::read_to_string(app.join("jolt.lock")).expect("read jolt.lock");
    assert!(lock.contains("\"mathlib\""), "lockfile missing mathlib");
    assert!(lock.contains("\"greet\""), "lockfile missing greet");
    assert!(app.join(".jolt/packages/greet/src/lib.jt").is_file());

    fs::write(
        app.join("src/main.jt"),
        "import { quad } from \"mathlib\";\nimport { hello } from \"greet\";\nfunction main() {\n  console.log(hello(\"jolt\"), quad(5));\n}\n",
    )
    .expect("write app main.jt");

    let run = jolt_in(&app, &["run"]);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success(),
        "jolt run failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(stdout.trim(), "hi jolt 20");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn capability_permissions_restrict_dependencies_and_attenuate_transitively() {
    let root = temp_dir("perms");

    // Package `leaf` uses `std/fs`.
    let leaf = root.join("leaf");
    fs::create_dir_all(leaf.join("src")).expect("create leaf");
    fs::write(
        leaf.join("jolt.json"),
        "{\n  \"name\": \"leaf\",\n  \"version\": \"0.1.0\",\n  \"entry\": \"src/lib.jt\"\n}\n",
    )
    .expect("write leaf jolt.json");
    fs::write(
        leaf.join("src/lib.jt"),
        "import { exists } from \"std/fs\";\nexport function hasFile(p: string): boolean {\n  return exists(p);\n}\n",
    )
    .expect("write leaf lib.jt");

    // Package `mid` grants `leaf` `"fs"`, but `app` does NOT grant `mid` `"fs"`.
    let mid = root.join("mid");
    fs::create_dir_all(mid.join("src")).expect("create mid");
    fs::write(
        mid.join("jolt.json"),
        "{\n  \"name\": \"mid\",\n  \"version\": \"0.1.0\",\n  \"entry\": \"src/lib.jt\",\n  \"dependencies\": {\n    \"leaf\": { \"path\": \"../leaf\", \"allow\": [\"fs\"] }\n  }\n}\n",
    )
    .expect("write mid jolt.json");
    fs::write(
        mid.join("src/lib.jt"),
        "import { hasFile } from \"leaf\";\nexport function check(p: string): boolean {\n  return hasFile(p);\n}\n",
    )
    .expect("write mid lib.jt");

    // Package `netpkg` tries to import `std/net` without permission.
    let netpkg = root.join("netpkg");
    fs::create_dir_all(netpkg.join("src")).expect("create netpkg");
    fs::write(
        netpkg.join("jolt.json"),
        "{\n  \"name\": \"netpkg\",\n  \"version\": \"0.5.0\",\n  \"entry\": \"src/lib.jt\"\n}\n",
    )
    .expect("write netpkg jolt.json");
    fs::write(
        netpkg.join("src/lib.jt"),
        "import { TcpListener } from \"std/net\";\nexport async function ping(): Promise<boolean> {\n  const l = await TcpListener.bind(\"127.0.0.1\", 0);\n  return l.ok;\n}\n",
    )
    .expect("write netpkg lib.jt");

    let app = root.join("app");
    fs::create_dir_all(app.join("src")).expect("create app");
    fs::write(
        app.join("jolt.json"),
        "{\n  \"name\": \"app\",\n  \"entry\": \"src/main.jt\",\n  \"dependencies\": {\n    \"netpkg\": { \"path\": \"../netpkg\" }\n  }\n}\n",
    )
    .expect("write app jolt.json");
    fs::write(
        app.join("src/main.jt"),
        "import { ping } from \"netpkg\";\nasync function main() {\n  console.log(await ping());\n}\n",
    )
    .expect("write app main.jt");

    // Denied: `netpkg` lacks `"net"`.
    let denied = jolt_in(&app, &["check"]);
    let stderr = String::from_utf8_lossy(&denied.stderr);
    assert!(!denied.status.success(), "expected permission-denied");
    assert!(
        stderr.contains("permission-denied") && stderr.contains("std/net"),
        "unexpected stderr: {stderr}"
    );

    // Granted: adding `"allow": ["net"]` succeeds.
    fs::write(
        app.join("jolt.json"),
        "{\n  \"name\": \"app\",\n  \"entry\": \"src/main.jt\",\n  \"dependencies\": {\n    \"netpkg\": { \"path\": \"../netpkg\", \"allow\": [\"net\"] }\n  }\n}\n",
    )
    .expect("write allowed jolt.json");
    let allowed = jolt_in(&app, &["check"]);
    assert!(
        allowed.status.success(),
        "expected allowed check to pass: {}",
        String::from_utf8_lossy(&allowed.stderr)
    );

    // Transitive attenuation: `app` does NOT grant `mid` `"fs"`, so `leaf` cannot use `std/fs`.
    fs::write(
        app.join("jolt.json"),
        "{\n  \"name\": \"app\",\n  \"entry\": \"src/main.jt\",\n  \"dependencies\": {\n    \"mid\": { \"path\": \"../mid\" }\n  }\n}\n",
    )
    .expect("write transitive denied jolt.json");
    fs::write(
        app.join("src/main.jt"),
        "import { check } from \"mid\";\nfunction main() {\n  console.log(check(\".\"));\n}\n",
    )
    .expect("write transitive main.jt");
    let trans_denied = jolt_in(&app, &["check"]);
    let trans_stderr = String::from_utf8_lossy(&trans_denied.stderr);
    assert!(
        !trans_denied.status.success(),
        "expected transitive permission attenuation to deny std/fs"
    );
    assert!(
        trans_stderr.contains("permission-denied") && trans_stderr.contains("std/fs"),
        "unexpected transitive stderr: {trans_stderr}"
    );

    // Granting `mid` `"fs"` allows `leaf` to use `std/fs`.
    fs::write(
        app.join("jolt.json"),
        "{\n  \"name\": \"app\",\n  \"entry\": \"src/main.jt\",\n  \"dependencies\": {\n    \"mid\": { \"path\": \"../mid\", \"allow\": [\"fs\"] }\n  }\n}\n",
    )
    .expect("write transitive allowed jolt.json");
    let trans_ok = jolt_in(&app, &["run"]);
    assert!(
        trans_ok.status.success(),
        "expected transitive allowed run to pass: {}",
        String::from_utf8_lossy(&trans_ok.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&trans_ok.stdout).trim(), "true");

    let _ = fs::remove_dir_all(&root);
}
