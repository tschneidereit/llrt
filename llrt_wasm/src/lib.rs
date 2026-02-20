// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0
//
// WASM entry point for LLRT using wasip3 async exports.
// This replaces main.rs for wasm32-wasip2 targets, using wit-bindgen's
// component model async runtime instead of Tokio.

use std::{
    env,
    path::Path,
    process::exit,
};

use llrt_core::{
    modules::path::name_extname,
    vm::Vm,
    libs::utils::io::{is_supported_ext, SUPPORTED_EXTENSIONS, BYTECODE_EXT},
    libs::utils::fs::DirectoryWalker,
    libs::utils::sysinfo::{ARCH, PLATFORM},
    VERSION,
};

use constcat::concat;

// Export the wasi:cli/command world with an async run function
wasip3::cli::command::export!(LlrtWasm);

struct LlrtWasm;

impl wasip3::exports::cli::run::Guest for LlrtWasm {
    async fn run() -> Result<(), ()> {

        // Create a Tokio runtime context so that modules depending on
        // tokio::time and tokio::sync (e.g. timers) don't panic.
        // The runtime's event loop isn't driven here — wit-bindgen's
        // async loop drives all futures — but the context handle lets
        // Tokio types be constructed without errors.
        let tokio_rt = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("failed to create tokio runtime");
        let _guard = tokio_rt.enter();

        let vm = Vm::new().await.map_err(|e| {
            eprintln!("Failed to initialize VM: {e}");
        })?;

        start_cli(&vm).await;

        vm.idle().await.map_err(|e| {
            eprintln!("VM idle error: {e}");
        })?;

        Ok(())
    }
}

pub const VERSION_STRING: &str = concat!("LLRT v", VERSION, " (", PLATFORM, ", ", ARCH, ")");

fn print_version() {
    println!("{VERSION_STRING}");
}

fn usage() {
    print_version();
    println!(
        r#"

Usage:
  llrt <filename>
  llrt -v | --version
  llrt -h | --help
  llrt -e | --eval <source>

Options:
  -v, --version     Print version information
  -h, --help        Print this help message
  -e, --eval        Evaluate the provided source code

"#
    );
}

async fn start_cli(vm: &Vm) {
    let args: Vec<String> = env::args().collect();

    if args.len() <= 1 {
        eprintln!("REPL not supported in this build.");
        exit(1);
    }

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-v" | "--version" => {
                print_version();
                return;
            },
            "-h" | "--help" => {
                usage();
                return;
            },
            "-e" | "--eval" => {
                if i + 1 >= args.len() {
                    eprintln!("-e requires an argument");
                    exit(1);
                }
                let source = &args[i + 1];
                vm.run(source.as_bytes(), false, false).await;
                return;
            },
            "--import" => {
                if i + 1 >= args.len() {
                    eprintln!("--import requires a filename");
                    exit(1);
                }
                let file = &args[i + 1];
                vm.run_file(file, true, true).await;
                i += 2;
                continue;
            },
            "test" => {
                if let Err(error) = run_tests(vm, &args[i + 1..]).await {
                    eprintln!("{error}");
                    exit(1);
                }
                return;
            },
            "compile" => {
                eprintln!("compile not supported in this build.");
                exit(1);
            },
            _ => break,
        }
    }

    if i >= args.len() {
        eprintln!("No main script provided");
        exit(1);
    }

    let arg = &args[i];
    let (_, ext) = name_extname(arg);

    let filename = Path::new(arg);
    let file_exists = filename.exists();

    let global = ext == ".cjs";

    if is_supported_ext(ext) {
        if file_exists {
            return vm.run_file(arg, true, global).await;
        } else {
            eprintln!("No such file: {}", arg);
            exit(1);
        }
    } else {
        if file_exists {
            return vm.run_file(arg, true, false).await;
        }
        eprintln!("Unknown command: {}", arg);
        usage();
        exit(1);
    }
}

async fn run_tests(vm: &Vm, args: &[String]) -> Result<(), String> {
    let mut filters: Vec<&str> = Vec::with_capacity(args.len());
    let mut root = ".";
    let mut skip_next = false;

    for (i, arg) in args.iter().enumerate() {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "-d" {
            if let Some(dir) = args.get(i + 1) {
                if !Path::new(dir.as_str()).exists() {
                    return Err(["\"", dir.as_str(), "\" does not exist"].concat());
                }
                root = dir;
                skip_next = true;
            }
        } else {
            filters.push(arg)
        }
    }

    let mut entries: Vec<String> = Vec::with_capacity(100);
    let has_filters = !filters.is_empty();

    let mut directory_walker = DirectoryWalker::new(std::path::PathBuf::from(root), |name: &str| {
        name != "node_modules" && !name.starts_with('.')
    });
    directory_walker.set_recursive(true);

    let test_js_extensions: Vec<String> = SUPPORTED_EXTENSIONS
        .iter()
        .filter(|&ext| *ext != BYTECODE_EXT)
        .map(|ext| [".test", ext].concat())
        .collect();

    let pwd = env::current_dir().map_err(|e| e.to_string())?;
    let pwd = pwd.to_string_lossy();

    while let Some((entry, _)) = directory_walker.walk_sync().map_err(|e| e.to_string())? {
        if let Some(name) = entry.file_name() {
            let name = name.to_string_lossy();
            let name = name.as_ref();
            for ext_name in &test_js_extensions {
                if name.ends_with(ext_name.as_str())
                    && (!has_filters || filters.iter().any(|&f| name.contains(f)))
                {
                    entries.push([pwd.as_ref(), "/", entry.to_string_lossy().as_ref()].concat());
                }
            }
        };
    }

    entries.sort_unstable();

    vm.run_with(|ctx| {
        ctx.globals().set("__testEntries", entries)?;
        Ok(())
    })
    .await;

    vm.run(
        r#"
        import "llrt:test/index_wasi"
    "#,
        false,
        false,
    )
    .await;

    Ok(())
}
