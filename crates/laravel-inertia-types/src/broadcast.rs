//! Broadcast channel & event TypeScript codegen (`broadcast.ts`) for Reverb + Laravel Echo.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::emitter::GENERATED_HEADER;
use crate::ts_type::{SourceLocation, format_ts_property_name, format_ts_string_literal};

/// Visibility/authorization kind of a Reverb / Echo broadcast channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BroadcastChannelKind {
    /// Public channel (`echo.channel(...)`).
    Public,
    /// Private channel (`echo.private(...)`).
    Private,
    /// Presence channel (`echo.join(...)`).
    Presence,
}

impl BroadcastChannelKind {
    /// TypeScript string literal value for this channel kind.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private => "private",
            Self::Presence => "presence",
        }
    }
}

/// A single `{param}` placeholder inside a broadcast channel pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BroadcastChannelParam {
    /// Parameter name (e.g. `"order_id"`).
    pub name: String,
    /// TypeScript type expression (e.g. `"number"` or `"string | number"`).
    pub ts_type: String,
}

/// A broadcast channel template (e.g. `private = "orders.{order_id}"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BroadcastChannelDecl {
    /// Channel visibility kind.
    pub kind: BroadcastChannelKind,
    /// Channel name pattern (without `private-`/`presence-` prefix, e.g. `"orders.{order_id}"`).
    pub pattern: String,
    /// Ordered template parameters with their TypeScript types.
    pub params: Vec<BroadcastChannelParam>,
}

impl BroadcastChannelDecl {
    /// Build a channel declaration from a pattern string, typing any `{param}` placeholders as
    /// `string | number`.
    #[must_use]
    pub fn from_pattern(kind: BroadcastChannelKind, pattern: impl Into<String>) -> Self {
        let pattern = pattern.into();
        let params = extract_channel_params(&pattern)
            .into_iter()
            .map(|name| BroadcastChannelParam {
                name,
                ts_type: "string | number".to_owned(),
            })
            .collect();
        Self {
            kind,
            pattern,
            params,
        }
    }
}

/// A broadcast event collected from `#[derive(InertiaBroadcast)]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BroadcastEventDecl {
    /// Wire event name emitted over Reverb/Echo (from `as = "..."` or the Rust struct name).
    pub event_name: String,
    /// JS property key in `BroadcastEvents` (e.g. `"OrderShipped"`).
    pub key_name: String,
    /// TypeScript type reference for the serialized event payload (e.g. `"OrderShipped"`).
    pub payload_ts_type: String,
    /// Source Rust type name.
    pub rust_type: &'static str,
    /// Channel templates this event broadcasts on.
    pub channels: Vec<BroadcastChannelDecl>,
    /// Optional doc comment on the event struct.
    pub doc: Option<String>,
    /// Optional Rust source location.
    pub source: Option<SourceLocation>,
}

/// Extract ordered `{param}` placeholder names from a broadcast channel pattern.
#[must_use]
pub fn extract_channel_params(pattern: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for segment in pattern.split('.') {
        if let Some(name) = segment.strip_prefix('{').and_then(|s| s.strip_suffix('}'))
            && !name.is_empty()
            && seen.insert(name.to_owned())
        {
            out.push(name.to_owned());
        }
    }
    out
}

/// Render `broadcast.ts` containing `BroadcastChannels`, `BroadcastEvents`,
/// `BroadcastEventPayloads`, and `declare global { interface Events { ... } }` for Laravel Echo.
#[must_use]
pub fn render_broadcast_file(
    events: &[BroadcastEventDecl],
    extra_channels: &[BroadcastChannelDecl],
    root_const_enum_names: &BTreeSet<String>,
    jsdoc: bool,
) -> String {
    let mut out = String::new();
    out.push_str(GENERATED_HEADER);
    out.push('\n');

    // Collect payload type imports from `./inertia` (or `./enums`)
    let mut inertia_imports: BTreeSet<String> = BTreeSet::new();
    let mut enum_imports: BTreeSet<String> = BTreeSet::new();
    for event in events {
        if let Some((top_ns, _)) = event.payload_ts_type.split_once('.') {
            inertia_imports.insert(top_ns.to_owned());
        } else if root_const_enum_names.contains(&event.payload_ts_type) {
            enum_imports.insert(event.payload_ts_type.clone());
        } else {
            inertia_imports.insert(event.payload_ts_type.clone());
        }
    }

    if !inertia_imports.is_empty() || !enum_imports.is_empty() {
        out.push('\n');
    }
    if !inertia_imports.is_empty() {
        let names: Vec<&str> = inertia_imports.iter().map(String::as_str).collect();
        let _ = writeln!(
            out,
            "import type {{ {} }} from './inertia';",
            names.join(", ")
        );
    }
    if !enum_imports.is_empty() {
        let names: Vec<&str> = enum_imports.iter().map(String::as_str).collect();
        let _ = writeln!(
            out,
            "import type {{ {} }} from './enums';",
            names.join(", ")
        );
    }

    out.push_str(
        r#"
export type BroadcastChannelKind = 'public' | 'private' | 'presence';

export interface BroadcastChannelDefinition<
    TKind extends BroadcastChannelKind = BroadcastChannelKind,
> {
    kind: TKind;
    name: string;
}
"#,
    );

    // Deduplicate channels by (kind, pattern), preferring more specific parameter types (from events)
    let mut channel_map: BTreeMap<(BroadcastChannelKind, String), BroadcastChannelDecl> =
        BTreeMap::new();
    for ch in extra_channels {
        channel_map.insert((ch.kind, ch.pattern.clone()), ch.clone());
    }
    for event in events {
        for ch in &event.channels {
            channel_map.insert((ch.kind, ch.pattern.clone()), ch.clone());
        }
    }

    if !channel_map.is_empty() {
        out.push_str("\nexport const BroadcastChannels = {\n");
        let mut used_keys: BTreeSet<String> = BTreeSet::new();
        for ch in channel_map.values() {
            let key = unique_channel_builder_name(ch.kind, &ch.pattern, &mut used_keys);
            let prop = format_ts_property_name(&key);
            let params_sig: Vec<String> = ch
                .params
                .iter()
                .map(|p| format!("{}: {}", p.name, p.ts_type))
                .collect();
            let template_expr = render_channel_template_expr(&ch.pattern);
            let kind_str = ch.kind.as_str();
            let _ = writeln!(
                out,
                "    {prop}: ({}): BroadcastChannelDefinition<'{kind_str}'> => ({{",
                params_sig.join(", ")
            );
            let _ = writeln!(out, "        kind: '{kind_str}',");
            let _ = writeln!(out, "        name: {template_expr},");
            out.push_str("    }),\n");
        }
        out.push_str("} as const;\n");
    }

    if !events.is_empty() {
        let mut sorted_events: Vec<&BroadcastEventDecl> = events.iter().collect();
        sorted_events.sort_by(|a, b| a.key_name.cmp(&b.key_name));

        out.push_str("\nexport const BroadcastEvents = {\n");
        for event in &sorted_events {
            if jsdoc {
                render_event_jsdoc(&mut out, event, "    ");
            }
            let prop = format_ts_property_name(&event.key_name);
            let val = format_ts_string_literal(&event.event_name);
            let _ = writeln!(out, "    {prop}: {val},");
        }
        out.push_str("} as const;\n");

        out.push_str(
            "\nexport type BroadcastEventName = (typeof BroadcastEvents)[keyof typeof BroadcastEvents];\n",
        );

        out.push_str("\nexport interface BroadcastEventPayloads {\n");
        for event in &sorted_events {
            let prop = format_ts_property_name(&event.event_name);
            let _ = writeln!(out, "    {prop}: {};", event.payload_ts_type);
        }
        out.push_str("}\n");

        out.push_str("\ndeclare global {\n");
        out.push_str("    interface Events {\n");
        for event in &sorted_events {
            let prop = format_ts_property_name(&event.event_name);
            let _ = writeln!(out, "        {prop}: {};", event.payload_ts_type);
        }
        out.push_str("    }\n");
        out.push_str("}\n");
    }

    out
}

fn render_channel_template_expr(pattern: &str) -> String {
    if !pattern.contains('{') {
        return format_ts_string_literal(pattern);
    }
    let mut out = String::from("`");
    for (idx, seg) in pattern.split('.').enumerate() {
        if idx > 0 {
            out.push('.');
        }
        if let Some(name) = seg.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            let _ = write!(out, "${{{name}}}");
        } else {
            out.push_str(
                &seg.replace('\\', "\\\\")
                    .replace('`', "\\`")
                    .replace("${", "\\${"),
            );
        }
    }
    out.push('`');
    out
}

fn unique_channel_builder_name(
    kind: BroadcastChannelKind,
    pattern: &str,
    used: &mut BTreeSet<String>,
) -> String {
    let base = channel_pattern_to_camel(pattern);
    if used.insert(base.clone()) {
        return base;
    }
    let prefixed = format!("{}{}", kind.as_str(), capitalize_first(&base));
    if used.insert(prefixed.clone()) {
        return prefixed;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{prefixed}{n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

fn channel_pattern_to_camel(pattern: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    for segment in pattern.split('.') {
        if segment.starts_with('{') && segment.ends_with('}') {
            continue;
        }
        for part in segment.split(|ch: char| !ch.is_ascii_alphanumeric()) {
            if !part.is_empty() {
                words.push(part.to_ascii_lowercase());
            }
        }
    }
    if words.is_empty() {
        return "channel".to_owned();
    }
    let mut out = String::new();
    for (idx, word) in words.into_iter().enumerate() {
        if idx == 0 {
            out.push_str(&word);
        } else {
            out.push_str(&capitalize_first(&word));
        }
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => {
            let mut out = String::with_capacity(s.len());
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
            out
        }
        None => String::new(),
    }
}

fn render_event_jsdoc(out: &mut String, event: &BroadcastEventDecl, indent: &str) {
    match (&event.doc, event.source) {
        (None, None) => {}
        (None, Some(loc)) => {
            let file = loc.file.replace("*/", "*\\/");
            let _ = writeln!(out, "{indent}/** @see {file}:{} */", loc.line);
        }
        (Some(doc), None) => {
            let escaped = doc.replace("*/", "*\\/");
            if !escaped.contains('\n') {
                let _ = writeln!(out, "{indent}/** {escaped} */");
            } else {
                let _ = writeln!(out, "{indent}/**");
                for line in escaped.lines() {
                    let _ = writeln!(out, "{indent} * {line}");
                }
                let _ = writeln!(out, "{indent} */");
            }
        }
        (Some(doc), Some(loc)) => {
            let escaped = doc.replace("*/", "*\\/");
            let file = loc.file.replace("*/", "*\\/");
            let _ = writeln!(out, "{indent}/**");
            for line in escaped.lines() {
                let _ = writeln!(out, "{indent} * {line}");
            }
            let _ = writeln!(out, "{indent} *");
            let _ = writeln!(out, "{indent} * @see {file}:{}", loc.line);
            let _ = writeln!(out, "{indent} */");
        }
    }
}
