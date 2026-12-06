//! The structural rules of `docs/domains.md` that a test can keep:
//!
//! - rule 1: a domain never reaches into another domain, in any crate;
//! - rule 4: `encore-core` stays pure (no GUI, runtime or network crate).
//!
//! This library holds the pure checks; `tests/rules.rs` applies them to the workspace.

use std::collections::HashMap;
use std::path::{Component, Path};

/// Module directories under a crate's `src/` that are not domains.
/// `shared` may be imported by every domain; `shell` is a file and may see every domain.
pub const NOT_DOMAINS: &[&str] = &["shared", "shell", "bin"];

/// Crate families that must never appear in `encore-core`'s dependency tree.
/// A name matches when it equals an entry or starts with the entry followed by `-` or `_`.
pub const FORBIDDEN_IN_CORE: &[&str] = &[
    // GUI and windowing
    "iced",
    "winit",
    "wgpu",
    "egui",
    "eframe",
    "slint",
    "gtk",
    "gtk4",
    "relm4",
    "tauri",
    "druid",
    "xilem",
    "fltk",
    "glutin",
    "softbuffer",
    "glib",
    // async runtimes and executors
    "tokio",
    "async-std",
    "smol",
    "async-io",
    "async-executor",
    "async-global-executor",
    "mio",
    "actix",
    "actix-rt",
    // network and Spotify clients
    "rspotify",
    "librespot",
    "reqwest",
    "hyper",
    "h2",
    "h3",
    "ureq",
    "isahc",
    "surf",
    "curl",
    "attohttpc",
    "rustls",
    "native-tls",
    "openssl",
    "socket2",
    "zbus",
    "keyring",
];

/// The absolute module path of a source file, crate name first.
///
/// `rel` is the file's path relative to the crate's `src/` directory:
/// `lib.rs`/`main.rs` is the crate root, `a/mod.rs` and `a.rs` are module `a`.
pub fn module_path(crate_ident: &str, rel: &Path) -> Vec<String> {
    let mut path = vec![crate_ident.to_string()];
    let parts: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    let last = parts.len().saturating_sub(1);
    for (i, part) in parts.into_iter().enumerate() {
        if i < last {
            path.push(part);
            continue;
        }
        let stem = part.strip_suffix(".rs").unwrap_or(&part);
        let is_root = i == 0 && (stem == "lib" || stem == "main");
        if stem != "mod" && !is_root {
            path.push(stem.to_string());
        }
    }
    path
}

/// Every path in `source` rooted at `crate`, `self`, `super`, a workspace crate (`encore_*`)
/// or an alias of one of these (`use encore_core as domain;`), resolved to an absolute module
/// path (crate name first) from the file's module `module`.
/// An alias is followed in the block that declares it and the blocks nested in it, wherever
/// in that block it is declared, as Rust does; never outside it.
/// Grouped imports (`use crate::{a, b::C}`) yield one path per item.
/// Comments, string and character literals are ignored.
pub fn resolved_paths(source: &str, module: &[String]) -> Vec<Vec<String>> {
    let tokens = tokenize(source);
    let scopes = Scopes::of(&tokens);
    // An alias may be used before it is declared, or rename another alias:
    // scan again until no new alias appears.
    let mut aliases = Aliases::new();
    loop {
        let (paths, found) = scan(&tokens, &scopes, module, &aliases);
        if found.len() == aliases.len() {
            return paths;
        }
        aliases = found;
    }
}

/// Aliases by the block that declares them and their name.
type Aliases = HashMap<(usize, String), Vec<String>>;

/// The block of each token, and the enclosing block of each block (block 0 is the file).
/// Braces of a grouped import (`::{`) do not open a block.
struct Scopes {
    of_token: Vec<usize>,
    parent: Vec<usize>,
}

impl Scopes {
    fn of(tokens: &[Token]) -> Self {
        let mut of_token = Vec::with_capacity(tokens.len());
        let mut parent = vec![0];
        // For each open brace: the block it opened, if any.
        let mut open: Vec<Option<usize>> = Vec::new();
        let mut current = 0;
        for (i, token) in tokens.iter().enumerate() {
            match token {
                Token::Open if i > 0 && tokens[i - 1] == Token::PathSep => open.push(None),
                Token::Open => {
                    parent.push(current);
                    current = parent.len() - 1;
                    open.push(Some(current));
                }
                Token::Close => {
                    if let Some(Some(block)) = open.pop() {
                        current = parent[block];
                    }
                }
                _ => {}
            }
            of_token.push(current);
        }
        Scopes { of_token, parent }
    }

    /// The path `name` stands for at token `at`, looking from its block outwards.
    fn alias<'a>(&self, aliases: &'a Aliases, at: usize, name: &str) -> Option<&'a Vec<String>> {
        let mut block = self.of_token[at];
        loop {
            if let Some(path) = aliases.get(&(block, name.to_string())) {
                return Some(path);
            }
            if block == 0 {
                return None;
            }
            block = self.parent[block];
        }
    }
}

/// The paths of `tokens` resolved with `aliases`, and the aliases they declare.
fn scan(
    tokens: &[Token],
    scopes: &Scopes,
    module: &[String],
    aliases: &Aliases,
) -> (Vec<Vec<String>>, Aliases) {
    let mut paths = Vec::new();
    let mut declared = aliases.clone();
    let mut i = 0;
    while i < tokens.len() {
        // A path starts at an identifier that is not itself preceded by `::`.
        let starts_path =
            matches!(&tokens[i], Token::Ident(_)) && !(i > 0 && tokens[i - 1] == Token::PathSep);
        if !starts_path {
            i += 1;
            continue;
        }
        let start = i;
        let (segments, next) = read_segments(tokens, i);
        i = next.max(i + 1);
        let alias = segments
            .first()
            .and_then(|first| scopes.alias(aliases, start, first));
        let Some(base) = resolve_root(&segments, module, alias) else {
            continue;
        };
        let block = scopes.of_token[start];
        // `prefix::{a, b::c, d::{..}}`: one path per item.
        if next + 1 < tokens.len()
            && tokens[next] == Token::PathSep
            && tokens[next + 1] == Token::Open
        {
            let mut j = next + 2;
            let mut depth = 1;
            let mut expect_item = true;
            while j < tokens.len() && depth > 0 {
                match &tokens[j] {
                    Token::Open => depth += 1,
                    Token::Close => depth -= 1,
                    Token::Comma if depth == 1 => expect_item = true,
                    Token::Ident(_) if depth == 1 && expect_item => {
                        let (items, after) = read_segments(tokens, j);
                        let mut full = base.clone();
                        push_resolved(&mut full, &items);
                        declare_alias(tokens, after, block, &full, &mut declared);
                        paths.push(full);
                        expect_item = false;
                        j = after;
                        continue;
                    }
                    _ => {}
                }
                j += 1;
            }
            i = j;
        } else {
            declare_alias(tokens, next, block, &base, &mut declared);
            paths.push(base);
        }
    }
    (paths, declared)
}

/// Records `path` in `block` under the name that follows at `at` as `as name`, if any.
fn declare_alias(
    tokens: &[Token],
    at: usize,
    block: usize,
    path: &[String],
    declared: &mut Aliases,
) {
    if let (Some(Token::Ident(keyword)), Some(Token::Ident(name))) =
        (tokens.get(at), tokens.get(at + 1))
        && keyword == "as"
        && name != "_"
    {
        declared.insert((block, name.clone()), path.to_vec());
    }
}

/// The paths of `source` that reach into a domain other than `own_domain`.
/// `domains` lists every domain name of the workspace.
pub fn cross_domain_paths(
    source: &str,
    module: &[String],
    own_domain: &str,
    domains: &[String],
) -> Vec<String> {
    resolved_paths(source, module)
        .into_iter()
        .filter(|path| {
            path.get(1)
                .is_some_and(|top| top != own_domain && domains.iter().any(|d| d == top))
        })
        .map(|path| path.join("::"))
        .collect()
}

/// The package names among `names` that belong to a forbidden family.
pub fn forbidden_in_core<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    names
        .into_iter()
        .filter(|name| {
            FORBIDDEN_IN_CORE.iter().any(|family| {
                name.strip_prefix(family)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', '_']))
            })
        })
        .map(str::to_string)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Ident(String),
    PathSep,
    Open,
    Close,
    Comma,
    Other,
}

/// Reads `ident (:: ident)*` from `start`; returns the identifiers and the index after them.
fn read_segments(tokens: &[Token], start: usize) -> (Vec<String>, usize) {
    let mut segments = Vec::new();
    let mut i = start;
    while let Some(Token::Ident(name)) = tokens.get(i) {
        segments.push(name.clone());
        if tokens.get(i + 1) == Some(&Token::PathSep)
            && matches!(tokens.get(i + 2), Some(Token::Ident(_)))
        {
            i += 2;
        } else {
            i += 1;
            break;
        }
    }
    (segments, i)
}

/// Resolves a path's root against the current module, or the path its first segment
/// stands for when it is an alias in scope; `None` when the root is not ours.
fn resolve_root(
    segments: &[String],
    module: &[String],
    alias: Option<&Vec<String>>,
) -> Option<Vec<String>> {
    let first = segments.first()?;
    let mut base = match (first.as_str(), alias) {
        ("crate", _) => vec![module.first()?.clone()],
        ("self" | "super", _) => module.to_vec(),
        (_, Some(path)) => path.clone(),
        (name, None) if name.starts_with("encore_") => vec![name.to_string()],
        _ => return None,
    };
    let rest = if first == "super" {
        segments
    } else {
        &segments[1..]
    };
    push_resolved(&mut base, rest);
    Some(base)
}

fn push_resolved(path: &mut Vec<String>, segments: &[String]) {
    for segment in segments {
        match segment.as_str() {
            "super" => {
                if path.len() > 1 {
                    path.pop();
                }
            }
            "self" => {}
            _ => path.push(segment.clone()),
        }
    }
}

/// A coarse Rust tokenizer: identifiers, `::`, braces and commas; comments and literals dropped.
fn tokenize(source: &str) -> Vec<Token> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < chars.len() {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if c == '"' {
            i = skip_string(&chars, i + 1);
            tokens.push(Token::Other);
        } else if (c == 'r' || c == 'b') && raw_string_start(&chars, i).is_some() {
            let (hashes, body) = raw_string_start(&chars, i).unwrap();
            i = body;
            while i < chars.len() {
                if chars[i] == '"' && (1..=hashes).all(|k| chars.get(i + k) == Some(&'#')) {
                    i += 1 + hashes;
                    break;
                }
                i += 1;
            }
            tokens.push(Token::Other);
        } else if c == '\'' {
            // A character literal, or a lifetime / label.
            if next == Some('\\') {
                i += 2;
                while i < chars.len() && chars[i] != '\'' {
                    i += 1;
                }
                i += 1;
            } else if chars.get(i + 2) == Some(&'\'') {
                i += 3;
            } else {
                i += 1;
            }
            tokens.push(Token::Other);
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if word == "b" && chars.get(i) == Some(&'"') {
                i = skip_string(&chars, i + 1);
                tokens.push(Token::Other);
            } else {
                tokens.push(Token::Ident(word.trim_start_matches("r#").to_string()));
            }
        } else if c == ':' && next == Some(':') {
            tokens.push(Token::PathSep);
            i += 2;
        } else if c.is_whitespace() {
            i += 1;
        } else {
            tokens.push(match c {
                '{' => Token::Open,
                '}' => Token::Close,
                ',' => Token::Comma,
                _ => Token::Other,
            });
            i += 1;
        }
    }
    tokens
}

/// Index just after the closing quote of a string whose body starts at `i`.
fn skip_string(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            '"' => return i + 1,
            _ => i += 1,
        }
    }
    i
}

/// For `r"`, `r#"`, `br#"`… at `i`: the number of `#` and the index where the body starts.
fn raw_string_start(chars: &[char], i: usize) -> Option<(usize, usize)> {
    let mut j = i;
    if chars.get(j) == Some(&'b') {
        j += 1;
    }
    if chars.get(j) != Some(&'r') {
        return None;
    }
    // Not the tail of a longer identifier such as `for`.
    if i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_') {
        return None;
    }
    j += 1;
    let mut hashes = 0;
    while chars.get(j) == Some(&'#') {
        hashes += 1;
        j += 1;
    }
    (chars.get(j) == Some(&'"')).then_some((hashes, j + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn path(segments: &[&str]) -> Vec<String> {
        segments.iter().map(|s| s.to_string()).collect()
    }

    fn domains() -> Vec<String> {
        path(&["session", "playback", "devices"])
    }

    fn session_file() -> Vec<String> {
        path(&["encore_core", "session", "auth"])
    }

    #[test]
    fn module_path_of_crate_root_is_the_crate() {
        assert_eq!(
            module_path("encore_core", Path::new("lib.rs")),
            path(&["encore_core"])
        );
        assert_eq!(
            module_path("encore_app", Path::new("main.rs")),
            path(&["encore_app"])
        );
    }

    #[test]
    fn module_path_of_mod_rs_and_plain_file() {
        assert_eq!(
            module_path("encore_core", Path::new("session/mod.rs")),
            path(&["encore_core", "session"])
        );
        assert_eq!(
            module_path("encore_core", Path::new("session/auth.rs")),
            path(&["encore_core", "session", "auth"])
        );
        assert_eq!(
            module_path("encore_core", Path::new("session/auth/mod.rs")),
            path(&["encore_core", "session", "auth"])
        );
    }

    #[test]
    fn crate_rooted_use_is_a_cross_domain_import() {
        let found = cross_domain_paths(
            "use crate::playback::State;",
            &session_file(),
            "session",
            &domains(),
        );
        assert_eq!(found, vec!["encore_core::playback::State".to_string()]);
    }

    #[test]
    fn fully_qualified_paths_outside_use_are_caught() {
        let source = "fn f(x: crate::playback::State) -> encore_core::devices::Device { todo!() }";
        let found = cross_domain_paths(source, &session_file(), "session", &domains());
        assert_eq!(
            found,
            vec![
                "encore_core::playback::State".to_string(),
                "encore_core::devices::Device".to_string(),
            ]
        );
    }

    #[test]
    fn other_crates_domains_are_caught() {
        let found = cross_domain_paths(
            "use encore_spotify::playback::Adapter;",
            &path(&["encore_app", "session"]),
            "session",
            &domains(),
        );
        assert_eq!(found, vec!["encore_spotify::playback::Adapter".to_string()]);
    }

    #[test]
    fn super_chains_are_resolved() {
        // From encore_core::session::auth, super::super is the crate root.
        let found = cross_domain_paths(
            "use super::super::playback::Message;",
            &session_file(),
            "session",
            &domains(),
        );
        assert_eq!(found, vec!["encore_core::playback::Message".to_string()]);
    }

    #[test]
    fn super_inside_own_domain_is_allowed() {
        // From encore_core::session::auth, super::playback is a submodule of session.
        let found = cross_domain_paths(
            "use super::playback::Thing; use super::State;",
            &session_file(),
            "session",
            &domains(),
        );
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn grouped_imports_are_expanded() {
        let found = cross_domain_paths(
            "use crate::{shared::Track, playback::{State, Message}};",
            &session_file(),
            "session",
            &domains(),
        );
        assert_eq!(found, vec!["encore_core::playback".to_string()]);
    }

    #[test]
    fn shared_and_own_domain_are_allowed() {
        let source =
            "use crate::shared::Error; use crate::session::State; use encore_core::shared::Track;";
        let found = cross_domain_paths(source, &session_file(), "session", &domains());
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn external_crates_and_local_names_are_ignored() {
        let source = "use std::fmt; use iced::widget::text; let playback = 1; playback::foo();";
        let found = cross_domain_paths(source, &session_file(), "session", &domains());
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn comments_and_literals_are_ignored() {
        let source = r##"
            // use crate::playback::State;
            /* crate::playback::State */
            /// See crate::playback::State.
            const A: &str = "crate::playback::State";
            const B: &str = r#"crate::playback::State"#;
            const C: char = '"';
            fn f<'a>(x: &'a str) {}
        "##;
        let found = cross_domain_paths(source, &session_file(), "session", &domains());
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn whitespace_around_separators_is_tolerated() {
        let found = cross_domain_paths(
            "use crate :: playback\n    :: State;",
            &session_file(),
            "session",
            &domains(),
        );
        assert_eq!(found, vec!["encore_core::playback::State".to_string()]);
    }

    fn app_session_file() -> Vec<String> {
        path(&["encore_app", "session"])
    }

    #[test]
    fn a_renamed_crate_is_followed() {
        let found = cross_domain_paths(
            "use encore_core as domain; use domain::playback::State;",
            &app_session_file(),
            "session",
            &domains(),
        );
        assert_eq!(found, vec!["encore_core::playback::State".to_string()]);
    }

    #[test]
    fn an_alias_declared_after_its_use_is_followed() {
        let found = cross_domain_paths(
            "fn f(x: domain::playback::State) {} use encore_core as domain;",
            &app_session_file(),
            "session",
            &domains(),
        );
        assert_eq!(found, vec!["encore_core::playback::State".to_string()]);
    }

    #[test]
    fn aliases_in_grouped_imports_and_extern_crate_are_followed() {
        let source = "use encore_core::{self as a, shared}; extern crate encore_spotify as b; \
                      fn f(x: a::playback::State, y: b::devices::Adapter) {}";
        let found = cross_domain_paths(source, &app_session_file(), "session", &domains());
        assert_eq!(
            found,
            vec![
                "encore_core::playback::State".to_string(),
                "encore_spotify::devices::Adapter".to_string(),
            ]
        );
    }

    #[test]
    fn a_renamed_crate_root_is_followed() {
        let found = cross_domain_paths(
            "use crate as root; use root::playback::State;",
            &session_file(),
            "session",
            &domains(),
        );
        assert_eq!(found, vec!["encore_core::playback::State".to_string()]);
    }

    #[test]
    fn an_alias_declared_in_a_block_does_not_leak_out_of_it() {
        let source = "fn a() { use encore_core as api; let _ = api::session::State::default(); } \
                      mod api { pub mod playback { pub struct State; } } \
                      fn b(_: api::playback::State) {}";
        let found = cross_domain_paths(source, &session_file(), "session", &domains());
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn an_alias_declared_in_a_block_is_followed_inside_it() {
        let found = cross_domain_paths(
            "fn a() { let x: api::playback::State = todo!(); { use encore_core as api; } \
             { use encore_core as api; let y: api::devices::Device = todo!(); } }",
            &app_session_file(),
            "session",
            &domains(),
        );
        assert_eq!(found, vec!["encore_core::devices::Device".to_string()]);
    }

    #[test]
    fn an_alias_declared_at_the_top_is_followed_in_nested_blocks() {
        let found = cross_domain_paths(
            "use encore_core::{self as api}; fn a() { if true { let _ = api::playback::State; } }",
            &app_session_file(),
            "session",
            &domains(),
        );
        assert_eq!(found, vec!["encore_core::playback::State".to_string()]);
    }

    #[test]
    fn a_function_body_alias_does_not_reach_its_signature() {
        let found = cross_domain_paths(
            "fn a(x: api::playback::State) { use encore_core as api; }",
            &app_session_file(),
            "session",
            &domains(),
        );
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn casts_are_not_aliases() {
        let source = "let n = count as u32; let m = u32::MAX; let k = crate::shared::N as usize;";
        let found = cross_domain_paths(source, &session_file(), "session", &domains());
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn forbidden_families_are_matched_by_name_and_prefix() {
        let names = [
            "serde",
            "iced",
            "iced_widget",
            "tokio",
            "tokio-util",
            "rspotify-http",
            "reqwest",
            "hyper",
            "hyper-util",
            "async-std",
            "smol",
            "tokenizers",
            "hypersonic",
            "smoltcp",
        ];
        assert_eq!(
            forbidden_in_core(names),
            path(&[
                "iced",
                "iced_widget",
                "tokio",
                "tokio-util",
                "rspotify-http",
                "reqwest",
                "hyper",
                "hyper-util",
                "async-std",
                "smol",
            ])
        );
    }
}
