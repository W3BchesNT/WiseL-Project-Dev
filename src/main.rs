mod codegen;
mod manager;
mod lexer;
mod lexer_helpers;
mod parser;
mod parser_helpers;
mod parser_pratt;

// "use kawaii::*;"
use manager::*;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if handle_cli(&args) {
        return;
    }

    let target_override = args.iter()
        .find_map(|a| a.strip_prefix("--target="))
        .map(|v| v.trim_matches('"').to_string());
    let path: String = get_entry_path();
    let out_asm_path = std::env::current_dir().unwrap().join("out.asm");
    compile_file(&path, out_asm_path.to_str().unwrap(), target_override.as_deref());
}