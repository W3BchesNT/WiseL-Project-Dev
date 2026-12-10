use crate::parser::Expr;
use super::ctx::{Ctx, TargetPlatform};
use super::abi::reg_for_type;
use super::expr::{emit_arg_to_reg, emit_binary, expr_src};
use super::call::emit_call;

// [STMT] Генерация локальных let
pub fn emit_let(ctx: &mut Ctx, name: &str, ty: &str, value: &Expr) {
    let slots = (super::abi::type_layout(ty).bytes + 7) / 8;
    let offset = if let Some(existing) = ctx.local_vars.get(name) {
        existing.offset
    } else {
        let new_offset = ctx.current_var_index * 8;
        ctx.current_var_index += slots;
        ctx.local_vars.insert(
            name.to_string(),
            super::ctx::LocalVar { offset: new_offset, ty: ty.to_string() },
        );
        new_offset
    };

    if ty.starts_with('[') {
        return;
    }

    if ty == "str" {
        match value {
            Expr::String(s) => {
                let lit = ctx.strings.intern(&ctx.current_func, s);
                ctx.line(&format!("lea rax, [{}]", lit));
                ctx.line(&format!("mov rdx, {}_len", lit));
            }
            Expr::Ident(src_var) => {
                if let Some(src_offset) = ctx.local_vars.get(src_var).map(|lv| lv.offset) {
                    ctx.line(&format!("mov rax, [rbp - {}]", src_offset + 8));
                    ctx.line(&format!("mov rdx, [rbp - {}]", src_offset + 16));
                } else {
                    ctx.line(&format!("lea rax, [{}]", src_var));
                    ctx.line(&format!("mov rdx, {}_len", src_var));
                }
            }
            _ => emit_arg_to_reg(ctx, "rax", value),
        }
        ctx.line(&format!("mov [rbp - {}], rax", offset + 8));
        ctx.line(&format!("mov [rbp - {}], rdx", offset + 16));
    } else {
        let reg = reg_for_type("rax", ty);
        emit_arg_to_reg(ctx, reg, value);
        ctx.line(&format!("mov [rbp - {}], {}", offset + 8, reg));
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

    ctx.break_labels.push(end_label.clone());
    for stmt in body {
        emit_stmt(ctx, stmt);
    }
    ctx.break_labels.pop();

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

    ctx.break_labels.push(end_label.clone());
    for stmt in body {
        emit_stmt(ctx, stmt);
    }
    ctx.break_labels.pop();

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
        crate::parser::Stmt::InlineFor { item, collection, body } => {
            if collection.is_empty() {
                for s in body {
                    emit_stmt(ctx, s);
                }
                return;
            }
            let items = ctx
                .variadic_args
                .get(collection)
                .cloned()
                .unwrap_or_else(|| panic!("[ERROR.CODEGEN]: unknown variadic collection `{}`", collection));

            for expr_item in items {
                for inner_stmt in body {
                    let expanded = substitute_stmt(inner_stmt, item, &expr_item, ctx);
                    emit_stmt(ctx, &expanded);
                }
            }
        }
        crate::parser::Stmt::For { init, condition, step, body } => {
            emit_for(ctx, init.as_deref(), condition.as_ref(), step.as_deref(), body);
        }
        crate::parser::Stmt::IndexAssign { name, index, value } => {
            let (base_offset, slots) = ctx
                .local_vars
                .get(name)
                .map(|lv| (lv.offset, (super::abi::type_layout(&lv.ty).bytes + 7) / 8))
                .unwrap_or_else(|| panic!("[ERROR.CODEGEN]: unknown array `{}`", name));
            let bottom_offset = base_offset + slots * 8;

            emit_arg_to_reg(ctx, "rcx", value);
            emit_arg_to_reg(ctx, "rax", index);
            ctx.line("movsxd rax, eax");
            ctx.line(&format!("lea rdx, [rbp - {}]", bottom_offset));
            ctx.line("mov byte [rdx + rax], cl");
        }
        crate::parser::Stmt::DerefAssign { name, value } => {
            emit_arg_to_reg(ctx, "rax", value);
            if let Some(lv) = ctx.local_vars.get(name) {
                ctx.line(&format!("mov rdx, [rbp - {}]", lv.offset + 8));
                ctx.line("mov [rdx], rax");
            }
        }
        crate::parser::Stmt::Assign { name, value } => {
            if let Some(lv) = ctx.local_vars.get(name) {
                let offset = lv.offset;
                let ty = lv.ty.clone();
                if ty == "str" {
                    emit_arg_to_reg(ctx, "rax", value);
                    ctx.line(&format!("mov [rbp - {}], rax", offset + 8));
                    ctx.line(&format!("mov [rbp - {}], rdx", offset + 16));
                } else {
                    let reg = reg_for_type("rax", &ty);
                    emit_arg_to_reg(ctx, reg, value);
                    ctx.line(&format!("mov [rbp - {}], {}", offset + 8, reg));
                }
            }
        }
        crate::parser::Stmt::Break => {
            if let Some(lbl) = ctx.break_labels.last().cloned() {
                ctx.line(&format!("jmp {}", lbl));
            }
        }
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

fn infer_expr_type(ctx: &Ctx, expr: &Expr) -> &'static str {
    match expr {
        Expr::String(_) => "str",
        Expr::FloatNumber(_) => "f32",
        Expr::IntegerNumber(_) | Expr::Index { .. } | Expr::FieldAccess { .. } => "i32",
        Expr::AddrOf(name) => match ctx.lookup_var_type(name).as_deref() {
            Some("str") => "*str",
            Some("f32") => "*f32",
            _ => "*i32",
        },
        Expr::Ident(name) => match ctx.lookup_var_type(name).as_deref() {
            Some("str") => "str",
            Some("f32") => "f32",
            _ => "i32",
        },
        _ => "i32",
    }
}

fn substitute_expr(expr: &Expr, target: &str, replacement: &Expr) -> Expr {
    match expr {
        Expr::Ident(name) if name == target => replacement.clone(),
        Expr::Binary { op, left, right } => Expr::Binary {
            op: op.clone(),
            left: Box::new(substitute_expr(left, target, replacement)),
            right: Box::new(substitute_expr(right, target, replacement)),
        },
        Expr::Call { name, args } => Expr::Call {
            name: name.clone(),
            args: args.iter().map(|a| substitute_expr(a, target, replacement)).collect(),
        },
        Expr::FieldAccess { target: t, field } => Expr::FieldAccess {
            target: Box::new(substitute_expr(t, target, replacement)),
            field: field.clone(),
        },
        Expr::Index { target: t, index } => Expr::Index {
            target: Box::new(substitute_expr(t, target, replacement)),
            index: Box::new(substitute_expr(index, target, replacement)),
        },
        Expr::TypeOf(inner) => Expr::TypeOf(Box::new(substitute_expr(inner, target, replacement))),
        other => other.clone(),
    }
}

fn substitute_stmt(stmt: &crate::parser::Stmt, target: &str, replacement: &Expr, ctx: &Ctx) -> crate::parser::Stmt {
    use crate::parser::Stmt;
    match stmt {
        Stmt::Call { name, args } => Stmt::Call {
            name: name.clone(),
            args: args.iter().map(|a| substitute_expr(a, target, replacement)).collect(),
        },
        Stmt::Let { mutable, name, ty, value } => Stmt::Let {
            mutable: *mutable,
            name: name.clone(),
            ty: ty.clone(),
            value: substitute_expr(value, target, replacement),
        },
        Stmt::DerefAssign { name, value } => {
            let new_val = substitute_expr(value, target, replacement);
            if name == target {
                if let Expr::AddrOf(var_name) = replacement {
                    return Stmt::Assign { name: var_name.clone(), value: new_val };
                }
            }
            Stmt::DerefAssign { name: name.clone(), value: new_val }
        }
        Stmt::Assign { name, value } => Stmt::Assign {
            name: name.clone(),
            value: substitute_expr(value, target, replacement),
        },
        Stmt::Return(val) => Stmt::Return(val.as_ref().map(|v| substitute_expr(v, target, replacement))),
        Stmt::If { condition, then_body, else_body } => {
            let cond = substitute_expr(condition, target, replacement);
            if let Expr::Binary { op: crate::parser::BinaryOp::Eq, left, right } = &cond {
                if let (Expr::TypeOf(inner), Expr::String(expected_ty)) = (left.as_ref(), right.as_ref()) {
                    let actual_ty = infer_expr_type(ctx, inner);
                    let chosen_raw = if actual_ty == expected_ty {
                        then_body
                    } else {
                        else_body.as_deref().unwrap_or(&[])
                    };
                    let chosen = chosen_raw
                        .iter()
                        .map(|s| substitute_stmt(s, target, replacement, ctx))
                        .collect();
                    return Stmt::InlineFor {
                        item: String::new(),
                        collection: String::new(),
                        body: chosen,
                    };
                }
            }
            Stmt::If {
                condition: cond,
                then_body: then_body.iter().map(|s| substitute_stmt(s, target, replacement, ctx)).collect(),
                else_body: else_body.as_ref().map(|b| b.iter().map(|s| substitute_stmt(s, target, replacement, ctx)).collect()),
            }
        }
        other => other.clone(),
    }
}
