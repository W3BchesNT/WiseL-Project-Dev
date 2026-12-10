use crate::parser::ASTNode;
use std::collections::HashMap;

mod ctx;
mod abi;
mod expr;
mod stmt;
mod call;
mod data;
mod func;

use ctx::*;
use func::*;
use data::*;

fn flatten_ast(ast: &[ASTNode], current_platform: TargetPlatform) -> Vec<ASTNode> {
    let mut result = Vec::new();
    for node in ast {
        match node {
            ASTNode::TargetBlock { target, nodes } => {
                let t_lower = target.to_lowercase();
                let matches = match current_platform {
                    TargetPlatform::Windows => t_lower.contains("windows"),
                    TargetPlatform::Linux => t_lower.contains("linux"),
                };
                if matches {
                    result.extend(flatten_ast(nodes, current_platform));
                }
            }
            _ => {
                result.push(node.clone());
            }
        }
    }
    result
}

pub fn generate(raw_ast: &[ASTNode], target_override: Option<&str>) -> String {
    let target = match target_override {
        Some(t) if t.to_lowercase().contains("linux") => TargetPlatform::Linux,
        Some(_) => TargetPlatform::Windows,
        None => if cfg!(target_os = "linux") { TargetPlatform::Linux } else { TargetPlatform::Windows },
    };

    let ast = flatten_ast(raw_ast, target);
    let mut functions: Vec<FuncInfo> = Vec::new();

    for node in &ast {
        if let ASTNode::Func { name, params, body, is_inline } = node {
            if name != "main" {
                functions.push(FuncInfo {
                    name: name.clone(),
                    params: params.clone(),
                    body: body.clone(),
                    is_inline: *is_inline,
                });
            }
        }
    };

    let mut globals: HashMap<String, String> = HashMap::new();
    for node in &ast {
        if let ASTNode::Let { name, ty, .. } = node {
            globals.insert(name.clone(), ty.clone());
        }
    }

    let mut strings = StringLiterals::default();
    let mut code = String::new();

    {
        let mut ctx = Ctx {
            asm: &mut code,
            local_vars: HashMap::new(),
            current_var_index: 0,
            stack_size: 0,
            functions: &functions,
            platform: target,
            label_counter: 0,
            globals: &globals,
            strings: &mut strings,
            epilogue_label: String::new(),
            current_func: String::new(),
            variadic_args: HashMap::new(),
            break_labels: Vec::new(),
        };
        emit_all_funcs(&mut ctx, &ast);
    }

    // [GEN] RU: Финальная склейка out.asm
    let mut asm = String::new();
    asm.push_str("include 'kernel/FASM/fasmg/extension/format.inc'\n");
    asm.push_str("include 'kernel/FASM/fasmg/extension/wir_ll.inc'\n\n");

    let platform_name = match target {
        TargetPlatform::Windows => "Windows",
        TargetPlatform::Linux => "Linux",
    };
    asm.push_str(&format!("set_build X64, {}, Console\n\n", platform_name));
    asm.push_str("entry start\n\n");

    emit_includes(&mut asm, &ast);
    asm.push_str("data_block\n");
    emit_data(&mut asm, &ast, &mut globals, &strings);

    asm.push_str("\ncode_block\n");
    asm.push_str(&code);
    asm.push('\n');

    if target == TargetPlatform::Windows {
        emit_imports(&mut asm, &ast);
    }

    asm
}