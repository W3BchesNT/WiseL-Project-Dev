use crate::codegen::*;
use crate::lexer::*;
use crate::parser::*;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

pub enum Step {
    READ      = 1,
    TOKENIZED = 2,
    PARSED    = 3,
    GENERATED = 4,
}

pub fn print_step(step: Step, size: usize) {
    let message: String = match step {
        Step::READ      => format!("Read main.wise:         {size} bytes"),
        Step::TOKENIZED => format!("Tokenized:              {size} tokens"),
        Step::PARSED    => format!("Parsed:                 {size} AST nodes"),
        Step::GENERATED => format!("Generated out.asm:      {size} bytes\n[*.*] {}",
                                   "Run:                    fasm.exe out.asm main.exe && main.exe"
        ),
    };
    let current = step as usize;

    println!("[{current}/4] {message}");
}

pub fn get_entry_path() -> String {
    std::env::args()
        .nth(1)
        .unwrap_or_else(|| String::from("main.wise"))
}

pub fn read_file(path: &str) -> String {
    match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(error)  => {
            eprintln!("[ERROR] Cannot read {path}: {error}");
            std::process::exit(1);
        }
    }
}

fn get_wiselc_root() -> PathBuf {
    let mut current = std::env::current_exe()
        .expect("Failed to get current executable path")
        .parent()
        .expect("Executable has no parent directory")
        .to_path_buf();

    let fasmg_marker = if cfg!(target_os = "windows") {
        "kernel/FASM/fasmg/fasmg.exe"
    } else {
        "kernel/FASM/fasmg/fasmg"
    };

    loop {
        if current.join(fasmg_marker).exists() || current.join("Cargo.toml").exists() {
            return current;
        }

        if !current.pop() {
            eprintln!("[ERROR] Could not find wisel root directory (missing kernel/FASM/fasmg or Cargo.toml)");
            std::process::exit(1);
        }
    }
}

pub fn print_help() {
    println!("Hello, I am WiseL! The compiler for the WiseL language.");
    println!();
    println!("Usage:");
    println!("  wisel new <name>           Create a new WiseL project");
    println!("  wisel build [file]         Build the project (default: main.wise)");
    println!("  wisel run                  Run the existing main.exe without building");
    println!("  wisel br [file] [flags]    Force build and run");
    println!("  wisel help                 Show this help message");
    println!("  wisel <file>               Compile a specific file");
    println!();
    println!("Flags for 'br':");
    println!("  --benchmark                Measure build and run time");
    println!("  --target=<os>              Target OS (windows, linux, or \"windows && linux\")");
}

pub fn handle_cli(args: &[String]) -> bool {
    if args.len() == 1 {
        print_help();
        return true;
    }

    if args[1] == "help" || args[1] == "-h" || args[1] == "--help" {
        print_help();
        return true;
    }

    if args[1] == "new" {
        if args.len() < 3 {
            eprintln!("[ERROR] Usage: wisel new <project_name>");
            std::process::exit(1);
        }
        let project_name = &args[2];
        std::fs::create_dir_all(project_name).unwrap();

        let main_wise = format!("{}/main.wise", project_name);
        
        let starter_code = r#"fn main() {

}"#;
        
        std::fs::write(&main_wise, starter_code).unwrap();

        println!("Created project '{}'", project_name);
        println!("Run: cd {} && wisel run", project_name);
        return true;
    }

    if args[1] == "run" {
        let exe_name = if cfg!(target_os = "windows") { "main.exe" } else { "main" };
        let exe_path = std::env::current_dir().unwrap().join(exe_name);
        
        if !exe_path.exists() {
            eprintln!("[ERROR] {exe_name} not found. Run 'wisel build' first.");
            std::process::exit(1);
        }

        println!("[*.*] Running {exe_name}...");
        let status = Command::new(&exe_path)
            .status()
            .expect("Failed to run executable");
        
        if !status.success() {
            std::process::exit(status.code().unwrap_or(1));
        }
        return true;
    }

    if args[1] == "build" || args[1] == "build-run" || args[1] == "br" {
        
        let benchmark = args.iter().any(|a| a == "--benchmark");
        let mut total_bench = std::time::Duration::ZERO;
        let target_override = args.iter()
            .find_map(|a| a.strip_prefix("--target="))
            .map(|v| v.trim_matches('"').to_string());
        let targets: Vec<&str> = match target_override.as_deref() {
            Some(t) if t.contains('&') => t
                .split('&')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect(),
            Some(t) => vec![t],
            None => vec![],
        };
        let file_name = if args.len() >= 3 && !args[2].starts_with("--") { &args[2] } else { "main.wise" };
        

        
        let user_path = PathBuf::from(file_name);
        
        let absolute_path = if user_path.is_absolute() {
            user_path
        } else {
            std::env::current_dir().unwrap().join(&user_path)
        };

        let original_dir = std::env::current_dir().unwrap();
        let wiselc_root = get_wiselc_root();
        
        let exe_name = if cfg!(target_os = "windows") { "main.exe" } else { "main" };
        let out_asm_path = original_dir.join("out.asm");
        let main_exe_path = original_dir.join(exe_name);
        let exe_path = main_exe_path.clone();
        let is_build_run = args[1] == "build-run" || args[1] == "br";
        let start_compile = Instant::now();

        if targets.is_empty() {
            compile_file(
                absolute_path.to_str().unwrap(),
                out_asm_path.to_str().unwrap(),
                None,
            );
            println!("[*.*] Running assembler...");
            let output = run_fasmg(&wiselc_root, &out_asm_path, &main_exe_path);
            if !output.status.success() {
                println!("{}", String::from_utf8_lossy(&output.stdout));
                println!("{}", String::from_utf8_lossy(&output.stderr));
                eprintln!("[ERROR] Assembler failed.");
                std::process::exit(1);
            }
        } else {
            for t in &targets {
                let is_linux = t.to_lowercase().contains("linux");
                let out_exe = if is_linux {
                    original_dir.join("main")
                } else {
                    original_dir.join("main.exe")
                };
                let out_asm = original_dir.join(format!("out_{}.asm", t));
                let t0 = Instant::now();
                compile_file(
                    absolute_path.to_str().unwrap(),
                    out_asm.to_str().unwrap(),
                    Some(t),
                );

                println!("[*.*] Running assembler for {}...", t);
                let output = run_fasmg(&wiselc_root, &out_asm, &out_exe);
                if !output.status.success() {
                    println!("{}", String::from_utf8_lossy(&output.stdout));
                    println!("{}", String::from_utf8_lossy(&output.stderr));
                    eprintln!("[ERROR] Assembler failed for {}", t);
                    std::process::exit(1);
                }
                let elapsed = t0.elapsed();
                total_bench += elapsed;
                if benchmark {
                    println!("[BENCHMARK] {} build time: {:.2?}", t, elapsed);
                }
            }
        }

        if benchmark {
            if targets.len() > 1 {
                println!("\n[BENCHMARK] Total build time: {:.2?}", total_bench);
            } else {
                let elapsed = start_compile.elapsed();
                println!("\n[BENCHMARK] Build time: {:.2?}", elapsed);
            }
        }

        if is_build_run {
            println!("[*.*] Running {}...", exe_name);
            
            let start_run = Instant::now();
            let status = Command::new(&exe_path)
                .status()
                .expect("Failed to run executable");
            
            if benchmark {
                let elapsed = start_run.elapsed();
                println!("\n[BENCHMARK] Run time: {:.2?}", elapsed);
            }

            if !status.success() {
                std::process::exit(status.code().unwrap_or(1));
            }
        }

        return true;
    }

    false
}

pub fn compile_file(path: &str, out_asm_path: &str, target_override: Option<&str>) {
    let source: String = read_file(path);
    print_step(Step::READ, source.len());

    let tokens: Vec<Token> = tokenize(&source);
    print_step(Step::TOKENIZED, tokens.len());

    let ast: Vec<ASTNode> = parse(&tokens);
    print_step(Step::PARSED, ast.len());

    let asm: String = generate(&ast, target_override);
    if let Err(e) = fs::write(out_asm_path, &asm) {
        eprintln!("[ERROR] Cannot write {out_asm_path}: {e}");
        std::process::exit(1);
    }
    print_step(Step::GENERATED, asm.len());
}

fn run_fasmg(wiselc_root: &std::path::Path, asm_path: &std::path::Path, out_exe: &std::path::Path) -> std::process::Output {
    let fasmg = if cfg!(target_os = "windows") {
        wiselc_root.join("kernel/FASM/fasmg/fasmg.exe")
    } else {
        wiselc_root.join("kernel/FASM/fasmg/fasmg")
    };
    let include = wiselc_root.join("kernel/FASM/fasmg/packages/x86/include");

    Command::new(&fasmg)
        .arg(asm_path)
        .arg(out_exe)
        .env("INCLUDE", &include)
        .current_dir(wiselc_root)
        .output()
        .expect("Failed to execute fasmg")
}