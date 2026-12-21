//! The schema of a signed content: `Signed.Body.context` (nodo dd19a1e4,
//! `src/identity/schemas.py`).
//!
//! A schema names the type of a message and gives its definition: the text of the `.proto` source
//! of the type and of each type that it reaches, with the comments, and nothing else of the files.
//! The text is a document and the formal names it by its id. Nodo builds the text from the bytes
//! of `contract/celaut.proto`, `contract/extensions/` and the files that they import (the files
//! of `celaut-proto/protos`). The formal names too the stone and the documents of the language
//! (`contract/descriptors/documents/`, copied in `contract/` of this crate, see
//! `contract.lock`). Its line `class` is the id of the class descriptor of a schema
//! (`contract/descriptors/classes/schema.descriptor`, copied too). A reader opens a content
//! only when the context is the schema of the type that it needs, by the exact bytes of the
//! formal (`schemas.is_schema_of`).

use std::sync::OnceLock;

use blake2::{digest::consts::U32, Blake2b, Digest};
use celaut_proto::celaut::Descriptor;

/// The files of `contract/` that this library has, by the path that an import writes.
const CONTRACT: &[(&str, &[u8])] = &[
    (
        "celaut.proto",
        include_bytes!("../../celaut-proto/protos/celaut.proto"),
    ),
    (
        "buffer.proto",
        include_bytes!("../../celaut-proto/protos/buffer.proto"),
    ),
    (
        "extensions/chat.proto",
        include_bytes!("../../celaut-proto/protos/extensions/chat.proto"),
    ),
    (
        "extensions/observe.proto",
        include_bytes!("../../celaut-proto/protos/extensions/observe.proto"),
    ),
];

/// The file that defines the types of each package (`schemas._ROOTS`), in its order.
const ROOTS: &[(&str, &str)] = &[
    ("celaut.chat.", "extensions/chat.proto"),
    ("celaut.observe.", "extensions/observe.proto"),
    ("celaut.", "celaut.proto"),
];

/// `schemas.LANGUAGE_DOCUMENTS`: the documents of the language of the files and of the
/// encoding of the messages on the wire.
const LANGUAGE_DOCUMENTS: &[&[u8]] = &[
    include_bytes!(
        "../contract/descriptors/documents/protobuf-dev-proto3-spec-7712b0c3.descriptor"
    ),
    include_bytes!("../contract/descriptors/documents/protobuf-dev-encoding-7712b0c3.descriptor"),
];

/// `contract/descriptors/signatures/schemes/ed25519.descriptor` (`signed.signature_scheme`).
const ED25519: &[u8] =
    include_bytes!("../contract/descriptors/signatures/schemes/ed25519.descriptor");

/// `schemas.STONE_DOCUMENT`: the document that teaches a reader (`base`).
const STONE: &[u8] = include_bytes!("../contract/descriptors/documents/stone.descriptor");

/// `contract/descriptors/classes/schema.descriptor`: the class descriptor of a schema. Its id
/// is the value of the line `class` (`descriptor_file.class_id("schema")`).
const SCHEMA_CLASS: &[u8] = include_bytes!("../contract/descriptors/classes/schema.descriptor");

const MARKER: &[u8] = b"\n=== formal\n";

/// A schema of a type of the protos of `celaut-proto`: the type of a signed content.
pub trait Schema: prost::Message + Default {
    /// The full name of the type, for example `celaut.Peer`.
    const TYPE: &'static str;
}

macro_rules! schema_of {
    ($($ty:ident),*) => {$(
        impl Schema for celaut_proto::celaut::$ty {
            const TYPE: &'static str = concat!("celaut.", stringify!($ty));
        }
    )*};
}

schema_of!(
    Peer,
    EstimatedCost,
    BalanceStatement,
    ReputationProof,
    StartReceipt,
    TunnelCheckpoint
);

impl Schema for celaut_proto::celaut::observe::ObserveCheckpoint {
    const TYPE: &'static str = "celaut.observe.ObserveCheckpoint";
}

impl Schema for celaut_proto::celaut::chat::ChatEntry {
    const TYPE: &'static str = "celaut.chat.ChatEntry";
}

fn blake2b_256_hex(data: &[u8]) -> String {
    let mut hasher = Blake2b::<U32>::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

/// `descriptor_file.formal_id`: `<type>:<digest>`, the type being the digest of the empty
/// input (`hash_type`).
pub(crate) fn formal_id(formal: &[u8]) -> String {
    format!("{}:{}", blake2b_256_hex(b""), blake2b_256_hex(formal))
}

/// The tags, the prose and the formal of the bytes of a descriptor file
/// (`descriptor_file.parse`). `None` where `parse` raises.
pub(crate) fn parse(data: &[u8]) -> Option<Descriptor> {
    if !data.ends_with(b"\n") || !data.starts_with(b"tags:") {
        return None;
    }
    let at = data.windows(MARKER.len()).position(|w| w == MARKER)?;
    let (head, formal) = (&data[..at], &data[at + MARKER.len()..data.len() - 1]);
    if head.contains(&b'\r') || formal.is_empty() {
        return None;
    }
    let text = std::str::from_utf8(head).ok()?;
    let (first, prose) = text.split_once('\n').unwrap_or((text, ""));
    let tags = first["tags:".len()..]
        .split(',')
        .map(py_strip)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    Some(Descriptor {
        tags,
        prose: prose.trim_matches('\n').to_string(),
        formal: crate::formal_stub::from_text(formal),
    })
}

/// Python `str.isspace` of one character: what `\s` and `str.strip()` read as white space.
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

pub(crate) fn py_strip(s: &str) -> &str {
    s.trim_matches(py_space)
}

/// The signature scheme of nodo, as `signed.signature_scheme` reads it from its file.
// The input is a constant file of the contract, not a peer's bytes: a unit test parses it.
#[allow(clippy::expect_used)]
pub fn signature_scheme() -> Descriptor {
    parse(ED25519).expect("the file of ed25519 is a descriptor file")
}

/// The imports of `text`: `schemas._IMPORT.findall`, the pattern
/// `^\s*import\s+(?:public\s+|weak\s+)?"([^"]+)"\s*;` with `re.MULTILINE`, read by hand. Its
/// parts never give back a character, so one try at each start of a line is the search.
fn imports(text: &str) -> Vec<String> {
    let c: Vec<char> = text.chars().collect();
    let spaces = |mut i: usize| {
        while i < c.len() && py_space(c[i]) {
            i += 1;
        }
        i
    };
    let word = |i: usize, w: &str| {
        let w: Vec<char> = w.chars().collect();
        (c.len() >= i + w.len() && c[i..i + w.len()] == w[..]).then_some(i + w.len())
    };
    let at = |i: usize| -> Option<(String, usize)> {
        let i = word(spaces(i), "import")?;
        let mut j = spaces(i);
        if j == i {
            return None;
        }
        for w in ["public", "weak"] {
            if let Some(k) = word(j, w) {
                let after = spaces(k);
                if after > k && c.get(after) == Some(&'"') {
                    j = after;
                    break;
                }
            }
        }
        if c.get(j) != Some(&'"') {
            return None;
        }
        let end = j + 1 + c[j + 1..].iter().position(|&x| x == '"')?;
        if end == j + 1 {
            return None;
        }
        let semi = spaces(end + 1);
        (c.get(semi) == Some(&';')).then(|| (c[j + 1..end].iter().collect(), semi + 1))
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i <= c.len() {
        if i == 0 || c[i - 1] == '\n' {
            if let Some((name, end)) = at(i) {
                out.push(name);
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn read(rel: &str) -> Option<&'static [u8]> {
    CONTRACT.iter().find(|(r, _)| *r == rel).map(|(_, b)| *b)
}

/// `rel` and each file that it imports, at all depths (`schemas._closure`). `None` for a file
/// that this library does not have (nodo raises).
fn closure(root: &str) -> Option<Vec<String>> {
    let mut seen: Vec<String> = Vec::new();
    let mut todo = vec![root.to_string()];
    while let Some(rel) = todo.pop() {
        if seen.contains(&rel) {
            continue;
        }
        let text = std::str::from_utf8(read(&rel)?).ok()?;
        todo.extend(imports(text));
        seen.push(rel);
    }
    Some(seen)
}

/// The file that defines `type_name` (`schemas.root_of`). `None` for a type of no known
/// package, or of a package whose files this library does not have.
fn root_of(type_name: &str) -> Option<&'static str> {
    ROOTS
        .iter()
        .find(|(prefix, _)| type_name.starts_with(prefix))
        .map(|(_, root)| *root)
}

/// The line `language`: the ids of the documents of the language, sorted (`schemas.language`).
// The documents are constant files of the contract, not a peer's bytes: a unit test parses them.
#[allow(clippy::expect_used)]
fn language() -> &'static str {
    static LANGUAGE: OnceLock<String> = OnceLock::new();
    LANGUAGE.get_or_init(|| {
        let mut ids: Vec<String> = LANGUAGE_DOCUMENTS
            .iter()
            .map(|d| {
                let file = parse(d).expect("a document is a descriptor file");
                formal_id(&crate::formal_stub::text_bytes(&file.formal))
            })
            .collect();
        ids.sort();
        ids.join(",")
    })
}

/// The id of the stone (`schemas.base`): the document that teaches a reader.
// The stone is a constant file of the contract, not a peer's bytes: a unit test parses it.
#[allow(clippy::expect_used)]
fn base() -> &'static str {
    static BASE: OnceLock<String> = OnceLock::new();
    BASE.get_or_init(|| {
        let file = parse(STONE).expect("the stone is a descriptor file");
        formal_id(&crate::formal_stub::text_bytes(&file.formal))
    })
}

/// The id of the class descriptor of a schema (`descriptor_file.class_id("schema")`): the
/// value of the line `class`.
// The class descriptor is a constant file of the contract, not a peer's bytes: a unit test
// parses it.
#[allow(clippy::expect_used)]
fn class() -> &'static str {
    static CLASS: OnceLock<String> = OnceLock::new();
    CLASS.get_or_init(|| {
        let file = parse(SCHEMA_CLASS).expect("a class descriptor file");
        formal_id(&crate::formal_stub::text_bytes(&file.formal))
    })
}

/// `text` with each comment and each string as spaces: the same length, the same newlines
/// (`schemas._blank_comments_and_strings`). It works on characters, as Python does.
fn blank_comments_and_strings(text: &[char]) -> Vec<char> {
    let blank = |from: usize, to: usize, out: &mut Vec<char>| {
        out.extend(
            text[from..to]
                .iter()
                .map(|&c| if c == '\n' { '\n' } else { ' ' }),
        );
    };
    let find = |from: usize, what: &[char]| {
        (from..text.len().saturating_sub(what.len() - 1))
            .find(|&k| text[k..k + what.len()] == *what)
    };
    let (mut out, mut i, n) = (Vec::with_capacity(text.len()), 0, text.len());
    while i < n {
        let j = if text[i] == '/' && text.get(i + 1) == Some(&'/') {
            find(i, &['\n']).unwrap_or(n)
        } else if text[i] == '/' && text.get(i + 1) == Some(&'*') {
            find(i + 2, &['*', '/']).map_or(n, |k| k + 2)
        } else if text[i] == '"' || text[i] == '\'' {
            let mut j = i + 1;
            while j < n && text[j] != text[i] {
                j += if text[j] == '\\' { 2 } else { 1 };
            }
            (j + 1).min(n)
        } else {
            out.push(text[i]);
            i += 1;
            continue;
        };
        blank(i, j, &mut out);
        i = j;
    }
    out
}

/// A message, an enum or a service of the top level of a file, with its comments
/// (`schemas._Definition`).
struct Definition {
    name: String,
    /// As the file has it, with the comment before it.
    text: String,
    /// The same, with no comment and no string.
    code: String,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `(?:message|enum|service)\s+(\w+)\s*\{` matched at `i` (`schemas._DEFINITION.match`):
/// the name and the index after the `{`.
fn definition_at(code: &[char], i: usize) -> Option<(String, usize)> {
    let keyword = ["message", "enum", "service"].into_iter().find_map(|k| {
        let k: Vec<char> = k.chars().collect();
        (code.len() >= i + k.len() && code[i..i + k.len()] == k[..]).then_some(i + k.len())
    })?;
    let mut j = keyword;
    while j < code.len() && py_space(code[j]) {
        j += 1;
    }
    if j == keyword {
        return None;
    }
    let start = j;
    while j < code.len() && is_word(code[j]) {
        j += 1;
    }
    if j == start {
        return None;
    }
    let name: String = code[start..j].iter().collect();
    while j < code.len() && py_space(code[j]) {
        j += 1;
    }
    (code.get(j) == Some(&'{')).then_some((name, j + 1))
}

/// The definitions of the top level of the file `source`, in the order of the file
/// (`schemas._definitions`).
fn definitions(source: &str) -> Vec<Definition> {
    let text: Vec<char> = source.chars().collect();
    let code = blank_comments_and_strings(&text);
    let mut starts = vec![0usize];
    let mut lines: Vec<&[char]> = Vec::new();
    let mut from = 0;
    for (k, &c) in text.iter().enumerate() {
        if c == '\n' {
            lines.push(&text[from..k]);
            from = k + 1;
            starts.push(from);
        }
    }
    lines.push(&text[from..]);
    let slice = |a: usize, b: usize, of: &[char]| of[a..b].iter().collect::<String>();
    let (mut found, mut depth, mut i) = (Vec::new(), 0i64, 0usize);
    while i < code.len() {
        if depth == 0 && (i == 0 || code[i - 1] == '\n') {
            if let Some((name, mut j)) = definition_at(&code, i) {
                let mut level = 1i64;
                while j < code.len() && level != 0 {
                    level += match code[j] {
                        '{' => 1,
                        '}' => -1,
                        _ => 0,
                    };
                    j += 1;
                }
                let end = (j..code.len())
                    .find(|&k| code[k] == '\n')
                    .unwrap_or(code.len());
                let Some(mut first) = starts.iter().position(|&s| s == i) else {
                    return found;
                };
                while first > 0
                    && lines[first - 1].iter().copied().find(|&c| !py_space(c)) == Some('/')
                    && lines[first - 1]
                        .iter()
                        .copied()
                        .filter(|&c| !py_space(c))
                        .nth(1)
                        == Some('/')
                {
                    first -= 1;
                }
                found.push(Definition {
                    name,
                    text: slice(starts[first], end, &text),
                    code: slice(i, end, &code),
                });
                i = end;
                continue;
            }
        }
        depth += match code[i] {
            '{' => 1,
            '}' => -1,
            _ => 0,
        };
        i += 1;
    }
    found
}

/// The package of a file (`schemas._PACKAGE`): `^package\s+([\w.]+)\s*;`, read on each line.
fn package_of(source: &str) -> Option<String> {
    source
        .lines()
        .find_map(|line| package_line(line).map(str::to_string))
}

fn package_line(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("package")?;
    let name = py_strip_start(rest);
    if name.len() == rest.len() {
        return None;
    }
    let end = name
        .find(|c: char| !(is_word(c) || c == '.'))
        .unwrap_or(name.len());
    let (word, after) = name.split_at(end);
    (!word.is_empty() && py_strip_start(after).starts_with(';')).then_some(word)
}

fn py_strip_start(s: &str) -> &str {
    s.trim_start_matches(py_space)
}

/// The header of a file (`schemas._HEADER`): its `syntax` line and its `package` line, each
/// stripped, joined by a newline. The patterns end with `\s*$`, so a line that has anything
/// after its `;` is not a header.
fn header_of(source: &str) -> String {
    source
        .lines()
        .filter(|line| {
            let end = line.trim_end_matches(py_space);
            let syntax = line
                .strip_prefix("syntax")
                .is_some_and(|rest| py_strip_start(rest).starts_with('=') && end.ends_with(';'));
            let package = package_line(line).is_some() && end.ends_with(';');
            syntax || package
        })
        .map(py_strip)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The words of `code` (`schemas._IDENTIFIER.findall`: `[A-Za-z_]\w*`).
fn identifiers(code: &str) -> Vec<String> {
    let c: Vec<char> = code.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        if c[i].is_ascii_alphabetic() || c[i] == '_' {
            let start = i;
            while i < c.len() && is_word(c[i]) {
                i += 1;
            }
            out.push(c[start..i].iter().collect());
        } else {
            i += 1;
        }
    }
    out
}

/// The definition of `type_name` and of each type that it reaches, at all depths: one text for
/// each file that has a definition of the closure, in the order of the closure
/// (`schemas._extracts`). The text is the header of the file and the definitions, with their
/// comments, in the order of the file. `None` where nodo raises `KeyError`.
fn extracts(type_name: &str) -> Option<Vec<String>> {
    let root = root_of(type_name)?;
    let files = closure(root)?;
    let mut sources = Vec::new();
    for rel in &files {
        sources.push(std::str::from_utf8(read(rel)?).ok()?);
    }
    let defs: Vec<Vec<Definition>> = sources.iter().map(|s| definitions(s)).collect();
    // The first definition of each name wins, the root first: (file, index in the file).
    let mut by_name: std::collections::HashMap<&str, (usize, usize)> = Default::default();
    for (f, list) in defs.iter().enumerate() {
        for (d, def) in list.iter().enumerate() {
            by_name.entry(def.name.as_str()).or_insert((f, d));
        }
    }
    let package = package_of(sources[0])?;
    let first = type_name
        .strip_prefix(&format!("{package}."))?
        .split('.')
        .next()?;
    if by_name.get(first)?.0 != 0 {
        return None;
    }
    let mut needed = std::collections::HashSet::from([first]);
    let mut todo = vec![first];
    while let Some(name) = todo.pop() {
        let (f, d) = by_name[name];
        for word in identifiers(&defs[f][d].code) {
            if let Some((key, _)) = by_name.get_key_value(word.as_str()) {
                if needed.insert(key) {
                    todo.push(key);
                }
            }
        }
    }
    let mut out = Vec::new();
    for (f, source) in sources.iter().enumerate() {
        let chosen: Vec<&str> = defs[f]
            .iter()
            .enumerate()
            .filter(|(d, def)| {
                needed.contains(def.name.as_str()) && by_name[def.name.as_str()] == (f, *d)
            })
            .map(|(_, def)| def.text.as_str())
            .collect();
        if !chosen.is_empty() {
            out.push(format!(
                "{}\n\n{}\n",
                header_of(source),
                chosen.join("\n\n")
            ));
        }
    }
    Some(out)
}

/// The formal of the schema of `type_name` (`schemas._formal`): the `key=value` lines of
/// `node_identity.component_formal`, sorted by key. `None` where nodo raises.
pub fn formal(type_name: &str) -> Option<Vec<u8>> {
    let mut documents: Vec<String> = extracts(type_name)?
        .iter()
        .map(|text| formal_id(text.as_bytes()))
        .collect();
    documents.sort();
    let documents = documents.join(",");
    let pairs = std::collections::BTreeMap::from([
        ("base", base()),
        ("class", class()),
        ("documents", documents.as_str()),
        ("language", language()),
        ("type", type_name),
    ]);
    let lines: Vec<String> = pairs.iter().map(|(k, v)| format!("{k}={v}")).collect();
    Some(lines.join("\n").into_bytes())
}

/// The schema of `type_name` (for example `celaut.Peer`), as nodo writes it in a context
/// (`schemas.schema`).
pub fn schema(type_name: &str) -> Option<Descriptor> {
    Some(Descriptor {
        tags: vec![type_name.to_string()],
        prose: String::new(),
        formal: crate::formal_stub::from_text(&formal(type_name)?),
    })
}

/// Whether `context` is the schema of `type_name` that this library knows, by the bytes of
/// the formal (`schemas.is_schema_of`). An absent context has an empty formal: never.
pub fn is_schema_of(context: Option<&Descriptor>, type_name: &str) -> bool {
    let given = context.map(|c| crate::formal_stub::text_bytes(&c.formal)).unwrap_or_default();
    !given.is_empty() && formal(type_name).as_deref() == Some(given.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The id of the formal of each schema, as `schemas._formal` of nodo dd19a1e4 gives it
    /// (`descriptor_file.formal_id`). The first id is the type of the hash.
    const NODO: &[(&str, &str)] = &[
        (
            "celaut.Peer",
            "85c42cb9a88ac5afa769988c86442248d0410a35118762bf6e9714d0c27eec51",
        ),
        (
            "celaut.EstimatedCost",
            "347e2d874c60970fdcb110de5247495a90de7883beafa7982457467bebe04bdd",
        ),
        (
            "celaut.BalanceStatement",
            "fa3284c57fb60b8e54b88448f26f768f0af1fc3cd0595d51b0a7afe64ae11f61",
        ),
        (
            "celaut.ReputationProof",
            "b22ae8a75c2926f974ef712a474400fbcde027d2aef7206c26b4ca97a434db81",
        ),
        (
            "celaut.StartReceipt",
            "51ff619cecbf6515adb164302949ca1e3e40d03de74972a3b3ee36a6baa2b02b",
        ),
        (
            "celaut.TunnelCheckpoint",
            "51f29ebacbb1777a2530c3a6f322414122cb39cdf0b7af8c7aca880fa04acd9b",
        ),
        (
            "celaut.observe.ObserveCheckpoint",
            "8ea29b29067b2262858733e17bb74c97902d72857a116eb57df6201982773389",
        ),
        (
            "celaut.chat.ChatEntry",
            "5b8f2fd7122f5dd94926a1ee612bd6552c1dff08ba4dcf508e8f623334c8d338",
        ),
        (
            "celaut.Service",
            "b134063c2474950e82500dc13202e092fb6b5f8847c80a1e4de21a26ba5d8198",
        ),
    ];

    #[test]
    fn the_formal_of_each_schema_is_the_formal_of_nodo() {
        for (type_name, digest) in NODO {
            let formal = formal(type_name).expect("a type of the contract");
            let id = formal_id(&formal);
            assert_eq!(
                id.split_once(':').map(|(_, d)| d),
                Some(*digest),
                "{type_name}"
            );
        }
    }

    #[test]
    fn a_type_of_no_package_or_not_defined_has_no_schema() {
        assert!(formal("other.Peer").is_none());
        assert!(formal("celaut.NoSuchType").is_none());
    }
}
