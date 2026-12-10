use crate::lexer::Token;
use crate::lexer::helpers::map_token;
use crate::parser::{ASTNode, Expr, Stmt};
use crate::parser::pratt::parse_expr;

pub fn expect(
    iter: &mut std::iter::Peekable<std::slice::Iter<'_, Token>>,
    kind: Token,
    description: &str,
) -> Token {
    match iter.next() {
        Some(token) if token == &kind => token.clone(),
        other => panic!(
            "[ERROR.PARSER]: expected {}, got {:?}",
            description, other
        ),
    }
}

pub fn expect_ident(
    iter: &mut std::iter::Peekable<std::slice::Iter<'_, Token>>,
    description: &str,
) -> String {
    match iter.next() {
        Some(Token::Identifier(name)) => name.clone(),
        other => panic!(
            "[ERROR.PARSER]: expected {}, got {:?}",
            description, other
        ),
    }
}

pub fn skip_if(
    iter: &mut std::iter::Peekable<std::slice::Iter<'_, Token>>,
    kind: Token,
) -> bool {
    if let Some(t) = iter.peek() {
        if t == &&kind {
            iter.next();
            return true;
        }
    }
    false
}

pub fn parse_value(
    iter: &mut std::iter::Peekable<std::slice::Iter<'_, Token>>,
) -> Expr {
    match iter.next() {
        Some(Token::FloatNumber(value)) => {
            let val = value.parse::<f32>().unwrap_or(0.0);
            Expr::FloatNumber(val)
        }
        Some(Token::WholeNumber(value)) => {
            let val = value.parse::<i32>().unwrap_or(0);
            Expr::IntegerNumber(val)
        }
        Some(Token::Identifier(value)) => {
            let mut expr = if matches!(iter.peek(), Some(Token::LParen)) {
                iter.next();
                let mut args = Vec::new();
                while let Some(t) = iter.peek() {
                    if matches!(t, Token::RParen) { iter.next(); break; }
                    if matches!(t, Token::Comma) { iter.next(); continue; }
                    args.push(parse_expr(iter));
                }
                Expr::Call { name: value.clone(), args }
            } else {
                Expr::Ident(value.clone())
            };

            loop {
                match iter.peek() {
                    Some(Token::Dot) => {
                        iter.next();
                        let field = expect_ident(iter, "field name after '.'");
                        expr = Expr::FieldAccess {
                            target: Box::new(expr),
                            field,
                        };
                    }
                    Some(Token::LBracket) => {
                        iter.next();
                        let first = parse_expr(iter);
                        if matches!(iter.peek(), Some(Token::DotDot)) {
                            iter.next();
                            let second = parse_expr(iter);
                            expect(iter, Token::RBracket, "']'");
                            expr = Expr::Slice {
                                target: Box::new(expr),
                                start: Box::new(first),
                                end: Box::new(second),
                            };
                        } else {
                            expect(iter, Token::RBracket, "']'");
                            expr = Expr::Index {
                                target: Box::new(expr),
                                index: Box::new(first),
                            };
                        }
                    }
                    _ => break,
                }
            }

            expr
        }
        Some(Token::Directive(dir)) if dir == "@type_of" => {
            expect(iter, Token::LParen, "'(' after '@type_of'");
            let inner = parse_expr(iter);
            expect(iter, Token::RParen, "')'");
            Expr::TypeOf(Box::new(inner))
        }
        Some(Token::Ampersand) => {
            let var_name = expect_ident(iter, "variable name after '&'");
            Expr::AddrOf(var_name)
        }
        Some(Token::StringLiteral(value, _)) => Expr::String(value.clone()),

        other => panic!(
            "[ERROR.PARSER]: expected value (number, identifier, or string), got {:?}",
            other
        ),
    }
}

pub fn handle_let(
    iter: &mut std::iter::Peekable<std::slice::Iter<'_, Token>>,
) -> (ASTNode, Stmt) {
    let mutable = skip_if(iter, Token::Mut);
    let name = expect_ident(iter, "variable name");
    skip_if(iter, Token::Colon);

    let ty = if skip_if(iter, Token::LBracket) {
        let elem_ty = expect_ident(iter, "array element type");
        expect(iter, Token::Semicolon, "';'");
        let len = match iter.next() {
            Some(Token::WholeNumber(n)) => n.clone(),
            other => panic!("[ERROR.PARSER]: expected array size, got {:?}", other),
        };
        expect(iter, Token::RBracket, "']'");
        format!("[{}; {}]", elem_ty, len)
    } else {
        expect_ident(iter, "type")
    };

    let value = if skip_if(iter, Token::Assign) {
        parse_expr(iter)
    } else {
        Expr::IntegerNumber(0)
    };
    skip_if(iter, Token::Newline);

    (
        ASTNode::Let { mutable, name: name.clone(), ty: ty.clone(), value: value.clone() },
        Stmt::Let { mutable, name: name.clone(), ty: ty.clone(), value: value.clone() },
    )
}

pub fn handle_raw_statement(
    iter: &mut std::iter::Peekable<std::slice::Iter<'_, Token>>,
    token: &Token,
) -> Stmt {
    let mut raw = map_token(token);
    while let Some(t) = iter.peek() {
        if matches!(t, Token::Newline | Token::RBrace) { break }
        raw.push(' ');
        let next_token = iter.next().unwrap();
        raw.push_str(map_token(next_token).as_str());
    }
    skip_if(iter, Token::Newline);

    Stmt::Raw(raw)
}