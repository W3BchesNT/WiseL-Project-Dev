use proc_macro::{Delimiter, TokenStream, TokenTree};

mod myregex;
use myregex::regex_to_rust;

enum RuleKind {
    Token(String),
    Regex(String),
}

struct Rule {
    kind: RuleKind,
    variant: Option<String>,
    callback: Option<String>,
    fields_count: usize,
}

#[proc_macro_derive(MyLogos, attributes(token, regex, mylogos))]
pub fn derive_mylogos(input: TokenStream) -> TokenStream {
    let mut it = input.into_iter().peekable();
    let mut enum_name = String::new();
    let mut has_lifetime = false;
    let mut rules: Vec<Rule> = Vec::new();

    while let Some(tt) = it.next() {
        match tt {
            TokenTree::Punct(p) if p.as_char() == '#' => {
                if let Some(TokenTree::Group(g)) = it.next() {
                    parse_skip_attr(g.stream(), &mut rules);
                }
            }
            TokenTree::Ident(id) if id.to_string() == "enum" => {
                if let Some(TokenTree::Ident(name)) = it.next() {
                    enum_name = name.to_string();
                }
                if let Some(TokenTree::Punct(p)) = it.peek() {
                    if p.as_char() == '<' {
                        has_lifetime = true;
                    }
                }
            }
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => {
                parse_variants(g.stream(), &mut rules);
                break;
            }
            _ => {}
        }
    }

    rules.sort_by_key(|r| match r.kind {
        RuleKind::Token(_) => 0,
        RuleKind::Regex(_) => 1,
    });

    let lt = if has_lifetime { "<'a>" } else { "" };
    let mut match_arms = String::new();
    let mut checks = String::new();

    for (idx, rule) in rules.iter().enumerate() {
        let len_calc = match &rule.kind {
            RuleKind::Token(lit) => format!(
                "let len = if rest.starts_with({lit:?}) {{ {} }} else {{ 0 }};",
                lit.len()
            ),
            RuleKind::Regex(pat) => {
                let matcher = regex_to_rust(pat);
                format!("let len = {{ {matcher} end }};")
            }
        };

        checks.push_str(&format!(
            "{{ {len_calc} if len > best_len {{ best_len = len; best_idx = {idx}; }} }}\n"
        ));

        match &rule.variant {
            Some(v) => {
                if let Some(cb) = &rule.callback {
                    if rule.fields_count == 0 {
                        match_arms.push_str(&format!(
                            "{idx} => {{ let f: fn(&mut {enum_name}Lexer{lt}) -> Option<()> = {cb}; match f(self) {{ Some(()) => return Some(Ok({enum_name}::{v})), None => return Some(Err(())) }} }}\n"
                        ));
                    } else if rule.fields_count == 1 {
                        match_arms.push_str(&format!(
                            "{idx} => {{ let f: fn(&mut {enum_name}Lexer{lt}) -> Option<_> = {cb}; match f(self) {{ Some(val) => return Some(Ok({enum_name}::{v}(val))), None => return Some(Err(())) }} }}\n"
                        ));
                    } else {
                        match_arms.push_str(&format!(
                            "{idx} => {{ let f: fn(&mut {enum_name}Lexer{lt}) -> Option<_> = {cb}; match f(self) {{ Some((v1, v2)) => return Some(Ok({enum_name}::{v}(v1, v2))), None => return Some(Err(())) }} }}\n"
                        ));
                    }
                } else {
                    let construct = match rule.kind {
                        RuleKind::Token(_) => format!("{enum_name}::{v}"),
                        RuleKind::Regex(_) => format!("{enum_name}::{v}(self.slice())"),
                    };
                    match_arms.push_str(&format!("{idx} => return Some(Ok({construct})),\n"));
                }
            }
            None => {
                match_arms.push_str(&format!("{idx} => continue,\n"));
            }
        }
    }

    let code = format!(
        r#"
        pub struct {enum_name}Lexer<'a> {{
            src: &'a str,
            token_start: usize,
            pos: usize,
        }}

        impl<'a> {enum_name}Lexer<'a> {{
            pub fn slice(&self) -> &'a str {{
                &self.src[self.token_start..self.pos]
            }}

            pub fn remainder(&self) -> &'a str {{
                &self.src[self.pos..]
            }}

            pub fn bump(&mut self, n: usize) {{
                self.pos += n;
            }}
        }}

        impl{lt} {enum_name}{lt} {{
            pub fn lexer(src: &str) -> {enum_name}Lexer<'_> {{
                {enum_name}Lexer {{ src, token_start: 0, pos: 0 }}
            }}
        }}

        impl<'a> Iterator for {enum_name}Lexer<'a> {{
            type Item = Result<{enum_name}{lt}, ()>;

            fn next(&mut self) -> Option<Self::Item> {{
                while self.pos < self.src.len() {{
                    self.token_start = self.pos;
                    let rest = &self.src[self.pos..];
                    let mut best_len = 0;
                    let mut best_idx = usize::MAX;

                    {checks}

                    if best_len > 0 {{
                        self.pos += best_len;
                        match best_idx {{
                            {match_arms}
                            _ => unreachable!(),
                        }}
                    }}

                    self.pos += rest.chars().next().unwrap().len_utf8();
                    return Some(Err(()));
                }}
                None
            }}
        }}
        "#
    );

    code.parse().unwrap()
}

fn parse_skip_attr(stream: TokenStream, rules: &mut Vec<Rule>) {
    let mut it = stream.into_iter();
    if let Some(TokenTree::Ident(id)) = it.next() {
        if id.to_string() == "mylogos" {
            if let Some(TokenTree::Group(g)) = it.next() {
                let mut inner = g.stream().into_iter();
                if let Some(TokenTree::Ident(kw)) = inner.next() {
                    if kw.to_string() == "skip" {
                        if let Some(TokenTree::Literal(lit)) = inner.next() {
                            let s = lit.to_string();
                            rules.push(Rule {
                                kind: RuleKind::Regex(unescape(&s[1..s.len() - 1])),
                                variant: None,
                                callback: None,
                                fields_count: 0,
                            });
                        }
                    }
                }
            }
        }
    }
}

fn parse_variants(stream: TokenStream, out: &mut Vec<Rule>) {
    let mut it = stream.into_iter().peekable();
    let mut pending_attrs: Vec<(RuleKind, Option<String>)> = Vec::new();

    while let Some(tt) = it.next() {
        match tt {
            TokenTree::Punct(p) if p.as_char() == '#' => {
                if let Some(TokenTree::Group(g)) = it.next() {
                    let mut attr = g.stream().into_iter();
                    if let Some(TokenTree::Ident(kind)) = attr.next() {
                        if let Some(TokenTree::Group(arg)) = attr.next() {
                            let mut arg_it = arg.stream().into_iter();
                            if let Some(TokenTree::Literal(lit)) = arg_it.next() {
                                let s = lit.to_string();
                                let pat = unescape(&s[1..s.len() - 1]);
                                let rk = match kind.to_string().as_str() {
                                    "token" => Some(RuleKind::Token(pat)),
                                    "regex" => Some(RuleKind::Regex(pat)),
                                    _ => None,
                                };
                                let mut cb = None;
                                if let Some(TokenTree::Punct(comma)) = arg_it.next() {
                                    if comma.as_char() == ',' {
                                        let rest: String = arg_it.map(|t| t.to_string()).collect();
                                        if !rest.is_empty() {
                                            cb = Some(rest);
                                        }
                                    }
                                }
                                if let Some(rule_kind) = rk {
                                    pending_attrs.push((rule_kind, cb));
                                }
                            }
                        }
                    }
                }
            }
            TokenTree::Ident(variant) => {
                let mut fields_count = 0;
                if let Some(TokenTree::Group(g)) = it.peek() {
                    if g.delimiter() == Delimiter::Parenthesis {
                        let commas = g
                            .stream()
                            .into_iter()
                            .filter(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ','))
                            .count();
                        fields_count = commas + 1;
                        it.next();
                    }
                }
                for (kind, callback) in pending_attrs.drain(..) {
                    out.push(Rule {
                        kind,
                        variant: Some(variant.to_string()),
                        callback,
                        fields_count,
                    });
                }
            }
            _ => {}
        }
    }
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                match next {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '0' => out.push('\0'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}
