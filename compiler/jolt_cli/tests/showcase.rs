//! End-to-end stress tests for the real-world showcase applications in `examples/`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("compiler dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn run_example(example: &str, args: &[&str]) -> (String, String, Option<i32>) {
    let output = Command::new(env!("CARGO_BIN_EXE_jolt"))
        .arg("run")
        .arg(repo_root().join("examples").join(example))
        .args(args)
        .env("JOLT_CHECK_MEMORY", "1")
        .output()
        .expect("run showcase example");
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code(),
    )
}

#[test]
fn api_server_handles_authenticated_concurrent_requests() {
    let (stdout, stderr, code) = run_example("api_server.jt", &[]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    assert_eq!(
        stdout,
        "\
health: 200 {\"status\":\"ok\"}
unauth: 401
created: 201 201 201 count: 3
missing: 404
"
    );
}

#[test]
fn jgrep_searches_directories_in_all_modes() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("showcase-jgrep");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("sub")).expect("create sub dir");
    fs::create_dir_all(root.join(".hidden")).expect("create hidden dir");
    fs::write(
        root.join("alpha.txt"),
        "hello world\nerror 404\nerror 500\n",
    )
    .expect("write alpha.txt");
    fs::write(root.join("sub/beta.txt"), "ok\nerror 503\n").expect("write beta.txt");
    fs::write(root.join(".hidden/skip.txt"), "error 999\n").expect("write skip.txt");

    let root_str = root.to_str().expect("utf-8 path");

    let (stdout, stderr, code) = run_example("jgrep.jt", &["error [0-9]+", root_str]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    assert_eq!(
        stdout,
        format!(
            "{alpha}:2:error 404\n{alpha}:3:error 500\n{beta}:2:error 503\n",
            alpha = root.join("alpha.txt").display(),
            beta = root.join("sub/beta.txt").display(),
        )
    );

    let (stdout, stderr, code) = run_example("jgrep.jt", &["-c", "error [0-9]+", root_str]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    assert_eq!(
        stdout,
        format!(
            "{alpha}:2\n{beta}:1\n",
            alpha = root.join("alpha.txt").display(),
            beta = root.join("sub/beta.txt").display(),
        )
    );

    let (stdout, stderr, code) = run_example("jgrep.jt", &["-l", "error [0-9]+", root_str]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    assert_eq!(
        stdout,
        format!(
            "{alpha}\n{beta}\n",
            alpha = root.join("alpha.txt").display(),
            beta = root.join("sub/beta.txt").display(),
        )
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn job_scheduler_runs_priority_workers_with_arena_scratch() {
    let (stdout, stderr, code) = run_example("job_scheduler.jt", &[]);
    assert_eq!(code, Some(0), "stderr: {stderr}");
    assert!(stderr.is_empty(), "stderr: {stderr}");
    assert_eq!(
        stdout,
        "\
dispatched: 6 firstPriorityId: 2 lastPriorityId: 5
completed: 6 stored: 6 checksum: 3759
"
    );
}
