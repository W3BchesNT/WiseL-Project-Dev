use crate::parser::Expr;
use super::ctx::{Ctx, FuncInfo};
use super::abi::{abi_arg_reg, reg32};
use super::expr::{emit_arg_to_reg, resolve_arg};

// [COLLECT] RU: Поиск функции по имени
pub fn find_func<'a>(name: &str, functions: &'a [FuncInfo]) -> Option<&'a FuncInfo> {
    functions
        .iter()
        .find(|f| f.name == name)
        .or_else(|| {
            let suffix = format!("_{}", name);
            functions.iter().find(|f| f.name.ends_with(&suffix))
        })
}

// [STMT] RU: Генератор вызовов: inline-функция
pub fn emit_call(ctx: &mut Ctx, name: &str, call_args: &[Expr]) {
    if let Some(func) = find_func(name, ctx.functions).filter(|f| f.is_inline) {
        for stmt in &func.body {
            if let crate::parser::Stmt::Let { name: _let_name, ty, value, .. } = stmt {
                let target = if ty == "i32" { "eax" } else { "rax" };
                emit_arg_to_reg(ctx, target, value);
            }
        }
        let mut out = String::new();
        for stmt in &func.body {
            if let crate::parser::Stmt::Asm(raw) = stmt {
                out.push_str(raw);
                out.push('\n');
            }
        }
        for ((pname, pty), arg) in func.params.iter().zip(call_args.iter()) {
            let val = resolve_arg(ctx, arg, pty, func.name.as_str());
            let is_local = pty == "str" && matches!(arg, Expr::Ident(_));
            if is_local {
                if let Expr::Ident(name) = arg {
                    if let Some(lv) = ctx.local_vars.get(name) {
                        let addr_offset = lv.offset + 8;
                        let len_offset = lv.offset + 16;
                        out = out.replace(
                            &format!("lea rsi, [{}]", val),
                            &format!("mov rsi, [rbp - {}]", addr_offset),
                        );
                        out = out.replace(
                            &format!("lea rdx, [{}]", val),
                            &format!("mov rdx, [rbp - {}]", addr_offset),
                        );
                        out = out.replace(
                            &format!("{{{}}}_len", pname),
                            &format!("[rbp - {}]", len_offset),
                        );
                    }
                }
            }
            out = out.replace(&format!("{{{}}}", pname), &val);
        }
        for line in out.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                ctx.line(trimmed);
            }
        }
        return;
    }

    let mut slot = 0usize;
    for a in call_args.iter() {
        let ptr_reg = match abi_arg_reg(ctx.platform, slot) {
            Some(r) => r,
            None => break,
        };
        let len_reg = abi_arg_reg(ctx.platform, slot + 1).unwrap_or("rax");

        if let Expr::Ident(var_name) = a {
            if let Some(lv) = ctx.local_vars.get(var_name) {
                let lv_offset = lv.offset;
                let lv_ty = lv.ty.clone();
                if lv_ty == "i32" {
                    ctx.line(&format!("mov {}, dword [rbp - {}]", reg32(ptr_reg), lv_offset + 8));
                    slot += 1;
                    continue;
                }
                if lv_ty == "str" {
                    ctx.line(&format!("mov {}, [rbp - {}]", ptr_reg, lv_offset + 8));
                    ctx.line(&format!("mov {}, [rbp - {}]", len_reg, lv_offset + 16));
                    slot += 2;
                    continue;
                }
            }
            if let Some(ty) = ctx.globals.get(var_name) {
                if ty == "i32" || ty == "i64" {
                    ctx.line(&format!("mov {}, dword [{}]", reg32(ptr_reg), var_name));
                    slot += 1;
                    continue;
                }
                if ty == "str" || ty == "string" {
                    ctx.line(&format!("lea {}, [{}]", ptr_reg, var_name));
                    ctx.line(&format!("mov {}, {}_len", len_reg, var_name));
                    slot += 2;
                    continue;
                }
            }
        }
        if let Expr::String(s) = a {
            let lit = ctx.strings.intern(&ctx.current_func, s);
            ctx.line(&format!("lea {}, [{}]", ptr_reg, lit));
            ctx.line(&format!("mov {}, {}_len", len_reg, lit));
            slot += 2;
            continue;
        }
        emit_arg_to_reg(ctx, ptr_reg, a);
        slot += 1;
    }

    let resolved = find_func(name, ctx.functions).map(|f| f.name.clone());
    if let Some(full) = resolved {
        ctx.line(&format!("call fn_{}", full));
    } else {
        ctx.line(&format!("call {}", name));
    }
}