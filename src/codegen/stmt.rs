use crate::parser::Expr;
use super::ctx::{Ctx, TargetPlatform};
use super::expr::{emit_arg_to_reg, emit_binary, expr_src};
use super::call::emit_call;

// [STMT] RU: Генерация локальных let
pub fn emit_let(ctx: &mut Ctx, name: &str, ty: &str, value: &Expr) {
    if ctx.local_vars.contains_key(name) {
        let offset = ctx.local_vars.get(name).unwrap().offset;
        if ty == "str" {
            if let Expr::String(s) = value {
                let lit = ctx.strings.intern(&ctx.current_func, s);
                ctx.line(&format!("lea rax, [{}]", lit));
                ctx.line(&format!("mov rdx, {}_len", lit));
            } else {
                emit_arg_to_reg(ctx, "rax", value);
            }
            ctx.line(&format!("mov [rbp - {}], rax", offset + 8));
            ctx.line(&format!("mov [rbp - {}], rdx", offset + 16));
        } else {
            let target = if ty == "i32" { "eax" } else { "rax" };
            emit_arg_to_reg(ctx, target, value);
            ctx.line(&format!("mov [rbp - {}], {}", offset + 8, target));
        }
        return;
    }
    let offset = ctx.current_var_index * 8;
    if ty == "str" {
        ctx.current_var_index += 2;
    } else {
        ctx.current_var_index += 1;
    }
    if ty == "str" {
        match value {
            Expr::String(s) => {
                let lit = ctx.strings.intern(&ctx.current_func, s);
                ctx.line(&format!("lea rax, [{}]", lit));
                ctx.line(&format!("mov rdx, {}_len", lit));
            }
            _ => emit_arg_to_reg(ctx, "rax", value),
        }
    } else {
        let target = if ty == "i32" { "eax" } else { "rax" };
        emit_arg_to_reg(ctx, target, value);
    }
    ctx.local_vars.insert(name.to_string(), super::ctx::LocalVar {
        offset,
        ty: ty.to_string(),
    });
    let store_reg = if ty == "i32" { "eax" } else { "rax" };
    ctx.line(&format!("mov [rbp - {}], {}", offset + 8, store_reg));
    if ty == "str" {
        ctx.line(&format!("mov [rbp - {}], rdx", offset + 16));
    }
}

// [STMT] RU: Генератор return
pub fn emit_return(ctx: &mut Ctx, value: Option<&Expr>) {
    if let Some(v) = value {
        emit_arg_to_reg(ctx, "rax", v);
    }
    ctx.line(&format!("jmp {}", ctx.epilogue_label));
}

// [CONTROL] RU: Генератор if/else
pub fn emit_if(
    ctx: &mut Ctx,
    condition: &Expr,
    then_body: &[crate::parser::Stmt],
    else_body: &Option<Vec<crate::parser::Stmt>>,
) {
    let else_label = ctx.new_label("else");
    let end_label = ctx.new_label("end");

    match condition {
        Expr::Binary { op, left, right } => emit_binary(ctx, op, left, right),
        _ => emit_arg_to_reg(ctx, "rax", condition),
    }
    ctx.line("cmp rax, 0");

    if else_body.is_some() {
        ctx.line(&format!("je {}", else_label));
    } else {
        ctx.line(&format!("je {}", end_label));
    }

    for stmt in then_body {
        emit_stmt(ctx, stmt);
    }

    if let Some(else_stmts) = else_body {
        ctx.line(&format!("jmp {}", end_label));
        ctx.label(&else_label);
        for stmt in else_stmts {
            emit_stmt(ctx, stmt);
        }
    }

    ctx.label(&end_label);
}

// [CONTROL] RU: Генератор циклов while
pub fn emit_while(ctx: &mut Ctx, condition: &Expr, body: &[crate::parser::Stmt]) {
    let start_label = ctx.new_label("while_start");
    let end_label = ctx.new_label("while_end");

    ctx.label(&start_label);

    match condition {
        Expr::Binary { op, left, right } => emit_binary(ctx, op, left, right),
        _ => emit_arg_to_reg(ctx, "rax", condition),
    }
    ctx.line("cmp rax, 0");
    ctx.line(&format!("je {}", end_label));

    for stmt in body {
        emit_stmt(ctx, stmt);
    }

    ctx.line(&format!("jmp {}", start_label));
    ctx.label(&end_label);
}

// [CONTROL] RU: Генератор циклов for
pub fn emit_for(
    ctx: &mut Ctx,
    init: Option<&crate::parser::Stmt>,
    condition: Option<&Expr>,
    step: Option<&crate::parser::Stmt>,
    body: &[crate::parser::Stmt],
) {
    let start_label = ctx.new_label("for_start");
    let end_label = ctx.new_label("for_end");
    let step_label = ctx.new_label("for_step");

    if let Some(i) = init {
        emit_stmt(ctx, i);
    }

    ctx.label(&start_label);

    if let Some(c) = condition {
        match c {
            Expr::Binary { op, left, right } => emit_binary(ctx, op, left, right),
            _ => emit_arg_to_reg(ctx, "rax", c),
        }
        ctx.line("cmp rax, 0");
        ctx.line(&format!("je {}", end_label));
    }

    for stmt in body {
        emit_stmt(ctx, stmt);
    }

    ctx.label(&step_label);
    if let Some(s) = step {
        emit_stmt(ctx, s);
    }
    ctx.line(&format!("jmp {}", start_label));
    ctx.label(&end_label);
}

// [SRC_MAP] RU: Восстановление исходного кода из Stmt для комментариев
pub fn stmt_src(stmt: &crate::parser::Stmt) -> String {
    use crate::parser::Stmt;
    match stmt {
        Stmt::Call { name, args } => {
            let a: Vec<String> = args.iter().map(expr_src).collect();
            format!("{}({})", name, a.join(", "))
        }
        Stmt::Let { mutable, name, ty, value } => {
            let m = if *mutable { "mut " } else { "" };
            format!("let {}{}: {} = {}", m, name, ty, expr_src(value))
        }
        Stmt::Assign { name, value } => format!("{} = {}", name, expr_src(value)),
        Stmt::Return(Some(v)) => format!("return {}", expr_src(v)),
        Stmt::Return(None) => "return".to_string(),
        Stmt::If { condition, .. } => format!("if ({})", expr_src(condition)),
        Stmt::While { condition, .. } => format!("while ({})", expr_src(condition)),
        Stmt::For { .. } => "for (...)".to_string(),
        Stmt::Break => "break".to_string(),
        _ => return String::new(),
    }
}

// [STMT] RU: Диспетчер операторов
pub fn emit_stmt(ctx: &mut Ctx, stmt: &crate::parser::Stmt) {
    let s = stmt_src(stmt);
    if !s.is_empty() {
        ctx.asm.push_str(&format!("    ; {}\n", s));
    }
    match stmt {
        crate::parser::Stmt::Call { name, args } => emit_call(ctx, name, args),
        crate::parser::Stmt::Let { name, ty, value, .. } => emit_let(ctx, name, ty, value),
        crate::parser::Stmt::Return(value) => emit_return(ctx, value.as_ref()),
        crate::parser::Stmt::Asm(raw) => {
            for line in raw.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    ctx.line(trimmed);
                }
            }
        }
        crate::parser::Stmt::Raw(raw) => ctx.line(raw),
        crate::parser::Stmt::If { condition, then_body, else_body } => {
            emit_if(ctx, condition, then_body, else_body);
        }
        crate::parser::Stmt::While { condition, body } => {
            emit_while(ctx, condition, body);
        }
        crate::parser::Stmt::For { init, condition, step, body } => {
            emit_for(ctx, init.as_deref(), condition.as_ref(), step.as_deref(), body);
        }
        crate::parser::Stmt::Assign { name, value } => {
            if let Some(lv) = ctx.local_vars.get(name) {
                let offset = lv.offset;
                let ty = lv.ty.clone();
                if ty == "i32" {
                    emit_arg_to_reg(ctx, "eax", value);
                    ctx.line(&format!("mov [rbp - {}], eax", offset + 8));
                } else {
                    emit_arg_to_reg(ctx, "rax", value);
                    ctx.line(&format!("mov [rbp - {}], rax", offset + 8));
                }
            }
        }
        crate::parser::Stmt::Break => {}
        crate::parser::Stmt::TargetBlock { target, stmts } => {
            let t_lower = target.to_lowercase();
            let matches = match ctx.platform {
                TargetPlatform::Windows => t_lower.contains("windows"),
                TargetPlatform::Linux => t_lower.contains("linux"),
            };
            if matches {
                for s in stmts {
                    emit_stmt(ctx, s);
                }
            }
        }
    }
}