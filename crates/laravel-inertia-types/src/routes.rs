//! Wayfinder-style type-safe route function & `.form()` TypeScript codegen.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use laravel::routing::{RouteInfo, RouteTable};

use crate::emitter::{GENERATED_HEADER, GeneratedOutput};
use crate::ts_type::{format_ts_property_name, format_ts_string_literal};

/// Metadata describing a single application route for TypeScript route generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteDescriptor {
    /// HTTP methods in lowercase (e.g. `["get", "head"]`, `["post"]`, `["put"]`).
    pub methods: Vec<String>,
    /// Route URI pattern (e.g. `"/posts/{post}"` or `"/posts/{post:slug}"`).
    pub uri: String,
    /// Optional domain pattern (e.g. `Some("{tenant}.example.com")`).
    pub domain: Option<String>,
    /// Rust handler path (e.g. `"app::http::handlers::posts::show"`).
    pub handler: String,
    /// Optional strongly-typed query TypeScript type name (e.g. `"OrdersQuery"`).
    pub query_type: Option<String>,
    /// Optional linked Inertia page component name (e.g. `"Articles/Index"`).
    pub page_component: Option<String>,
}

/// Extracted route parameter from a URI or domain template.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RouteParam {
    name: String,
    binding_key: String,
    optional: bool,
    placeholder: String,
}

/// Convert a [`RouteTable`] from `laravel::Application::routes()` into [`RouteDescriptor`]s,
/// filtering out internal framework routes and non-handler targets (closures, redirects, fallbacks).
#[must_use]
pub fn descriptors_from_route_table(table: &RouteTable) -> Vec<RouteDescriptor> {
    table
        .iter()
        .filter(|route| is_generatable_route(route))
        .map(|route| RouteDescriptor {
            methods: normalize_methods(&route.methods),
            uri: route.uri.clone(),
            domain: route.domain.clone(),
            handler: route.handler.clone(),
            query_type: None,
            page_component: None,
        })
        .collect()
}

fn is_generatable_route(route: &RouteInfo) -> bool {
    let h = route.handler.trim();
    !(h.is_empty()
        || h.contains(' ')
        || h.contains("{{closure}}")
        || h.starts_with("laravel::")
        || h.starts_with("laravel_")
        || h == "fallback")
}

fn normalize_methods(methods: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for m in methods {
        let lower = m.trim().to_ascii_lowercase();
        if lower == "any" {
            for all in ["get", "head", "post", "put", "patch", "delete", "options"] {
                if !out.iter().any(|existing| existing == all) {
                    out.push(all.to_owned());
                }
            }
        } else if !lower.is_empty() && !out.contains(&lower) {
            out.push(lower);
        }
    }
    if out.is_empty() {
        out.push("get".to_owned());
    }
    out
}

/// Check whether `handler` matches a `#[ts(route = "...")]` pattern.
///
/// Matches exact equality (`"posts::index" == "posts::index"`) or a `::`-bounded suffix
/// (`"my_app::http::handlers::posts::index"` matches `"posts::index"` and `"index"`).
#[must_use]
pub fn handler_matches_route_pattern(handler: &str, pattern: &str) -> bool {
    let pattern = pattern.trim().trim_start_matches("::");
    if pattern.is_empty() {
        return false;
    }
    if handler == pattern {
        return true;
    }
    handler
        .strip_suffix(pattern)
        .is_some_and(|prefix| prefix.ends_with("::"))
}

/// Emit `routes/wayfinder.ts`, per-module `routes/**/*.ts` files, and `routes/**/index.ts` barrels
/// into `output`. Returns `true` if any route files were emitted.
pub fn emit_routes(
    routes: &[RouteDescriptor],
    root_const_enum_names: &BTreeSet<String>,
    output: &mut GeneratedOutput,
) -> bool {
    if routes.is_empty() {
        return false;
    }

    output.insert("routes/wayfinder.ts", render_wayfinder_runtime());

    let mut tree = RouteModuleNode::default();
    let mut used_actions_per_module: BTreeMap<Vec<String>, BTreeSet<String>> = BTreeMap::new();

    for route in routes {
        let (module_path, raw_action) = split_handler_path(&route.handler);
        let used = used_actions_per_module
            .entry(module_path.clone())
            .or_default();
        let action_name = unique_action_name(&raw_action, &route.methods, used);
        tree.insert(&module_path, action_name, route);
    }

    emit_module_tree(&tree, &[], root_const_enum_names, output);
    true
}

#[derive(Default)]
struct RouteModuleNode<'a> {
    actions: Vec<(String, &'a RouteDescriptor)>,
    children: BTreeMap<String, RouteModuleNode<'a>>,
}

impl<'a> RouteModuleNode<'a> {
    fn insert(&mut self, path: &[String], action: String, route: &'a RouteDescriptor) {
        if let Some((head, tail)) = path.split_first() {
            self.children
                .entry(head.clone())
                .or_default()
                .insert(tail, action, route);
        } else {
            self.actions.push((action, route));
        }
    }
}

fn emit_module_tree(
    node: &RouteModuleNode<'_>,
    path: &[String],
    root_const_enum_names: &BTreeSet<String>,
    output: &mut GeneratedOutput,
) {
    let is_root = path.is_empty();
    let has_children = !node.children.is_empty();

    if !is_root && !has_children {
        // Leaf module -> emit `routes/<path>.ts`
        let rel_path = PathBuf::from("routes").join(format!("{}.ts", path.join("/")));
        let depth_from_routes = path.len() - 1;
        let rendered = render_route_module_file(
            &node.actions,
            depth_from_routes,
            root_const_enum_names,
            false,
            &BTreeMap::new(),
        );
        output.insert(rel_path, rendered);
        return;
    }

    for (child_name, child) in &node.children {
        let mut child_path = path.to_vec();
        child_path.push(child_name.clone());
        emit_module_tree(child, &child_path, root_const_enum_names, output);
    }

    // Directory barrel (including `routes/index.ts` at root)
    let barrel_rel = if is_root {
        PathBuf::from("routes/index.ts")
    } else {
        PathBuf::from("routes")
            .join(path.join("/"))
            .join("index.ts")
    };
    let depth_from_routes = path.len();
    let rendered = render_route_module_file(
        &node.actions,
        depth_from_routes,
        root_const_enum_names,
        is_root,
        &node.children,
    );
    output.insert(barrel_rel, rendered);
}

fn render_route_module_file(
    actions: &[(String, &RouteDescriptor)],
    depth_from_routes: usize,
    root_const_enum_names: &BTreeSet<String>,
    is_routes_root: bool,
    children: &BTreeMap<String, RouteModuleNode<'_>>,
) -> String {
    let wayfinder_prefix = if depth_from_routes == 0 {
        "./".to_owned()
    } else {
        "../".repeat(depth_from_routes)
    };
    let generated_root_prefix = "../".repeat(depth_from_routes + 1);

    let mut out = String::new();
    out.push_str(GENERATED_HEADER);
    out.push('\n');

    let mut inertia_type_imports: BTreeSet<String> = BTreeSet::new();
    let mut enum_type_imports: BTreeSet<String> = BTreeSet::new();

    for (_, route) in actions {
        if let Some(q) = &route.query_type {
            if let Some((top_ns, _)) = q.split_once('.') {
                inertia_type_imports.insert(top_ns.to_owned());
            } else if root_const_enum_names.contains(q) {
                enum_type_imports.insert(q.clone());
            } else {
                inertia_type_imports.insert(q.clone());
            }
        }
    }

    let needs_runtime = !actions.is_empty();
    let needs_component_type = actions.iter().any(|(_, r)| r.page_component.is_some());

    if needs_runtime
        || !inertia_type_imports.is_empty()
        || !enum_type_imports.is_empty()
        || is_routes_root
    {
        out.push('\n');
    }

    if needs_runtime {
        let mut type_imports = vec![
            "RouteDefinition",
            "RouteFormDefinition",
            "RouteQueryOptions",
        ];
        if needs_component_type {
            type_imports.push("RouteDefinitionWithComponent");
        }
        let _ = writeln!(
            out,
            "import {{ applyUrlDefaults, queryParams, validateParameters }} from '{wayfinder_prefix}wayfinder';"
        );
        let _ = writeln!(
            out,
            "import type {{ {} }} from '{wayfinder_prefix}wayfinder';",
            type_imports.join(", ")
        );
    }
    if !inertia_type_imports.is_empty() {
        let names: Vec<&str> = inertia_type_imports.iter().map(String::as_str).collect();
        let _ = writeln!(
            out,
            "import type {{ {} }} from '{generated_root_prefix}inertia';",
            names.join(", ")
        );
    }
    if !enum_type_imports.is_empty() {
        let names: Vec<&str> = enum_type_imports.iter().map(String::as_str).collect();
        let _ = writeln!(
            out,
            "import type {{ {} }} from '{generated_root_prefix}enums';",
            names.join(", ")
        );
    }
    if is_routes_root {
        out.push_str(
            "export { queryParams, resetUrlDefaults, setUrlDefaults } from './wayfinder';\n",
        );
        out.push_str(
            "export type { QueryParams, QueryValue, RouteDefinition, RouteDefinitionWithComponent, RouteFormDefinition, RouteQueryOptions } from './wayfinder';\n",
        );
    }

    for child_name in children.keys() {
        let _ = writeln!(out, "export * as {child_name} from './{child_name}';");
    }

    for (action_name, route) in actions {
        out.push('\n');
        render_route_action(&mut out, action_name, route);
    }

    out
}

fn render_route_action(out: &mut String, action_name: &str, route: &RouteDescriptor) {
    let params = extract_route_params(route.domain.as_deref(), &route.uri);
    let primary_method = primary_http_method(&route.methods);
    let query_opt_ty = match &route.query_type {
        Some(q) => format!("RouteQueryOptions<{q}>"),
        None => "RouteQueryOptions".to_owned(),
    };
    let (local_ident, needs_alias_export) = safe_js_binding(action_name);

    // Emit JSDoc pointing to the Rust handler and HTTP methods/URI
    let methods_upper: Vec<String> = route
        .methods
        .iter()
        .map(|m| m.to_ascii_uppercase())
        .collect();
    let _ = writeln!(out, "/**");
    let _ = writeln!(out, " * @see {}", route.handler.replace("*/", "*\\/"));
    if let Some(domain) = &route.domain {
        let _ = writeln!(
            out,
            " * @route {} //{domain}{}",
            methods_upper.join("|"),
            route.uri
        );
    } else {
        let _ = writeln!(out, " * @route {} {}", methods_upper.join("|"), route.uri);
    }
    let _ = writeln!(out, " */");

    let args_param_sig = build_args_param_signature(&params);
    let call_params_sig = match &args_param_sig {
        Some(arg_sig) => format!("{arg_sig}, options?: {query_opt_ty}"),
        None => format!("options?: {query_opt_ty}"),
    };
    let forward_args = if params.is_empty() {
        "options"
    } else {
        "args, options"
    };

    let export_prefix = if needs_alias_export { "" } else { "export " };

    // Primary callable route function
    let _ = writeln!(
        out,
        "{export_prefix}const {local_ident} = ({call_params_sig}): RouteDefinition<'{primary_method}'> => ({{"
    );
    let _ = writeln!(out, "    url: {local_ident}.url({forward_args}),");
    let _ = writeln!(out, "    method: '{primary_method}',");
    out.push_str("});\n");

    // `.definition`
    let methods_literals: Vec<String> = route
        .methods
        .iter()
        .map(|m| format_ts_string_literal(m))
        .collect();
    let url_template = match &route.domain {
        Some(domain) => format!("//{domain}{}", route.uri),
        None => route.uri.clone(),
    };
    let _ = writeln!(
        out,
        "\n{local_ident}.definition = {{\n    methods: [{}],\n    url: {},\n}} as const;",
        methods_literals.join(", "),
        format_ts_string_literal(&url_template)
    );

    // `.url`
    let _ = writeln!(
        out,
        "\n{local_ident}.url = ({call_params_sig}): string => {{"
    );
    if params.is_empty() {
        let _ = writeln!(
            out,
            "    return {local_ident}.definition.url + queryParams(options);"
        );
    } else {
        render_url_builder_body(out, &local_ident, &params);
    }
    out.push_str("};\n");

    // Per-method helpers (`.get`, `.head`, `.post`, etc.)
    for method in &route.methods {
        let _ = writeln!(
            out,
            "\n{local_ident}.{method} = ({call_params_sig}): RouteDefinition<'{method}'> => ({{"
        );
        let _ = writeln!(out, "    url: {local_ident}.url({forward_args}),");
        let _ = writeln!(out, "    method: '{method}',");
        out.push_str("});\n");
    }

    // `.form` helper (with `_method` spoofing for PUT/PATCH/DELETE)
    let form_http_method = if primary_method == "get" || primary_method == "head" {
        "get"
    } else {
        "post"
    };
    let needs_method_spoof = !matches!(primary_method, "get" | "head" | "post");
    let _ = writeln!(
        out,
        "\n{local_ident}.form = ({call_params_sig}): RouteFormDefinition<'{form_http_method}'> => ({{"
    );
    if needs_method_spoof {
        let spoof_upper = primary_method.to_ascii_uppercase();
        if params.is_empty() {
            let _ = writeln!(
                out,
                "    action: {local_ident}.url({{ ...options, query: {{ _method: '{spoof_upper}', ...(options?.query ?? {{}}) }} as {query_opt_ty}['query'] }}),"
            );
        } else {
            let _ = writeln!(
                out,
                "    action: {local_ident}.url(args, {{ ...options, query: {{ _method: '{spoof_upper}', ...(options?.query ?? {{}}) }} as {query_opt_ty}['query'] }}),"
            );
        }
    } else {
        let _ = writeln!(out, "    action: {local_ident}.url({forward_args}),");
    }
    let _ = writeln!(out, "    method: '{form_http_method}',");
    out.push_str("});\n");

    // Inertia v3 instant-visit `.component` & `.withComponent()` when linked to an InertiaPage
    if let Some(component) = &route.page_component {
        let comp_lit = format_ts_string_literal(component);
        let _ = writeln!(out, "\n{local_ident}.component = {comp_lit} as const;");
        let _ = writeln!(
            out,
            "\n{local_ident}.withComponent = ({call_params_sig}): RouteDefinitionWithComponent<'{primary_method}'> => ({{"
        );
        let _ = writeln!(out, "    ...{local_ident}({forward_args}),");
        let _ = writeln!(out, "    component: {comp_lit},");
        out.push_str("});\n");
    }

    if needs_alias_export {
        let _ = writeln!(out, "\nexport {{ {local_ident} as {action_name} }};");
    }
}

fn build_args_param_signature(params: &[RouteParam]) -> Option<String> {
    if params.is_empty() {
        return None;
    }
    let all_optional = params.iter().all(|p| p.optional);
    let opt_mark = if all_optional { "?" } else { "" };

    let obj_fields: Vec<String> = params
        .iter()
        .map(|p| {
            let prop = format_ts_property_name(&p.name);
            let q = if p.optional { "?" } else { "" };
            let binding = format_ts_property_name(&p.binding_key);
            format!("{prop}{q}: string | number | {{ {binding}: string | number }}")
        })
        .collect();
    let tuple_elems: Vec<String> = params
        .iter()
        .map(|p| {
            let q = if p.optional { "?" } else { "" };
            let binding = format_ts_property_name(&p.binding_key);
            format!(
                "{}{q}: string | number | {{ {binding}: string | number }}",
                p.name
            )
        })
        .collect();

    if params.len() == 1 {
        let p = &params[0];
        let binding = format_ts_property_name(&p.binding_key);
        let direct = format!("string | number | {{ {binding}: string | number }}");
        Some(format!(
            "args{opt_mark}: {{ {} }} | [{}] | {direct}",
            obj_fields.join("; "),
            tuple_elems.join(", "),
        ))
    } else {
        Some(format!(
            "args{opt_mark}: {{ {} }} | [{}]",
            obj_fields.join("; "),
            tuple_elems.join(", "),
        ))
    }
}

fn render_url_builder_body(out: &mut String, local_ident: &str, params: &[RouteParam]) {
    if params.len() == 1 {
        let p = &params[0];
        let name = &p.name;
        let binding = &p.binding_key;
        let binding_access = format_ts_property_access("args", binding);
        let _ = writeln!(
            out,
            "    if (typeof args === 'string' || typeof args === 'number') {{"
        );
        let _ = writeln!(out, "        args = {{ {name}: args }};");
        let _ = writeln!(
            out,
            "    }} else if (typeof args === 'object' && args !== null && !Array.isArray(args) && {} in args && !({} in args)) {{",
            format_ts_string_literal(binding),
            format_ts_string_literal(name),
        );
        let _ = writeln!(out, "        args = {{ {name}: {binding_access} }};");
        out.push_str("    }\n");
    }

    out.push_str("    if (Array.isArray(args)) {\n");
    out.push_str("        args = {\n");
    for (idx, p) in params.iter().enumerate() {
        let prop = format_ts_property_name(&p.name);
        let _ = writeln!(out, "            {prop}: args[{idx}],");
    }
    out.push_str("        };\n");
    out.push_str("    }\n");

    out.push_str(
        "    const normalizedArgs = applyUrlDefaults((args ?? {}) as Record<string, unknown>);\n",
    );
    let required: Vec<String> = params
        .iter()
        .filter(|p| !p.optional)
        .map(|p| format_ts_string_literal(&p.name))
        .collect();
    if !required.is_empty() {
        let _ = writeln!(
            out,
            "    validateParameters(normalizedArgs, [{}]);",
            required.join(", ")
        );
    }

    out.push_str("    const parsedArgs: Record<string, string | undefined> = {\n");
    for p in params {
        let prop = format_ts_property_name(&p.name);
        let access = format_ts_property_access("normalizedArgs", &p.name);
        let binding_lit = format_ts_string_literal(&p.binding_key);
        let _ = writeln!(
            out,
            "        {prop}: {access} === undefined || {access} === null ? undefined : typeof {access} === 'object' ? String(({access} as Record<string, string | number>)[{binding_lit}]) : String({access}),"
        );
    }
    out.push_str("    };\n");

    let _ = writeln!(out, "    const resolved = {local_ident}.definition.url");
    for p in params {
        let placeholder_lit = format_ts_string_literal(&p.placeholder);
        let parsed_access = format_ts_property_access("parsedArgs", &p.name);
        let _ = writeln!(
            out,
            "        .replace({placeholder_lit}, {parsed_access} !== undefined ? encodeURIComponent({parsed_access}) : '')"
        );
    }
    out.push_str("        .replace(/([^:])\\/\\/+/g, '$1/')\n");
    out.push_str("        .replace(/\\/+$/, '') || '/';\n");
    out.push_str("    return resolved + queryParams(options);\n");
}

fn format_ts_property_access(obj: &str, key: &str) -> String {
    if format_ts_property_name(key) == key {
        format!("{obj}.{key}")
    } else {
        format!("{obj}[{}]", format_ts_string_literal(key))
    }
}

fn primary_http_method(methods: &[String]) -> &str {
    methods
        .iter()
        .find(|m| m.as_str() != "head")
        .or_else(|| methods.first())
        .map(String::as_str)
        .unwrap_or("get")
}

fn extract_route_params(domain: Option<&str>, uri: &str) -> Vec<RouteParam> {
    let mut params = Vec::new();
    let mut seen = BTreeSet::new();
    for source in domain.into_iter().chain(std::iter::once(uri)) {
        let bytes = source.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'{'
                && let Some(end_rel) = source[i + 1..].find('}')
            {
                let end = i + 1 + end_rel;
                let placeholder = &source[i..=end];
                let inner = &source[i + 1..end];
                let (inner, optional) = match inner.strip_suffix('?') {
                    Some(s) => (s, true),
                    None => (inner, false),
                };
                let (name, binding_key) = match inner.split_once(':') {
                    Some((n, k)) if !k.is_empty() => (n.trim(), k.trim()),
                    _ => (inner.trim(), "id"),
                };
                if !name.is_empty() && seen.insert(name.to_owned()) {
                    params.push(RouteParam {
                        name: name.to_owned(),
                        binding_key: binding_key.to_owned(),
                        optional,
                        placeholder: placeholder.to_owned(),
                    });
                }
                i = end + 1;
                continue;
            }
            i += 1;
        }
    }
    params
}

fn split_handler_path(handler: &str) -> (Vec<String>, String) {
    let raw_segments: Vec<&str> = handler.split("::").filter(|s| !s.is_empty()).collect();
    let Some((&last, prefix)) = raw_segments.split_last() else {
        return (Vec::new(), "route".to_owned());
    };

    let mut module_parts: Vec<&str> = prefix.to_vec();
    // Strip the crate name (first segment in Rust `type_name` paths such as `app::...`)
    if !module_parts.is_empty() {
        module_parts.remove(0);
    }
    // Strip conventional Laravel-Rust HTTP handler directory prefixes
    while let Some(&first) = module_parts.first() {
        if matches!(
            first,
            "http" | "handlers" | "controllers" | "actions" | "routes"
        ) && module_parts.len() > 1
        {
            module_parts.remove(0);
        } else {
            break;
        }
    }
    if module_parts.len() == 1
        && matches!(
            module_parts[0],
            "http" | "handlers" | "controllers" | "actions" | "routes"
        )
    {
        module_parts.clear();
    }

    let modules = module_parts
        .into_iter()
        .map(sanitize_module_segment)
        .collect();
    (modules, sanitize_action_name(last))
}

fn sanitize_module_segment(seg: &str) -> String {
    let cleaned: String = seg
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        .collect();
    if cleaned.is_empty() {
        "routes".to_owned()
    } else {
        cleaned
    }
}

fn sanitize_action_name(seg: &str) -> String {
    let cleaned: String = seg
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        .collect();
    if cleaned.is_empty() {
        "index".to_owned()
    } else {
        cleaned
    }
}

fn unique_action_name(base: &str, methods: &[String], used: &mut BTreeSet<String>) -> String {
    if used.insert(base.to_owned()) {
        return base.to_owned();
    }
    let method_candidate = format!("{base}_{}", primary_http_method(methods));
    if used.insert(method_candidate.clone()) {
        return method_candidate;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}_{n}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

fn safe_js_binding(name: &str) -> (String, bool) {
    const RESERVED: &[&str] = &[
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "debugger",
        "default",
        "delete",
        "do",
        "else",
        "enum",
        "export",
        "extends",
        "false",
        "finally",
        "for",
        "function",
        "if",
        "import",
        "in",
        "instanceof",
        "new",
        "null",
        "return",
        "super",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "typeof",
        "var",
        "void",
        "while",
        "with",
        "yield",
        "await",
    ];
    if RESERVED.contains(&name) {
        (format!("{name}_"), true)
    } else {
        (name.to_owned(), false)
    }
}

fn render_wayfinder_runtime() -> String {
    format!(
        r#"{GENERATED_HEADER}

export type QueryValue =
    | string
    | number
    | boolean
    | null
    | undefined
    | QueryValue[]
    | {{ [key: string]: QueryValue }};

export type QueryParams = Record<string, QueryValue>;

export type RouteQueryOptions<TQuery = QueryParams> = {{
    query?: TQuery;
    mergeQuery?: Partial<TQuery>;
}};

export type RouteDefinition<TMethod extends string = string> = {{
    url: string;
    method: TMethod;
}};

export type RouteDefinitionWithComponent<TMethod extends string = string> =
    RouteDefinition<TMethod> & {{
        component: string;
    }};

export type RouteFormDefinition<TMethod extends 'get' | 'post'> = {{
    action: string;
    method: TMethod;
}};

let urlDefaults: Record<string, string | number> = {{}};

export function setUrlDefaults(defaults: Record<string, string | number>): void {{
    urlDefaults = {{ ...urlDefaults, ...defaults }};
}}

export function resetUrlDefaults(): void {{
    urlDefaults = {{}};
}}

export function applyUrlDefaults<T extends Record<string, unknown>>(args: T): T {{
    const merged: Record<string, unknown> = {{ ...urlDefaults }};
    for (const [key, value] of Object.entries(args)) {{
        if (value !== undefined) {{
            merged[key] = value;
        }}
    }}
    return merged as T;
}}

export function validateParameters(args: Record<string, unknown>, required: string[]): void {{
    const missing = required.filter((key) => args[key] === undefined || args[key] === null);
    if (missing.length > 0) {{
        throw new Error(`Missing required route parameter(s): ${{missing.join(', ')}}`);
    }}
}}

function appendQueryPair(params: URLSearchParams, key: string, value: unknown): void {{
    if (value === undefined) {{
        return;
    }}
    if (value === null) {{
        params.append(key, '');
        return;
    }}
    if (Array.isArray(value)) {{
        for (const item of value) {{
            appendQueryPair(params, `${{key}}[]`, item);
        }}
        return;
    }}
    if (typeof value === 'object') {{
        for (const [nestedKey, nestedValue] of Object.entries(value as Record<string, unknown>)) {{
            appendQueryPair(params, `${{key}}[${{nestedKey}}]`, nestedValue);
        }}
        return;
    }}
    if (typeof value === 'boolean') {{
        params.append(key, value ? '1' : '0');
        return;
    }}
    params.append(key, String(value));
}}

export function queryParams<TQuery = QueryParams>(options?: RouteQueryOptions<TQuery>): string {{
    if (!options?.query && !options?.mergeQuery) {{
        return '';
    }}

    const search = new URLSearchParams(
        options.mergeQuery && typeof window !== 'undefined' ? window.location.search : '',
    );

    const source = (options.mergeQuery ?? options.query) as Record<string, unknown> | undefined;
    if (source) {{
        for (const [key, value] of Object.entries(source)) {{
            if (options.mergeQuery && (value === undefined || value === null)) {{
                search.delete(key);
                continue;
            }}
            if (options.mergeQuery) {{
                search.delete(key);
            }}
            appendQueryPair(search, key, value);
        }}
    }}

    const serialized = search.toString();
    return serialized ? `?${{serialized}}` : '';
}}
"#
    )
}
