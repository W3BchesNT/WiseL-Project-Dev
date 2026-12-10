use crate::parser::Expr;
use super::ctx::Ctx;
use super::abi::{reg32, reg64, reg_for_type, mov_from_rax, type_layout};
use super::call::emit_call;

pub fn resolve_arg(ctx: &mut Ctx, arg: &Expr, param_ty: &str, func_name: &str) -> String {
    let size_prefix = |ty: &str| -> &'static str {
        type_layout(ty).mem_prefix
    };

    match (param_ty, arg) {
        ("any", Expr::Ident(name)) => {
            if let Some(lv) = ctx.local_vars.get(name) {
                format!("{} [rbp - {}]", size_prefix(&lv.ty), lv.offset + 8)
            } else {
                name.clone()
            }
        }
        ("any", Expr::String(s)) => format!("\"{}\"", s),
        ("any", Expr::IntegerNumber(n)) => n.to_string(),
        ("any", other) => panic!("[ERROR.CODEGEN]: unsupported any arg: {:?}", other),

        ("str", Expr::Ident(name)) => {
            match ctx.lookup_var_type(name) {
                Some(ty) if ty == "str" => {
                    if let Some(lv) = ctx.local_vars.get(name) {
                        format!("[rbp - {}]", lv.offset + 8)
                    } else {
                        name.clone()
                    }
                }
                Some(ty) => panic!(
                    "[ERROR.CODEGEN]: variable `{}` has type `{}`, expected `str`",
                    name, ty
                ),
                None => panic!("[ERROR.CODEGEN]: unknown variable `{}`", name),
            }
        }
        ("str", Expr::String(s)) => ctx.strings.intern(func_name, s),
        ("str", other) => panic!(
            "[ERROR.CODEGEN]: parameter of type `str` expects a string literal or str variable, got {:?}",
            other
        ),

        (pty, Expr::IntegerNumber(n)) if matches!(pty, "i8" | "u8" | "i16" | "u16" | "i32" | "u32" | "i64" | "u64" | "isize" | "usize" | "bool") => {
            n.to_string()
        }
        (pty, Expr::Ident(name)) if matches!(pty, "i8" | "u8" | "i16" | "u16" | "i32" | "u32" | "i64" | "u64" | "isize" | "usize" | "bool") => {
            match ctx.lookup_var_type(name) {
                Some(ty) => {
                    let layout = type_layout(&ty);
                    if let Some(lv) = ctx.local_vars.get(name) {
                        format!("{} [rbp - {}]", layout.mem_prefix, lv.offset + 8)
                    } else {
                        format!("{} [{}]", layout.mem_prefix, name)
                    }
                }
                None => panic!("[ERROR.CODEGEN]: unknown variable `{}`", name),
            }
        }

        (_, other) => panic!("[ERROR.CODEGEN]: unsupported argument type: {:?}", other),
    }
}

pub fn emit_arg_to_reg(ctx: &mut Ctx, target_reg: &str, arg: &Expr) {
    match arg {
        Expr::Binary { op, left, right } => {
            emit_binary(ctx, op, left, right);
            if let Some(instr) = mov_from_rax(target_reg) {
                ctx.line(&instr);
            }
        }
        Expr::FloatNumber(_n) => {}
        Expr::IntegerNumber(n) => ctx.line(&format!("mov {}, {}", target_reg, n)),
        Expr::String(_) => panic!(
            "[ERROR.CODEGEN]: string literal must be resolved before emit_arg_to_reg"
        ),
        Expr::Call { name, args } => {
            emit_call(ctx, name, args);
            if let Some(instr) = mov_from_rax(target_reg) {
                ctx.line(&instr);
            }
        }
        Expr::Ident(s) => {
            let (mem_addr, ty) = if let Some(lv) = ctx.local_vars.get(s) {
                (format!("[rbp - {}]", lv.offset + 8), lv.ty.clone())
            } else {
                let g_ty = ctx.globals.get(s).cloned().unwrap_or_else(|| "i32".to_string());
                (format!("[{}]", s), g_ty)
            };
            let layout = type_layout(&ty);
            let r64 = reg64(target_reg);
            let r32 = reg32(r64);
            match layout.bytes {
                1 | 2 => {
                    let ext = if layout.signed { "movsx" } else { "movzx" };
                    let dst = if layout.signed { r64 } else { r32 };
                    ctx.line(&format!("{} {}, {} {}", ext, dst, layout.mem_prefix, mem_addr));
                }
                4 => {
                    if layout.signed {
                        ctx.line(&format!("movsxd {}, dword {}", r64, mem_addr));
                    } else {
                        ctx.line(&format!("mov {}, dword {}", r32, mem_addr));
                    }
                }
                _ => {
                    ctx.line(&format!("mov {}, qword {}", r64, mem_addr));
                }
            }
        }
        Expr::FieldAccess { target, field } => {
            if let Expr::Ident(var_name) = target.as_ref() {
                if field == "len" {
                    let r64 = reg64(target_reg);
                    if let Some(lv) = ctx.local_vars.get(var_name) {
                        let len_offset = lv.offset + 16;
                        ctx.line(&format!("mov {}, [rbp - {}]", r64, len_offset));
                        if target_reg != r64 {
                            ctx.line(&format!("mov {}, {}", target_reg, reg32(r64)));
                        }
                    } else {
                        ctx.line(&format!("mov {}, {}_len", r64, var_name));
                    }
                    return;
                }
            }
            panic!("[ERROR.CODEGEN]: unsupported field access `.{}`", field);
        }
        Expr::Index { target, index } => {
            emit_arg_to_reg(ctx, "rax", index);
            ctx.line("movsxd rax, eax");
            if let Expr::Ident(var_name) = target.as_ref() {
                if let Some(lv) = ctx.local_vars.get(var_name) {
                    ctx.line(&format!("mov rdx, [rbp - {}]", lv.offset + 8));
                } else {
                    ctx.line(&format!("lea rdx, [{}]", var_name));
                }
                let r32 = reg32(reg64(target_reg));
                ctx.line(&format!("movzx {}, byte [rdx + rax]", r32));
                if target_reg != r32 {
                    ctx.line(&format!("mov {}, {}", target_reg, reg64(r32)));
                }
                return;
            }
            panic!("[ERROR.CODEGEN]: unsupported index target");
        }
        Expr::Slice { .. } => panic!("[ERROR.CODEGEN]: slice can only be passed as a str argument"),
        Expr::AddrOf(var_name) => {
            if let Some(lv) = ctx.local_vars.get(var_name) {
                ctx.line(&format!("lea {}, [rbp - {}]", reg64(target_reg), lv.offset + 8));
            } else {
                ctx.line(&format!("lea {}, [{}]", reg64(target_reg), var_name));
            }
        }
        Expr::TypeOf(_) => panic!("[ERROR.CODEGEN]: @type_of can only be used inside inline for"),
    }
}

pub fn emit_binary(ctx: &mut Ctx, op: &crate::parser::BinaryOp, left: &Expr, right: &Expr) {
    emit_arg_to_reg(ctx, "rax", left);
    let right_is_complex = matches!(
        right,
        Expr::Binary { .. } | Expr::Call { .. } | Expr::Index { .. }
    );
    if right_is_complex {
        ctx.line("push rax");
        emit_arg_to_reg(ctx, "rcx", right);
        ctx.line("pop rax");
    } else {
        emit_arg_to_reg(ctx, "rcx", right);
    }

    match op {
        crate::parser::BinaryOp::Add => ctx.line("add rax, rcx"),
        crate::parser::BinaryOp::Sub => ctx.line("sub rax, rcx"),
        crate::parser::BinaryOp::Mul => ctx.line("imul rax, rcx"),
        crate::parser::BinaryOp::Div => {
            ctx.line("cqo");
            ctx.line("idiv rcx");
        }
        crate::parser::BinaryOp::Mod => {
            ctx.line("cqo");
            ctx.line("idiv rcx");
            ctx.line("mov rax, rdx");
        }
        crate::parser::BinaryOp::Eq
        | crate::parser::BinaryOp::Ne
        | crate::parser::BinaryOp::Lt
        | crate::parser::BinaryOp::Gt
        | crate::parser::BinaryOp::Le
        | crate::parser::BinaryOp::Ge => {
            let cc = match op {
                crate::parser::BinaryOp::Eq => "e",
                crate::parser::BinaryOp::Ne => "ne",
                crate::parser::BinaryOp::Lt => "l",
                crate::parser::BinaryOp::Gt => "g",
                crate::parser::BinaryOp::Le => "le",
                crate::parser::BinaryOp::Ge => "ge",
                _ => unreachable!(),
            };
            ctx.line("cmp rax, rcx");
            ctx.line(&format!("set{} al", cc));
            ctx.line("movzx eax, al");
        }
        crate::parser::BinaryOp::And => ctx.line("and rax, rcx"),
        crate::parser::BinaryOp::Or => ctx.line("or rax, rcx"),
    }
}

pub fn expr_src(e: &crate::parser::Expr) -> String {
    use crate::parser::Expr;
    match e {
        Expr::Ident(s) => s.clone(),
        Expr::String(s) => format!("\"{}\"", s.replace('\n', "\\n")),
        Expr::IntegerNumber(n) => n.to_string(),
        Expr::FloatNumber(n) => n.to_string(),
        Expr::Binary { op, left, right } => {
            use crate::parser::BinaryOp;
            let o = match op {
                BinaryOp::Add => "+",
                BinaryOp::Sub => "-",
                BinaryOp::Mul => "*",
                BinaryOp::Div => "/",
                BinaryOp::Mod => "%",
                BinaryOp::Eq => "==",
                BinaryOp::Ne => "!=",
                BinaryOp::Lt => "<",
                BinaryOp::Gt => ">",
                BinaryOp::Le => "<=",
                BinaryOp::Ge => ">=",
                BinaryOp::And => "&&",
                BinaryOp::Or => "||",
            };
            format!("{} {} {}", expr_src(left), o, expr_src(right))
        }
        Expr::Call { name, args } => {
            let a: Vec<String> = args.iter().map(expr_src).collect();
            format!("{}({})", name, a.join(", "))
        }
        Expr::FieldAccess { target, field } => {
            format!("{}.{}", expr_src(target), field)
        }
        Expr::Index { target, index } => {
            format!("{}[{}]", expr_src(target), expr_src(index))
        }
        Expr::Slice { target, start, end } => {
            format!("{}[{}..{}]", expr_src(target), expr_src(start), expr_src(end))
        }
        Expr::AddrOf(var_name) => format!("&{}", var_name),
        Expr::TypeOf(inner) => {
            format!("@type_of({})", expr_src(inner))
        }
    }
}
