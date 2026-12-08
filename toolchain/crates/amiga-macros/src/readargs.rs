//! `#[derive(ReadArgs)]`, and the `#[arg]` fields it shares with
//! `#[derive(ToolTypes)]`.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Expr, ExprLit, ExprUnary, Fields, GenericArgument, Ident, Lit, LitStr, PathArguments, Type, UnOp};

/// The most options a template may have (`MAX_TEMPLATE_ITEMS`).
const MAX_OPTIONS: usize = 100;

/// A field's Rust type, without `Option`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    String,
    Number,
    Bool,
    Strings,
    Numbers,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DefaultValue {
    Str(String),
    Int(i32),
    Bool(bool),
}

/// One field and its `#[arg(...)]`.
pub(crate) struct Field {
    pub ident: Ident,
    pub span: Span,
    pub kind: Kind,
    pub optional: bool,
    pub name: String,
    pub aliases: Vec<String>,
    pub required: bool,
    pub keyword: bool,
    pub rest: bool,
    pub toggle: bool,
    pub default: Option<DefaultValue>,
}

/// The struct's fields and its `#[arg(help = "...")]`.
pub(crate) struct Options {
    pub fields: Vec<Field>,
    pub help: Option<String>,
}

const TYPES: &str = "unsupported field type: use String, Option<String>, i32, Option<i32>, bool, Vec<String> or Vec<i32>";

/// The one type argument of `Option<T>` or `Vec<T>`.
fn inner<'a>(ty: &'a Type, wrapper: &str) -> Option<&'a Type> {
    let Type::Path(path) = ty else { return None };
    let segment = path.path.segments.last()?;
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else { return None };
    match arguments.args.first() {
        Some(GenericArgument::Type(inner)) if segment.ident == wrapper && arguments.args.len() == 1 => Some(inner),
        _ => None,
    }
}

fn plain(ty: &Type) -> Option<Kind> {
    let Type::Path(path) = ty else { return None };
    let segment = path.path.segments.last()?;
    if !segment.arguments.is_empty() || path.qself.is_some() {
        return None;
    }
    match segment.ident.to_string().as_str() {
        "String" => Some(Kind::String),
        "i32" => Some(Kind::Number),
        "bool" => Some(Kind::Bool),
        _ => None,
    }
}

/// The field's kind and whether it is an `Option`.
fn classify(ty: &Type) -> syn::Result<(Kind, bool)> {
    let found = if let Some(inner) = inner(ty, "Option") {
        plain(inner).filter(|kind| matches!(kind, Kind::String | Kind::Number)).map(|kind| (kind, true))
    } else if let Some(inner) = inner(ty, "Vec") {
        match plain(inner) {
            Some(Kind::String) => Some((Kind::Strings, false)),
            Some(Kind::Number) => Some((Kind::Numbers, false)),
            _ => None,
        }
    } else {
        plain(ty).map(|kind| (kind, false))
    };
    found.ok_or_else(|| Error::new_spanned(ty, TYPES))
}

fn keyword(text: &LitStr) -> syn::Result<String> {
    let value = text.value();
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')) {
        return Err(Error::new_spanned(text, "argument names may use only letters, digits, `_` and `-`"));
    }
    Ok(value)
}

fn default_value(expression: &Expr) -> syn::Result<DefaultValue> {
    let invalid = || Error::new_spanned(expression, "default must be a string, integer or bool literal");
    match expression {
        Expr::Lit(ExprLit { lit: Lit::Str(text), .. }) => {
            let value = text.value();
            if value.contains(['\0', '\n']) {
                return Err(Error::new_spanned(text, "default cannot contain a NUL or a newline"));
            }
            Ok(DefaultValue::Str(value))
        }
        Expr::Lit(ExprLit { lit: Lit::Int(number), .. }) => Ok(DefaultValue::Int(number.base10_parse()?)),
        Expr::Unary(ExprUnary { op: UnOp::Neg(_), expr, .. }) => match &**expr {
            Expr::Lit(ExprLit { lit: Lit::Int(number), .. }) => {
                let value: i64 = number.base10_parse()?;
                i32::try_from(-value).map(DefaultValue::Int).map_err(|_| Error::new_spanned(expression, "default must fit an i32"))
            }
            _ => Err(invalid()),
        },
        Expr::Lit(ExprLit { lit: Lit::Bool(value), .. }) => Ok(DefaultValue::Bool(value.value)),
        _ => Err(invalid()),
    }
}

fn field(field: &syn::Field) -> syn::Result<Field> {
    let ident = field.ident.clone().ok_or_else(|| Error::new_spanned(field, "fields must be named"))?;
    let (kind, optional) = classify(&field.ty)?;
    let unraw = ident.to_string();
    let mut parsed = Field {
        name: unraw.trim_start_matches("r#").to_ascii_uppercase(),
        span: field.span(),
        ident,
        kind,
        optional,
        aliases: Vec::new(),
        required: false,
        keyword: false,
        rest: false,
        toggle: false,
        default: None,
    };
    let mut named = false;
    for attribute in field.attrs.iter().filter(|attribute| attribute.path().is_ident("arg")) {
        attribute.parse_nested_meta(|meta| {
            let key = meta.path.get_ident().map(Ident::to_string).unwrap_or_default();
            let flag = |set: &mut bool| {
                if std::mem::replace(set, true) {
                    Err(meta.error(format!("duplicate `{key}`")))
                } else {
                    Ok(())
                }
            };
            match key.as_str() {
                "name" => {
                    flag(&mut named)?;
                    parsed.name = keyword(&meta.value()?.parse()?)?;
                }
                "alias" => parsed.aliases.push(keyword(&meta.value()?.parse()?)?),
                "required" => flag(&mut parsed.required)?,
                "keyword" => flag(&mut parsed.keyword)?,
                "rest" => flag(&mut parsed.rest)?,
                "toggle" => flag(&mut parsed.toggle)?,
                "default" => {
                    if parsed.default.is_some() {
                        return Err(meta.error("duplicate `default`"));
                    }
                    parsed.default = Some(default_value(&meta.value()?.parse()?)?);
                }
                "help" => return Err(meta.error("`help` belongs on the struct, not a field")),
                _ => return Err(meta.error("unknown `arg` key: expected name, alias, required, keyword, rest, toggle or default")),
            }
            Ok(())
        })?;
    }
    let error = |message: &str| Err(Error::new(parsed.span, message));
    let list = matches!(kind, Kind::Strings | Kind::Numbers);
    match (&parsed.default, kind) {
        (Some(_), _) if optional || list => return error("an Option or Vec field has no default"),
        (Some(_), _) if parsed.required => return error("a required field has no default"),
        (Some(DefaultValue::Str(_)), Kind::String) | (Some(DefaultValue::Int(_)), Kind::Number) | (Some(DefaultValue::Bool(_)), Kind::Bool) | (None, _) => {}
        (Some(_), _) => return error("default must have the field's type"),
    }
    if parsed.required && (optional || kind == Kind::Bool) {
        return error("an Option or bool field cannot be required");
    }
    if parsed.toggle && kind != Kind::Bool {
        return error("toggle applies only to a bool field");
    }
    if parsed.keyword && kind == Kind::Bool {
        return error("a bool field is always a keyword; remove `keyword`");
    }
    if parsed.rest && kind != Kind::String {
        return error("rest applies only to a String or Option<String> field");
    }
    if parsed.rest && parsed.keyword {
        return error("a rest-of-line field cannot be a keyword");
    }
    // A plain string or number with nothing to fall back on must be given.
    parsed.required |= !optional && matches!(kind, Kind::String | Kind::Number) && parsed.default.is_none();
    Ok(parsed)
}

/// Reads the struct's fields and `#[arg]` attributes, with the checks both
/// derives share.
pub(crate) fn parse(input: &DeriveInput, derive: &str) -> syn::Result<Options> {
    let Data::Struct(data) = &input.data else {
        return Err(Error::new_spanned(&input.ident, format!("{derive} needs a struct with named fields")));
    };
    let Fields::Named(named) = &data.fields else {
        return Err(Error::new_spanned(&input.ident, format!("{derive} needs a struct with named fields")));
    };
    if !input.generics.params.is_empty() {
        return Err(Error::new_spanned(&input.generics, format!("{derive} cannot be derived for a generic struct")));
    }
    let mut help = None;
    for attribute in input.attrs.iter().filter(|attribute| attribute.path().is_ident("arg")) {
        attribute.parse_nested_meta(|meta| {
            if !meta.path.is_ident("help") {
                return Err(meta.error("unknown `arg` key on the struct: expected help"));
            }
            if help.is_some() {
                return Err(meta.error("duplicate `help`"));
            }
            let text: LitStr = meta.value()?.parse()?;
            let mut value = text.value();
            if value.contains('\0') {
                return Err(Error::new_spanned(text, "help cannot contain a NUL"));
            }
            // ReadArgs prompts again right after the help text.
            if !value.ends_with('\n') {
                value.push('\n');
            }
            help = Some(value);
            Ok(())
        })?;
    }
    let fields = named.named.iter().map(field).collect::<syn::Result<Vec<_>>>()?;
    if fields.is_empty() {
        return Err(Error::new_spanned(&input.ident, format!("{derive} needs at least one field")));
    }
    let mut seen: Vec<String> = Vec::new();
    for field in &fields {
        for name in std::iter::once(&field.name).chain(&field.aliases) {
            if seen.iter().any(|other| other.eq_ignore_ascii_case(name)) {
                return Err(Error::new(field.span, format!("duplicate argument name `{name}`")));
            }
            seen.push(name.clone());
        }
    }
    Ok(Options { fields, help })
}

pub(crate) fn expand(input: TokenStream) -> syn::Result<TokenStream> {
    let input: DeriveInput = syn::parse2(input)?;
    let Options { fields, help } = parse(&input, "ReadArgs")?;
    if fields.len() > MAX_OPTIONS {
        return Err(Error::new_spanned(&input.ident, format!("ReadArgs takes at most {MAX_OPTIONS} options")));
    }
    let lists = || fields.iter().filter(|field| matches!(field.kind, Kind::Strings | Kind::Numbers));
    if let Some(second) = lists().nth(1) {
        return Err(Error::new(second.span, "only one Vec field is allowed: ReadArgs takes one /M option"));
    }
    let rests = || fields.iter().filter(|field| field.rest);
    if let Some(second) = rests().nth(1) {
        return Err(Error::new(second.span, "only one rest-of-line field is allowed"));
    }
    if let (Some(rest), Some(_)) = (rests().next(), lists().next()) {
        return Err(Error::new(rest.span, "a rest-of-line field cannot be combined with a Vec field"));
    }
    for field in &fields {
        if field.kind == Kind::Bool && !field.toggle && field.default == Some(DefaultValue::Bool(true)) {
            return Err(Error::new(field.span, "a switch is off unless given; use #[arg(toggle, default = true)]"));
        }
    }
    let specs = fields.iter().map(|field| {
        let Field { name, aliases, required, keyword, rest, .. } = field;
        let kind = match field.kind {
            Kind::String => quote!(String),
            Kind::Number => quote!(Number),
            Kind::Bool if field.toggle => {
                let on = field.default == Some(DefaultValue::Bool(true));
                quote!(Toggle(#on))
            }
            Kind::Bool => quote!(Switch),
            Kind::Strings => quote!(Strings),
            Kind::Numbers => quote!(Numbers),
        };
        quote! {
            ::amiga::args::ArgSpec {
                name: #name,
                aliases: &[#(#aliases),*],
                kind: ::amiga::args::ArgKind::#kind,
                required: #required,
                keyword: #keyword,
                rest: #rest,
            }
        }
    });
    let values = fields.iter().enumerate().map(|(index, field)| {
        let ident = &field.ident;
        let value = match (field.kind, &field.default) {
            (Kind::String, Some(DefaultValue::Str(text))) => quote!(values.string_or(#index, #text)),
            (Kind::String, _) if field.optional => quote!(values.string(#index)),
            (Kind::String, _) => quote!(values.string(#index).unwrap_or_default()),
            (Kind::Number, Some(DefaultValue::Int(number))) => quote!(values.number_or(#index, #number)),
            (Kind::Number, _) if field.optional => quote!(values.number(#index)),
            (Kind::Number, _) => quote!(values.number(#index).unwrap_or_default()),
            (Kind::Bool, _) => quote!(values.switch(#index)),
            (Kind::Strings, _) => quote!(values.strings(#index)),
            (Kind::Numbers, _) => quote!(values.numbers(#index)),
        };
        quote!(#ident: #value)
    });
    let help = match help {
        Some(text) => quote!(::core::option::Option::Some(#text)),
        None => quote!(::core::option::Option::None),
    };
    let ident = &input.ident;
    Ok(quote! {
        impl ::amiga::args::ReadArgs for #ident {
            fn arg_specs() -> &'static [::amiga::args::ArgSpec] {
                const SPECS: &[::amiga::args::ArgSpec] = &[#(#specs),*];
                SPECS
            }

            fn arg_help() -> ::core::option::Option<&'static str> {
                #help
            }

            fn from_arg_values(values: &mut ::amiga::args::ArgValues) -> Self {
                Self { #(#values),* }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(input: TokenStream) -> String {
        expand(input).unwrap_err().to_string()
    }

    fn template(input: TokenStream) -> Vec<String> {
        let input: DeriveInput = syn::parse2(input).unwrap();
        parse(&input, "ReadArgs").unwrap().fields.iter().map(|field| {
            format!("{} {:?} opt={} req={} key={} rest={} toggle={} aliases={:?} default={:?}",
                field.name, field.kind, field.optional, field.required, field.keyword, field.rest, field.toggle, field.aliases, field.default)
        }).collect()
    }

    #[test]
    fn fields_map_to_options() {
        let fields = template(quote! {
            struct Options {
                #[arg(required)] file: Vec<String>,
                quiet: bool,
                #[arg(keyword, alias = "S", default = 4096)] size: i32,
                #[arg(keyword)] to: Option<String>,
                name: String,
                #[arg(name = "COUNT")] r#count: Option<i32>,
                #[arg(toggle, default = true)] wait: bool,
                #[arg(default = -5)] offset: i32,
                #[arg(default = "x")] label: String,
            }
        });
        assert_eq!(fields, [
            "FILE Strings opt=false req=true key=false rest=false toggle=false aliases=[] default=None",
            "QUIET Bool opt=false req=false key=false rest=false toggle=false aliases=[] default=None",
            "SIZE Number opt=false req=false key=true rest=false toggle=false aliases=[\"S\"] default=Some(Int(4096))",
            "TO String opt=true req=false key=true rest=false toggle=false aliases=[] default=None",
            "NAME String opt=false req=true key=false rest=false toggle=false aliases=[] default=None",
            "COUNT Number opt=true req=false key=false rest=false toggle=false aliases=[] default=None",
            "WAIT Bool opt=false req=false key=false rest=false toggle=true aliases=[] default=Some(Bool(true))",
            "OFFSET Number opt=false req=false key=false rest=false toggle=false aliases=[] default=Some(Int(-5))",
            "LABEL String opt=false req=false key=false rest=false toggle=false aliases=[] default=Some(Str(\"x\"))",
        ]);
    }

    #[test]
    fn rejects_what_readargs_cannot_take() {
        let cases = [
            (quote!(struct A { a: u32 }), "unsupported field type"),
            (quote!(struct A { a: Option<bool> }), "unsupported field type"),
            (quote!(struct A { a: Vec<Vec<String>> }), "unsupported field type"),
            (quote!(struct A(String);), "named fields"),
            (quote!(enum A { B }), "named fields"),
            (quote!(struct A<T> { a: String, b: T }), "generic struct"),
            (quote!(struct A {}), "at least one field"),
            (quote!(struct A { a: Vec<String>, b: Vec<i32> }), "only one Vec field"),
            (quote!(struct A { #[arg(rest)] a: String, #[arg(rest)] b: String }), "only one rest-of-line"),
            (quote!(struct A { a: Vec<String>, #[arg(rest)] b: String }), "cannot be combined with a Vec"),
            (quote!(struct A { a: String, #[arg(name = "a")] b: String }), "duplicate argument name `a`"),
            (quote!(struct A { #[arg(alias = "B")] a: String, b: String }), "duplicate argument name `B`"),
            (quote!(struct A { #[arg(name = "A,B")] a: String }), "only letters, digits"),
            (quote!(struct A { #[arg(alias = "")] a: String }), "only letters, digits"),
            (quote!(struct A { #[arg(required)] a: Option<String> }), "cannot be required"),
            (quote!(struct A { #[arg(required)] a: bool }), "cannot be required"),
            (quote!(struct A { #[arg(required, default = "x")] a: String }), "required field has no default"),
            (quote!(struct A { #[arg(default = "x")] a: Option<String> }), "has no default"),
            (quote!(struct A { #[arg(default = 1)] a: Vec<i32> }), "has no default"),
            (quote!(struct A { #[arg(default = "x")] a: i32 }), "field's type"),
            (quote!(struct A { #[arg(default = 3000000000)] a: i32 }), "number too large"),
            (quote!(struct A { #[arg(default = -3000000000)] a: i32 }), "fit an i32"),
            (quote!(struct A { #[arg(default = 1.5)] a: i32 }), "literal"),
            (quote!(struct A { #[arg(default = "a\nb")] a: String }), "newline"),
            (quote!(struct A { #[arg(toggle)] a: String }), "toggle applies only"),
            (quote!(struct A { #[arg(keyword)] a: bool }), "always a keyword"),
            (quote!(struct A { #[arg(rest)] a: i32 }), "rest applies only"),
            (quote!(struct A { #[arg(rest, keyword)] a: String }), "cannot be a keyword"),
            (quote!(struct A { #[arg(default = true)] a: bool }), "switch is off unless given"),
            (quote!(struct A { #[arg(keyword, keyword)] a: String }), "duplicate `keyword`"),
            (quote!(struct A { #[arg(name = "X", name = "Y")] a: String }), "duplicate `name`"),
            (quote!(struct A { #[arg(default = 1, default = 2)] a: i32 }), "duplicate `default`"),
            (quote!(struct A { #[arg(bogus)] a: String }), "unknown `arg` key"),
            (quote!(struct A { #[arg(help = "x")] a: String }), "belongs on the struct"),
            (quote!(#[arg(bogus = "x")] struct A { a: String }), "expected help"),
            (quote!(#[arg(help = "a\0b")] struct A { a: String }), "NUL"),
        ];
        for (input, expected) in cases {
            let message = error(input.clone());
            assert!(message.contains(expected), "{input}: {message}");
        }
        let many: Vec<TokenStream> = (0..=MAX_OPTIONS).map(|index| {
            let ident = quote::format_ident!("a{index}");
            quote!(#ident: bool)
        }).collect();
        assert!(error(quote!(struct A { #(#many),* })).contains("at most 100"));
    }

    #[test]
    fn help_ends_with_a_newline() {
        let input: DeriveInput = syn::parse2(quote!(#[arg(help = "Copies files")] struct A { a: String })).unwrap();
        assert_eq!(parse(&input, "ReadArgs").unwrap().help.as_deref(), Some("Copies files\n"));
    }
}
