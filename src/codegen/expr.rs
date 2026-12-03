use crate::parser::Expr;
use super::ctx::Ctx;
use super::abi::{reg32, reg64};
use super::call::emit_call;

// [EXPR] RU: Приведение аргумента inline-вызова к ASM-Операнду с проверкой типа параметра.
pub fn resolve_arg(ctx: &mut Ctx, arg: &Expr, param_ty: &str, func_name: &str) -> String {
    let size_prefix = |ty: &str| -> &'static str {
        match ty {
            "i32" | "u32" | "f32" => "dword",
            _ => "qword",
        }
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

        ("i32", Expr::IntegerNumber(n)) => n.to_string(),
        ("i32", Expr::Ident(name)) => {
            match ctx.lookup_var_type(name) {
                Some(ty) if ty == "i32" => {
                    if let Some(lv) = ctx.local_vars.get(name) {
                        format!("dword [rbp - {}]", lv.offset + 8)
                    } else {
                        format!("dword [{}]", name)
                    }
                }
                Some(ty) => panic!(
                    "[ERROR.CODEGEN]: variable `{}` has type `{}`, expected `i32`",
                    name, ty
                ),
                None => panic!("[ERROR.CODEGEN]: unknown variable `{}`", name),
            }
        }
        ("i32", other) => panic!(
            "[ERROR.CODEGEN]: parameter of type `i32` expects an integer, got {:?}",
            other
        ),

        (_, other) => panic!("[ERROR.CODEGEN]: unsupported argument type: {:?}", other),
    }
}

// [EXPR] RU: Загружаем выражение в целевой регистр (rax, rcx, ...).
pub fn emit_arg_to_reg(ctx: &mut Ctx, target_reg: &str, arg: &Expr) {
    match arg {
        Expr::Binary { op, left, right } => {
            emit_binary(ctx, op, left, right);
            ctx.line(&format!("mov {}, rax", target_reg));
        }
        Expr::FloatNumber(_n) => {}
        Expr::IntegerNumber(n) => ctx.line(&format!("mov {}, {}", target_reg, n)),
        Expr::String(_) => panic!(
            "[ERROR.CODEGEN]: string literal must be resolved before emit_arg_to_reg"
        ),
        Expr::Call { name, args } => {
            emit_call(ctx, name, args);
            if target_reg == "rax" {
                return;
            }
            let src = if target_reg.starts_with('e') || target_reg.ends_with('d') {
                "eax"
            } else {
                "rax"
            };
            ctx.line(&format!("mov {}, {}", target_reg, src));
        }
        Expr::Ident(s) => {
            if let Some(lv) = ctx.local_vars.get(s) {
                let offset = lv.offset;
                let reg = if lv.ty == "i32" {
                    reg32(reg64(target_reg))
                } else {
                    reg64(target_reg)
                };
                ctx.line(&format!("mov {}, [rbp - {}]", reg, offset + 8));
            } else {
                ctx.line(&format!("mov {}, [{}]", reg32(target_reg), s));
            }
        }
    }
}

// [EXPR] RU: Генарато бенарных операций:
pub fn emit_binary(ctx: &mut Ctx, op: &crate::parser::BinaryOp, left: &Expr, right: &Expr) {
    emit_arg_to_reg(ctx, "rax", left);
    emit_arg_to_reg(ctx, "rcx", right);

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

// [SRC_MAP] RU: Восстановление исходного кода из Expr для комментариев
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
    }
}