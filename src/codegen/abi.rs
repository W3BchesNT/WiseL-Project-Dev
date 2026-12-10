use super::ctx::TargetPlatform;

pub fn abi_arg_reg(platform: TargetPlatform, slot: usize) -> Option<&'static str> {
    let regs: &'static [&'static str] = match platform {
        TargetPlatform::Linux => &["rdi", "rsi", "rdx", "rcx", "r8", "r9"],
        TargetPlatform::Windows => &["rcx", "rdx", "r8", "r9"],
    };
    regs.get(slot).copied()
}

struct RegNames {
    r64: &'static str,
    r32: &'static str,
    r16: &'static str,
    r8:  &'static str,
}

const REGS: &[RegNames] = &[
    RegNames { r64: "rax", r32: "eax",  r16: "ax",   r8: "al"   },
    RegNames { r64: "rbx", r32: "ebx",  r16: "bx",   r8: "bl"   },
    RegNames { r64: "rcx", r32: "ecx",  r16: "cx",   r8: "cl"   },
    RegNames { r64: "rdx", r32: "edx",  r16: "dx",   r8: "dl"   },
    RegNames { r64: "rsi", r32: "esi",  r16: "si",   r8: "sil"  },
    RegNames { r64: "rdi", r32: "edi",  r16: "di",   r8: "dil"  },
    RegNames { r64: "rbp", r32: "ebp",  r16: "bp",   r8: "bpl"  },
    RegNames { r64: "rsp", r32: "esp",  r16: "sp",   r8: "spl"  },
    RegNames { r64: "r8",  r32: "r8d",  r16: "r8w",  r8: "r8b"  },
    RegNames { r64: "r9",  r32: "r9d",  r16: "r9w",  r8: "r9b"  },
    RegNames { r64: "r10", r32: "r10d", r16: "r10w", r8: "r10b" },
    RegNames { r64: "r11", r32: "r11d", r16: "r11w", r8: "r11b" },
    RegNames { r64: "r12", r32: "r12d", r16: "r12w", r8: "r12b" },
    RegNames { r64: "r13", r32: "r13d", r16: "r13w", r8: "r13b" },
    RegNames { r64: "r14", r32: "r14d", r16: "r14w", r8: "r14b" },
    RegNames { r64: "r15", r32: "r15d", r16: "r15w", r8: "r15b" },
];

pub fn reg64(reg: &str) -> &str {
    REGS.iter().find(|r| r.r32 == reg || r.r16 == reg || r.r8 == reg).map(|r| r.r64).unwrap_or(reg)
}

pub fn reg32(reg: &str) -> &str {
    REGS.iter().find(|r| r.r64 == reg || r.r16 == reg || r.r8 == reg).map(|r| r.r32).unwrap_or(reg)
}

pub fn reg16(reg: &str) -> &str {
    REGS.iter().find(|r| r.r64 == reg || r.r32 == reg || r.r8 == reg).map(|r| r.r16).unwrap_or(reg)
}

pub fn reg8(reg: &str) -> &str {
    REGS.iter().find(|r| r.r64 == reg || r.r32 == reg || r.r16 == reg).map(|r| r.r8).unwrap_or(reg)
}

pub struct TypeLayout {
    pub bytes: usize,
    pub signed: bool,
    pub mem_prefix: &'static str,
}

pub fn type_layout(ty: &str) -> TypeLayout {
    if ty.starts_with('[') && ty.ends_with(']') {
        let inner = &ty[1..ty.len() - 1];
        if let Some((elem_ty, len_str)) = inner.split_once(';') {
            let elem_bytes = type_layout(elem_ty.trim()).bytes;
            let count = len_str.trim().parse::<usize>().unwrap_or(1);
            return TypeLayout {
                bytes: elem_bytes * count,
                signed: false,
                mem_prefix: "byte",
            };
        }
    }
    match ty {
        "i8" => TypeLayout { bytes: 1, signed: true, mem_prefix: "byte" },

        "u8" | "bool" => TypeLayout { bytes: 1, signed: false, mem_prefix: "byte" },
        "i16" => TypeLayout { bytes: 2, signed: true, mem_prefix: "word" },
        "u16" => TypeLayout { bytes: 2, signed: false, mem_prefix: "word" },
        "i32" | "f32" => TypeLayout { bytes: 4, signed: true, mem_prefix: "dword" },
        "u32" => TypeLayout { bytes: 4, signed: false, mem_prefix: "dword" },
        "i64" | "isize" => TypeLayout { bytes: 8, signed: true, mem_prefix: "qword" },
        "u64" | "usize" => TypeLayout { bytes: 8, signed: false, mem_prefix: "qword" },
        "str" | "string" => TypeLayout { bytes: 16, signed: false, mem_prefix: "qword" },
        _ => TypeLayout { bytes: 8, signed: true, mem_prefix: "qword" },
    }
}

pub fn reg_for_type<'a>(reg: &'a str, ty: &str) -> &'a str {
    match type_layout(ty).bytes {
        1 => reg8(reg),
        2 => reg16(reg),
        4 => reg32(reg),
        _ => reg64(reg),
    }
}

pub fn mov_from_rax(target_reg: &str) -> Option<String> {
    if target_reg == "rax" || target_reg == "eax" {
        return None;
    }
    let is_32 = REGS.iter().any(|r| r.r32 == target_reg);
    let src = if is_32 { "eax" } else { "rax" };
    Some(format!("mov {}, {}", target_reg, src))
}
