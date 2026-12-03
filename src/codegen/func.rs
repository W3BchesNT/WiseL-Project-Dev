use crate::parser::{ASTNode, Stmt};
use super::ctx::{Ctx, LocalVar};
use super::abi::{abi_arg_reg, reg32};
use super::stmt::emit_stmt;

// [FUNC] RU: Подсчёт количества локальных переменных для выделения стека
pub fn count_local_vars(stmts: &[Stmt]) -> usize {
    let mut n = 0;
    for s in stmts {
        match s {
            Stmt::Let { ty, .. } => n += if ty == "str" { 2 } else { 1 },
            Stmt::If { then_body, else_body, .. } => {
                n += count_local_vars(then_body);
                if let Some(e) = else_body { n += count_local_vars(e); }
            }
            Stmt::While { body, .. } => n += count_local_vars(body),
            Stmt::For { init, body, .. } => {
                if let Some(i) = init { n += count_local_vars(std::slice::from_ref(i.as_ref())); }
                n += count_local_vars(body);
            }
            Stmt::TargetBlock { stmts, .. } => n += count_local_vars(stmts),
            _ => {}
        }
    }
    n
}

// [FUNC] RU: Генератор тела функции
pub fn push_func_body(ctx: &mut Ctx, stmts: &[Stmt], params: &[(String, String)]) {
    ctx.local_vars.clear();
    ctx.current_var_index = 0;
    let asm_only = stmts.iter().all(|s| matches!(s, Stmt::Asm(_)));
    let total_vars = count_local_vars(stmts) + if asm_only { 0 } else { params.len() };
    ctx.stack_size = ((total_vars * 8) + 15) & !15;
    ctx.epilogue_label = ctx.new_label("epilogue");

    if asm_only {
        for stmt in stmts {
            emit_stmt(ctx, stmt);
        }
        ctx.raw("    ret\n");
        return;
    }

    ctx.raw("    push rbp\n");
    ctx.raw("    mov rbp, rsp\n");
    if ctx.stack_size > 0 {
        ctx.line(&format!("sub rsp, {}", ctx.stack_size));
    }

    let mut slot = 0usize;
    for (pname, pty) in params.iter() {
        let ptr_reg = match abi_arg_reg(ctx.platform, slot) {
            Some(r) => r,
            None => break,
        };
        let offset = ctx.current_var_index * 8;
        ctx.current_var_index += if pty == "str" { 2 } else { 1 };
        ctx.local_vars.insert(pname.clone(), LocalVar {
            offset,
            ty: pty.clone(),
        });
        if pty == "i32" {
            ctx.line(&format!("mov [rbp - {}], {}", offset + 8, reg32(ptr_reg)));
            slot += 1;
        } else if pty == "str" {
            let len_reg = abi_arg_reg(ctx.platform, slot + 1).unwrap_or("rax");
            ctx.line(&format!("mov [rbp - {}], {}", offset + 8, ptr_reg));
            ctx.line(&format!("mov [rbp - {}], {}", offset + 16, len_reg));
            slot += 2;
        } else {
            ctx.line(&format!("mov [rbp - {}], {}", offset + 8, ptr_reg));
            slot += 1;
        }
    }

    for stmt in stmts {
        emit_stmt(ctx, stmt);
    }

    let ep = ctx.epilogue_label.clone();
    ctx.label(&ep);
    ctx.raw("    mov rsp, rbp\n");
    ctx.raw("    pop rbp\n");
    ctx.raw("    ret\n");
}

// [FUNC] RU: Генератор функций: main -> entry; пользовательские через fn_{name}
pub fn emit_all_funcs(ctx: &mut Ctx, ast: &[ASTNode]) {
    for node in ast {
        if let ASTNode::Func { name, body, params, is_inline } = node {
            if *is_inline {
                continue;
            }
            ctx.current_func = name.clone();
            if name == "main" {
                ctx.raw("start:\n");
            } else {
                ctx.raw(&format!("fn_{}:\n", name));
            }
            push_func_body(ctx, body, params);
            ctx.raw("\n");
        }
    }
}