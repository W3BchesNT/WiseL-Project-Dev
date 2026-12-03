use std::collections::HashMap;
use crate::parser::{ASTNode, Expr};
use super::ctx::StringLiterals;

// [DATA] RU: Генератор include директив
pub fn emit_includes(asm: &mut String, ast: &[ASTNode]) {
    for node in ast {
        if let ASTNode::IncludeInc(inc) = node {
            asm.push_str(&format!("include {}\n\n", inc));
        }
    }
}

// [DATA] RU: Генератор WSTR с поддержкой \n через , 13, 10
pub fn emit_wstr(asm: &mut String, name: &str, val: &str) {
    if !val.contains('\n') {
        asm.push_str(&format!("    WSTR {}, '{}'\n", name, val));
        return;
    }
    let parts: Vec<&str> = val.split('\n').collect();
    let mut s = format!("    WSTR {}, '{}'", name, parts[0]);
    for p in &parts[1..] {
        s.push_str(", 13, 10");
        if !p.is_empty() {
            s.push_str(&format!(", '{}'", p));
        }
    }
    asm.push_str(&s);
    asm.push('\n');
}

// [DATA] RU: Генератор data_block:
pub fn emit_data(asm: &mut String, ast: &[ASTNode], globals: &mut HashMap<String, String>, strings: &StringLiterals) {
    for node in ast {
        match node {
            // @data {}
            ASTNode::Data(content) => {
                for line in content.lines() {
                    if !line.trim().is_empty() {
                        asm.push_str(&format!("    {}\n", line.trim()));
                    }
                }
                asm.push('\n');
            }
            // let [name]: [ty] = [value]
            ASTNode::Let { name, ty, value, .. } => {
                globals.insert(name.clone(), ty.clone());
                match (ty.as_str(), value) {
                    ("string" | "str", Expr::String(val)) => {
                        emit_wstr(asm, name, val);
                        asm.push_str(&format!("    WSTR_LEN {}\n", name));
                    }
                    ("i64" | "i32" , Expr::IntegerNumber(n)) => {
                        asm.push_str(&format!("    WVAR {}, {}, {}\n", name, ty, n));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    // [GEN] RU: Генерация строго литерала func_name("hello") ->
    // WSTR arg{n}_{type}_fn_{fn_name} + WSTR_LEN {name}
    for (name, content) in &strings.literals {
        emit_wstr(asm, name, content);
        asm.push_str(&format!("    WSTR_LEN {}\n", name));
    }
}

// [DATA] RU: Генератор import_block
pub fn emit_imports(asm: &mut String, ast: &[ASTNode]) {
    asm.push_str("import_block\n");
    let mut merged: Vec<(&String, Vec<&String>)> = Vec::new();

    for node in ast {
        if let ASTNode::Library { name, functions } = node {
            if let Some(entry) = merged.iter_mut().find(|(n, _)| *n == name) {
                for f in functions {
                    if !entry.1.iter().any(|e| *e == f) {
                        entry.1.push(f);
                    }
                }
            } else {
                merged.push((name, functions.iter().collect()));
            }
        }
    }

    if !merged.is_empty() {
        let lib_entries: Vec<String> = merged
            .iter()
            .map(|(lib, _)| {
                let dll = format!("{}.DLL", lib).to_uppercase();
                format!("{}, '{}'", lib, dll)
            })
            .collect();
        asm.push_str(&format!("    library {}\n", lib_entries.join(", \\\n        ")));
    }

    for (lib, funcs) in &merged {
        if funcs.is_empty() {
            continue;
        }
        let func_imports: Vec<String> = funcs.iter().map(|f| format!("{}, '{}'", f, f)).collect();
        asm.push_str(&format!(
            "    import {}, \\\n        {}\n",
            lib,
            func_imports.join(", \\\n        ")
        ));
    }
}