//! Package management commands: `jolt init`, `jolt add`, and `jolt install`.
// projects #what-a-dependency-is-allowed-to-do

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use jolt::project::{self, Config, DepSource, Dependency, Permission, RuntimeMode};

pub fn init_command(args: &[&str]) -> ExitCode {
    if args.len() > 1 {
        eprintln!("usage: jolt init [<name>]");
        return ExitCode::from(2);
    }
    let cwd = match env::current_dir() {
        Ok(dir) => dir,
        Err(error) => {
            eprintln!("error: cannot read current directory: {error}");
            return ExitCode::FAILURE;
        }
    };
    let manifest = cwd.join("jolt.json");
    if manifest.exists() {
        eprintln!("error: `jolt.json` already exists in this directory");
        return ExitCode::FAILURE;
    }
    let name = match args.first() {
        Some(&given) => given.to_owned(),
        None => cwd
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("app")
            .to_owned(),
    };
    let config = Config {
        name: Some(name.clone()),
        version: Some("0.1.0".to_owned()),
        entry: Some(cwd.join("src/main.jt")),
        runtime: RuntimeMode::Default,
        allow_unsafe: false,
        link: Vec::new(),
        dependencies: Vec::new(),
    };
    if let Err(error) = fs::write(&manifest, format_manifest(&config, &cwd)) {
        eprintln!("error: cannot write `jolt.json`: {error}");
        return ExitCode::FAILURE;
    }
    let src_dir = cwd.join("src");
    let main_file = src_dir.join("main.jt");
    if !main_file.exists() {
        if let Err(error) = fs::create_dir_all(&src_dir) {
            eprintln!("error: cannot create `src/`: {error}");
            return ExitCode::FAILURE;
        }
        let starter = format!(
            "function main() {{\n  console.log(\"hello from {}\");\n}}\n",
            escape_json(&name)
        );
        if let Err(error) = fs::write(&main_file, starter) {
            eprintln!("error: cannot write `src/main.jt`: {error}");
            return ExitCode::FAILURE;
        }
    }
    println!("initialized Jolt package `{name}`");
    ExitCode::SUCCESS
}

pub fn add_command(args: &[&str]) -> ExitCode {
    let Some(&dep_name) = args.first() else {
        eprintln!(
            "usage: jolt add <name> (--path <dir> | --git <url> [--tag <ref> | --rev <ref>]) [--allow <perms>]"
        );
        return ExitCode::from(2);
    };
    let mut path_arg: Option<String> = None;
    let mut git_arg: Option<String> = None;
    let mut rev_arg: Option<String> = None;
    let mut allow: Vec<Permission> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        match args[i] {
            "--path" => {
                let Some(&p) = args.get(i + 1) else {
                    eprintln!("error: `--path` requires a directory");
                    return ExitCode::from(2);
                };
                path_arg = Some(p.to_owned());
                i += 2;
            }
            "--git" => {
                let Some(&url) = args.get(i + 1) else {
                    eprintln!("error: `--git` requires a repository URL");
                    return ExitCode::from(2);
                };
                git_arg = Some(url.to_owned());
                i += 2;
            }
            "--tag" | "--rev" | "--branch" => {
                let Some(&r) = args.get(i + 1) else {
                    eprintln!("error: `{}` requires a value", args[i]);
                    return ExitCode::from(2);
                };
                rev_arg = Some(r.to_owned());
                i += 2;
            }
            "--allow" => {
                let Some(&list) = args.get(i + 1) else {
                    eprintln!("error: `--allow` requires a comma-separated permission list");
                    return ExitCode::from(2);
                };
                for raw in list.split(',').filter(|s| !s.is_empty()) {
                    let Some(perm) = Permission::parse(raw.trim()) else {
                        eprintln!(
                            "error: unknown permission `{raw}` (expected: fs, net, os, io, unsafe)"
                        );
                        return ExitCode::from(2);
                    };
                    if !allow.contains(&perm) {
                        allow.push(perm);
                    }
                }
                i += 2;
            }
            other => {
                eprintln!("error: unknown option `{other}` for `jolt add`");
                return ExitCode::from(2);
            }
        }
    }

    let (manifest_path, mut config) = match project::find(Path::new(".")) {
        Ok(Some(found)) => found,
        Ok(None) => {
            eprintln!("error: no `jolt.json` found (run `jolt init` first)");
            return ExitCode::FAILURE;
        }
        Err(reason) => {
            eprintln!("error: {reason}");
            return ExitCode::FAILURE;
        }
    };
    let root = manifest_path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);

    let source = match (path_arg, git_arg) {
        (Some(_), Some(_)) => {
            eprintln!("error: pass either `--path` or `--git`, not both");
            return ExitCode::from(2);
        }
        (Some(p), None) => DepSource::Path(root.join(p)),
        (None, Some(url)) => DepSource::Git { url, rev: rev_arg },
        (None, None) => {
            eprintln!("error: `jolt add` requires `--path <dir>` or `--git <url>`");
            return ExitCode::from(2);
        }
    };

    let dep = Dependency {
        name: dep_name.to_owned(),
        version: None,
        source: Some(source),
        allow,
    };
    if let Some(existing) = config.dependencies.iter_mut().find(|d| d.name == dep_name) {
        *existing = dep;
    } else {
        config.dependencies.push(dep);
    }

    if let Err(error) = fs::write(&manifest_path, format_manifest(&config, &root)) {
        eprintln!("error: cannot write `{}`: {error}", manifest_path.display());
        return ExitCode::FAILURE;
    }
    install_config(&root, &config)
}

pub fn install_command(args: &[&str]) -> ExitCode {
    if !args.is_empty() {
        eprintln!("usage: jolt install");
        return ExitCode::from(2);
    }
    let (manifest_path, config) = match project::find(Path::new(".")) {
        Ok(Some(found)) => found,
        Ok(None) => {
            eprintln!("error: no `jolt.json` found");
            return ExitCode::FAILURE;
        }
        Err(reason) => {
            eprintln!("error: {reason}");
            return ExitCode::FAILURE;
        }
    };
    let root = manifest_path
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    install_config(&root, &config)
}

struct LockedPackage {
    name: String,
    kind: String,
    source: String,
    resolved: String,
}

fn install_config(root: &Path, config: &Config) -> ExitCode {
    let mut locked = Vec::new();
    for dep in &config.dependencies {
        match &dep.source {
            Some(DepSource::Path(path)) => {
                if !path.is_dir() {
                    eprintln!(
                        "error: path dependency `{}` does not exist at `{}`",
                        dep.name,
                        path.display()
                    );
                    return ExitCode::FAILURE;
                }
                let rel = relative_display(root, path);
                locked.push(LockedPackage {
                    name: dep.name.clone(),
                    kind: "path".to_owned(),
                    source: rel.clone(),
                    resolved: rel,
                });
            }
            Some(DepSource::Git { url, rev }) => {
                let target = dep.package_dir(root);
                if let Err(msg) = sync_git_dep(&dep.name, url, rev.as_deref(), &target) {
                    eprintln!("error: {msg}");
                    return ExitCode::FAILURE;
                }
                let sha = git_head_sha(&target).unwrap_or_else(|| "unknown".to_owned());
                locked.push(LockedPackage {
                    name: dep.name.clone(),
                    kind: "git".to_owned(),
                    source: url.clone(),
                    resolved: sha,
                });
            }
            None => {}
        }
    }

    let lock_path = root.join("jolt.lock");
    if let Err(error) = fs::write(&lock_path, format_lockfile(&locked)) {
        eprintln!("error: cannot write `{}`: {error}", lock_path.display());
        return ExitCode::FAILURE;
    }
    println!(
        "installed {} package(s) and wrote `jolt.lock`",
        locked.len()
    );
    ExitCode::SUCCESS
}

fn sync_git_dep(name: &str, url: &str, rev: Option<&str>, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create `{}`: {e}", parent.display()))?;
    }
    if target.join(".git").exists() {
        let fetch = Command::new("git")
            .args(["fetch", "--all", "--tags", "--quiet"])
            .current_dir(target)
            .status()
            .map_err(|e| format!("failed to run `git fetch` for `{name}`: {e}"))?;
        if !fetch.success() {
            return Err(format!("`git fetch` failed for package `{name}`"));
        }
    } else {
        let clone = Command::new("git")
            .args(["clone", "--quiet", url])
            .arg(target)
            .status()
            .map_err(|e| format!("failed to run `git clone` for `{name}`: {e}"))?;
        if !clone.success() {
            return Err(format!("`git clone {url}` failed for package `{name}`"));
        }
    }
    if let Some(rev) = rev {
        let checkout = Command::new("git")
            .args(["checkout", "--quiet", rev])
            .current_dir(target)
            .status()
            .map_err(|e| format!("failed to run `git checkout {rev}` for `{name}`: {e}"))?;
        if !checkout.success() {
            return Err(format!("`git checkout {rev}` failed for package `{name}`"));
        }
    }
    Ok(())
}

fn git_head_sha(dir: &Path) -> Option<String> {
    let out = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(dir)
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        None
    }
}

fn relative_display(root: &Path, path: &Path) -> String {
    if let Ok(stripped) = path.strip_prefix(root) {
        let s = stripped.to_string_lossy().replace('\\', "/");
        if s.is_empty() { ".".to_owned() } else { s }
    } else {
        path.to_string_lossy().replace('\\', "/")
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn format_manifest(config: &Config, root: &Path) -> String {
    let mut lines = Vec::new();
    if let Some(name) = &config.name {
        lines.push(format!("  \"name\": \"{}\"", escape_json(name)));
    }
    if let Some(version) = &config.version {
        lines.push(format!("  \"version\": \"{}\"", escape_json(version)));
    }
    if let Some(entry) = &config.entry {
        lines.push(format!(
            "  \"entry\": \"{}\"",
            escape_json(&relative_display(root, entry))
        ));
    }
    if config.runtime == RuntimeMode::None {
        lines.push("  \"runtime\": \"none\"".to_owned());
    }
    if config.allow_unsafe {
        lines.push("  \"unsafe\": true".to_owned());
    }
    if config.dependencies.is_empty() {
        lines.push("  \"dependencies\": {}".to_owned());
    } else {
        let mut dep_lines = Vec::new();
        for dep in &config.dependencies {
            let mut fields = Vec::new();
            match &dep.source {
                Some(DepSource::Path(p)) => {
                    fields.push(format!(
                        "\"path\": \"{}\"",
                        escape_json(&relative_display(root, p))
                    ));
                }
                Some(DepSource::Git { url, rev }) => {
                    fields.push(format!("\"git\": \"{}\"", escape_json(url)));
                    if let Some(r) = rev {
                        fields.push(format!("\"rev\": \"{}\"", escape_json(r)));
                    }
                }
                None => {}
            }
            if let Some(ver) = &dep.version {
                fields.push(format!("\"version\": \"{}\"", escape_json(ver)));
            }
            if !dep.allow.is_empty() {
                let perms: Vec<String> = dep
                    .allow
                    .iter()
                    .map(|p| format!("\"{}\"", p.name()))
                    .collect();
                fields.push(format!("\"allow\": [{}]", perms.join(", ")));
            }
            dep_lines.push(format!(
                "    \"{}\": {{ {} }}",
                escape_json(&dep.name),
                fields.join(", ")
            ));
        }
        lines.push(format!(
            "  \"dependencies\": {{\n{}\n  }}",
            dep_lines.join(",\n")
        ));
    }
    format!("{{\n{}\n}}\n", lines.join(",\n"))
}

fn format_lockfile(packages: &[LockedPackage]) -> String {
    let mut entries = Vec::new();
    for pkg in packages {
        entries.push(format!(
            "    \"{}\": {{\n      \"kind\": \"{}\",\n      \"source\": \"{}\",\n      \"resolved\": \"{}\"\n    }}",
            escape_json(&pkg.name),
            escape_json(&pkg.kind),
            escape_json(&pkg.source),
            escape_json(&pkg.resolved)
        ));
    }
    if entries.is_empty() {
        "{\n  \"version\": 1,\n  \"packages\": {}\n}\n".to_owned()
    } else {
        format!(
            "{{\n  \"version\": 1,\n  \"packages\": {{\n{}\n  }}\n}}\n",
            entries.join(",\n")
        )
    }
}
