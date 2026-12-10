pub fn regex_to_rust(pat: &str) -> String {
    let chars: Vec<char> = pat.chars().collect();
    let mut i = 0;
    let body = compile_seq(&chars, &mut i, None);
    format!("let mut end = 0;\nlet mut ok = true;\n{body}if !ok {{ end = 0; }}\n")
}

fn compile_seq(chars: &[char], i: &mut usize, stop: Option<char>) -> String {
    let mut branches = vec![String::new()];

    while *i < chars.len() {
        if Some(chars[*i]) == stop {
            *i += 1;
            break;
        }
        if chars[*i] == '|' {
            *i += 1;
            branches.push(String::new());
            continue;
        }

        let item_code = if chars[*i] == '(' {
            *i += 1;
            compile_seq(chars, i, Some(')'))
        } else {
            let cond = parse_atom(chars, i);
            format!(
                "if let Some(c) = rest[end..].chars().next() {{ if {cond} {{ end += c.len_utf8(); }} else {{ ok = false; }} }} else {{ ok = false; }}\n"
            )
        };

        let quant = if *i < chars.len() && matches!(chars[*i], '+' | '*' | '?') {
            let q = chars[*i];
            *i += 1;
            q
        } else {
            '1'
        };

        let wrapped = match quant {
            '1' => format!("if ok {{\n{item_code}}}\n"),
            '?' => format!("if ok {{\nlet saved = end;\n{item_code}if !ok {{ end = saved; ok = true; }}\n}}\n"),
            '*' => format!("if ok {{\nloop {{\nlet saved = end;\n{item_code}if !ok {{ end = saved; ok = true; break; }}\nif end == saved {{ break; }}\n}}\n}}\n"),
            '+' => format!("if ok {{\nlet start_all = end;\nloop {{\nlet saved = end;\n{item_code}if !ok {{ end = saved; ok = true; break; }}\nif end == saved {{ break; }}\n}}\nif end == start_all {{ ok = false; }}\n}}\n"),
            _ => unreachable!(),
        };

        branches.last_mut().unwrap().push_str(&wrapped);
    }

    if branches.len() == 1 {
        branches.pop().unwrap()
    } else {
        let mut res = String::from("if ok {\nlet start_alt = end;\nlet mut matched_alt = false;\n");
        for b in branches {
            res.push_str(&format!(
                "if !matched_alt {{\nend = start_alt;\nok = true;\n{b}if ok {{ matched_alt = true; }}\n}}\n"
            ));
        }
        res.push_str("if !matched_alt { end = start_alt; ok = false; }\n}\n");
        res
    }
}

fn parse_atom(chars: &[char], i: &mut usize) -> String {
    if chars[*i] == '[' {
        *i += 1;
        let negated = *i < chars.len() && chars[*i] == '^';
        if negated {
            *i += 1;
        }

        let mut parts = Vec::new();
        while *i < chars.len() && chars[*i] != ']' {
            let c1 = parse_escaped(chars, i);
            if *i + 1 < chars.len() && chars[*i] == '-' && chars[*i + 1] != ']' {
                *i += 1;
                let c2 = parse_escaped(chars, i);
                parts.push(format!("({c1:?}..={c2:?}).contains(&c)"));
            } else {
                parts.push(format!("c == {c1:?}"));
            }
        }
        if *i < chars.len() {
            *i += 1;
        }

        let joined = if parts.is_empty() {
            "false".to_string()
        } else {
            parts.join(" || ")
        };
        if negated {
            format!("!({joined})")
        } else {
            format!("({joined})")
        }
    } else if chars[*i] == '.' {
        *i += 1;
        "(c != '\\n')".to_string()
    } else {
        let c = parse_escaped(chars, i);
        format!("(c == {c:?})")
    }
}

fn parse_escaped(chars: &[char], i: &mut usize) -> char {
    let c = chars[*i];
    *i += 1;
    if c == '\\' && *i < chars.len() {
        let esc = chars[*i];
        *i += 1;
        match esc {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '0' => '\0',
            other => other,
        }
    } else {
        c
    }
}
