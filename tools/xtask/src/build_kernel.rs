use crate::kernel_flags::apply_kernel_rustflags;
use crate::process::run_command;
use crate::workspace;

use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

const CARGO_CONFIG: &str = ".cargo/config.toml";
const KERNEL_TARGET: &str = "targets/x86_64-unknown-aesynx.json";
const KERNEL_LINKER: &str = "linker/kernel-x86_64.ld";
const STABLE_BOOT_TARGET: &str = "x86_64-unknown-none";

const CARGO_CONFIG_MARKERS: &[&str] = &[
    "linker = \"rust-lld\"",
    "[target.x86_64-unknown-none]",
    "code-model=kernel",
    "relocation-model=static",
    "link-arg=-Tlinker/kernel-x86_64.ld",
    "panic=abort",
    "target-feature=-sse,-sse2,-sse3,-ssse3,-sse4.1,-sse4.2,-avx,-avx2",
];

const KERNEL_TARGET_MARKERS: &[&str] = &[
    "\"arch\": \"x86_64\"",
    "\"code-model\": \"kernel\"",
    "\"disable-redzone\": true",
    "\"linker\": \"rust-lld\"",
    "\"os\": \"aesynx\"",
    "\"panic-strategy\": \"abort\"",
    "\"relocation-model\": \"static\"",
    "\"target-pointer-width\": 64",
];

const KERNEL_LINKER_MARKERS: &[&str] = &[
    "ENTRY(_start)",
    "KERNEL_VMA = 0xffffffff80000000;",
    ".text : ALIGN(4K)",
    ".rodata : ALIGN(4K)",
    ".data : ALIGN(4K)",
    ".bss : ALIGN(4K)",
    "/DISCARD/ :",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BuildKernelMode {
    StableValidation,
    CustomTargetProbe,
}

pub fn run(args: &[String]) -> ExitCode {
    let mode = match parse_args(args) {
        Ok(mode) => mode,
        Err(error) => {
            eprintln!("xtask: {error}");
            return ExitCode::from(2);
        }
    };

    let root = match workspace::root() {
        Ok(root) => root,
        Err(error) => {
            eprintln!("xtask: {error}");
            return ExitCode::FAILURE;
        }
    };

    match mode {
        BuildKernelMode::StableValidation => stable_validation(&root),
        BuildKernelMode::CustomTargetProbe => custom_target_probe(&root),
    }
}

fn parse_args(args: &[String]) -> Result<BuildKernelMode, &'static str> {
    match args {
        [] => Ok(BuildKernelMode::StableValidation),
        [flag] if flag == "--custom-target-probe" => Ok(BuildKernelMode::CustomTargetProbe),
        _ => Err("build-kernel accepts no arguments except --custom-target-probe"),
    }
}

fn stable_validation(root: &Path) -> ExitCode {
    if !validate_build_files(root) {
        return ExitCode::FAILURE;
    }

    let mut command = Command::new("cargo");
    command.args(["check", "-p", "aesynx-kernel"]);
    command.current_dir(root);
    let host_check = run_command(&mut command, "cargo check -p aesynx-kernel");
    if host_check != ExitCode::SUCCESS {
        return host_check;
    }

    let mut command = Command::new("cargo");
    command.args([
        "build",
        "--target",
        STABLE_BOOT_TARGET,
        "-p",
        "aesynx-kernel",
        "--bin",
        "aesynx-kernel",
        "--release",
    ]);
    command.current_dir(root);
    apply_kernel_rustflags(&mut command, root);
    let kernel_build = run_command(
        &mut command,
        "cargo build --target x86_64-unknown-none -p aesynx-kernel --bin aesynx-kernel --release",
    );
    if kernel_build != ExitCode::SUCCESS {
        return kernel_build;
    }

    println!("xtask: kernel host check passed");
    println!("xtask: stable release freestanding kernel ELF built for {STABLE_BOOT_TARGET}");
    println!("xtask: custom target metadata validated at {KERNEL_TARGET}");
    println!("xtask: linker script validated at {KERNEL_LINKER}");
    println!("xtask: stable kernel build path is ready");
    println!(
        "xtask: optional custom target probe is available with: cargo xtask build-kernel --custom-target-probe"
    );
    ExitCode::SUCCESS
}

fn custom_target_probe(root: &Path) -> ExitCode {
    if !validate_build_files(root) {
        return ExitCode::FAILURE;
    }

    eprintln!(
        "xtask: custom target probe uses nightly Cargo build-std and is not the stable release gate"
    );

    // The executable's freestanding entry is specific to target_os = "none".
    // Probe the no_std library instead of compiling the host-only main stub.
    let mut command = Command::new("cargo");
    command.args([
        "+nightly",
        "build",
        "-Zjson-target-spec",
        "-Zbuild-std=core",
        "--target",
        KERNEL_TARGET,
        "-p",
        "aesynx-kernel",
        "--lib",
    ]);
    command.current_dir(root);
    apply_kernel_rustflags(&mut command, root);
    run_command(&mut command, "nightly custom-target kernel library probe")
}

fn validate_build_files(root: &Path) -> bool {
    let config_ok = required_file_contains(root, CARGO_CONFIG, CARGO_CONFIG_MARKERS);
    let target_ok = required_file_contains(root, KERNEL_TARGET, KERNEL_TARGET_MARKERS);
    let linker_ok = required_file_contains(root, KERNEL_LINKER, KERNEL_LINKER_MARKERS);

    config_ok && target_ok && linker_ok
}

fn required_file_contains(root: &Path, path: &str, markers: &[&str]) -> bool {
    let full_path = root.join(path);
    let contents = match fs::read_to_string(&full_path) {
        Ok(contents) => contents,
        Err(error) => {
            eprintln!("xtask: required file unavailable: {path}: {error}");
            return false;
        }
    };

    let mut valid = true;
    for marker in markers {
        if !contents.contains(marker) {
            eprintln!("xtask: {path} is missing expected marker: {marker}");
            valid = false;
        }
    }

    valid
}

#[cfg(test)]
mod tests {
    use super::{BuildKernelMode, parse_args};

    #[test]
    fn build_kernel_defaults_to_stable_validation() {
        let args = Vec::new();

        assert_eq!(parse_args(&args), Ok(BuildKernelMode::StableValidation));
    }

    #[test]
    fn build_kernel_accepts_custom_target_probe() {
        let args = vec![String::from("--custom-target-probe")];

        assert_eq!(parse_args(&args), Ok(BuildKernelMode::CustomTargetProbe));
    }

    #[test]
    fn build_kernel_rejects_unknown_args() {
        let args = vec![String::from("--unknown")];

        assert!(parse_args(&args).is_err());
    }
}
