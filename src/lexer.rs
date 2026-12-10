use mylogos::MyLogos;

pub mod helpers;

#[derive(MyLogos, Clone, Debug, PartialEq)]
#[mylogos(skip "[ \t\r]+")]
#[mylogos(skip "//[^\n]*")]
pub enum Token {
    // === 1. Literals & Identifiers ===
    #[regex("[a-zA-Z_$][a-zA-Z0-9_$]*", |lex| Some(lex.slice().to_string()))]
    Identifier(String),

    #[token("true", |_| Some(true))]
    #[token("false", |_| Some(false))]
    Bool(bool),

    #[token("\"", parse_string)]
    #[token("'", parse_string)]
    #[token("`", parse_string)]
    StringLiteral(String, char),

    #[regex("[0-9]+\\.[0-9]+", |lex| Some(lex.slice().to_string()))]
    FloatNumber(String),

    #[regex("[0-9][0-9a-fA-F]*[hH]?", |lex| Some(lex.slice().to_string()))]
    WholeNumber(String),

    // === 2. Keywords: Declarations & Modifiers ===
    #[token("let")] Let,
    #[token("mut")] Mut,
    #[token("static")] Static,
    #[token("fn")] Func,
    #[token("inline")] Inline,

    // === 3. Keywords: Control Flow ===
    #[token("if")] If,
    #[token("else")] Else,
    #[token("while")] While,
    #[token("for")] For,
    #[token("break")] Break,
    #[token("return")] Return,
    #[token("switch")] Switch,
    #[token("case")] Case,
    #[token("match")] Match,

    // === 4. Operators ===
    #[token("**=")] ExponentAssign,
    #[token("++")] PlusPlus,
    #[token("--")] MinusMinus,
    #[token("**")] Exponent,
    #[token("->")]
    #[token("=>")]
    Arrow,
    #[token("==")] Eq,
    #[token("!=")] InEq,
    #[token(">=")] GreaterThanOrEq,
    #[token("<=")] LessThanOrEq,
    #[token("+=")] PlusAssign,
    #[token("-=")] MinusAssign,
    #[token("*=")] StarAssign,
    #[token("/=")] DivAssign,
    #[token("%=")] ModAssign,
    #[token("=")] Assign,
    #[token("/")] Div,
    #[token("%")] Mod,
    #[token("...")] DotDotDot,
    #[token("..")] DotDot,
    #[token(".")] Dot,
    #[token("+")] Plus,
    #[token("-")] Minus,
    #[token("*")] Star,
    #[token(">")] GreaterThan,
    #[token("<")] LessThan,
    #[token("&")] Ampersand,
    #[token("!")] Not,


    // === 5. Brackets & Delimiters ===
    #[token("(")] LParen,
    #[token(")")] RParen,
    #[token("{")] LBrace,
    #[token("}")] RBrace,
    #[token("[")] LBracket,
    #[token("]")] RBracket,

    // === 6. Punctuation ===
    #[token(":")] Colon,
    #[token(",")] Comma,
    #[token("\n")] Newline,
    #[token(";")] Semicolon,

    // === 7. System & Directives ===
    #[token("UseLib")] UseLib,
    #[token("Format")] Format,
    #[token("asm", parse_asm)] ASM(String),
    #[token("@data", parse_raw_directive)] RawDirective(String, String),
    #[regex("@[a-zA-Z0-9_.]+", |lex| Some(lex.slice().to_string()))]
    Directive(String),

    #[token("/*", parse_block_comment)]
    BlockComment,

    End,
}

fn parse_block_comment(lex: &mut TokenLexer<'_>) -> Option<()> {
    let rest = lex.remainder();
    let end_idx = rest.find("*/")?;
    lex.bump(end_idx + 2);
    Some(())
}

fn parse_string(lex: &mut TokenLexer<'_>) -> Option<(String, char)> {
    let quote = lex.slice().chars().next()?;
    let rest = lex.remainder();
    let mut out = String::new();
    let mut escaped = false;

    for (i, c) in rest.char_indices() {
        if escaped {
            escaped = false;
            match c {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                '\\' => out.push('\\'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if c == quote {
            lex.bump(i + c.len_utf8());
            return Some((out, quote));
        }
        out.push(c);
    }
    None
}

fn read_brace_block(lex: &mut TokenLexer<'_>) -> String {
    let rest = lex.remainder();
    let trimmed = rest.trim_start_matches(|c| matches!(c, ' ' | '\t' | '\r' | '\n'));
    let ws_len = rest.len() - trimmed.len();

    if !trimmed.starts_with('{') {
        return String::new();
    }

    let mut out = String::new();
    let mut depth = 0;
    let mut chars = trimmed.char_indices().peekable();

    while let Some((i, c)) = chars.next() {
        match c {
            '{' => {
                depth += 1;
                if depth > 1 {
                    out.push('{');
                }
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    lex.bump(ws_len + i + 1);
                    return out;
                }
                out.push('}');
            }
            '/' => {
                if let Some(&(_, '/')) = chars.peek() {
                    chars.next();
                    while let Some(&(_, nc)) = chars.peek() {
                        if nc == '\n' { break; }
                        chars.next();
                    }
                } else if let Some(&(_, '*')) = chars.peek() {
                    chars.next();
                    while let Some((_, nc)) = chars.next() {
                        if nc == '*' {
                            if let Some(&(_, '/')) = chars.peek() {
                                chars.next();
                                break;
                            }
                        }
                    }
                } else {
                    out.push('/');
                }
            }
            '"' | '\'' | '`' => {
                out.push(c);
                let mut esc = false;
                while let Some((_, sc)) = chars.next() {
                    if esc {
                        esc = false;
                        match sc {
                            'n' => out.push('\n'),
                            't' => out.push('\t'),
                            '\\' => out.push('\\'),
                            other => { out.push('\\'); out.push(other); }
                        }
                        continue;
                    }
                    if sc == '\\' { esc = true; continue; }
                    out.push(sc);
                    if sc == c { break; }
                }
            }
            _ => out.push(c),
        }
    }

    unreachable!("Found an invalid brace depth: {depth}");
}

fn parse_asm(lex: &mut TokenLexer<'_>) -> Option<String> {
    Some(read_brace_block(lex))
}

fn parse_raw_directive(lex: &mut TokenLexer<'_>) -> Option<(String, String)> {
    let name = lex.slice().to_string();
    let body = read_brace_block(lex);
    Some((name, body))
}

pub fn tokenize(source: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    for res in Token::lexer(source) {
        match res {
            Ok(Token::BlockComment) => continue,
            Ok(tok) => tokens.push(tok),
            Err(()) => panic!("[ERROR.LEXER]: Invalid character while tokenizing"),
        }
    }
    tokens.push(Token::End);
    tokens
}
