//! `#[amiga_handler]`: a DOS handler program and its mount file.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Expr, ImplItem, ItemImpl, Lit, MetaNameValue, Token};

/// What the attribute declares.
#[derive(Debug, PartialEq)]
pub(crate) struct Mount {
    pub device: String,
    pub volume: Option<String>,
    pub startup: Option<String>,
    pub stack: u32,
    pub priority: i8,
}

fn error<T>(span: Span, message: impl std::fmt::Display) -> syn::Result<T> {
    Err(syn::Error::new(span, message))
}

/// Characters AmigaDOS allows in a device or volume name here.
fn check_name(text: &str, span: Span, what: &str, extra: &[char]) -> syn::Result<()> {
    if text.ends_with(':') {
        return error(span, format!("{what} name is written without its colon"));
    }
    if text.is_empty() || text.len() > 30
        || !text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || extra.contains(&c)) {
        return error(span, format!("{what} name must be 1 to 30 ASCII letters, digits, - or _"));
    }
    Ok(())
}

fn parse_args(args: TokenStream) -> syn::Result<Mount> {
    let arguments = Punctuated::<MetaNameValue, Token![,]>::parse_terminated.parse2(args)?;
    let mut mount = Mount { device: String::new(), volume: None, startup: None, stack: 4096, priority: 5 };
    let mut seen = Vec::new();
    for argument in arguments {
        let key = argument.path.get_ident().map(ToString::to_string).unwrap_or_default();
        if seen.contains(&key) {
            return error(argument.path.span(), format!("duplicate `{key}`"));
        }
        let Expr::Lit(literal) = &argument.value else {
            return error(Span::call_site(), "expected a literal");
        };
        let (span, lit) = (literal.lit.span(), &literal.lit);
        match (key.as_str(), lit) {
            ("device", Lit::Str(text)) => {
                check_name(&text.value(), span, "device", &[])?;
                mount.device = text.value();
            }
            ("volume", Lit::Str(text)) => {
                check_name(&text.value(), span, "volume", &[' ', '.'])?;
                mount.volume = Some(text.value());
            }
            ("startup", Lit::Str(text)) => {
                let value = text.value();
                if !value.chars().all(|c| c.is_ascii() && !c.is_ascii_control() && c != '"') {
                    return error(span, "startup must be printable ASCII without quotes");
                }
                mount.startup = Some(value);
            }
            ("stack", Lit::Int(number)) => {
                mount.stack = number.base10_parse()?;
                if !(2048..=1_048_576).contains(&mount.stack) {
                    return error(span, "stack must be 2048 to 1048576 bytes");
                }
            }
            ("priority", Lit::Int(number)) => mount.priority = number.base10_parse()
                .map_err(|_| syn::Error::new(span, "priority must be -128 to 127"))?,
            ("device" | "volume" | "startup", _) => return error(span, format!("`{key}` must be a string")),
            ("stack" | "priority", _) => return error(span, format!("`{key}` must be an integer")),
            _ => return error(argument.path.span(),
                "expected device, volume, startup, stack, or priority"),
        }
        seen.push(key);
    }
    Ok(mount)
}

/// The `DEVS:DOSDrivers` file for the device: its name is the file name.
/// `Mount = 1` (`Activate` in 3.x) starts the handler when mounted; its
/// own stack comes from the program, so `StackSize` only covers startup.
pub(crate) fn mount_file(mount: &Mount, handler: &str) -> String {
    let mut text = format!(
        "/* {}: DOS handler L:{handler} */\n\
         Handler   = L:{handler}\n\
         StackSize = {}\n\
         Priority  = {}\n\
         GlobVec   = -1\n\
         Mount     = 1\n",
        mount.device, mount.stack, mount.priority,
    );
    if let Some(startup) = &mount.startup {
        text.push_str(&format!("Startup   = \"{startup}\"\n"));
    }
    text
}

pub(crate) fn expand(args: TokenStream, input: TokenStream, package: Option<String>) -> syn::Result<TokenStream> {
    let mut mount = parse_args(args)?;
    let package = package.ok_or_else(|| syn::Error::new(Span::call_site(), "CARGO_PKG_NAME is not set"))?;
    if package.len() > 30 {
        return error(Span::call_site(), "the package name is the L: file name, so at most 30 characters");
    }
    if mount.device.is_empty() {
        mount.device = package.to_ascii_uppercase();
        check_name(&mount.device, Span::call_site(), "device", &[])?;
    }
    let item: ItemImpl = syn::parse2(input).map_err(|error| {
        syn::Error::new(error.span(), "#[amiga_handler] goes on `impl FileSystem for Type`")
    })?;
    let is_filesystem_trait = item.trait_.as_ref()
        .and_then(|(bang, path, _)| bang.is_none().then(|| path.segments.last()).flatten())
        .is_some_and(|segment| segment.ident == "FileSystem");
    if !is_filesystem_trait {
        return error(Span::call_site(), "#[amiga_handler] goes on `impl FileSystem for Type`");
    }
    if !item.generics.params.is_empty() {
        return error(Span::call_site(), "a handler type cannot be generic");
    }
    let methods: Vec<String> = item.items.iter()
        .filter_map(|item| match item { ImplItem::Fn(function) => Some(function.sig.ident.to_string()), _ => None })
        .collect();
    let required: &[(&str, &str)] = if mount.volume.is_some() {
        &[("examine", "ACTION_EXAMINE_OBJECT"), ("list", "ACTION_EXAMINE_NEXT"), ("read", "ACTION_READ")]
    } else {
        &[]
    };
    for (method, action) in required {
        if !methods.iter().any(|name| name == method) {
            return error(Span::call_site(), format!("a filesystem handler must implement `{method}` ({action})"));
        }
    }
    if mount.volume.is_none() && !methods.iter().any(|name| name == "read" || name == "write") {
        return error(Span::call_site(), "a stream handler (no volume) must implement `read` or `write`");
    }
    let manifest = format!("NOVUS_HANDLER_V1\0{}\0{package}\0{}\0", mount.device, mount_file(&mount, &package));
    let self_ty = &item.self_ty;
    let volume = match &mount.volume {
        Some(name) => quote!(::core::option::Option::Some(#name)),
        None => quote!(::core::option::Option::None),
    };
    Ok(quote! {
        #item
        /// Mount file text for the build, which writes it to `DEVS/DOSDrivers`.
        #[doc(hidden)]
        #[used]
        static __NOVUS_HANDLER_MOUNT: &str = #manifest;
        #[cfg(target_arch = "m68k")]
        fn main() {
            ::amiga::retain_static(&__NOVUS_HANDLER_MOUNT);
            let _ = ::amiga::handler::run::<#self_ty>(#volume);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fs_impl() -> TokenStream {
        quote!(impl FileSystem for Ram {
            type File = ();
            fn start(_: &str) -> Result<Self, Error> { Ok(Ram) }
            fn examine(&mut self, _: &str) -> Result<Entry, Error> { todo!() }
            fn list(&mut self, _: &str) -> Result<Vec<Entry>, Error> { todo!() }
            fn open(&mut self, _: &str, _: OpenMode) -> Result<(), Error> { Ok(()) }
            fn read(&mut self, _: &mut (), _: u32, _: &mut [u8]) -> Result<usize, Error> { Ok(0) }
        })
    }

    fn expand_error(args: TokenStream, input: TokenStream) -> String {
        expand(args, input, Some("ram-handler".into())).unwrap_err().to_string()
    }

    #[test]
    fn writes_mount_file() {
        let mount = parse_args(quote!(device = "RAMFS", volume = "Rust RAM", startup = "size 64", stack = 8192, priority = -3)).unwrap();
        assert_eq!(mount_file(&mount, "ram-handler"), "\
/* RAMFS: DOS handler L:ram-handler */
Handler   = L:ram-handler
StackSize = 8192
Priority  = -3
GlobVec   = -1
Mount     = 1
Startup   = \"size 64\"
");
        let mount = parse_args(quote!(device = "ECHO")).unwrap();
        assert_eq!(mount, Mount { device: "ECHO".into(), volume: None, startup: None, stack: 4096, priority: 5 });
        assert!(!mount_file(&mount, "echo").contains("Startup"));
        let output = expand(quote!(volume = "V"), fs_impl(), Some("ram-handler".into())).unwrap().to_string();
        assert!(output.contains("NOVUS_HANDLER_V1\\0RAM-HANDLER\\0ram-handler\\0"), "{output}");
    }

    #[test]
    fn embeds_manifest_and_main() {
        let output = expand(quote!(device = "RAMFS", volume = "RustRAM"), fs_impl(), Some("ram-handler".into())).unwrap().to_string();
        assert!(output.contains("NOVUS_HANDLER_V1\\0RAMFS\\0ram-handler\\0/* RAMFS:"));
        assert!(output.contains(":: amiga :: handler :: run :: < Ram >"));
        assert!(output.contains("Some (\"RustRAM\")"));
    }

    #[test]
    fn rejects_bad_declarations() {
        assert!(expand_error(quote!(device = "RAM:"), fs_impl()).contains("without its colon"));
        assert!(expand_error(quote!(device = "RAM FS"), fs_impl()).contains("ASCII letters"));
        assert!(expand_error(quote!(device = "R", volume = "a/b"), fs_impl()).contains("volume name"));
        assert!(expand_error(quote!(device = "R", startup = "a\"b"), fs_impl()).contains("without quotes"));
        assert!(expand_error(quote!(device = "R", stack = 100), fs_impl()).contains("2048"));
        assert!(expand_error(quote!(device = "R", priority = 300), fs_impl()).contains("-128"));
        assert!(expand_error(quote!(device = "R", device = "S"), fs_impl()).contains("duplicate"));
        assert!(expand_error(quote!(device = "R", colour = "red"), fs_impl()).contains("expected device"));
        assert!(expand_error(quote!(device = 5), fs_impl()).contains("must be a string"));
        assert!(expand_error(quote!(device = "R"), quote!(impl Ram {})).contains("impl FileSystem"));
        assert!(expand_error(quote!(device = "R"), quote!(struct Ram;)).contains("impl FileSystem"));
        assert!(expand_error(quote!(device = "R"), quote!(impl<T> FileSystem for Ram<T> { fn read() {} }))
            .contains("generic"));
        assert!(expand_error(quote!(device = "R", volume = "V"), quote!(impl FileSystem for Ram {
            fn examine() {} fn list() {} fn open() {}
        })).contains("must implement `read`"));
        assert!(expand_error(quote!(device = "R"), quote!(impl FileSystem for Ram { fn open() {} }))
            .contains("`read` or `write`"));
        assert!(expand(quote!(device = "R"), fs_impl(), Some("a".repeat(31))).unwrap_err().to_string().contains("30"));
    }
}
