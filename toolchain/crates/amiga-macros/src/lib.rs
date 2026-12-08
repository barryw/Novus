use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{
    Expr, FnArg, Item, ItemMod, Lit, LitByteStr, LitStr, MetaNameValue, ReturnType, Token, Type, Visibility,
};

/// Defines a resident library and marks public functions for Exec vector generation.
///
/// The exported functions remain ordinary safe Rust. The linker consumes the
/// retained metadata and function pointers when building the resident image.
#[proc_macro_attribute]
pub fn amiga_library(args: TokenStream, input: TokenStream) -> TokenStream {
    match expand(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Defines an Exec device with safe handlers for synchronous command numbers.
#[proc_macro_attribute]
pub fn amiga_device(args: TokenStream, input: TokenStream) -> TokenStream {
    match expand_device(args.into(), input.into()) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

mod copper;
mod ilbm;
mod sprite;

/// Draws a sprite as rows of ASCII art: `.` is transparent and `1`, `2`, `3`
/// are the sprite's three colours. Every row has the same width, at most 16
/// pixels; narrower sprites are transparent on the right.
///
/// The result is an `amiga::game::Sprite` whose data is in chip RAM, ready
/// for `Screen::set_pointer` or `Screen::show_sprite`. Declare it `static`.
///
/// ```ignore
/// use amiga::game::{Sprite, sprite};
///
/// static ARROW: Sprite = sprite! {
///     "2.......",
///     "22......",
///     "212.....",
///     "2112....",
///     "21112...",
///     "222222..",
/// };
/// ```
#[proc_macro]
pub fn sprite(input: TokenStream) -> TokenStream {
    sprite::expand(input.into()).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Writes a Copper list for a screen, checked at compile time.
///
/// `WAIT line, x;` waits for the beam: `line` counts from the top of the
/// screen, 0 to 255, and `x` is 0 to 222; each wait is at or below the one
/// before. `MOVE register, value;` writes a register named as in the Amiga
/// Hardware Reference Manual: `COLOR00`-`COLOR31` (12-bit `$RGB`),
/// `BPLCON0`-`BPLCON4`, `BPL1MOD`, `BPL2MOD`, or a sprite's `SPRxPOS`,
/// `SPRxCTL`, `SPRxDATA`, `SPRxDATB`. Registers the Copper may not write
/// (COPCON) and registers that belong to the system are errors. An optional
/// `END;` closes the list.
///
/// The result is an `amiga::game::CopperList` for `Screen::set_copper`,
/// which merges it into the system's display.
///
/// ```ignore
/// use amiga::game::{CopperList, copper};
///
/// static SKY: CopperList = copper! {
///     WAIT 0, 0;   MOVE COLOR00, 0x004;
///     WAIT 64, 0;  MOVE COLOR00, 0x228;
///     WAIT 128, 0; MOVE COLOR00, 0x66C;
///     END;
/// };
/// ```
#[proc_macro]
pub fn copper(input: TokenStream) -> TokenStream {
    copper::expand(input.into()).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Includes an IFF ILBM picture, decoded at compile time, with the path
/// relative to the source file, as for `include_bytes!`.
///
/// The result is an `amiga::game::Picture`: planar data in chip RAM (with a
/// mask plane if the picture has a mask or a transparent colour), its
/// colours, and its display mode from `CAMG`, or from its size and depth
/// without one. Pictures of 1 to 8 planes, stored plain or with ByteRun1,
/// are supported. Declare it `static`.
///
/// ```ignore
/// use amiga::game::{Picture, Screen, include_ilbm};
///
/// static TITLE: Picture = include_ilbm!("title.iff");
///
/// let screen = Screen::open(&TITLE)?;
/// ```
#[proc_macro]
pub fn include_ilbm(input: TokenStream) -> TokenStream {
    let directory = proc_macro::Span::call_site()
        .local_file()
        .and_then(|file| file.parent().map(std::path::Path::to_path_buf))
        .or_else(|| std::env::var_os("CARGO_MANIFEST_DIR").map(Into::into))
        .unwrap_or_default();
    ilbm::expand(input.into(), &directory).unwrap_or_else(syn::Error::into_compile_error).into()
}

fn parse_definition(args: proc_macro2::TokenStream, suffix: &str) -> syn::Result<(LitStr, u16, u16)> {
    let arguments = Punctuated::<MetaNameValue, Token![,]>::parse_terminated.parse2(args)?;
    let mut name = None;
    let mut version = None;
    let mut revision = None;
    for argument in arguments {
        let key = argument.path.get_ident().ok_or_else(|| {
            syn::Error::new_spanned(&argument, "expected name, version, or revision")
        })?;
        let value = match &argument.value {
            Expr::Lit(literal) => &literal.lit,
            _ => {
                return Err(syn::Error::new_spanned(
                    &argument.value,
                    "expected a literal",
                ))
            }
        };
        match key.to_string().as_str() {
            "name" if name.is_none() => match value {
                Lit::Str(value) => name = Some(value.clone()),
                _ => return Err(syn::Error::new_spanned(value, "name must be a string")),
            },
            "version" if version.is_none() => match value {
                Lit::Int(value) => version = Some(value.base10_parse::<u16>()?),
                _ => return Err(syn::Error::new_spanned(value, "version must be an integer")),
            },
            "revision" if revision.is_none() => match value {
                Lit::Int(value) => revision = Some(value.base10_parse::<u16>()?),
                _ => {
                    return Err(syn::Error::new_spanned(
                        value,
                        "revision must be an integer",
                    ))
                }
            },
            _ => {
                return Err(syn::Error::new_spanned(
                    key,
                "duplicate or unknown module field",
                ))
            }
        }
    }
    let name = name
        .ok_or_else(|| syn::Error::new(proc_macro2::Span::call_site(), "missing module name"))?;
    let version = version.ok_or_else(|| {
        syn::Error::new(proc_macro2::Span::call_site(), "missing module version")
    })?;
    let revision = revision.ok_or_else(|| {
        syn::Error::new(proc_macro2::Span::call_site(), "missing module revision")
    })?;
    if version == 0 {
        return Err(syn::Error::new_spanned(&name, "version must be at least 1"));
    }
    let module_name = name.value();
    if !module_name.ends_with(suffix)
        || !module_name.is_ascii()
        || module_name
            .bytes()
            .any(|byte| byte == 0 || byte.is_ascii_whitespace()
                || matches!(byte, b'/' | b'\\' | b':'))
    {
        return Err(syn::Error::new_spanned(
            &name,
            format!("name must be an ASCII {suffix} filename without spaces or paths"),
        ));
    }
    Ok((name, version, revision))
}

fn expand(
    args: proc_macro2::TokenStream,
    input: proc_macro2::TokenStream,
) -> syn::Result<proc_macro2::TokenStream> {
    let (name, version, revision) = parse_definition(args, ".library")?;
    let library_name = name.value();

    let mut module: ItemMod = syn::parse2(input)?;
    let module_span = module.ident.span();
    let (_, items) = module
        .content
        .as_mut()
        .ok_or_else(|| syn::Error::new(module_span, "library module must be inline"))?;
    let mut exports = Vec::new();
    let mut export_entries = Vec::new();
    for item in items {
        let Item::Fn(function) = item else { continue };
        let exported = function
            .attrs
            .iter()
            .filter(|attr| attr.path().is_ident("export"))
            .count();
        if exported == 0 {
            continue;
        }
        if exported != 1 {
            return Err(syn::Error::new_spanned(
                &function.sig.ident,
                "duplicate #[export]",
            ));
        }
        function
            .attrs
            .retain(|attr| !attr.path().is_ident("export"));
        if !matches!(function.vis, Visibility::Public(_))
            || function.sig.unsafety.is_some()
            || function.sig.asyncness.is_some()
            || function.sig.abi.is_some()
            || !function.sig.generics.params.is_empty()
            || function.sig.variadic.is_some()
        {
            return Err(syn::Error::new_spanned(
                &function.sig,
                "export must be a public, safe, synchronous Rust function without generics",
            ));
        }
        let mut args = Vec::new();
        for input in &function.sig.inputs {
            let FnArg::Typed(arg) = input else {
                return Err(syn::Error::new_spanned(
                    input,
                    "export cannot have a receiver",
                ));
            };
            check_integer(&arg.ty)?;
            args.push(&arg.ty);
        }
        if args.len() > 2 {
            return Err(syn::Error::new_spanned(
                &function.sig,
                "export currently supports at most two integer arguments",
            ));
        }
        let ReturnType::Type(_, result) = &function.sig.output else {
            return Err(syn::Error::new_spanned(
                &function.sig,
                "export must return an integer",
            ));
        };
        check_integer(result)?;
        let symbol = format_ident!("__NOVUS_EXPORT_{}_{}", module.ident, function.sig.ident);
        if !module.ident.to_string().is_ascii() || !function.sig.ident.to_string().is_ascii() {
            return Err(syn::Error::new_spanned(&function.sig.ident,
                "exported module and function names must be ASCII"));
        }
        let bridge = format_ident!("__novus_abi_{}_{}", module.ident, function.sig.ident);
        let ident = &function.sig.ident;
        let module_ident = &module.ident;
        let parameters: Vec<_> = (0..args.len()).map(|index| format_ident!("arg_{index}")).collect();
        export_entries.push((ident.to_string(), args.len()));
        exports.push(quote! {
            #[doc(hidden)]
            extern "C" fn #bridge(#(#parameters: #args),*) -> #result {
                #module_ident::#ident(#(#parameters),*)
            }
            #[doc(hidden)]
            #[allow(non_upper_case_globals)]
            #[used]
            pub static #symbol: extern "C" fn(#(#args),*) -> #result = #bridge;
        });
    }
    if exports.is_empty() {
        return Err(syn::Error::new_spanned(
            &module.ident,
            "library must have at least one #[export] function",
        ));
    }
    let name_bytes = LitByteStr::new(format!("{library_name}\0").as_bytes(), name.span());
    let name_len = library_name.len() + 1;
    let mut manifest_value = format!("NOVUS_LIBRARY_V1\0{library_name}\0{version}\0{revision}\0{}\0{}\0",
                                     module.ident, export_entries.len());
    for (export_name, argc) in export_entries {
        manifest_value.push_str(&format!("{export_name}\0{argc}\0"));
    }
    let manifest_bytes = LitByteStr::new(manifest_value.as_bytes(), name.span());
    let manifest_len = manifest_value.len();
    Ok(quote! {
        #module
        #[doc(hidden)]
        #[used]
        pub static __NOVUS_LIBRARY_NAME: [u8; #name_len] = *#name_bytes;
        #[doc(hidden)]
        #[used]
        pub static __NOVUS_LIBRARY_VERSION: u16 = #version;
        #[doc(hidden)]
        #[used]
        pub static __NOVUS_LIBRARY_REVISION: u16 = #revision;
        #[doc(hidden)]
        #[used]
        pub static __NOVUS_LIBRARY_ABI_VERSION: u16 = 1;
        #[doc(hidden)]
        #[used]
        pub static __NOVUS_LIBRARY_MANIFEST: [u8; #manifest_len] = *#manifest_bytes;
        #(#exports)*
    })
}

fn expand_device(
    args: proc_macro2::TokenStream,
    input: proc_macro2::TokenStream,
) -> syn::Result<proc_macro2::TokenStream> {
    let (name, version, revision) = parse_definition(args, ".device")?;
    let mut module: ItemMod = syn::parse2(input)?;
    let module_span = module.ident.span();
    let (_, items) = module.content.as_mut().ok_or_else(|| {
        syn::Error::new(module_span, "device module must be inline")
    })?;
    let mut commands = Vec::new();
    for item in items {
        let Item::Fn(function) = item else { continue };
        let annotations: Vec<_> = function.attrs.iter()
            .filter(|attr| attr.path().is_ident("command")).collect();
        if annotations.is_empty() { continue; }
        if annotations.len() != 1 {
            return Err(syn::Error::new_spanned(&function.sig, "duplicate #[command]"));
        }
        let command: syn::LitInt = annotations[0].parse_args()?;
        let number = command.base10_parse::<u16>()?;
        if commands.iter().any(|(existing, _)| *existing == number) {
            return Err(syn::Error::new_spanned(command, "duplicate device command number"));
        }
        if !matches!(function.vis, Visibility::Public(_))
            || function.sig.unsafety.is_some()
            || function.sig.asyncness.is_some()
            || function.sig.abi.is_some()
            || !function.sig.generics.params.is_empty()
            || !function.sig.inputs.is_empty()
            || function.sig.variadic.is_some()
            || !matches!(&function.sig.output,
                ReturnType::Type(_, result) if matches!(&**result, Type::Path(path)
                    if path.path.is_ident("i8")))
        {
            return Err(syn::Error::new_spanned(&function.sig,
                "command must be a public, safe, synchronous fn() -> i8"));
        }
        function.attrs.retain(|attr| !attr.path().is_ident("command"));
        commands.push((number, function.sig.ident.clone()));
    }
    if commands.is_empty() {
        return Err(syn::Error::new_spanned(&module.ident,
            "device must have at least one #[command(N)] function"));
    }
    let module_ident = &module.ident;
    let arms = commands.iter().map(|(number, ident)| quote!(#number => #module_ident::#ident(),));
    let name_value = name.value();
    let name_bytes = LitByteStr::new(format!("{name_value}\0").as_bytes(), name.span());
    let name_len = name_value.len() + 1;
    let manifest_value = format!("NOVUS_DEVICE_V1\0{name_value}\0{version}\0{revision}\0");
    let manifest_bytes = LitByteStr::new(manifest_value.as_bytes(), name.span());
    let manifest_len = manifest_value.len();
    Ok(quote! {
        #module
        #[doc(hidden)]
        extern "C" fn __novus_device_dispatch(command: u16) -> i8 {
            match command {
                #(#arms)*
                _ => -3,
            }
        }
        #[doc(hidden)]
        #[used]
        pub static __NOVUS_DEVICE_DISPATCH: extern "C" fn(u16) -> i8 = __novus_device_dispatch;
        #[doc(hidden)]
        #[used]
        pub static __NOVUS_DEVICE_NAME: [u8; #name_len] = *#name_bytes;
        #[doc(hidden)]
        #[used]
        pub static __NOVUS_DEVICE_VERSION: u16 = #version;
        #[doc(hidden)]
        #[used]
        pub static __NOVUS_DEVICE_REVISION: u16 = #revision;
        #[doc(hidden)]
        #[used]
        pub static __NOVUS_DEVICE_ABI_VERSION: u16 = 1;
        #[doc(hidden)]
        #[used]
        pub static __NOVUS_DEVICE_MANIFEST: [u8; #manifest_len] = *#manifest_bytes;
    })
}

fn check_integer(value: &Type) -> syn::Result<()> {
    let Type::Path(path) = value else {
        return Err(syn::Error::new_spanned(
            value,
            "export ABI currently supports integer types only",
        ));
    };
    let Some(ident) = path.path.get_ident() else {
        return Err(syn::Error::new_spanned(
            value,
            "export ABI currently supports integer types only",
        ));
    };
    if matches!(
        ident.to_string().as_str(),
        "i8" | "u8" | "i16" | "u16" | "i32" | "u32"
    ) {
        Ok(())
    } else {
        Err(syn::Error::new_spanned(
            value,
            "export ABI currently supports i8, u8, i16, u16, i32, or u32",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{expand, expand_device};
    use quote::quote;

    #[test]
    fn rejects_non_abi_types() {
        let error = expand(
            quote!(name = "mathutils.library", version = 1, revision = 0),
            quote!(
                mod mathutils {
                    #[export]
                    pub fn add(a: String) -> i32 {
                        a.len() as i32
                    }
                }
            ),
        )
        .unwrap_err();
        assert!(error.to_string().contains("export ABI currently supports"));
    }

    #[test]
    fn rejects_private_exports() {
        let error = expand(
            quote!(name = "mathutils.library", version = 1, revision = 0),
            quote!(
                mod mathutils {
                    #[export]
                    fn add(a: i32) -> i32 {
                        a
                    }
                }
            ),
        )
        .unwrap_err();
        assert!(error.to_string().contains("public, safe"));
    }

    #[test]
    fn rejects_duplicate_device_commands() {
        let error = expand_device(
            quote!(name = "example.device", version = 1, revision = 0),
            quote!(mod example {
                #[command(1)] pub fn first() -> i8 { 0 }
                #[command(1)] pub fn second() -> i8 { 0 }
            }),
        ).unwrap_err();
        assert!(error.to_string().contains("duplicate device command"));
    }

    #[test]
    fn rejects_unsafe_device_commands() {
        let error = expand_device(
            quote!(name = "example.device", version = 1, revision = 0),
            quote!(mod example {
                #[command(1)] pub unsafe fn reset() -> i8 { 0 }
            }),
        ).unwrap_err();
        assert!(error.to_string().contains("public, safe"));
    }
}
