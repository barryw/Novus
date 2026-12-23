use crate::interface::{self, Arg, Function, Interface};
use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Attribute, Expr, FnArg, Ident, Item, ItemMod, Lit, LitByteStr, LitStr, Meta, Pat, ReturnType, Token, Type, Visibility};

/// `name`, `version`, and `revision` of a resident, and its other options.
pub(crate) struct Definition {
    pub name: LitStr,
    pub version: u16,
    pub revision: u16,
    pub options: Vec<Meta>,
}

pub(crate) fn parse_definition(args: TokenStream, suffix: &str) -> syn::Result<Definition> {
    let arguments = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(args)?;
    let mut name = None;
    let mut version = None;
    let mut revision = None;
    let mut options = Vec::new();
    for argument in arguments {
        let Meta::NameValue(pair) = &argument else {
            options.push(argument);
            continue;
        };
        let key = pair.path.get_ident().map(Ident::to_string).unwrap_or_default();
        if !matches!(key.as_str(), "name" | "version" | "revision") {
            options.push(argument);
            continue;
        }
        let Expr::Lit(literal) = &pair.value else {
            return Err(syn::Error::new_spanned(&pair.value, "expected a literal"));
        };
        match (key.as_str(), &literal.lit) {
            ("name", Lit::Str(value)) if name.is_none() => name = Some(value.clone()),
            ("version", Lit::Int(value)) if version.is_none() => version = Some(value.base10_parse::<u16>()?),
            ("revision", Lit::Int(value)) if revision.is_none() => revision = Some(value.base10_parse::<u16>()?),
            ("name", Lit::Str(_)) | ("version", Lit::Int(_)) | ("revision", Lit::Int(_)) => {
                return Err(syn::Error::new_spanned(&pair.path, "duplicate module field"));
            }
            ("name", value) => return Err(syn::Error::new_spanned(value, "name must be a string")),
            ("version", value) => return Err(syn::Error::new_spanned(value, "version must be an integer")),
            (_, value) => return Err(syn::Error::new_spanned(value, "revision must be an integer")),
        }
    }
    let name = name.ok_or_else(|| syn::Error::new(Span::call_site(), "missing module name"))?;
    let version = version.ok_or_else(|| syn::Error::new(Span::call_site(), "missing module version"))?;
    let revision = revision.ok_or_else(|| syn::Error::new(Span::call_site(), "missing module revision"))?;
    if version == 0 {
        return Err(syn::Error::new_spanned(&name, "version must be at least 1"));
    }
    let module_name = name.value();
    if !module_name.ends_with(suffix)
        || !module_name.is_ascii()
        || module_name.bytes().any(|byte| byte == 0 || byte.is_ascii_whitespace() || matches!(byte, b'/' | b'\\' | b':'))
    {
        return Err(syn::Error::new_spanned(
            &name,
            format!("name must be an ASCII {suffix} filename without spaces or paths"),
        ));
    }
    Ok(Definition { name, version, revision, options })
}

/// Checks a public, safe, synchronous, non-generic function signature.
pub(crate) fn check_plain(function: &syn::ItemFn, what: &str) -> syn::Result<()> {
    let signature = &function.sig;
    if !matches!(function.vis, Visibility::Public(_))
        || signature.unsafety.is_some()
        || signature.asyncness.is_some()
        || signature.abi.is_some()
        || !signature.generics.params.is_empty()
        || signature.variadic.is_some()
    {
        return Err(syn::Error::new_spanned(
            signature,
            format!("{what} must be a public, safe, synchronous Rust function without generics"),
        ));
    }
    Ok(())
}

/// Registers, privacy, and optional panic result from `#[export]`.
fn parse_export(attribute: &Attribute) -> syn::Result<(Vec<&'static str>, bool, Option<Expr>)> {
    if matches!(attribute.meta, Meta::Path(_)) {
        return Ok((Vec::new(), false, None));
    }
    let words = attribute.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
    let mut registers = Vec::new();
    let mut private = false;
    let mut panic_value = None;
    for word in words {
        match word {
            Meta::Path(path) if path.is_ident("private") && !private => private = true,
            Meta::NameValue(pair) if pair.path.is_ident("panic_value") && panic_value.is_none() => {
                panic_value = Some(pair.value);
            }
            Meta::Path(path) => {
                registers.push(interface::parse_register(&path.to_token_stream().to_string())
                    .map_err(|message| syn::Error::new_spanned(&path, message))?);
            }
            _ => return Err(syn::Error::new_spanned(word, "unknown or repeated export option")),
        }
    }
    Ok((registers, private, panic_value))
}

/// Rust integer type name of an export argument or result.
fn integer(value: &Type) -> syn::Result<String> {
    let name = match value {
        Type::Path(path) => path.path.get_ident().map(Ident::to_string),
        Type::Tuple(tuple) if tuple.elems.is_empty() => Some("()".into()),
        _ => None,
    };
    match name {
        Some(name) if name != "()" && interface::c_type(&name).is_some() => Ok(name),
        _ => Err(syn::Error::new_spanned(value, "export ABI supports i8, u8, i16, u16, i32, or u32")),
    }
}

/// Register argument that may carry an opaque writable byte buffer pointer.
/// Dereferencing remains explicit unsafe code in the library implementation.
fn argument_type(value: &Type) -> syn::Result<String> {
    if let Type::Ptr(pointer) = value {
        if pointer.mutability.is_some()
            && matches!(&*pointer.elem, Type::Path(path) if path.path.is_ident("u8"))
        {
            return Ok("*mut u8".into());
        }
    }
    integer(value).map_err(|_| syn::Error::new_spanned(value,
        "export ABI supports i8, u8, i16, u16, i32, u32, or *mut u8 arguments"))
}

pub(crate) fn resident_definition(args: TokenStream, suffix: &str, module: &Ident) -> syn::Result<Definition> {
    let mut arguments = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(args)?;
    let has_field = |arguments: &Punctuated<Meta, Token![,]>, field: &str| arguments.iter().any(|option| match option {
        Meta::NameValue(value) => value.path.is_ident(field),
        _ => false,
    });
    if !has_field(&arguments, "name") {
        let stem = std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| module.to_string());
        let name = LitStr::new(&format!("{stem}{suffix}"), module.span());
        arguments.push(syn::parse_quote!(name = #name));
    }
    if !has_field(&arguments, "version") {
        arguments.push(syn::parse_quote!(version = 1));
    }
    if !has_field(&arguments, "revision") {
        arguments.push(syn::parse_quote!(revision = 0));
    }
    parse_definition(arguments.into_token_stream(), suffix)
}

pub(crate) fn expand(args: TokenStream, input: TokenStream) -> syn::Result<TokenStream> {
    let mut module: ItemMod = syn::parse2(input)?;
    let definition = resident_definition(args, ".library", &module.ident)?;
    let mut opener: Option<Type> = None;
    for option in &definition.options {
        match option {
            Meta::NameValue(pair) if pair.path.is_ident("per_opener") && opener.is_none() => {
                opener = Some(syn::parse2(pair.value.to_token_stream())?);
            }
            _ => return Err(syn::Error::new_spanned(option,
                "unknown or repeated library option; expected name, version, revision, or per_opener = Type")),
        }
    }
    let library_name = definition.name.value();
    let module_ident = module.ident.clone();
    if !module_ident.to_string().is_ascii() {
        return Err(syn::Error::new_spanned(&module_ident, "library module name must be ASCII"));
    }
    let (_, items) = module.content.as_mut()
        .ok_or_else(|| syn::Error::new(module_ident.span(), "library module must be inline"))?;
    let base_type = match &opener {
        Some(_) => quote!(::amiga::library::LibraryHandle),
        None => quote!(*mut ::core::ffi::c_void),
    };
    let mut functions = Vec::new();
    let mut spans = Vec::new();
    let mut entries = Vec::new();
    let mut generated = Vec::new();
    for item in items.iter_mut() {
        let Item::Fn(function) = item else { continue };
        let exports: Vec<_> = function.attrs.iter().filter(|attr| attr.path().is_ident("export")).cloned().collect();
        if exports.is_empty() {
            continue;
        }
        if exports.len() != 1 {
            return Err(syn::Error::new_spanned(&function.sig.ident, "duplicate #[export]"));
        }
        function.attrs.retain(|attr| !attr.path().is_ident("export"));
        check_plain(function, "export")?;
        let ident = function.sig.ident.clone();
        if !ident.to_string().is_ascii() {
            return Err(syn::Error::new_spanned(&ident, "exported function names must be ASCII"));
        }
        let (given, private, panic_value) = parse_export(&exports[0])?;
        let mut takes_state = false;
        let mut arguments = Vec::new();
        for (index, input) in function.sig.inputs.iter().enumerate() {
            let FnArg::Typed(argument) = input else {
                return Err(syn::Error::new_spanned(input, "export cannot have a receiver"));
            };
            if index == 0 && matches!(*argument.ty, Type::Reference(_)) {
                if opener.is_none() {
                    return Err(syn::Error::new_spanned(&argument.ty,
                        "export takes opener state, but the library has no `per_opener = Type`"));
                }
                takes_state = true;
                continue;
            }
            let rust = argument_type(&argument.ty)?;
            let name = match &*argument.pat {
                Pat::Ident(pattern) => pattern.ident.to_string().trim_start_matches('_').to_owned(),
                _ => String::new(),
            };
            let name = if name.is_empty() { format!("arg{}", arguments.len()) } else { name };
            arguments.push((name, rust, argument.ty.clone()));
        }
        let registers = interface::assign_registers(&given, arguments.len())
            .map_err(|message| syn::Error::new_spanned(&exports[0], message))?;
        let result = match &function.sig.output {
            ReturnType::Default => "()".to_owned(),
            ReturnType::Type(_, result) if matches!(&**result, Type::Tuple(tuple) if tuple.elems.is_empty()) => "()".into(),
            ReturnType::Type(_, result) => integer(result)?,
        };
        if result == "()" && panic_value.is_some() {
            return Err(syn::Error::new_spanned(&exports[0], "void export cannot set panic_value"));
        }
        let c_name = interface::camel_case(&ident.to_string());
        if functions.iter().any(|existing: &Function| existing.name == c_name) {
            return Err(syn::Error::new_spanned(&ident, format!("two exports have the C name `{c_name}`")));
        }
        functions.push(Function {
            name: c_name,
            result: interface::c_type(&result).expect("checked type"),
            args: arguments.iter().zip(&registers)
                .map(|((name, rust, _), register)| Arg { name: name.clone(), c_type: interface::c_type(rust).expect("checked type"), register })
                .collect(),
            private,
        });
        spans.push(ident.span());
        entries.push(format!("{ident}\0{}\0", registers.join(",")));

        let bridge = format_ident!("__novus_abi_{}", ident);
        let symbol = format_ident!("__NOVUS_EXPORT_{}_{}", module_ident, ident);
        let parameters: Vec<_> = (0..arguments.len()).map(|index| format_ident!("__novus_arg{index}")).collect();
        let casts = parameters.iter().zip(&arguments).map(|(parameter, (_, _, ty))| quote!(#parameter as #ty));
        let call = match (&opener, takes_state) {
            (Some(state), true) => quote! {
                ::amiga::library::with_opener::<#state, _>(__novus_base, |__novus_state| #ident(__novus_state, #(#casts),*))
            },
            _ => quote!(#ident(#(#casts),*)),
        };
        let body = if result == "()" { quote!({ #call; 0 }) } else { quote!(#call as u32) };
        let failure = if let Some(value) = panic_value {
            let ReturnType::Type(_, ty) = &function.sig.output else { unreachable!() };
            quote!({ const VALUE: #ty = #value; VALUE as u32 })
        } else if result == "()" {
            quote!(0)
        } else {
            quote!(u32::MAX)
        };
        generated.push(quote! {
            #[doc(hidden)]
            #[allow(unused_variables)]
            extern "C" fn #bridge(__novus_base: #base_type, #(#parameters: u32),*) -> u32 {
                ::amiga::library::call_export_or(#failure, || #body)
            }
            #[doc(hidden)]
            #[allow(non_upper_case_globals, dead_code)]
            #[used]
            pub static #symbol: extern "C" fn(#base_type, #(#parameters: u32),*) -> u32 = #bridge;
        });
    }
    if functions.is_empty() {
        return Err(syn::Error::new_spanned(&module_ident, "library must have at least one #[export] function"));
    }
    if let Some(state) = &opener {
        let open = quote_spanned!(state.span()=> ::amiga::library::open_opener::<#state>(base));
        generated.push(quote! {
            #[doc(hidden)]
            extern "C" fn __novus_library_open(base: ::amiga::library::LibraryHandle) -> ::amiga::library::LibraryHandle {
                #open
            }
            #[doc(hidden)]
            extern "C" fn __novus_library_close(base: ::amiga::library::LibraryHandle) -> ::amiga::library::LibraryHandle {
                ::amiga::library::close_opener::<#state>(base)
            }
            #[doc(hidden)]
            #[allow(dead_code)]
            #[used]
            pub static __NOVUS_LIBRARY_OPEN: extern "C" fn(::amiga::library::LibraryHandle) -> ::amiga::library::LibraryHandle = __novus_library_open;
            #[doc(hidden)]
            #[allow(dead_code)]
            #[used]
            pub static __NOVUS_LIBRARY_CLOSE: extern "C" fn(::amiga::library::LibraryHandle) -> ::amiga::library::LibraryHandle = __novus_library_close;
        });
    }

    let interface = Interface { library: library_name.clone(), version: definition.version, revision: definition.revision, functions };
    if let Ok(directory) = std::env::var("CARGO_MANIFEST_DIR") {
        let file = format!("{}.lvo", interface.stem());
        let path = std::path::Path::new(&directory).join(&file);
        if let Ok(lock) = std::fs::read_to_string(&path) {
            interface.check_lock(&file, &lock).map_err(|(blame, message)| {
                syn::Error::new(blame.map_or(module_ident.span(), |index| spans[index]), message)
            })?;
            let path = path.to_string_lossy().into_owned();
            // Rebuild when the lock changes.
            generated.push(quote!(const _: &[u8] = include_bytes!(#path);));
        }
    }

    let files = interface.files();
    let mut manifest = format!(
        "NOVUS_LIBRARY_V2\0{library_name}\0{}\0{}\0{module_ident}\0{}\0{}\0{}{}\0",
        definition.version, definition.revision, u8::from(opener.is_some()), entries.len(), entries.concat(), files.len()
    );
    for (path, contents) in &files {
        manifest.push_str(&format!("{path}\0{contents}\0"));
    }
    let manifest_bytes = LitByteStr::new(manifest.as_bytes(), definition.name.span());
    let manifest_len = manifest.len();
    generated.push(quote! {
        #[doc(hidden)]
        #[allow(dead_code)]
        #[used]
        pub static __NOVUS_LIBRARY_MANIFEST: [u8; #manifest_len] = *#manifest_bytes;
    });
    for tokens in generated {
        items.push(Item::Verbatim(tokens));
    }
    Ok(quote!(#module))
}

#[cfg(test)]
mod tests {
    use super::expand;
    use quote::quote;

    fn error(module: proc_macro2::TokenStream) -> String {
        expand(quote!(name = "mathutils.library", version = 1, revision = 0), module).unwrap_err().to_string()
    }

    #[test]
    fn rejects_non_abi_types() {
        assert!(error(quote!(mod m { #[export] pub fn add(a: String) -> i32 { 0 } })).contains("export ABI supports"));
        assert!(error(quote!(mod m { #[export] pub fn add(a: i32) -> u64 { 0 } })).contains("export ABI supports"));
        assert!(error(quote!(mod m { #[export] pub fn add(a: *mut u16) -> u32 { 0 } })).contains("*mut u8"));
        assert!(error(quote!(mod m { #[export] pub fn add() -> *mut u8 { core::ptr::null_mut() } })).contains("export ABI supports"));
    }

    #[test]
    fn pointer_argument_preserves_c_buffer_abi() {
        let tokens = expand(
            quote!(name = "novusrng.library", version = 1, revision = 0),
            quote!(mod rng {
                #[export(a0, d0)] pub fn fill_random(output: *mut u8, length: u32) -> u32 { 3 }
            }),
        ).unwrap().to_string();
        assert!(tokens.contains("FillRandom(output,length)(a0/d0)"), "{tokens}");
        assert!(tokens.contains("ULONG FillRandom(APTR output, ULONG length)"), "{tokens}");
    }

    #[test]
    fn omitted_library_fields_use_package_name_and_initial_version() {
        let tokens = expand(quote!(), quote!(mod library {
            #[export] pub fn value() -> u32 { 42 }
        })).unwrap().to_string();
        let name = format!("{}.library", env!("CARGO_PKG_NAME"));
        assert!(tokens.contains(&name), "{tokens}");
        assert!(tokens.contains("amiga-macros_lib.sfd 1.0"), "{tokens}");
        assert!(tokens.contains("call_export_or (u32 :: MAX"), "{tokens}");
    }

    #[test]
    fn explicit_version_overrides_default_independently() {
        let tokens = expand(quote!(version = 5), quote!(mod library {
            #[export] pub fn value() -> u32 { 42 }
        })).unwrap().to_string();
        assert!(tokens.contains("amiga-macros_lib.sfd 5.0"), "{tokens}");
    }

    #[test]
    fn explicit_panic_value_is_typed_and_void_rejected() {
        let tokens = expand(quote!(), quote!(mod m {
            #[export(panic_value = 7)] pub fn status() -> u8 { 0 }
        })).unwrap().to_string();
        assert!(tokens.contains("const VALUE : u8 = 7"), "{tokens}");
        assert!(error(quote!(mod m { #[export(panic_value = 7)] pub fn f() {} }))
            .contains("void export cannot set panic_value"));
    }

    #[test]
    fn rejects_private_exports() {
        assert!(error(quote!(mod m { #[export] fn add(a: i32) -> i32 { a } })).contains("public, safe"));
    }

    #[test]
    fn rejects_bad_registers() {
        assert!(error(quote!(mod m { #[export(d0, a6)] pub fn f(a: u32, b: u32) {} })).contains("library base"));
        assert!(error(quote!(mod m { #[export(d0, d0)] pub fn f(a: u32, b: u32) {} })).contains("used twice"));
        assert!(error(quote!(mod m { #[export(d0)] pub fn f(a: u32, b: u32) {} })).contains("names 1 registers for 2"));
        assert!(error(quote!(mod m { #[export(q9)] pub fn f(a: u32) {} })).contains("unknown register"));
    }

    #[test]
    fn rejects_state_without_opener_and_unknown_options() {
        assert!(error(quote!(mod m { #[export] pub fn f(s: &mut u32) {} })).contains("no `per_opener = Type`"));
        let error = expand(quote!(name = "m.library", version = 1, revision = 0, shared), quote!(mod m { #[export] pub fn f() {} }))
            .unwrap_err().to_string();
        assert!(error.contains("unknown or repeated library option"));
    }

    #[test]
    fn manifest_lists_registers_and_files() {
        let tokens = expand(
            quote!(name = "mathutils.library", version = 3, revision = 2, per_opener = State),
            quote!(mod m {
                #[derive(Default)] pub struct State;
                #[export(a0, d1)] pub fn mix(state: &mut State, a: u32, b: i16) -> i16 { b }
                #[export(private)] pub fn spare() {}
            }),
        ).unwrap().to_string();
        assert!(tokens.contains("NOVUS_LIBRARY_V2\\0mathutils.library"), "{tokens}");
        assert!(tokens.contains("mix\\0a0,d1\\0spare\\0"), "{tokens}");
        assert!(tokens.contains("FD/mathutils_lib.fd\\0"), "{tokens}");
        assert!(tokens.contains("Mix(a,b)(a0/d1)"), "{tokens}");
        assert!(tokens.contains("__NOVUS_LIBRARY_OPEN"), "{tokens}");
        assert!(tokens.contains("with_opener"), "{tokens}");
    }
}
