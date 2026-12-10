use std::collections::HashMap;
use crate::parser::Expr;


#[derive(Debug, Clone)]
pub struct FuncInfo {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub body: Vec<crate::parser::Stmt>,
    pub is_inline: bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TargetPlatform {
    Windows,
    Linux,
}

#[derive(Debug, Clone)]
pub struct LocalVar {
    pub offset: usize,
    pub ty: String,
}

#[derive(Default)]
pub struct StringLiterals {
    pub literals: Vec<(String, String)>,
    pub counters: HashMap<String, usize>,
}

impl StringLiterals {
    pub fn intern(&mut self, func_name: &str, content: &str) -> String {
        let counter = self.counters.entry(func_name.to_string()).or_insert(0);
        *counter += 1;
        let n = *counter;
        let name = format!("arg{}_{}_fn_{}", n, "str", func_name);
        self.literals.push((name.clone(), content.to_string()));
        name
    }
}

pub struct Ctx<'a> {
    pub asm: &'a mut String,
    pub local_vars: HashMap<String, LocalVar>,
    pub current_var_index: usize,
    pub stack_size: usize,
    pub label_counter: usize,
    pub strings: &'a mut StringLiterals,
    pub epilogue_label: String,
    pub current_func: String,
    pub functions: &'a [FuncInfo],
    pub platform: TargetPlatform,
    pub globals: &'a HashMap<String, String>,
    pub variadic_args: HashMap<String, Vec<Expr>>,
    pub break_labels: Vec<String>,
}

impl<'a> Ctx<'a> {
    pub fn new_label(&mut self, prefix: &str) -> String {
        let label = format!(".{}_{}", prefix, self.label_counter);
        self.label_counter += 1;
        label
    }

    pub fn line(&mut self, s: &str) {
        self.asm.push_str(&format!("    {}\n", s));
    }

    pub fn label(&mut self, name: &str) {
        self.asm.push_str(&format!("{}:\n", name));
    }

    pub fn raw(&mut self, s: &str) {
        self.asm.push_str(s);
    }

    pub fn lookup_var_type(&self, name: &str) -> Option<String> {
        if let Some(lv) = self.local_vars.get(name) {
            return Some(lv.ty.clone());
        }
        if let Some(ty) = self.globals.get(name) {
            return Some(ty.clone());
        }
        None
    }
}