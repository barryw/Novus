//! C interface files and the LVO lock for an `#[amiga_library]`.

use std::fmt::Write;

/// Registers an export argument may use. `a6` holds the library base and
/// `a7` is the stack pointer.
const REGISTERS: [&str; 14] = ["d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7", "a0", "a1", "a2", "a3", "a4", "a5"];
/// Registers a library call may change; the rest are preserved.
const SCRATCH: [&str; 4] = ["d0", "d1", "a0", "a1"];
const C_KEYWORDS: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else", "enum", "extern",
    "float", "for", "goto", "if", "inline", "int", "long", "register", "restrict", "return", "short", "signed",
    "sizeof", "static", "struct", "switch", "typedef", "union", "unsigned", "void", "volatile", "while",
];

/// Parses one register name of `#[export(...)]`.
pub(crate) fn parse_register(name: &str) -> Result<&'static str, String> {
    let lower = name.to_ascii_lowercase();
    if let Some(register) = REGISTERS.iter().find(|register| **register == lower) {
        return Ok(register);
    }
    Err(match lower.as_str() {
        "a6" => "`a6` holds the library base; use d0-d7 or a0-a5".into(),
        "a7" | "sp" => format!("`{name}` is the stack pointer; use d0-d7 or a0-a5"),
        _ => format!("unknown register `{name}`; use d0-d7 or a0-a5"),
    })
}

/// Registers for `count` arguments: `given`, or d0, d1, ... when none are given.
pub(crate) fn assign_registers(given: &[&'static str], count: usize) -> Result<Vec<&'static str>, String> {
    if count > REGISTERS.len() {
        return Err(format!("an export takes at most {} register arguments (d0-d7, a0-a5)", REGISTERS.len()));
    }
    if given.is_empty() {
        if count > 8 {
            return Err(format!("{count} arguments need registers named, as in #[export(d0, d1, a0)]"));
        }
        return Ok(REGISTERS[..count].to_vec());
    }
    if given.len() != count {
        return Err(format!("#[export] names {} registers for {count} arguments", given.len()));
    }
    for (index, register) in given.iter().enumerate() {
        if given[..index].contains(register) {
            return Err(format!("register `{register}` is used twice"));
        }
    }
    Ok(given.to_vec())
}

/// C type for an export integer type, or `VOID` for no result.
pub(crate) fn c_type(rust: &str) -> Option<&'static str> {
    Some(match rust {
        "i8" => "BYTE",
        "u8" => "UBYTE",
        "i16" => "WORD",
        "u16" => "UWORD",
        "i32" => "LONG",
        "u32" => "ULONG",
        "*mut u8" => "APTR",
        "()" => "VOID",
        _ => return None,
    })
}

/// `snake_case` Rust name to the Amiga `CamelCase` C name.
pub(crate) fn camel_case(name: &str) -> String {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| part[..1].to_ascii_uppercase() + &part[1..])
        .collect()
}

fn c_name(name: &str) -> String {
    if C_KEYWORDS.contains(&name) { format!("{name}_") } else { name.to_owned() }
}

/// One C argument.
pub(crate) struct Arg {
    pub name: String,
    pub c_type: &'static str,
    pub register: &'static str,
}

/// One library function, in LVO order.
pub(crate) struct Function {
    pub name: String,
    pub result: &'static str,
    pub args: Vec<Arg>,
    pub private: bool,
}

/// A library's C-visible interface.
pub(crate) struct Interface {
    pub library: String,
    pub version: u16,
    pub revision: u16,
    pub functions: Vec<Function>,
}

pub(crate) fn lvo(index: usize) -> i32 {
    -30 - 6 * index as i32
}

impl Function {
    fn signature(&self) -> String {
        let types: Vec<_> = self.args.iter().map(|arg| arg.c_type).collect();
        let registers: Vec<_> = self.args.iter().map(|arg| arg.register).collect();
        format!("{} {}({})({})", self.result, self.name, types.join(","), registers.join(","))
    }

    fn prototype(&self) -> String {
        let args: Vec<_> = self.args.iter().map(|arg| format!("{} {}", arg.c_type, c_name(&arg.name))).collect();
        format!("{} {}({})", self.result, self.name, if args.is_empty() { "VOID".into() } else { args.join(", ") })
    }

    fn names(&self) -> String {
        self.args.iter().map(|arg| c_name(&arg.name)).collect::<Vec<_>>().join(", ")
    }
}

impl Interface {
    /// File name stem: `mathutils` for `mathutils.library`.
    pub fn stem(&self) -> &str {
        self.library.strip_suffix(".library").unwrap_or(&self.library)
    }

    /// C library base variable, such as `MathutilsBase`.
    pub fn base(&self) -> String {
        camel_case(self.stem()) + "Base"
    }

    fn guard(&self) -> String {
        self.stem().chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect()
    }

    fn public(&self) -> impl Iterator<Item = (usize, &Function)> {
        self.functions.iter().enumerate().filter(|(_, function)| !function.private)
    }

    /// Generated files, as paths relative to the build's dev directory.
    pub fn files(&self) -> Vec<(String, String)> {
        let stem = self.stem();
        vec![
            (format!("FD/{stem}_lib.fd"), self.fd()),
            (format!("SFD/{stem}_lib.sfd"), self.sfd()),
            (format!("Include_H/clib/{stem}_protos.h"), self.clib()),
            (format!("Include_H/proto/{stem}.h"), self.proto()),
            (format!("Include_H/inline/{stem}.h"), self.inline_gcc()),
            (format!("Include_H/inline/{stem}_protos.h"), self.inline_vbcc()),
            (format!("Rust/{stem}.rs"), self.rust()),
            (format!("{stem}.lvo"), self.lock()),
        ]
    }

    pub fn fd(&self) -> String {
        let mut out = format!("* \"{}\" generated by Novus\n##base _{}\n##bias 30\n##public\n", self.library, self.base());
        let mut private = false;
        for function in &self.functions {
            if function.private != private {
                private = function.private;
                out += if private { "##private\n" } else { "##public\n" };
            }
            let names: Vec<_> = function.args.iter().map(|arg| c_name(&arg.name)).collect();
            let registers: Vec<_> = function.args.iter().map(|arg| arg.register).collect();
            let _ = writeln!(out, "{}({})({})", function.name, names.join(","), registers.join("/"));
        }
        out + "##end\n"
    }

    pub fn sfd(&self) -> String {
        let mut out = format!(
            "==id $Id: {stem}_lib.sfd {}.{} $\n* \"{}\" generated by Novus\n==base _{}\n==basetype struct Library *\n\
             ==libname {}\n==bias 30\n==public\n==include <exec/types.h>\n",
            self.version, self.revision, self.library, self.base(), self.library, stem = self.stem()
        );
        let mut private = false;
        for function in &self.functions {
            if function.private != private {
                private = function.private;
                out += if private { "==private\n" } else { "==public\n" };
            }
            let registers: Vec<_> = function.args.iter().map(|arg| arg.register).collect();
            let _ = writeln!(out, "{}({})", function.prototype(), registers.join(","));
        }
        out + "==end\n"
    }

    pub fn clib(&self) -> String {
        let guard = format!("CLIB_{}_PROTOS_H", self.guard());
        let mut out = format!(
            "#ifndef {guard}\n#define {guard}\n\n/* C prototypes for {}, generated by Novus. */\n\n\
             #ifndef EXEC_TYPES_H\n#include <exec/types.h>\n#endif\n\n#ifdef __cplusplus\nextern \"C\" {{\n#endif\n\n",
            self.library
        );
        for (_, function) in self.public() {
            let _ = writeln!(out, "{};", function.prototype());
        }
        out + &format!("\n#ifdef __cplusplus\n}}\n#endif\n\n#endif /* {guard} */\n")
    }

    pub fn proto(&self) -> String {
        let guard = format!("PROTO_{}_H", self.guard());
        let stem = self.stem();
        format!(
            "#ifndef {guard}\n#define {guard}\n\n/* {} for C: base variable {}. Generated by Novus. */\n\n\
             #ifndef EXEC_LIBRARIES_H\n#include <exec/libraries.h>\n#endif\n\n#ifndef __NOLIBBASE__\n\
             extern struct Library *{};\n#endif\n\n#include <clib/{stem}_protos.h>\n\n#ifndef _NO_INLINE\n\
             #if defined(__VBCC__)\n#include <inline/{stem}_protos.h>\n#elif defined(__GNUC__)\n\
             #include <inline/{stem}.h>\n#endif\n#endif\n\n#endif /* {guard} */\n",
            self.library, self.base(), self.base()
        )
    }

    /// GCC and Clang inline calls: arguments in their registers, base in A6.
    pub fn inline_gcc(&self) -> String {
        let guard = format!("_INLINE_{}_H", self.guard());
        let base_name = format!("{}_BASE_NAME", self.guard());
        let mut out = format!(
            "#ifndef {guard}\n#define {guard}\n\n/* GCC and Clang calls for {}, generated by Novus. */\n\n\
             #ifndef EXEC_TYPES_H\n#include <exec/types.h>\n#endif\n\n#ifndef {base_name}\n#define {base_name} {}\n#endif\n",
            self.library, self.base()
        );
        for (index, function) in self.public() {
            let params: Vec<_> = function.args.iter().enumerate().map(|(n, arg)| format!("{} __p{n}", arg.c_type)).collect();
            let _ = write!(out, "\nstatic __inline__ {} __{}(void *__base{}{})\n{{\n", function.result, function.name,
                           if params.is_empty() { "" } else { ", " }, params.join(", "));
            let mut outputs = Vec::new();
            let mut inputs = vec!["[__base] \"r\" (__base)".to_owned()];
            for (n, arg) in function.args.iter().enumerate() {
                let _ = writeln!(out, "    register ULONG __{0} __asm(\"{0}\") = (ULONG)__p{n};", arg.register);
                if SCRATCH.contains(&arg.register) {
                    outputs.push(format!("\"+r\" (__{})", arg.register));
                } else {
                    inputs.push(format!("\"r\" (__{})", arg.register));
                }
            }
            let has_d0 = function.args.iter().any(|arg| arg.register == "d0");
            let returns = function.result != "VOID";
            if returns && !has_d0 {
                out += "    register ULONG __d0 __asm(\"d0\");\n";
                outputs.insert(0, "\"=r\" (__d0)".into());
            }
            let clobbers: Vec<_> = SCRATCH.iter()
                .filter(|register| !function.args.iter().any(|arg| arg.register == **register))
                .filter(|register| !(returns && **register == "d0"))
                .map(|register| format!("\"{register}\""))
                .chain(["\"cc\"".into(), "\"memory\"".into()])
                .collect();
            let _ = writeln!(out,
                "    __asm volatile (\"move.l %%a6,-(%%sp)\\n\\tmove.l %[__base],%%a6\\n\\tjsr ({},%%a6)\\n\\tmove.l (%%sp)+,%%a6\"\n        : {}\n        : {}\n        : {});",
                lvo(index), outputs.join(", "), inputs.join(", "), clobbers.join(", "));
            if returns {
                let _ = writeln!(out, "    return ({})__d0;", function.result);
            }
            let names = function.names();
            let args: Vec<_> = function.args.iter().map(|arg| format!("({})", c_name(&arg.name))).collect();
            let _ = writeln!(out, "}}\n#define {}({names}) __{}((void *)({base_name}){}{})", function.name, function.name,
                             if args.is_empty() { "" } else { ", " }, args.join(", "));
        }
        out + &format!("\n#endif /* {guard} */\n")
    }

    /// vbcc inline calls in `__reg` form.
    pub fn inline_vbcc(&self) -> String {
        let guard = format!("_VBCCINLINE_{}_H", self.guard());
        let mut out = format!(
            "#ifndef {guard}\n#define {guard}\n\n/* vbcc calls for {}, generated by Novus. */\n\n\
             #ifndef EXEC_TYPES_H\n#include <exec/types.h>\n#endif\n\n",
            self.library
        );
        for (index, function) in self.public() {
            let params: String = function.args.iter()
                .map(|arg| format!(", __reg(\"{}\") {} {}", arg.register, arg.c_type, c_name(&arg.name)))
                .collect();
            let names = function.names();
            let args: String = function.args.iter().map(|arg| format!(", ({})", c_name(&arg.name))).collect();
            let _ = writeln!(out, "{} __{}(__reg(\"a6\") void *{params})=\"\\tjsr\\t{}(a6)\";", function.result, function.name, lvo(index));
            let _ = writeln!(out, "#define {}({names}) __{}({}{args})", function.name, function.name, self.base());
        }
        out + &format!("\n#endif /* {guard} */\n")
    }

    /// Raw Rust calls for clients; callers add safe wrappers for pointer contracts.
    pub fn rust(&self) -> String {
        let mut out = format!("// @generated by Novus from {}. Do not edit.\n\n", self.library);
        for (index, function) in self.public() {
            let rust_type = |c_type: &str| match c_type {
                "BYTE" => "i8", "UBYTE" => "u8", "WORD" => "i16", "UWORD" => "u16",
                "LONG" => "i32", "ULONG" => "u32", "APTR" => "*mut u8", "VOID" => "()",
                _ => unreachable!("export types are checked before interface generation"),
            };
            let args: Vec<_> = function.args.iter().enumerate()
                .map(|(n, arg)| format!("__p{n}: {}", rust_type(arg.c_type))).collect();
            let result = rust_type(function.result);
            let _ = writeln!(out, "/// {} LVO {}. Caller must uphold pointer and library contracts.\n#[allow(non_snake_case)]\n#[inline(always)]\npub unsafe fn {}(__base: *mut core::ffi::c_void{}{}) -> {result} {{",
                self.library, lvo(index), function.name,
                if args.is_empty() { "" } else { ", " }, args.join(", "));
            if result != "()" { out += "    let __d0: u32;\n"; }
            out += "    unsafe {\n        core::arch::asm!(\n            \"move.l %a6, -(%sp)\",\n";
            let saved: Vec<_> = ["a4", "a5"].into_iter()
                .filter(|reg| function.args.iter().any(|arg| arg.register == *reg)).collect();
            for reg in &saved {
                let _ = writeln!(out, "            \"move.l %{reg}, -(%sp)\",");
            }
            for reg in &saved {
                let _ = writeln!(out, "            \"move.l {{arg_{reg}}}, -(%sp)\",");
            }
            out += "            \"move.l {base}, %a6\",\n";
            for reg in saved.iter().rev() {
                let _ = writeln!(out, "            \"move.l (%sp)+, %{reg}\",");
            }
            let _ = writeln!(out, "            \"jsr ({}, %a6)\",", lvo(index));
            for reg in saved.iter().rev() {
                let _ = writeln!(out, "            \"move.l (%sp)+, %{reg}\",");
            }
            out += "            \"move.l (%sp)+, %a6\",\n            base = in(reg) __base as u32,\n";
            for (n, arg) in function.args.iter().enumerate() {
                if ["a4", "a5"].contains(&arg.register) {
                    let _ = writeln!(out, "            arg_{} = in(reg) __p{n} as u32,", arg.register);
                } else {
                    let output = if arg.register == "d0" && result != "()" { "__d0" } else { "_" };
                    let _ = writeln!(out, "            inlateout(\"{}\") __p{n} as u32 => {output},", arg.register);
                }
            }
            for reg in ["d0", "d1", "a0", "a1"] {
                if function.args.iter().any(|arg| arg.register == reg) { continue; }
                let output = if reg == "d0" && result != "()" { "__d0" } else { "_" };
                let _ = writeln!(out, "            lateout(\"{reg}\") {output},");
            }
            out += "        );\n    }\n";
            if result != "()" { let _ = writeln!(out, "    __d0 as {result}"); }
            out += "}\n\n";
        }
        out
    }

    /// The LVO lock: one line per function, `LVO RESULT Name(TYPES)(REGISTERS)`.
    pub fn lock(&self) -> String {
        let mut out = format!(
            "# LVO lock for {}. Published functions keep their slot; add new ones at the end.\n\
             # Publish by copying this file from the build's dev directory into the project.\n",
            self.library
        );
        for (index, function) in self.functions.iter().enumerate() {
            let _ = writeln!(out, "{} {}", lvo(index), function.signature());
        }
        out
    }

    /// Checks the functions against a published lock. On error, returns the
    /// index of the function to blame, if any, and a one-line message.
    pub fn check_lock(&self, file: &str, lock: &str) -> Result<(), (Option<usize>, String)> {
        let mut published = Vec::new();
        for (line_number, line) in lock.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parsed = line.split_once(' ').and_then(|(offset, signature)| {
                let name = signature.split('(').next()?.split_whitespace().nth(1)?;
                (offset.parse::<i32>().ok()? == lvo(published.len())).then(|| (name.to_owned(), signature.trim().to_owned()))
            });
            let Some(entry) = parsed else {
                return Err((None, format!(
                    "{file} line {} is not `LVO RESULT Name(TYPES)(REGISTERS)` in LVO order; restore it from version control",
                    line_number + 1)));
            };
            published.push(entry);
        }
        let current: Vec<_> = self.functions.iter().map(|function| (function.name.clone(), function.signature())).collect();
        for (index, (name, signature)) in published.iter().enumerate() {
            let offset = lvo(index);
            match current.get(index) {
                Some((_, now)) if now == signature => {}
                Some((now_name, now)) if now_name == name => return Err((Some(index), format!(
                    "`{name}` at LVO {offset} changed from `{signature}` to `{now}`: a published function keeps its arguments, registers, and result; add the new form as a new function at the end"))),
                slot => match current.iter().position(|(now_name, _)| now_name == name) {
                    Some(moved) => match slot {
                        Some((inserted, _)) if !published.iter().any(|(old, _)| old == inserted) => return Err((Some(index), format!(
                            "`{inserted}` was inserted at LVO {offset}, before published `{name}`: published functions keep their slot; add new functions at the end"))),
                        _ => return Err((Some(moved), format!(
                            "`{name}` moved from LVO {offset} to {}: published functions keep their slot; add new functions at the end", lvo(moved)))),
                    },
                    None => return Err((None, format!(
                        "published `{name}` at LVO {offset} was removed: published functions keep their slot; to retire one, keep it as a stub marked #[export(private)]"))),
                },
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arg(name: &str, c_type: &'static str, register: &'static str) -> Arg {
        Arg { name: name.into(), c_type, register }
    }

    fn math() -> Interface {
        Interface {
            library: "math-utils.library".into(),
            version: 2,
            revision: 1,
            functions: vec![
                Function { name: "Add".into(), result: "LONG", args: vec![arg("a", "LONG", "d0"), arg("b", "LONG", "d1")], private: false },
                Function { name: "Reserved".into(), result: "VOID", args: vec![], private: true },
                Function { name: "Mix".into(), result: "UWORD", args: vec![arg("int", "ULONG", "a0"), arg("b", "UBYTE", "d2")], private: false },
            ],
        }
    }

    #[test]
    fn registers_parse_and_reject() {
        assert_eq!(parse_register("D3"), Ok("d3"));
        assert_eq!(parse_register("a5"), Ok("a5"));
        assert!(parse_register("a6").unwrap_err().contains("library base"));
        assert!(parse_register("sp").unwrap_err().contains("stack pointer"));
        assert!(parse_register("a7").unwrap_err().contains("stack pointer"));
        assert!(parse_register("x0").unwrap_err().contains("unknown register"));
    }

    #[test]
    fn registers_default_check_count_and_clash() {
        assert_eq!(assign_registers(&[], 2), Ok(vec!["d0", "d1"]));
        assert_eq!(assign_registers(&["a0", "d0"], 2), Ok(vec!["a0", "d0"]));
        assert!(assign_registers(&[], 9).unwrap_err().contains("need registers named"));
        assert!(assign_registers(&["d0"], 2).unwrap_err().contains("names 1 registers for 2"));
        assert!(assign_registers(&["d0", "d0"], 2).unwrap_err().contains("used twice"));
        assert!(assign_registers(&[], 15).unwrap_err().contains("at most 14"));
    }

    #[test]
    fn names_and_types() {
        assert_eq!(camel_case("get_value"), "GetValue");
        assert_eq!(camel_case("value"), "Value");
        assert_eq!(camel_case("x2y"), "X2y");
        assert_eq!(c_type("u16"), Some("UWORD"));
        assert_eq!(c_type("()"), Some("VOID"));
        assert_eq!(c_type("u64"), None);
        assert_eq!(math().base(), "MathUtilsBase");
    }

    #[test]
    fn fd_lists_bias_privacy_and_registers() {
        assert_eq!(math().fd(), "* \"math-utils.library\" generated by Novus\n##base _MathUtilsBase\n##bias 30\n##public\n\
            Add(a,b)(d0/d1)\n##private\nReserved()()\n##public\nMix(int_,b)(a0/d2)\n##end\n");
    }

    #[test]
    fn sfd_has_types_and_registers() {
        let sfd = math().sfd();
        assert!(sfd.starts_with("==id $Id: math-utils_lib.sfd 2.1 $\n"));
        assert!(sfd.contains("==base _MathUtilsBase\n==basetype struct Library *\n==libname math-utils.library\n==bias 30\n"));
        assert!(sfd.contains("LONG Add(LONG a, LONG b)(d0,d1)\n==private\nVOID Reserved(VOID)()\n==public\nUWORD Mix(ULONG int_, UBYTE b)(a0,d2)\n==end\n"));
    }

    #[test]
    fn headers_skip_private_functions() {
        let library = math();
        let clib = library.clib();
        assert!(clib.contains("#ifndef CLIB_MATH_UTILS_PROTOS_H"));
        assert!(clib.contains("LONG Add(LONG a, LONG b);\nUWORD Mix(ULONG int_, UBYTE b);\n"));
        assert!(!clib.contains("Reserved"));
        let proto = library.proto();
        assert!(proto.contains("extern struct Library *MathUtilsBase;"));
        assert!(proto.contains("#include <clib/math-utils_protos.h>"));
        assert!(proto.contains("#include <inline/math-utils_protos.h>"));
        assert!(proto.contains("#include <inline/math-utils.h>"));
        let vbcc = library.inline_vbcc();
        assert!(vbcc.contains("LONG __Add(__reg(\"a6\") void *, __reg(\"d0\") LONG a, __reg(\"d1\") LONG b)=\"\\tjsr\\t-30(a6)\";\n#define Add(a, b) __Add(MathUtilsBase, (a), (b))\n"));
        assert!(vbcc.contains("jsr\\t-42(a6)"));
        assert!(!vbcc.contains("Reserved"));
    }

    #[test]
    fn gcc_inline_uses_registers_and_lvo() {
        let gcc = math().inline_gcc();
        assert!(gcc.contains("#define MATH_UTILS_BASE_NAME MathUtilsBase"));
        // Add: both arguments in scratch registers, result in d0.
        assert!(gcc.contains("register ULONG __d0 __asm(\"d0\") = (ULONG)__p0;"));
        assert!(gcc.contains("jsr (-30,%%a6)"));
        assert!(gcc.contains(": \"+r\" (__d0), \"+r\" (__d1)\n        : [__base] \"r\" (__base)\n        : \"a0\", \"a1\", \"cc\", \"memory\");"));
        // Mix at -42: a0 changes, d2 is preserved, d0 is the result.
        assert!(gcc.contains("jsr (-42,%%a6)"));
        assert!(gcc.contains(": \"=r\" (__d0), \"+r\" (__a0)\n        : [__base] \"r\" (__base), \"r\" (__d2)\n        : \"d1\", \"a1\", \"cc\", \"memory\");"));
        assert!(gcc.contains("return (UWORD)__d0;"));
        assert!(gcc.contains("#define Mix(int_, b) __Mix((void *)(MATH_UTILS_BASE_NAME), (int_), (b))"));
        assert!(!gcc.contains("Reserved"));
    }

    #[test]
    fn rust_client_uses_declared_registers_and_skips_private_slots() {
        let library = math();
        let source = library.rust();
        syn::parse_file(&source).expect("generated Rust client parses");
        assert!(source.contains("pub unsafe fn Add(__base: *mut core::ffi::c_void, __p0: i32, __p1: i32) -> i32"));
        assert!(source.contains("inlateout(\"d0\") __p0 as u32 => __d0"));
        assert!(source.contains("jsr (-42, %a6)"));
        assert!(source.contains("inlateout(\"a0\") __p0 as u32 => _"));
        assert!(!source.contains("fn Reserved"));
        assert!(library.files().iter().any(|(path, _)| path == "Rust/math-utils.rs"));
    }

    #[test]
    fn rust_client_captures_a4_a5_inputs_before_assigning_them() {
        let mut library = math();
        library.functions.push(Function {
            name: "Pair".into(), result: "ULONG",
            args: vec![arg("first", "ULONG", "a4"), arg("second", "ULONG", "a5")],
            private: false,
        });
        let source = library.rust();
        syn::parse_file(&source).expect("generated Rust client parses");
        let pair = source.split("pub unsafe fn Pair").nth(1).unwrap();
        let pushed = pair.find("move.l {arg_a5}, -(%sp)").unwrap();
        let loaded = pair.find("move.l (%sp)+, %a5").unwrap();
        assert!(pushed < loaded);
        assert!(pair.find("move.l {base}, %a6").unwrap() < loaded);
    }

    #[test]
    fn lock_round_trips_and_allows_appending() {
        let library = math();
        let lock = library.lock();
        assert!(lock.contains("-30 LONG Add(LONG,LONG)(d0,d1)\n-36 VOID Reserved()()\n-42 UWORD Mix(ULONG,UBYTE)(a0,d2)\n"));
        assert_eq!(library.check_lock("m.lvo", &lock), Ok(()));
        let mut grown = math();
        grown.functions.push(Function { name: "Late".into(), result: "VOID", args: vec![], private: false });
        assert_eq!(grown.check_lock("m.lvo", &lock), Ok(()));
        // Retiring a function as private keeps its slot and signature.
        let mut retired = math();
        retired.functions[0].private = true;
        assert_eq!(retired.check_lock("m.lvo", &lock), Ok(()));
    }

    #[test]
    fn lock_rejects_each_change() {
        let lock = math().lock();
        let mut changed = math();
        changed.functions[0].args[1].register = "d2";
        let (blame, message) = changed.check_lock("m.lvo", &lock).unwrap_err();
        assert_eq!(blame, Some(0));
        assert!(message.contains("`Add` at LVO -30 changed from `LONG Add(LONG,LONG)(d0,d1)` to `LONG Add(LONG,LONG)(d0,d2)`"));

        let mut retyped = math();
        retyped.functions[2].result = "ULONG";
        assert!(retyped.check_lock("m.lvo", &lock).unwrap_err().1.contains("`Mix` at LVO -42 changed"));

        let mut moved = math();
        moved.functions.swap(0, 2);
        let (blame, message) = moved.check_lock("m.lvo", &lock).unwrap_err();
        assert_eq!(blame, Some(2));
        assert!(message.contains("`Add` moved from LVO -30 to -42: published functions keep their slot"));

        let mut removed = math();
        removed.functions.remove(2);
        let (blame, message) = removed.check_lock("m.lvo", &lock).unwrap_err();
        assert_eq!(blame, None);
        assert!(message.contains("published `Mix` at LVO -42 was removed"));

        let mut inserted = math();
        inserted.functions.insert(1, Function { name: "New".into(), result: "VOID", args: vec![], private: false });
        let (blame, message) = inserted.check_lock("m.lvo", &lock).unwrap_err();
        assert_eq!(blame, Some(1));
        assert!(message.contains("`New` was inserted at LVO -36, before published `Reserved`"));

        let message = math().check_lock("m.lvo", "-30 LONG Add(LONG,LONG)(d0,d1)\n-40 VOID X()()\n").unwrap_err().1;
        assert!(message.contains("m.lvo line 2 is not"));
    }
}
