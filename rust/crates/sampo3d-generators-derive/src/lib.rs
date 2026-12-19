// SPDX-License-Identifier: MPL-2.0
//! `#[derive(Generator)]` and `#[derive(SettingEnum)]` for `sampo3d-generators`.
//!
//! The derive only reads attributes and writes descriptions; the manifest and the validation are
//! ordinary code in `sampo3d-generators`, built from those descriptions. What it can check
//! from the source it checks at compile time: attribute names, units, kinds, context keys,
//! groups, string lengths, the settings limit and `visible_when`'s three forms.
#![deny(missing_docs)]

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote, quote_spanned};
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, ExprArray, ExprLit, ExprRange, ExprUnary, Fields,
    Lit, LitStr, RangeLimits, Result, Type, UnOp, parse_macro_input,
};

const UNITS: [&str; 3] = ["mm", "deg", "percent"];
const KINDS: [&str; 4] = ["font", "image", "color", "printer-axis"];
const CONTEXT_KEYS: [(&str, &str); 5] = [
    ("printer.bed", "PrinterBed"),
    ("printer.nozzle", "PrinterNozzle"),
    ("printer.fit_clearance", "PrinterFitClearance"),
    ("printer.layer_height", "PrinterLayerHeight"),
    ("preferences.material", "PreferencesMaterial"),
];
const MAX_SETTINGS: usize = 48;
const MAX_STRING_LENGTH: u64 = 200;

/// Describes a settings struct as a generator. See `sampo3d-generators` for the attributes.
#[proc_macro_derive(Generator, attributes(generator, setting))]
pub fn derive_generator(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    generator(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// Makes a unit-only enum a setting type: its variants are the options, `snake_case` unless
/// `#[setting(value = "…")]` says otherwise, titled from their names unless
/// `#[setting(title = "…")]` does.
#[proc_macro_derive(SettingEnum, attributes(setting))]
pub fn derive_setting_enum(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    setting_enum(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

// MARK: - Generator

#[derive(Default)]
struct GeneratorAttrs {
    id: Option<LitStr>,
    version: Option<syn::LitInt>,
    core: Option<LitStr>,
    title: Option<LitStr>,
    summary: Option<LitStr>,
    category: Option<LitStr>,
    keywords: Vec<LitStr>,
    groups: Vec<(LitStr, LitStr, bool)>,
    outputs: Vec<(LitStr, LitStr)>,
    printing: Vec<(String, LitStr)>,
    presets: Vec<(LitStr, LitStr, LitStr)>,
}

struct Field {
    ident: syn::Ident,
    ty: Type,
    attrs: SettingAttrs,
    description: Option<String>,
}

#[derive(Default)]
struct SettingAttrs {
    group: Option<LitStr>,
    title: Option<LitStr>,
    unit: Option<LitStr>,
    kind: Option<LitStr>,
    range: Option<(Option<Expr>, Option<Expr>)>,
    step: Option<Expr>,
    default: Option<Expr>,
    length: Option<(Option<Expr>, Option<Expr>)>,
    default_from: Option<LitStr>,
    advanced: bool,
    required: bool,
    visible_when: Option<LitStr>,
    enum_titles: Option<Vec<LitStr>>,
}

fn generator(input: &DeriveInput) -> Result<TokenStream2> {
    let name = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &input.generics,
            "a generator can't be generic",
        ));
    }
    let Data::Struct(data) = &input.data else {
        return Err(Error::new_spanned(
            name,
            "Generator derives only on a struct",
        ));
    };
    let Fields::Named(named) = &data.fields else {
        return Err(Error::new_spanned(
            name,
            "a generator's settings are named fields",
        ));
    };
    let attrs = generator_attrs(&input.attrs, name.span())?;
    let mut fields = Vec::new();
    for f in &named.named {
        fields.push(Field {
            ident: f.ident.clone().expect("named field"),
            ty: f.ty.clone(),
            attrs: setting_attrs(&f.attrs)?,
            description: doc_text(&f.attrs),
        });
    }
    if fields.len() > MAX_SETTINGS {
        return Err(Error::new_spanned(
            name,
            format!("a generator has at most {MAX_SETTINGS} settings"),
        ));
    }
    for f in &fields {
        check_field(f, &fields, &attrs)?;
    }

    let id = attrs.id.as_ref().expect("checked");
    let version = attrs.version.as_ref().expect("checked");
    let core = attrs.core.as_ref().expect("checked");
    let title = attrs.title.as_ref().expect("checked");
    let category = attrs.category.as_ref().expect("checked");
    let summary = match (&attrs.summary, doc_text(&input.attrs)) {
        (Some(s), _) => quote!(Some(#s)),
        (None, Some(doc)) => quote!(Some(#doc)),
        (None, None) => {
            return Err(Error::new_spanned(
                name,
                "a generator needs a summary: a doc comment on the struct or \
                 #[generator(summary = \"…\")]",
            ));
        }
    };
    let keywords = &attrs.keywords;
    let groups = attrs.groups.iter().map(|(id, title, advanced)| {
        quote!(::sampo3d_generators::Group { id: #id, title: #title, advanced: #advanced })
    });
    let outputs = attrs
        .outputs
        .iter()
        .map(|(id, title)| quote!(::sampo3d_generators::Output { id: #id, title: #title }));
    let printing = attrs.printing.iter().map(|(k, v)| quote!((#k, #v)));
    let presets = attrs.presets.iter().map(|(id, title, values)| {
        quote!(::sampo3d_generators::Preset {
            id: #id,
            title: #title,
            values: ::sampo3d_generators::serde_json::from_str(#values)
                .unwrap_or(::sampo3d_generators::serde_json::Value::Null),
        })
    });

    let specs = fields.iter().map(|f| spec(f, &fields));
    let idents: Vec<_> = fields.iter().map(|f| &f.ident).collect();
    let locals: Vec<_> = fields
        .iter()
        .map(|f| syn::Ident::new(&format!("__setting_{}", f.ident), f.ident.span()))
        .collect();
    let keys: Vec<String> = fields.iter().map(|f| f.ident.to_string()).collect();
    let types: Vec<_> = fields.iter().map(|f| &f.ty).collect();

    Ok(quote! {
        impl ::sampo3d_generators::Generator for #name {
            fn info() -> ::sampo3d_generators::GeneratorInfo {
                ::sampo3d_generators::GeneratorInfo {
                    id: #id,
                    version: #version,
                    core: #core,
                    title: #title,
                    summary: #summary,
                    category: #category,
                    keywords: ::std::vec![#(#keywords),*],
                    groups: ::std::vec![#(#groups),*],
                    outputs: ::std::vec![#(#outputs),*],
                    printing: ::std::vec![#(#printing),*],
                    presets: ::std::vec![#(#presets),*],
                }
            }

            fn settings() -> ::std::vec::Vec<::sampo3d_generators::SettingSpec> {
                ::std::vec![#(#specs),*]
            }

            fn from_values(
                __values: &::sampo3d_generators::serde_json::Value,
                __cx: &::sampo3d_generators::Context,
            ) -> ::std::result::Result<Self, ::std::vec::Vec<::sampo3d_generators::Finding>> {
                let __specs = <Self as ::sampo3d_generators::Generator>::settings();
                let __resolved =
                    ::sampo3d_generators::settings::resolve(&__specs, __values, __cx)?;
                let mut __errors = ::std::vec::Vec::new();
                #(
                    let #locals = match ::sampo3d_generators::settings::take::<#types>(
                        &__resolved, #keys,
                    ) {
                        ::std::result::Result::Ok(v) => ::std::option::Option::Some(v),
                        ::std::result::Result::Err(e) => {
                            __errors.push(e);
                            ::std::option::Option::None
                        }
                    };
                )*
                #(
                    let ::std::option::Option::Some(#locals) = #locals else {
                        return ::std::result::Result::Err(__errors);
                    };
                )*
                ::std::result::Result::Ok(Self { #(#idents: #locals),* })
            }

            fn to_values(&self) -> ::sampo3d_generators::serde_json::Value {
                let mut __map = ::sampo3d_generators::serde_json::Map::new();
                #(
                    __map.insert(
                        ::std::string::String::from(#keys),
                        ::sampo3d_generators::SettingValue::to_setting(&self.#idents),
                    );
                )*
                ::sampo3d_generators::serde_json::Value::Object(__map)
            }
        }
    })
}

fn generator_attrs(attrs: &[Attribute], span: Span) -> Result<GeneratorAttrs> {
    let mut g = GeneratorAttrs::default();
    for attr in attrs.iter().filter(|a| a.path().is_ident("generator")) {
        attr.parse_nested_meta(|meta| {
            let key = meta
                .path
                .get_ident()
                .map(ToString::to_string)
                .unwrap_or_default();
            match key.as_str() {
                "id" => g.id = Some(meta.value()?.parse()?),
                "version" => g.version = Some(meta.value()?.parse()?),
                "core" => g.core = Some(meta.value()?.parse()?),
                "title" => g.title = Some(meta.value()?.parse()?),
                "summary" => g.summary = Some(meta.value()?.parse()?),
                "category" => g.category = Some(meta.value()?.parse()?),
                "keywords" => g.keywords = strings(&meta.value()?.parse()?)?,
                "group" => {
                    let (mut id, mut title, mut advanced) = (None, None, false);
                    meta.parse_nested_meta(|inner| {
                        if inner.path.is_ident("id") {
                            id = Some(inner.value()?.parse::<LitStr>()?);
                        } else if inner.path.is_ident("title") {
                            title = Some(inner.value()?.parse::<LitStr>()?);
                        } else if inner.path.is_ident("advanced") {
                            advanced = true;
                        } else {
                            return Err(inner.error("a group takes id, title and advanced"));
                        }
                        Ok(())
                    })?;
                    match (id, title) {
                        (Some(id), Some(title)) => g.groups.push((id, title, advanced)),
                        _ => return Err(meta.error("a group needs an id and a title")),
                    }
                }
                "output" => {
                    let (mut id, mut title) = (None, None);
                    meta.parse_nested_meta(|inner| {
                        if inner.path.is_ident("id") {
                            id = Some(inner.value()?.parse::<LitStr>()?);
                        } else if inner.path.is_ident("title") {
                            title = Some(inner.value()?.parse::<LitStr>()?);
                        } else {
                            return Err(inner.error("an output takes id and title"));
                        }
                        Ok(())
                    })?;
                    match (id, title) {
                        (Some(id), Some(title)) => g.outputs.push((id, title)),
                        _ => return Err(meta.error("an output needs an id and a title")),
                    }
                }
                "printing" => {
                    meta.parse_nested_meta(|inner| {
                        let Some(k) = inner.path.get_ident() else {
                            return Err(inner.error("printing takes key = \"value\" pairs"));
                        };
                        let k = camel_case(&k.to_string());
                        g.printing.push((k, inner.value()?.parse::<LitStr>()?));
                        Ok(())
                    })?;
                }
                "preset" => {
                    let (mut id, mut title, mut values) = (None, None, None);
                    meta.parse_nested_meta(|inner| {
                        if inner.path.is_ident("id") {
                            id = Some(inner.value()?.parse::<LitStr>()?);
                        } else if inner.path.is_ident("title") {
                            title = Some(inner.value()?.parse::<LitStr>()?);
                        } else if inner.path.is_ident("values") {
                            values = Some(inner.value()?.parse::<LitStr>()?);
                        } else {
                            return Err(inner.error("a preset takes id, title and values"));
                        }
                        Ok(())
                    })?;
                    match (id, title, values) {
                        (Some(id), Some(title), Some(values)) => {
                            g.presets.push((id, title, values))
                        }
                        _ => {
                            return Err(meta.error(
                                "a preset needs an id, a title and values (a JSON object)",
                            ));
                        }
                    }
                }
                _ => {
                    return Err(meta.error(
                        "unknown generator attribute; expected id, version, core, title, \
                         summary, category, keywords, group, output, printing or preset",
                    ));
                }
            }
            Ok(())
        })?;
    }
    let missing = [
        ("id", g.id.is_none()),
        ("version", g.version.is_none()),
        ("core", g.core.is_none()),
        ("title", g.title.is_none()),
        ("category", g.category.is_none()),
    ];
    if let Some((name, _)) = missing.iter().find(|(_, m)| *m) {
        return Err(Error::new(
            span,
            format!("#[generator(...)] needs `{name}`"),
        ));
    }
    if g.outputs.is_empty() {
        return Err(Error::new(
            span,
            "#[generator(...)] needs at least one output(id = …, title = …)",
        ));
    }
    let id = g.id.as_ref().expect("checked");
    let text = id.value();
    if text.is_empty()
        || !text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(Error::new_spanned(
            id,
            "a generator id is lowercase words joined by hyphens",
        ));
    }
    Ok(g)
}

fn setting_attrs(attrs: &[Attribute]) -> Result<SettingAttrs> {
    let mut s = SettingAttrs::default();
    for attr in attrs.iter().filter(|a| a.path().is_ident("setting")) {
        attr.parse_nested_meta(|meta| {
            let key = meta
                .path
                .get_ident()
                .map(ToString::to_string)
                .unwrap_or_default();
            match key.as_str() {
                "group" => s.group = Some(meta.value()?.parse()?),
                "title" => s.title = Some(meta.value()?.parse()?),
                "unit" => s.unit = Some(meta.value()?.parse()?),
                "kind" => s.kind = Some(meta.value()?.parse()?),
                "range" => s.range = Some(range(&meta.value()?.parse()?)?),
                "length" => s.length = Some(range(&meta.value()?.parse()?)?),
                "step" => s.step = Some(number(meta.value()?.parse()?)?),
                "default" => s.default = Some(literal(meta.value()?.parse()?)?),
                "default_from" => s.default_from = Some(meta.value()?.parse()?),
                "visible_when" => s.visible_when = Some(meta.value()?.parse()?),
                "enum_titles" => s.enum_titles = Some(strings(&meta.value()?.parse()?)?),
                "advanced" => s.advanced = true,
                "required" => s.required = true,
                _ => {
                    return Err(meta.error(
                        "unknown setting attribute; expected group, title, unit, kind, range, \
                         step, default, length, default_from, advanced, required, visible_when \
                         or enum_titles",
                    ));
                }
            }
            Ok(())
        })?;
    }
    Ok(s)
}

/// What a field's type is, read from its last path segment.
#[derive(Clone, Copy, PartialEq)]
enum TypeClass {
    Number,
    Bool,
    Text,
    /// Anything else, such as an enum with `#[derive(SettingEnum)]`.
    Other,
}

fn type_class(ty: &Type) -> TypeClass {
    match type_name(ty).as_deref() {
        Some("f32" | "f64" | "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64") => {
            TypeClass::Number
        }
        Some("bool") => TypeClass::Bool,
        Some("String") => TypeClass::Text,
        _ => TypeClass::Other,
    }
}

fn check_field(f: &Field, fields: &[Field], g: &GeneratorAttrs) -> Result<()> {
    let a = &f.attrs;
    let class = type_class(&f.ty);
    let refuse = |what: &str, wants: &str| {
        Err(Error::new_spanned(
            &f.ty,
            format!("`{what}` needs {wants}; `{}` isn't", f.ident),
        ))
    };
    if class != TypeClass::Number {
        if a.range.is_some() {
            return refuse("range", "a number setting (f32, f64 or an integer)");
        }
        if a.step.is_some() {
            return refuse("step", "a number setting (f32, f64 or an integer)");
        }
        if a.unit.is_some() {
            return refuse("unit", "a number setting (f32, f64 or an integer)");
        }
    }
    if class != TypeClass::Text && a.length.is_some() {
        return refuse("length", "a String setting");
    }
    if matches!(class, TypeClass::Number | TypeClass::Bool) && a.kind.is_some() {
        return refuse("kind", "a String or enum setting");
    }
    if class != TypeClass::Other && a.enum_titles.is_some() {
        return refuse("enum_titles", "an enum setting");
    }
    if let (Some(key), None) = (&a.default_from, &a.default) {
        return Err(Error::new_spanned(
            key,
            "default_from needs a default too, for when there's no printer",
        ));
    }
    if let Some(unit) = &a.unit {
        if !UNITS.contains(&unit.value().as_str()) {
            return Err(Error::new_spanned(unit, "unit is mm, deg or percent"));
        }
    }
    if let Some(kind) = &a.kind {
        if !KINDS.contains(&kind.value().as_str()) {
            return Err(Error::new_spanned(
                kind,
                "kind is font, image, color or printer-axis",
            ));
        }
    }
    if let Some(key) = &a.default_from {
        if !CONTEXT_KEYS.iter().any(|(k, _)| *k == key.value()) {
            return Err(Error::new_spanned(
                key,
                "default_from is printer.bed, printer.nozzle, printer.fit_clearance, \
                 printer.layer_height or preferences.material",
            ));
        }
    }
    if let Some(group) = &a.group {
        if !g
            .groups
            .iter()
            .any(|(id, _, _)| id.value() == group.value())
        {
            return Err(Error::new_spanned(
                group,
                "no such group; declare it with #[generator(group(id = …, title = …))]",
            ));
        }
    }
    if let Some((_, Some(max))) = &a.length {
        let n = int_value(max)?;
        if n > MAX_STRING_LENGTH {
            return Err(Error::new_spanned(
                max,
                format!("strings are at most {MAX_STRING_LENGTH} characters"),
            ));
        }
    }
    if let Some(when) = &a.visible_when {
        parse_visible_when(when, f, fields)?;
    }
    Ok(())
}

fn spec(f: &Field, fields: &[Field]) -> TokenStream2 {
    let a = &f.attrs;
    let ty = &f.ty;
    let id = f.ident.to_string();
    let title = a
        .title
        .as_ref()
        .map(LitStr::value)
        .unwrap_or_else(|| title_case_words(&id));
    let opt_str = |s: &Option<LitStr>| match s {
        Some(s) => quote!(::std::option::Option::Some(#s)),
        None => quote!(::std::option::Option::None),
    };
    let opt_f64 = |e: Option<&Expr>| match e {
        Some(e) => quote!(::std::option::Option::Some((#e) as f64)),
        None => quote!(::std::option::Option::None),
    };
    let opt_u32 = |e: Option<&Expr>| match e {
        Some(e) => quote!(::std::option::Option::Some((#e) as u32)),
        None => quote!(::std::option::Option::None),
    };
    let description = match &f.description {
        Some(d) => quote!(::std::option::Option::Some(#d)),
        None => quote!(::std::option::Option::None),
    };
    let group = opt_str(&a.group);
    let unit = opt_str(&a.unit);
    let kind = opt_str(&a.kind);
    let (min, max) = a.range.clone().unwrap_or((None, None));
    let minimum = opt_f64(min.as_ref());
    let maximum = opt_f64(max.as_ref());
    let step = opt_f64(a.step.as_ref());
    let (min_len, max_len) = a.length.clone().unwrap_or((None, None));
    let min_length = opt_u32(min_len.as_ref());
    let max_length = opt_u32(max_len.as_ref());
    let default = match &a.default {
        Some(e) => quote!(::std::option::Option::Some(
            ::sampo3d_generators::settings::default_value::<#ty>(
                ::sampo3d_generators::serde_json::Value::from(#e)
            )
        )),
        None => quote!(::std::option::Option::None),
    };
    let default_from = match &a.default_from {
        Some(key) => {
            let variant = CONTEXT_KEYS
                .iter()
                .find(|(k, _)| *k == key.value())
                .map(|(_, v)| syn::Ident::new(v, key.span()))
                .expect("checked");
            quote!(::std::option::Option::Some(::sampo3d_generators::ContextKey::#variant))
        }
        None => quote!(::std::option::Option::None),
    };
    let advanced = a.advanced;
    let required = a.required;
    let visible_when = match &a.visible_when {
        Some(when) => {
            let condition = parse_visible_when(when, f, fields).expect("checked");
            quote!(::std::option::Option::Some(#condition))
        }
        None => quote!(::std::option::Option::None),
    };
    let enum_titles = match &a.enum_titles {
        Some(t) => quote!(::std::option::Option::Some(::std::vec![#(#t),*])),
        None => quote!(::std::option::Option::None),
    };
    quote_spanned! {f.ident.span()=>
        ::sampo3d_generators::SettingSpec {
            description: #description,
            group: #group,
            unit: #unit,
            kind: #kind,
            minimum: #minimum,
            maximum: #maximum,
            step: #step,
            min_length: #min_length,
            max_length: #max_length,
            default: #default,
            default_from: #default_from,
            advanced: #advanced,
            required: #required,
            visible_when: #visible_when,
            enum_titles: #enum_titles,
            ..::sampo3d_generators::SettingSpec::new(
                #id,
                #title,
                <#ty as ::sampo3d_generators::SettingValue>::setting_type(),
            )
        }
    }
}

/// `field == value`, `field != value` or `field` (a boolean), as a `VisibleWhen`.
fn parse_visible_when(lit: &LitStr, this: &Field, fields: &[Field]) -> Result<TokenStream2> {
    let text = lit.value();
    let error = |m: &str| Error::new_spanned(lit, m);
    let form_error = "visible_when is `field == value`, `field != value` or `field` (a boolean)";
    let target = |name: &str| -> Result<&Field> {
        if name == this.ident.to_string().as_str() {
            return Err(error("visible_when can't name its own setting"));
        }
        fields
            .iter()
            .find(|f| f.ident == name)
            .ok_or_else(|| error(&format!("visible_when names no setting `{name}`")))
    };
    let (op, parts) = if let Some((l, r)) = text.split_once("==") {
        ("==", Some((l.trim(), r.trim())))
    } else if let Some((l, r)) = text.split_once("!=") {
        ("!=", Some((l.trim(), r.trim())))
    } else {
        ("", None)
    };
    let Some((name, value)) = parts else {
        let name = text.trim();
        if !is_ident(name) {
            return Err(error(form_error));
        }
        let field = target(name)?;
        if type_name(&field.ty).as_deref() != Some("bool") {
            return Err(error("visible_when `field` alone needs a bool setting"));
        }
        return Ok(quote!(::sampo3d_generators::VisibleWhen::IsTrue(#name)));
    };
    if !is_ident(name) || value.is_empty() {
        return Err(error(form_error));
    }
    let field = target(name)?;
    let json = if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        if inner.contains(['"', '\\']) {
            return Err(error(
                "visible_when's quoted value can't hold quotes or backslashes",
            ));
        }
        format!("\"{inner}\"")
    } else if value == "true" || value == "false" {
        value.to_owned()
    } else if let Ok(n) = value.parse::<i64>() {
        n.to_string()
    } else if let Some(n) = value.parse::<f64>().ok().filter(|n| n.is_finite()) {
        format!("{n:?}")
    } else if value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        format!("\"{value}\"")
    } else {
        return Err(error(form_error));
    };
    let ty = type_name(&field.ty).unwrap_or_default();
    let numeric = [
        "f32", "f64", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64",
    ]
    .contains(&ty.as_str());
    let is_bool = json == "true" || json == "false";
    let is_string = json.starts_with('"');
    if ty == "bool" && !is_bool {
        return Err(error(
            "this setting is a bool: compare it with true or false",
        ));
    }
    if numeric && (is_bool || is_string) {
        return Err(error("this setting is a number: compare it with a number"));
    }
    if ty == "String" && !is_string {
        return Err(error(
            "this setting is a string: compare it with a quoted string",
        ));
    }
    let value = quote!(::sampo3d_generators::serde_json::from_str(#json)
        .unwrap_or(::sampo3d_generators::serde_json::Value::Null));
    Ok(if op == "==" {
        quote!(::sampo3d_generators::VisibleWhen::Equals(#name, #value))
    } else {
        quote!(::sampo3d_generators::VisibleWhen::NotEquals(#name, #value))
    })
}

// MARK: - SettingEnum

fn setting_enum(input: &DeriveInput) -> Result<TokenStream2> {
    let name = &input.ident;
    let Data::Enum(data) = &input.data else {
        return Err(Error::new_spanned(
            name,
            "SettingEnum derives only on an enum",
        ));
    };
    if data.variants.is_empty() {
        return Err(Error::new_spanned(name, "a setting enum needs a variant"));
    }
    let mut variants = Vec::new();
    let mut values = Vec::new();
    let mut titles = Vec::new();
    for v in &data.variants {
        if !matches!(v.fields, Fields::Unit) {
            return Err(Error::new_spanned(
                v,
                "a setting enum's variants have no fields",
            ));
        }
        let mut value = snake_case(&v.ident.to_string());
        let mut title = title_case_words(&value);
        for attr in v.attrs.iter().filter(|a| a.path().is_ident("setting")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("value") {
                    value = meta.value()?.parse::<LitStr>()?.value();
                } else if meta.path.is_ident("title") {
                    title = meta.value()?.parse::<LitStr>()?.value();
                } else {
                    return Err(meta.error("a variant takes value and title"));
                }
                Ok(())
            })?;
        }
        if values.contains(&value) {
            return Err(Error::new_spanned(v, format!("two variants are `{value}`")));
        }
        variants.push(&v.ident);
        values.push(value);
        titles.push(title);
    }
    Ok(quote! {
        impl ::sampo3d_generators::SettingValue for #name {
            fn setting_type() -> ::sampo3d_generators::SettingType {
                ::sampo3d_generators::SettingType::Enum(::std::vec![
                    #(::sampo3d_generators::EnumOption { value: #values, title: #titles }),*
                ])
            }

            fn from_setting(
                value: &::sampo3d_generators::serde_json::Value,
            ) -> ::std::option::Option<Self> {
                match value.as_str()? {
                    #(#values => ::std::option::Option::Some(#name::#variants),)*
                    _ => ::std::option::Option::None,
                }
            }

            fn to_setting(&self) -> ::sampo3d_generators::serde_json::Value {
                ::sampo3d_generators::serde_json::Value::from(match self {
                    #(#name::#variants => #values,)*
                })
            }
        }
    })
}

// MARK: - Helpers

fn doc_text(attrs: &[Attribute]) -> Option<String> {
    let lines: Vec<String> = attrs
        .iter()
        .filter(|a| a.path().is_ident("doc"))
        .filter_map(|a| match &a.meta {
            syn::Meta::NameValue(nv) => match &nv.value {
                Expr::Lit(ExprLit {
                    lit: Lit::Str(s), ..
                }) => Some(s.value().trim().to_owned()),
                _ => None,
            },
            _ => None,
        })
        .filter(|l| !l.is_empty())
        .collect();
    (!lines.is_empty()).then(|| lines.join(" "))
}

fn strings(array: &ExprArray) -> Result<Vec<LitStr>> {
    array
        .elems
        .iter()
        .map(|e| match e {
            Expr::Lit(ExprLit {
                lit: Lit::Str(s), ..
            }) => Ok(s.clone()),
            other => Err(Error::new_spanned(other, "expected a string")),
        })
        .collect()
}

/// `a..=b`, `a..` or `..=b`, with number literals.
fn range(expr: &Expr) -> Result<(Option<Expr>, Option<Expr>)> {
    let Expr::Range(ExprRange {
        start, limits, end, ..
    }) = expr
    else {
        return Err(Error::new_spanned(
            expr,
            "expected a range such as 1.0..=10.0",
        ));
    };
    if end.is_some() && matches!(limits, RangeLimits::HalfOpen(_)) {
        return Err(Error::new_spanned(
            expr,
            "use an inclusive range (..=): JSON Schema's maximum is inclusive",
        ));
    }
    if start.is_none() && end.is_none() {
        return Err(Error::new_spanned(expr, "the range needs an end"));
    }
    let start = start.as_deref().cloned().map(number).transpose()?;
    let end = end.as_deref().cloned().map(number).transpose()?;
    Ok((start, end))
}

fn number(expr: Expr) -> Result<Expr> {
    match &expr {
        Expr::Lit(ExprLit {
            lit: Lit::Int(_) | Lit::Float(_),
            ..
        }) => Ok(expr),
        Expr::Unary(ExprUnary {
            op: UnOp::Neg(_),
            expr: inner,
            ..
        }) if matches!(
            inner.as_ref(),
            Expr::Lit(ExprLit {
                lit: Lit::Int(_) | Lit::Float(_),
                ..
            })
        ) =>
        {
            Ok(expr)
        }
        _ => Err(Error::new_spanned(&expr, "expected a number")),
    }
}

fn literal(expr: Expr) -> Result<Expr> {
    match &expr {
        Expr::Lit(ExprLit {
            lit: Lit::Str(_) | Lit::Bool(_),
            ..
        }) => Ok(expr),
        _ => number(expr)
            .map_err(|e| Error::new(e.span(), "expected a number, a string, true or false")),
    }
}

fn int_value(expr: &Expr) -> Result<u64> {
    match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Int(i), ..
        }) => i.base10_parse(),
        _ => Err(Error::new_spanned(expr, "expected a whole number")),
    }
}

fn type_name(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn title_case_words(snake: &str) -> String {
    snake
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn snake_case(camel: &str) -> String {
    let mut out = String::new();
    for (i, c) in camel.chars().enumerate() {
        if c.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn camel_case(snake: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in snake.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}
