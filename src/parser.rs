use crate::lexer::{Token, tokenize};
use crate::lexer::helpers::map_token;

pub mod helpers;
pub mod pratt;

use helpers::{
    expect,
    expect_ident,
    skip_if,
    handle_let,
    handle_raw_statement,
};
use pratt::parse_expr;

#[derive(Debug, Clone)]
pub enum BinaryOp {
    Add, Sub, Mul, Div, Mod,
    Eq, Ne, Lt, Gt, Le, Ge,
    And, Or,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum Expr {
    FloatNumber(f32),
    IntegerNumber(i32),
    Ident(String),
    String(String),

    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
    FieldAccess {
        target: Box<Expr>,
        field: String,
    },
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
    },
    Slice {
        target: Box<Expr>,
        start: Box<Expr>,
        end: Box<Expr>,
    },
    AddrOf(String),
    TypeOf(Box<Expr>),
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum Stmt {
    Call {
        name: String,
        args: Vec<Expr>,
    },
    Let {
        mutable: bool,
        name: String,
        ty: String,
        value: Expr,
    },
    Return(Option<Expr>),
    Asm(String),
    Raw(String),

    If {
        condition: Expr,
        then_body: Vec<Stmt>,
        else_body: Option<Vec<Stmt>>,
    },
    While {
        condition: Expr,
        body: Vec<Stmt>,
    },
    For {
        init: Option<Box<Stmt>>,
        condition: Option<Expr>,
        step: Option<Box<Stmt>>,
        body: Vec<Stmt>,
    },
    InlineFor {
        item: String,
        collection: String,
        body: Vec<Stmt>,
    },
    Assign { 
        name: String,
        value: Expr
    },
    IndexAssign {
        name: String,
        index: Expr,
        value: Expr,
    },
    DerefAssign {
        name: String,
        value: Expr,
    },
    Break,
    TargetBlock {
        target: String,
        stmts: Vec<Stmt>,
    },
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum ASTNode {
    UseLib(String),
    Asm(String),
    Let {
        mutable: bool,
        name: String,
        ty: String,
        value: Expr,
    },
    Data(String),
    Library {
        name: String,
        functions: Vec<String>,
    },
    IncludeInc(String),
    Func {
        name: String,
        params: Vec<(String, String)>,
        body: Vec<Stmt>,
        is_inline: bool,
    },
    TargetBlock {
        target: String,
        nodes: Vec<ASTNode>,
    }
}

fn parse_braces_block(iter: &mut std::iter::Peekable<std::slice::Iter<'_, Token>>) -> Option<String> {
    let next_t = iter.peek()?;
    if **next_t != Token::LBrace {
        return None;
    }
    iter.next();

    let mut content = String::new();
    let mut depth = 1;

    while let Some(inner) = iter.next() {
        match inner {
            Token::LBrace => {
                depth += 1;
                content.push('{');
            }
            Token::RBrace => {
                depth -= 1;
                if depth == 0 { break }
                content.push('}');
            }
            Token::Newline => content.push('\n'),
            Token::LParen => content.push('('),
            Token::RParen => content.push(')'),
            Token::Comma => content.push(','),

            _ => {
                content.push_str(map_token(inner).as_str());
                content.push(' ');
            }
        }
    }
    Some(content.trim().to_string())
}

fn parse_stmts_body(iter: &mut std::iter::Peekable<std::slice::Iter<'_, Token>>) -> Vec<Stmt> {
    let mut stmts = Vec::new();

    while let Some(token) = iter.next() {
        match token {
            Token::Let => { let (_, stmt) = handle_let(iter); stmts.push(stmt) },
            Token::Return => {
                let value = if let Some(t) = iter.peek() {
                    if matches!(t, Token::Newline | Token::RBrace) { None }
                    else { Some(parse_expr(iter)) }
                } else { None };
                skip_if(iter, Token::Newline);
                stmts.push(Stmt::Return(value));
            }
            Token::ASM(content) => { stmts.push(Stmt::Asm(content.to_string())) }
            Token::Identifier(identifier_value) => {
                let ident = identifier_value.clone();
                match iter.peek() {
                    Some(Token::LParen) => {
                        iter.next();
                        let mut args = Vec::new();
                        while let Some(arg_token) = iter.peek() {
                            match arg_token {
                                Token::RParen => { iter.next(); break },
                                Token::Comma  => { iter.next(); continue },
                                _             => {},
                            }
                            args.push(parse_expr(iter));
                        }
                        skip_if(iter, Token::Newline);
                        stmts.push(Stmt::Call { name: ident, args });
                    }
                    Some(Token::LBracket) => {
                        iter.next();
                        let index = parse_expr(iter);
                        expect(iter, Token::RBracket, "']'");
                        expect(iter, Token::Assign, "'='");
                        let value = parse_expr(iter);
                        skip_if(iter, Token::Newline);
                        stmts.push(Stmt::IndexAssign { name: ident, index, value });
                    }
                    Some(Token::Assign) => {
                        iter.next();
                        let value = parse_expr(iter);
                        skip_if(iter, Token::Newline);
                        stmts.push(Stmt::Assign { name: ident, value });
                    }
                    _ => {
                        stmts.push(handle_raw_statement(iter, token));
                    }
                }
            }
            Token::If => {
                skip_if(iter, Token::LParen);
                let condition = parse_expr(iter);
                skip_if(iter, Token::RParen);
                skip_if(iter, Token::Newline);
                let then_body = parse_stmts(iter);
                skip_if(iter, Token::Newline);
                let else_body = if skip_if(iter, Token::Else) {
                    skip_if(iter, Token::Newline);
                    Some(parse_stmts(iter))
                } else {
                    None
                };
                stmts.push(Stmt::If { condition, then_body, else_body });
            }
            Token::While => {
                skip_if(iter, Token::LParen);
                let condition = parse_expr(iter);
                skip_if(iter, Token::RParen);
                skip_if(iter, Token::Newline);
                let body = parse_stmts(iter);
                stmts.push(Stmt::While { condition, body });
            }
            Token::Break => {
                skip_if(iter, Token::Newline);
                stmts.push(Stmt::Break);
            }
            Token::Directive(directive_kind) if directive_kind == "@target" => {
                skip_if(iter, Token::Assign);
                let target_name = match iter.next() {
                    Some(Token::StringLiteral(value, _)) => value.to_string(),
                    Some(Token::Identifier(value)) => value.clone(),
                    _ => String::new(),
                };
                if let Some(block_content) = parse_braces_block(iter) {
                    let sub_tokens = tokenize(&block_content);
                    let mut sub_iter = sub_tokens.iter().peekable();
                    let sub_stmts = parse_stmts_body(&mut sub_iter);
                    stmts.push(Stmt::TargetBlock {
                        target: target_name,
                        stmts: sub_stmts,
                    });
                }
            }
            Token::Newline => {}
            _ => {
                stmts.push(handle_raw_statement(iter, token));
            }
        }
    }

    stmts
}

fn parse_stmts(iter: &mut std::iter::Peekable<std::slice::Iter<'_, Token>>) -> Vec<Stmt> {
    let mut stmts = Vec::new();

    while skip_if(iter, Token::Newline) {}
    expect(iter, Token::LBrace, "'{'");

    let mut depth: usize = 0;
    while let Some(token) = iter.next() {
        match token {
            Token::LBrace => { depth += 1 },
            Token::RBrace => { if depth == 0 { break }; depth -= 1 },
            _             => {},
        };
        match token {
            Token::Let => { let (_, stmt) = handle_let(iter); stmts.push(stmt) },
            Token::Return => {
                let value = if let Some(t) = iter.peek() {
                    if matches!(t, Token::Newline | Token::RBrace) { None }
                    else { Some(parse_expr(iter)) }
                } else { None };
                skip_if(iter, Token::Newline);
                stmts.push(Stmt::Return(value));
            }
            Token::ASM(content)                 => { stmts.push(Stmt::Asm(content.to_string())) }
            Token::Identifier(identifier_value) => {
                let ident = identifier_value.clone();
                match iter.peek() {
                    Some(Token::LParen) => {
                        iter.next();
                        let mut args = Vec::new();

                        while let Some(arg_token) = iter.peek() {
                            match arg_token {
                                Token::RParen => { iter.next(); break },
                                Token::Comma  => { iter.next(); continue },
                                _             => {},
                            }
                            args.push(parse_expr(iter));
                        }

                        skip_if(iter, Token::Newline);
                        stmts.push(Stmt::Call { name: ident, args });
                    }
                    Some(Token::LBracket) => {
                        iter.next();
                        let index = parse_expr(iter);
                        expect(iter, Token::RBracket, "']'");
                        expect(iter, Token::Assign, "'='");
                        let value = parse_expr(iter);
                        skip_if(iter, Token::Newline);
                        stmts.push(Stmt::IndexAssign { name: ident, index, value });
                    }
                    Some(Token::Assign) => {
                        iter.next();
                        let value = parse_expr(iter);
                        skip_if(iter, Token::Newline);
                        stmts.push(Stmt::Assign { name: ident, value });
                    }
                    _ => {
                        stmts.push(handle_raw_statement(iter, token));
                    }
                }
            }

            Token::If => {
                skip_if(iter, Token::LParen);
                let condition = parse_expr(iter);
                skip_if(iter, Token::RParen);
                skip_if(iter, Token::Newline);
                let then_body = parse_stmts(iter);
                skip_if(iter, Token::Newline);

                let else_body = if skip_if(iter, Token::Else) {
                    skip_if(iter, Token::Newline);
                    Some(parse_stmts(iter))
                } else {
                    None
                };

                stmts.push(Stmt::If { condition, then_body, else_body } );
            }

            Token::While => {
                skip_if(iter, Token::LParen);
                let condition = parse_expr(iter);
                skip_if(iter, Token::RParen);
                skip_if(iter, Token::Newline);
                let body = parse_stmts(iter);
                stmts.push(Stmt::While { condition, body } );
            }

            Token::Star => {
                let ptr_name = expect_ident(iter, "pointer name after '*'");
                expect(iter, Token::Assign, "'='");
                let value = parse_expr(iter);
                skip_if(iter, Token::Newline);
                stmts.push(Stmt::DerefAssign { name: ptr_name, value });
            },

            Token::Inline => {
                expect(iter, Token::For, "'for' after 'inline'");
                let has_paren = matches!(iter.peek(), Some(Token::LParen));
                if has_paren {
                    iter.next();
                }
                let item = expect_ident(iter, "loop variable name");
                let in_kw = expect_ident(iter, "'in'");
                if in_kw != "in" {
                    panic!("[ERROR.PARSER]: expected 'in', got '{}'", in_kw);
                }
                let collection = expect_ident(iter, "variadic parameter name");
                if has_paren {
                    expect(iter, Token::RParen, "')'");
                }
                let body = parse_stmts(iter);
                stmts.push(Stmt::InlineFor { item, collection, body });
            },

            Token::For => {
                skip_if(iter, Token::LParen);
                let init = match iter.peek() {
                    Some(Token::Let) => {
                        iter.next();
                        let (_, stmt) = handle_let(iter);
                        Some(Box::new(stmt))
                    }
                    Some(Token::Semicolon) => None,
                    _ => {
                        let name = expect_ident(iter, "for init variable");
                        let value = if skip_if(iter, Token::Assign) {
                            parse_expr(iter)
                        } else {
                            Expr::IntegerNumber(0)
                        };
                        Some(Box::new(Stmt::Assign { name, value }))
                    }
                };
                skip_if(iter, Token::Semicolon);
                let condition = match iter.peek() {
                    Some(Token::Semicolon) => None,
                    _ => Some(parse_expr(iter)),
                };
                skip_if(iter, Token::Semicolon);
                let step = match iter.peek() {
                    Some(Token::RParen) => None,
                    _ => {
                        let name = expect_ident(iter, "for step variable");
                        if skip_if(iter, Token::Assign) {
                            let value = parse_expr(iter);
                            Some(Box::new(Stmt::Assign { name, value }))
                        } else {
                            None
                        }
                    }
                };
                skip_if(iter, Token::RParen);
                skip_if(iter, Token::Newline);
                let body = parse_stmts(iter);
                stmts.push(Stmt::For { init, condition, step, body } );
            }

            Token::Break => {
                skip_if(iter, Token::Newline);
                stmts.push(Stmt::Break);
            }

            Token::Directive(directive_kind) if directive_kind == "@target" => {
                skip_if(iter, Token::Assign);
                let target_name = match iter.next() {
                    Some(Token::StringLiteral(value, _)) => value.to_string(),
                    Some(Token::Identifier(value)) => value.clone(),
                    _ => String::new(),
                };
                if let Some(block_content) = parse_braces_block(iter) {
                    let sub_tokens = tokenize(&block_content);
                    let mut sub_iter = sub_tokens.iter().peekable();
                    let sub_stmts = parse_stmts_body(&mut sub_iter);
                    stmts.push(Stmt::TargetBlock {
                        target: target_name,
                        stmts: sub_stmts,
                    });
                }
            }

            Token::Newline => {}
            _              => {
                stmts.push(handle_raw_statement(iter, token));
            }
        }
    }
    
    stmts
}

fn parse_params(iter: &mut std::iter::Peekable<std::slice::Iter<'_, Token>>) -> Vec<(String, String)> {
    let mut params = Vec::new();

    if let Some(Token::LParen) = iter.peek() {
        iter.next();
        let mut cur_name: Option<String> = None;
        let mut cur_type: Option<String> = None;

        while let Some(inner) = iter.next() {
            match inner {
                Token::RParen => {
                    if let Some(n) = cur_name.take() {
                        params.push((n, cur_type.take().unwrap_or_else(|| "any".to_string())));
                    }
                    break;
                }
                Token::Comma => {
                    if let Some(n) = cur_name.take() {
                        params.push((n, cur_type.take().unwrap_or_else(|| "any".to_string())));
                    }
                }
                Token::DotDotDot => {
                    cur_type = Some("...".to_string());
                }
                Token::Identifier(val) => {
                    if cur_name.is_none() {
                        cur_name = Some(val.clone());
                    } else if cur_type.is_none() {
                        cur_type = Some(val.clone());
                    }
                }
                _ => {}
            }
        }
    }

    params
}

pub fn parse(tokens: &[Token]) -> Vec<ASTNode> {
    let mut statements = Vec::new();
    let mut iter = tokens.iter().peekable();

    while let Some(token) = iter.next() {
        match token {
            Token::UseLib => {
                let lib_path = match iter.next() {
                    Some(Token::StringLiteral(value, _)) => value.clone(),
                    other => panic!("[ERROR.PARSER]: expected library path after 'UseLib', got {:?}",other),
                };

                let resolved = if std::path::Path::new(&lib_path).exists() {
                    Some(std::path::PathBuf::from(&lib_path))
                } else {
                    let mut current = std::env::current_exe().ok()
                        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                        .unwrap_or_default();
                    let mut found = None;
                    loop {
                        let candidate = current.join(&lib_path);
                        if candidate.exists() { found = Some(candidate.clone()); break }
                        let fasmg_marker = if cfg!(target_os = "windows") {
                            "kernel/FASM/fasmg/fasmg.exe"
                        } else {
                            "kernel/FASM/fasmg/fasmg"
                        };
                        if candidate.parent().map(|p| p.join(fasmg_marker).exists()).unwrap_or(false) {
                            found = Some(candidate);
                            break;
                        }
                        if !current.pop() { break }
                    }
                    found
                };
                match resolved.and_then(|p| std::fs::read_to_string(p).ok()) {
                    Some(lib_source) => {
                        let stem = std::path::Path::new(&lib_path)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("lib")
                            .to_string();
                        let sub_tokens = tokenize(&lib_source);
                        let sub_nodes = parse(&sub_tokens);
                        for node in sub_nodes {
                            match node {
                                ASTNode::Func { name, params, body, is_inline } => {
                                    statements.push(ASTNode::Func {
                                        name: format!("{}_{}", stem, name),
                                        params,
                                        body,
                                        is_inline,
                                    });
                                }
                                other => statements.push(other),
                            }
                        }
                    }
                    None => {
                        eprintln!("[ERROR] Cannot read library '{lib_path}'");
                    }
                }
            },

            Token::Func | Token::Inline => {
                let is_inline = matches!(token, Token::Inline);
                let func_name = expect_ident(&mut iter, "function name");
                let params = parse_params(&mut iter);
                let body = parse_stmts(&mut iter);

                statements.push(ASTNode::Func {
                    name: func_name,
                    params,
                    body,
                    is_inline,
                });
            },

            Token::RawDirective(directive_kind, directive_value) => match directive_kind.as_str() {
                "@data" => {
                    let trimmed = directive_value.trim();
                    let cleaned = if trimmed.starts_with("asm") {
                        let without_asm = &trimmed[3..].trim();
                        if without_asm.starts_with('{') && without_asm.ends_with('}') {
                            &without_asm[1..without_asm.len() - 1]
                        } else { without_asm }
                    } else { trimmed };

                    statements.push(ASTNode::Data(cleaned.trim().to_string()));
                },
                other   => { eprintln!("[ERROR] unknown raw directive {other}") },
            },
            Token::Directive(directive_kind) => {
                match directive_kind.as_str() {
                    "@library" => {
                        let lib_name = expect_ident(&mut iter, "library name");

                        if let Some(block) = parse_braces_block(&mut iter) {
                            let functions: Vec<String> = block
                                .split_whitespace()
                                .map(|s| s.to_string())
                                .filter(|s| !s.is_empty())
                                .collect();

                            statements.push(ASTNode::Library {
                                name: lib_name,
                                functions,
                            });
                        }
                    },
                    "@include.inc" => if let Some(content) = parse_braces_block(&mut iter) {
                        let inc_val = content.to_string();
                        statements.push(ASTNode::IncludeInc(inc_val));
                    },
                    "@target" => {
                        skip_if(&mut iter, Token::Assign);
                        let target_name = match iter.next() {
                            Some(Token::StringLiteral(value, _)) => {
                                value.to_string()
                            }
                            Some(Token::Identifier(value)) => value.clone(),
                            _ => String::new(),
                        };
                        if let Some(block_content) = parse_braces_block(&mut iter) {
                            let sub_tokens = tokenize(&block_content);
                            let sub_nodes = parse(&sub_tokens);
                            statements.push(ASTNode::TargetBlock{
                                target: target_name,
                                nodes: sub_nodes,
                            });
                        }
                    },
                    _ => {}
                }
            },

            Token::ASM(content) => { statements.push(ASTNode::Asm(content.to_string())) },
            Token::Let => { let (ast_node, _) = handle_let(&mut iter); statements.push(ast_node) },
            Token::End => { break },
            _          => {},
        }
    }

    statements
}