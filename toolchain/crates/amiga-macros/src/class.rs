//! `#[amiga_class]` and `#[amiga_datatype]`: BOOPSI class libraries.

use crate::library::parse_definition;
use proc_macro2::{Literal, Span, TokenStream};
use quote::{ToTokens, quote};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{
    Expr, ExprLit, Fields, FnArg, Ident, ImplItem, Item, ItemFn, ItemMod, Lit, LitByteStr, LitStr,
    Meta, ReturnType, Token, Type,
};

/// Which handler trait a class implements, from its superclass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Plain,
    Image,
    Gadget,
}

/// Kind and dependency library (opened before `MakeClass`) of a superclass:
/// a class in Intuition, or a public class from a file in `SYS:Classes`.
pub(crate) fn superclass(name: &LitStr) -> syn::Result<(Kind, Option<String>)> {
    let value = name.value();
    match value.as_str() {
        "rootclass" | "icclass" | "modelclass" | "pointerclass" => return Ok((Kind::Plain, None)),
        "imageclass" | "frameiclass" | "sysiclass" | "fillrectclass" | "itexticlass" => {
            return Ok((Kind::Image, None));
        }
        "gadgetclass" | "propgclass" | "strgclass" | "buttongclass" | "frbuttonclass"
        | "groupgclass" => return Ok((Kind::Gadget, None)),
        _ => {}
    }
    let file_name = value.is_ascii()
        && !value.bytes().any(|byte| byte == 0 || byte.is_ascii_whitespace() || matches!(byte, b'/' | b'\\' | b':'));
    match value.rsplit_once('.') {
        Some((stem, "image")) if file_name && !stem.is_empty() => Ok((Kind::Image, Some(format!("images/{value}")))),
        Some((stem, "gadget")) if file_name && !stem.is_empty() => Ok((Kind::Gadget, Some(format!("gadgets/{value}")))),
        Some((stem, "class")) if file_name && !stem.is_empty() => Ok((Kind::Plain, Some(value))),
        Some((_, "datatype")) => Err(syn::Error::new_spanned(name, "datatype classes use #[amiga_datatype]")),
        _ => Err(syn::Error::new_spanned(
            name,
            "unknown superclass: name an Intuition class such as \"imageclass\" or \"gadgetclass\", \
             or a public class file such as \"bevel.image\" or \"button.gadget\"",
        )),
    }
}

/// Splits macro arguments into the `name`, `version`, and `revision` that
/// `parse_definition` reads, and the `extra` keys, each at most once.
fn split(args: TokenStream, extra: &[&str], suffix: &str) -> syn::Result<((LitStr, u16, u16), Vec<Meta>)> {
    let mut definition = Punctuated::<Meta, Token![,]>::new();
    let mut others: Vec<Meta> = Vec::new();
    for meta in Punctuated::<Meta, Token![,]>::parse_terminated.parse2(args)? {
        let key = meta.path().get_ident().map(ToString::to_string).unwrap_or_default();
        if matches!(key.as_str(), "name" | "version" | "revision") {
            definition.push(meta);
        } else if extra.contains(&key.as_str()) && !others.iter().any(|other| other.path().is_ident(&key)) {
            others.push(meta);
        } else {
            return Err(syn::Error::new_spanned(
                meta.path(),
                format!("duplicate or unknown argument; expected name, version, revision, {}", extra.join(", ")),
            ));
        }
    }
    let parsed = parse_definition(definition.into_token_stream(), suffix)?;
    let definition = (parsed.name, parsed.version, parsed.revision);
    if definition.1 > 255 {
        // The ROMTag holds the version in a byte.
        return Err(syn::Error::new_spanned(&definition.0, "version must be at most 255"));
    }
    Ok((definition, others))
}

fn string(value: &Expr, message: &str) -> syn::Result<LitStr> {
    match value {
        Expr::Lit(ExprLit { lit: Lit::Str(text), .. }) => Ok(text.clone()),
        _ => Err(syn::Error::new_spanned(value, message)),
    }
}

fn c_string(value: &str) -> Literal {
    // Names are validated without NUL bytes before they get here.
    Literal::c_string(&std::ffi::CString::new(value).expect("name without NUL"))
}

/// Applicability letters of `#[attr]`: `i` (OM_NEW), `s` (OM_SET), `g`
/// (OM_GET), `u` (OM_UPDATE). Returns the runtime's INIT/SET/UPDATE mask and
/// whether the attribute is gettable.
pub(crate) fn applicability(letters: &Ident) -> syn::Result<(u8, bool)> {
    let mut mask = 0u8;
    for letter in letters.to_string().chars() {
        let bit = match letter {
            'i' => 1,
            's' => 2,
            'u' => 4,
            'g' => 8,
            _ => 0,
        };
        if bit == 0 || mask & bit != 0 {
            return Err(syn::Error::new_spanned(
                letters,
                "applicability is letters from i (OM_NEW), s (OM_SET), g (OM_GET), u (OM_UPDATE), each once",
            ));
        }
        mask |= bit;
    }
    Ok((mask & 7, mask & 8 != 0))
}

/// Removes a marker attribute such as `#[instance]`; true if it was there.
fn take_marker(attrs: &mut Vec<syn::Attribute>, name: &str) -> syn::Result<bool> {
    let count = attrs.iter().filter(|attr| attr.path().is_ident(name)).count();
    if let Some(attr) = attrs.iter().find(|attr| attr.path().is_ident(name)) {
        attr.meta.require_path_only()?;
        if count > 1 {
            return Err(syn::Error::new_spanned(attr, format!("duplicate #[{name}]")));
        }
    }
    attrs.retain(|attr| !attr.path().is_ident(name));
    Ok(count == 1)
}

/// One `#[attr(TAG, letters)]` field of the instance data.
struct Attribute {
    field: Ident,
    ty: Type,
    tag: Expr,
    mask: u8,
    get: bool,
}

/// One `#[method(ID)]` handler.
struct Method {
    id: Expr,
    handler: Ident,
    message: Option<Type>,
}

fn method(function: &mut syn::ImplItemFn) -> syn::Result<Option<Method>> {
    let Some(position) = function.attrs.iter().position(|attr| attr.path().is_ident("method")) else {
        return Ok(None);
    };
    let attr = function.attrs.remove(position);
    if function.attrs.iter().any(|attr| attr.path().is_ident("method")) {
        return Err(syn::Error::new_spanned(&function.sig.ident, "duplicate #[method]"));
    }
    let id: Expr = attr.parse_args()?;
    let signature = &function.sig;
    let wrong = || {
        syn::Error::new_spanned(
            signature,
            "a #[method] handler is a safe fn(&mut self) or fn(&mut self, message: &Message) returning a value",
        )
    };
    if signature.unsafety.is_some()
        || signature.asyncness.is_some()
        || signature.abi.is_some()
        || !signature.generics.params.is_empty()
        || signature.variadic.is_some()
        || signature.inputs.len() > 2
    {
        return Err(wrong());
    }
    let mut inputs = signature.inputs.iter();
    match inputs.next() {
        Some(FnArg::Receiver(receiver)) if receiver.reference.is_some() => {}
        _ => return Err(wrong()),
    }
    let message = match inputs.next() {
        None => None,
        Some(FnArg::Typed(argument)) => match &*argument.ty {
            Type::Reference(reference) if reference.mutability.is_none() => Some((*reference.elem).clone()),
            _ => return Err(wrong()),
        },
        Some(FnArg::Receiver(_)) => return Err(wrong()),
    };
    Ok(Some(Method { id, handler: signature.ident.clone(), message }))
}

/// `impl Message` for a `#[message]` struct: one data word per field.
fn message(item: &syn::ItemStruct) -> syn::Result<TokenStream> {
    if !item.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(&item.generics, "a #[message] struct cannot have generic parameters"));
    }
    let next = quote!(fields.next());
    let build = match &item.fields {
        Fields::Named(named) => {
            let names = named.named.iter().map(|field| &field.ident);
            quote!(Self { #(#names: #next),* })
        }
        Fields::Unnamed(unnamed) => {
            let values = unnamed.unnamed.iter().map(|_| &next);
            quote!(Self(#(#values),*))
        }
        Fields::Unit => quote!({ let _ = fields; Self }),
    };
    let ident = &item.ident;
    Ok(quote! {
        impl ::amiga::class::__private::Message for #ident {
            fn read(fields: &mut ::amiga::class::__private::Fields<'_>) -> Self {
                #build
            }
        }
    })
}

pub(crate) fn expand_class(args: TokenStream, input: TokenStream) -> syn::Result<TokenStream> {
    let ((name, version, revision), extras) = split(args, &["superclass", "public"], "")?;
    let mut superclass_name = None;
    let mut public = false;
    for meta in extras {
        match meta {
            Meta::Path(path) if path.is_ident("public") => public = true,
            Meta::NameValue(value) if value.path.is_ident("superclass") => {
                superclass_name = Some(string(&value.value, "superclass must be a class name string, such as \"imageclass\"")?);
            }
            other => {
                return Err(syn::Error::new_spanned(other, "write public without a value and superclass = \"name\""));
            }
        }
    }
    let superclass_name = superclass_name.ok_or_else(|| {
        syn::Error::new(Span::call_site(), "missing superclass, such as superclass = \"imageclass\"")
    })?;
    let (kind, dependency) = superclass(&superclass_name)?;
    let file = name.value();
    let fits = match file.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => match extension {
            "class" => true,
            "image" => kind == Kind::Image,
            "gadget" => kind == Kind::Gadget,
            _ => false,
        },
        _ => false,
    };
    if !fits {
        return Err(syn::Error::new_spanned(
            &name,
            "name a class NAME.class, an image class NAME.image, or a gadget class NAME.gadget",
        ));
    }

    let mut module: ItemMod = syn::parse2(input)?;
    let module_span = module.ident.span();
    let (_, items) = module
        .content
        .as_mut()
        .ok_or_else(|| syn::Error::new(module_span, "class module must be inline"))?;
    let mut instance = None;
    let mut attributes = Vec::new();
    let mut methods = Vec::new();
    let mut traits = Vec::new();
    let mut generated = Vec::new();
    for item in items.iter_mut() {
        match item {
            Item::Struct(item) => {
                let is_instance = take_marker(&mut item.attrs, "instance")?;
                if take_marker(&mut item.attrs, "message")? {
                    generated.push(message(item)?);
                }
                if !is_instance {
                    continue;
                }
                if instance.is_some() {
                    return Err(syn::Error::new_spanned(&item.ident, "a class has one #[instance] struct"));
                }
                if !item.generics.params.is_empty() {
                    return Err(syn::Error::new_spanned(
                        &item.generics,
                        "instance data must be 'static: remove its lifetime and type parameters",
                    ));
                }
                for field in item.fields.iter_mut() {
                    let Some(position) = field.attrs.iter().position(|attr| attr.path().is_ident("attr")) else {
                        continue;
                    };
                    let attr = field.attrs.remove(position);
                    let (tag, letters) = attr.parse_args_with(|input: syn::parse::ParseStream| {
                        let tag: Expr = input.parse()?;
                        input.parse::<Token![,]>()?;
                        let letters: Ident = input.parse()?;
                        Ok((tag, letters))
                    })?;
                    let (mask, get) = applicability(&letters)?;
                    let field_name = field.ident.clone().ok_or_else(|| {
                        syn::Error::new_spanned(&attr, "#[attr] needs a named field")
                    })?;
                    if field.attrs.iter().any(|attr| attr.path().is_ident("attr")) {
                        return Err(syn::Error::new_spanned(&field_name, "duplicate #[attr]"));
                    }
                    attributes.push(Attribute { field: field_name, ty: field.ty.clone(), tag, mask, get });
                }
                instance = Some(item.ident.clone());
            }
            Item::Impl(block) => {
                if let Some((_, path, _)) = &block.trait_ {
                    if let Some(segment) = path.segments.last() {
                        traits.push(segment.ident.clone());
                    }
                    continue;
                }
                for item in block.items.iter_mut() {
                    if let ImplItem::Fn(function) = item
                        && let Some(found) = method(function)?
                    {
                        methods.push(found);
                    }
                }
            }
            _ => {}
        }
    }
    let instance = instance.ok_or_else(|| {
        syn::Error::new(module_span, "class module needs one #[instance] struct for the instance data")
    })?;
    let (wanted, unwanted): (Option<&str>, &[&str]) = match kind {
        Kind::Plain => (None, &["Image", "Gadget"]),
        Kind::Image => (Some("Image"), &["Gadget"]),
        Kind::Gadget => (Some("Gadget"), &["Image"]),
    };
    if let Some(wrong) = traits.iter().find(|name| unwanted.contains(&name.to_string().as_str())) {
        return Err(syn::Error::new_spanned(
            wrong,
            format!("the superclass {} has no {wrong} handlers", superclass_name.value()),
        ));
    }

    let private = quote!(::amiga::class::__private);
    if let Some(wanted) = wanted
        && !traits.iter().any(|name| name == wanted)
    {
        let wanted = Ident::new(wanted, Span::call_site());
        generated.push(quote!(impl #private::#wanted for #instance {}));
    }
    let standard = match kind {
        Kind::Plain => quote!({ let _ = call; ::core::option::Option::None }),
        Kind::Image => quote!(#private::image(self, call)),
        Kind::Gadget => quote!(#private::gadget(self, call)),
    };
    let applied = attributes.iter().filter(|attribute| attribute.mask != 0).map(|attribute| {
        let Attribute { field, ty, tag, mask, .. } = attribute;
        quote! {
            if tag == (#tag) && when & #mask != 0 {
                self.#field = <#ty as #private::AttrValue>::from_data(data);
                return true;
            }
        }
    });
    let gotten = attributes.iter().filter(|attribute| attribute.get).map(|attribute| {
        let Attribute { field, tag, .. } = attribute;
        quote! {
            if tag == (#tag) {
                return ::core::option::Option::Some(#private::AttrValue::to_data(self.#field));
            }
        }
    });
    let handled = methods.iter().map(|method| {
        let Method { id, handler, message } = method;
        let call = match message {
            Some(message) => quote! {
                let message = <#message as #private::Message>::read(fields);
                Self::#handler(self, &message)
            },
            None => quote!(Self::#handler(self)),
        };
        quote! {
            if id == (#id) {
                let result = { #call };
                return ::core::option::Option::Some(#private::AttrValue::to_data(result));
            }
        }
    });
    let tags = attributes.iter().map(|attribute| &attribute.tag);
    let ids = methods.iter().map(|method| &method.id);
    let superclass_c = c_string(&superclass_name.value());
    let class_id = if public {
        let id = c_string(&file);
        quote!(::core::option::Option::Some(#id))
    } else {
        quote!(::core::option::Option::None)
    };
    let dependency = match dependency {
        Some(library) => {
            let library = c_string(&library);
            quote!(::core::option::Option::Some(#library))
        }
        None => quote!(::core::option::Option::None),
    };
    let gadget = kind == Kind::Gadget;
    let manifest = format!("NOVUS_CLASS_V1\0{file}\0{version}\0{revision}\0");
    let manifest_len = manifest.len();
    let manifest = LitByteStr::new(manifest.as_bytes(), name.span());
    generated.push(quote! {
        const _: () = #private::check::<#instance>(&[#(#tags),*], &[#(#ids),*]);

        impl #private::Definition for #instance {
            const SUPERCLASS: &'static ::core::ffi::CStr = #superclass_c;
            const CLASS_ID: ::core::option::Option<&'static ::core::ffi::CStr> = #class_id;
            const DEPENDENCY: ::core::option::Option<&'static ::core::ffi::CStr> = #dependency;
            const GADGET: bool = #gadget;

            fn apply(&mut self, when: u8, tag: u32, data: u32) -> bool {
                #(#applied)*
                let _ = (when, tag, data);
                false
            }

            fn get(&self, tag: u32) -> ::core::option::Option<u32> {
                #(#gotten)*
                let _ = tag;
                ::core::option::Option::None
            }

            fn method(&mut self, id: u32, fields: &mut #private::Fields<'_>) -> ::core::option::Option<u32> {
                #(#handled)*
                let _ = (id, fields);
                ::core::option::Option::None
            }

            fn standard(&mut self, call: &mut #private::Call<'_>) -> ::core::option::Option<u32> {
                #standard
            }
        }

        #[doc(hidden)]
        #[used]
        pub static __NOVUS_CLASS_ENTRY: #private::ClassEntry =
            #private::ClassEntry::of::<#private::Boopsi<#instance>>();

        #[doc(hidden)]
        #[used]
        pub static __NOVUS_CLASS_MANIFEST: [u8; #manifest_len] = *#manifest;
    });
    for tokens in generated {
        items.push(Item::Verbatim(tokens));
    }
    Ok(module.into_token_stream())
}

pub(crate) fn expand_datatype(args: TokenStream, input: TokenStream) -> syn::Result<TokenStream> {
    let ((name, version, revision), extras) = split(args, &["magic", "pattern"], ".datatype")?;
    let mut magic = None;
    let mut pattern = String::from("#?");
    for meta in extras {
        let Meta::NameValue(value) = &meta else {
            return Err(syn::Error::new_spanned(meta, "write magic = b\"...\" and pattern = \"...\""));
        };
        if value.path.is_ident("magic") {
            magic = Some(match &value.value {
                Expr::Lit(ExprLit { lit: Lit::ByteStr(bytes), .. }) => (bytes.value(), bytes.span()),
                Expr::Lit(ExprLit { lit: Lit::Str(text), .. }) => (text.value().into_bytes(), text.span()),
                other => return Err(syn::Error::new_spanned(other, "magic must be a byte string, such as b\"qoif\"")),
            });
        } else {
            let text = string(&value.value, "pattern must be an AmigaDOS pattern string, such as \"#?.qoi\"")?;
            pattern = text.value();
            if pattern.is_empty() || !pattern.is_ascii() || pattern.contains('\0') {
                return Err(syn::Error::new_spanned(text, "pattern must be nonempty ASCII without NUL"));
            }
        }
    }
    let (magic, magic_span) = magic.ok_or_else(|| {
        syn::Error::new(
            Span::call_site(),
            "datatype needs a recognizer: magic = b\"...\", the bytes its files start with",
        )
    })?;
    if magic.is_empty() || magic.len() > 64 {
        return Err(syn::Error::new(magic_span, "magic must be 1 to 64 bytes"));
    }
    let function: ItemFn = syn::parse2(input)?;
    let signature = &function.sig;
    if signature.unsafety.is_some()
        || signature.asyncness.is_some()
        || signature.constness.is_some()
        || signature.abi.is_some()
        || !signature.generics.params.is_empty()
        || signature.variadic.is_some()
        || signature.inputs.len() != 2
        || matches!(signature.output, ReturnType::Default)
    {
        return Err(syn::Error::new_spanned(
            signature,
            "a datatype decoder is a safe fn(&mut File, &mut Picture) -> Result<(), Error>",
        ));
    }
    let decoder = &signature.ident;
    let file = name.value();
    let magic_hex: String = magic.iter().map(|byte| format!("{byte:02x}")).collect();
    let manifest = format!("NOVUS_DATATYPE_V1\0{file}\0{version}\0{revision}\0{magic_hex}\0{pattern}\0");
    let manifest_len = manifest.len();
    let manifest = LitByteStr::new(manifest.as_bytes(), name.span());
    let class_id = c_string(&file);
    let private = quote!(::amiga::datatype::__private);
    Ok(quote! {
        #function

        #[doc(hidden)]
        pub struct __NovusDatatype;

        impl #private::Decode for __NovusDatatype {
            const CLASS_ID: &'static ::core::ffi::CStr = #class_id;

            fn decode(
                file: &mut #private::File<'_>,
                picture: &mut #private::Picture<'_>,
            ) -> ::core::result::Result<(), #private::Error> {
                #decoder(file, picture)
            }
        }

        #[doc(hidden)]
        #[used]
        pub static __NOVUS_CLASS_ENTRY: ::amiga::class::__private::ClassEntry =
            ::amiga::class::__private::ClassEntry::of::<#private::Datatype<__NovusDatatype>>();

        #[doc(hidden)]
        #[used]
        pub static __NOVUS_DATATYPE_MANIFEST: [u8; #manifest_len] = *#manifest;
    })
}

#[cfg(test)]
mod tests {
    use super::{Kind, applicability, expand_class, expand_datatype, superclass};
    use proc_macro2::{Span, TokenStream, TokenTree};
    use quote::quote;
    use syn::{Ident, LitByteStr, LitStr};

    /// Whether the output holds the byte string `bytes`, as a manifest.
    fn has_bytes(output: &str, bytes: &[u8]) -> bool {
        fn walk(tokens: TokenStream, bytes: &[u8]) -> bool {
            tokens.into_iter().any(|token| match token {
                TokenTree::Group(group) => walk(group.stream(), bytes),
                TokenTree::Literal(literal) => {
                    syn::parse_str::<LitByteStr>(&literal.to_string()).is_ok_and(|text| text.value() == bytes)
                }
                _ => false,
            })
        }
        walk(output.parse().unwrap(), bytes)
    }

    fn kind(name: &str) -> syn::Result<(Kind, Option<String>)> {
        superclass(&LitStr::new(name, Span::call_site()))
    }

    fn letters(text: &str) -> syn::Result<(u8, bool)> {
        applicability(&Ident::new(text, Span::call_site()))
    }

    fn class(args: TokenStream, body: TokenStream) -> Result<String, String> {
        expand_class(args, body).map(|tokens| tokens.to_string()).map_err(|error| error.to_string())
    }

    fn stub() -> TokenStream {
        quote!(mod stub {
            #[instance]
            pub struct Stub {
                #[attr(0x8550_0001, isg)]
                pen: u8,
            }
            impl Class for Stub { fn new() -> Option<Self> { None } }
        })
    }

    #[test]
    fn classifies_superclasses() {
        assert_eq!(kind("imageclass").unwrap(), (Kind::Image, None));
        assert_eq!(kind("frbuttonclass").unwrap(), (Kind::Gadget, None));
        assert_eq!(kind("modelclass").unwrap(), (Kind::Plain, None));
        assert_eq!(kind("bevel.image").unwrap(), (Kind::Image, Some("images/bevel.image".into())));
        assert_eq!(kind("button.gadget").unwrap(), (Kind::Gadget, Some("gadgets/button.gadget".into())));
        assert_eq!(kind("window.class").unwrap(), (Kind::Plain, Some("window.class".into())));
        for unknown in ["widgetclass", "gadgets/button.gadget", ".image", "a b.image", "x.library", ""] {
            assert!(kind(unknown).unwrap_err().to_string().contains("unknown superclass"), "{unknown}");
        }
        assert!(kind("picture.datatype").unwrap_err().to_string().contains("#[amiga_datatype]"));
    }

    #[test]
    fn parses_applicability() {
        assert_eq!(letters("isgu").unwrap(), (7, true));
        assert_eq!(letters("g").unwrap(), (0, true));
        assert_eq!(letters("si").unwrap(), (3, false));
        assert_eq!(letters("u").unwrap(), (4, false));
        for bad in ["isgg", "x", "iS", "ii"] {
            assert!(letters(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn generates_class_definition() {
        let output = class(
            quote!(name = "stub.image", version = 3, revision = 7, superclass = "imageclass", public),
            stub(),
        )
        .unwrap();
        assert!(has_bytes(&output, b"NOVUS_CLASS_V1\0stub.image\03\07\0"), "{output}");
        assert!(output.contains("__NOVUS_CLASS_ENTRY"));
        assert!(output.contains("Some (c\"stub.image\")"), "public class ID: {output}");
        assert!(output.contains("Image for Stub { }"), "{output}");
        let private = class(quote!(name = "stub.class", version = 1, revision = 0, superclass = "rootclass"), stub()).unwrap();
        assert!(!private.contains("Some (c\"stub.class\")"), "{private}");
        assert!(!private.contains("Image for Stub"));
    }

    #[test]
    fn rejects_bad_classes() {
        let cases = [
            (quote!(name = "stub.image", version = 1, revision = 0), "missing superclass"),
            (quote!(name = "stub.gadget", version = 1, revision = 0, superclass = "imageclass"), "NAME.gadget"),
            (quote!(name = "stub", version = 1, revision = 0, superclass = "imageclass"), "NAME.class"),
            (quote!(name = "stub.image", version = 256, revision = 0, superclass = "imageclass"), "at most 255"),
            (quote!(name = "stub.image", version = 1, revision = 0, superclass = "imageclass", public, public), "duplicate or unknown"),
            (quote!(name = "stub.image", version = 1, revision = 0, superclass = "imageclass", public = true), "write public"),
        ];
        for (args, message) in cases {
            let error = class(args, stub()).unwrap_err();
            assert!(error.contains(message), "{message}: {error}");
        }
        let args = || quote!(name = "stub.image", version = 1, revision = 0, superclass = "imageclass");
        let bodies = [
            (quote!(mod stub { pub struct Stub; }), "needs one #[instance]"),
            (quote!(mod stub { #[instance] pub struct A; #[instance] pub struct B; }), "one #[instance]"),
            (quote!(mod stub { #[instance] pub struct A<T>(T); }), "must be 'static"),
            (quote!(mod stub;), "must be inline"),
            (quote!(mod stub { #[instance] pub struct A; impl Gadget for A {} }), "no Gadget handlers"),
            (quote!(mod stub { #[instance] pub struct A { #[attr(0x8000_0001, isx)] x: u8 } }), "applicability"),
            (quote!(mod stub { #[instance] pub struct A(#[attr(0x8000_0001, g)] u8); }), "named field"),
            (quote!(mod stub { #[instance] pub struct A; impl A { #[method(1)] fn f(self) -> u32 { 0 } } }), "#[method] handler"),
            (quote!(mod stub { #[instance] pub struct A; impl A { #[method(1)] fn f<T>(&mut self) -> u32 { 0 } } }), "#[method] handler"),
            (quote!(mod stub { #[instance] pub struct A; #[message] pub struct M<T>(T); }), "generic parameters"),
        ];
        for (body, message) in bodies {
            let error = class(args(), body).unwrap_err();
            assert!(error.contains(message), "{message}: {error}");
        }
    }

    fn datatype(args: TokenStream) -> Result<String, String> {
        let body = quote!(pub fn decode(file: &mut File<'_>, picture: &mut Picture<'_>) -> Result<(), Error> { Ok(()) });
        expand_datatype(args, body).map(|tokens| tokens.to_string()).map_err(|error| error.to_string())
    }

    #[test]
    fn generates_datatype_manifest() {
        let output = datatype(quote!(name = "qoi.datatype", version = 2, revision = 1, magic = b"qo\0f", pattern = "#?.qoi")).unwrap();
        assert!(has_bytes(&output, b"NOVUS_DATATYPE_V1\0qoi.datatype\02\01\0716f0066\0#?.qoi\0"), "{output}");
        assert!(output.contains("c\"qoi.datatype\""));
        let default = datatype(quote!(name = "x.datatype", version = 1, revision = 0, magic = "AB")).unwrap();
        assert!(has_bytes(&default, b"NOVUS_DATATYPE_V1\0x.datatype\01\00\04142\0#?\0"), "{default}");
    }

    #[test]
    fn rejects_bad_datatypes() {
        let cases = [
            (quote!(name = "x.datatype", version = 1, revision = 0), "needs a recognizer"),
            (quote!(name = "x.datatype", version = 1, revision = 0, magic = b""), "1 to 64 bytes"),
            (quote!(name = "x.datatype", version = 1, revision = 0, magic = 7), "byte string"),
            (quote!(name = "x.datatype", version = 1, revision = 0, magic = b"A", pattern = ""), "nonempty ASCII"),
            (quote!(name = "x.class", version = 1, revision = 0, magic = b"A"), ".datatype filename"),
            (quote!(name = "x.datatype", version = 1, revision = 0, magic = b"A", superclass = "x"), "duplicate or unknown"),
        ];
        for (args, message) in cases {
            let error = datatype(args).unwrap_err();
            assert!(error.contains(message), "{message}: {error}");
        }
        let long = LitStr::new(&"x".repeat(65), Span::call_site());
        assert!(datatype(quote!(name = "x.datatype", version = 1, revision = 0, magic = #long)).unwrap_err().contains("1 to 64"));
        let unsafe_fn = quote!(pub unsafe fn decode(file: &mut File<'_>, picture: &mut Picture<'_>) -> Result<(), Error> { Ok(()) });
        let error = expand_datatype(quote!(name = "x.datatype", version = 1, revision = 0, magic = b"A"), unsafe_fn).unwrap_err();
        assert!(error.to_string().contains("safe fn"));
    }
}
