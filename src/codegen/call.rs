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
    if let Some(func) = find_func(name, ctx.functions).cloned() {
        if let Some((var_param_name, _)) = func.params.iter().find(|(_, ty)| ty == "...") {
            let fixed_count = func.params.len() - 1;
            let var_values = call_args[fixed_count..].to_vec();
            let prev_variadic = ctx.variadic_args.insert(var_param_name.clone(), var_values);

            for stmt in &func.body {
                super::stmt::emit_stmt(ctx, stmt);
            }

            if let Some(old) = prev_variadic {
                ctx.variadic_args.insert(var_param_name.clone(), old);
            } else {
                ctx.variadic_args.remove(var_param_name);
            }
            return;
        }
    }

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

            if pty == "str" {
                if let Expr::Ident(name) = arg {
                    if let Some(lv) = ctx.local_vars.get(name) {
                        let len_offset = lv.offset + 16;
                        out = out.replace(&format!("{{{pname}}}_len"), &format!("[rbp - {len_offset}]"));
                        out = out.replace(&format!("{{{pname}}}"), &val);

                        // Превращаем любую инструкцию вида `lea <reg>, [[rbp - X]]` в `mov <reg>, [rbp - X]`
                        let broken_mem = format!("[{val}]");
                        out = out
                            .lines()
                            .map(|line| {
                                let trimmed = line.trim();
                                if trimmed.starts_with("lea ") && trimmed.ends_with(&broken_mem) {
                                    trimmed
                                        .replacen("lea ", "mov ", 1)
                                        .replace(&broken_mem, &val)
                                } else {
                                    line.to_string()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        continue;
                    }
                }
            }

            out = out.replace(&format!("{{{pname}}}"), &val);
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
                if lv_ty == "str" {
                    ctx.line(&format!("mov {}, [rbp - {}]", ptr_reg, lv_offset + 8));
                    ctx.line(&format!("mov {}, [rbp - {}]", len_reg, lv_offset + 16));
                    slot += 2;
                    continue;
                }
                emit_arg_to_reg(ctx, ptr_reg, a);
                slot += 1;
                continue;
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
        if let Expr::Slice { target, start, end } = a {
            if let Expr::Ident(var_name) = target.as_ref() {
                let (base_offset, slots) = ctx
                    .local_vars
                    .get(var_name)
                    .map(|lv| (lv.offset, (super::abi::type_layout(&lv.ty).bytes + 7) / 8))
                    .unwrap_or_else(|| panic!("[ERROR.CODEGEN]: unknown buffer `{}`", var_name));
                let bottom_offset = base_offset + slots * 8;

                emit_arg_to_reg(ctx, "rax", start);
                ctx.line("movsxd rax, eax");
                ctx.line(&format!("lea {}, [rbp - {}]", ptr_reg, bottom_offset));
                ctx.line(&format!("add {}, rax", ptr_reg));

                emit_arg_to_reg(ctx, len_reg, end);
                if len_reg != "rax" {
                    ctx.line(&format!("sub {}, rax", len_reg));
                }
                slot += 2;
                continue;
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