//! Finds the functions of a crate, in Rust or in Rattle.
//!
//! This is a scanner and not a compiler. It reads only what the referee
//! decides on: which functions exist, which are public, which are total, and
//! what their clauses say. Where it cannot follow the source it leaves a
//! function out or leaves a clause off, so a mistake costs the port a rung
//! and never gives it one. Whether the code is correct is the build's to say.

use std::fs;
use std::path::{Path, PathBuf};

/// One function found in a crate.
#[derive(Debug, Clone)]
pub struct Function {
    /// The function's own name.
    pub name: String,
    /// The type of the inherent `impl` that holds it, if one does.
    pub owner: Option<String>,
    /// The trait, when it is in an `impl Trait for Type`.
    pub of_trait: Option<String>,
    /// Declared `pub`, with no restriction such as `pub(crate)`.
    pub public: bool,
    /// Marked `#[total]`, or inside `#![total]` and not marked `#[partial]`.
    pub total: bool,
    /// Inside `#![dialect(Rust)]`, where a panic is allowed and nothing more is proved.
    pub rust_dialect: bool,
    /// Its clauses, in the order written.
    pub clauses: Vec<Clause>,
    /// Its signature, from the name to the first clause, with single spaces.
    pub signature: String,
    /// The module that holds it, or nothing in the crate's root.
    pub module: Option<String>,
    /// Every module around it is `pub`.
    pub reachable: bool,
    /// Where it is.
    pub file: PathBuf,
    pub line: usize,
}

/// One clause of a contract, such as `ensures fits { .. }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clause {
    /// `ensures`, `requires`, `panics_only_if` and so on.
    pub keyword: String,
    /// The words between the keyword and the brace, usually none or a name.
    pub label: String,
    /// What is inside the braces, with single spaces.
    pub text: String,
}

impl Function {
    /// The name the ledger knows it by: `Type::name`, or `name` for a free function.
    pub fn unit(&self) -> String {
        match (&self.owner, &self.of_trait) {
            (Some(owner), Some(of_trait)) => format!("<{owner} as {of_trait}>::{}", self.name),
            (Some(owner), None) => format!("{owner}::{}", self.name),
            _ => self.name.clone(),
        }
    }

    /// Whether it states what it returns.
    pub fn has_ensures(&self) -> bool {
        self.clauses
            .iter()
            .any(|clause| clause.keyword == "ensures")
    }
}

/// What a scan finds in a crate.
#[derive(Debug, Default)]
pub struct Found {
    pub functions: Vec<Function>,
    /// The types declared `pub`: name, module, and whether every module around it is `pub`.
    types: Vec<(String, Option<String>, bool)>,
    /// Every word of every `pub use`.
    reexported: Vec<String>,
    /// The modules that a `pub use module::*` gives out whole.
    reexported_whole: Vec<String>,
}

impl Found {
    /// Whether a `pub` item is part of the crate's API: its modules are all
    /// `pub`, or a `pub use` names it or the whole of its module.
    fn exported(&self, name: &str, module: &Option<String>, reachable: bool) -> bool {
        reachable
            || self.reexported.iter().any(|word| word == name)
            || module
                .as_ref()
                .is_some_and(|module| self.reexported_whole.contains(module))
    }

    /// The units of work: the public free functions, and the public methods
    /// of the inherent `impl`s of public types. Methods of trait `impl`s are
    /// not units, since a port may answer them with another trait.
    pub fn units(&self) -> Vec<String> {
        let mut units: Vec<String> = self
            .functions
            .iter()
            .filter(|function| function.public && function.of_trait.is_none())
            .filter(|function| match &function.owner {
                Some(owner) => self.types.iter().any(|(name, module, reachable)| {
                    name == owner && self.exported(name, module, *reachable)
                }),
                None => self.exported(&function.name, &function.module, function.reachable),
            })
            .map(|function| function.unit())
            .collect();
        units.sort();
        units.dedup();
        units
    }
}

/// Scans the crate whose root file is `root`, following `mod name;` to other files.
///
/// `features` are the Cargo features taken as on, for `#[cfg(feature = "..")]`.
pub fn scan_crate(root: &Path, features: &[String]) -> Result<Found, String> {
    let mut found = Found::default();
    let scope = Scope {
        owner: None,
        of_trait: None,
        total: false,
        rust_dialect: root.extension().is_some_and(|extension| extension == "rs"),
        module: None,
        reachable: true,
    };
    scan_file(root, true, scope, features, &mut found)?;
    Ok(found)
}

#[derive(Clone)]
struct Scope {
    owner: Option<String>,
    of_trait: Option<String>,
    total: bool,
    rust_dialect: bool,
    module: Option<String>,
    reachable: bool,
}

fn scan_file(
    path: &Path,
    is_root: bool,
    scope: Scope,
    features: &[String],
    found: &mut Found,
) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let tokens = lex(&text);
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        file: path,
        is_root,
        features,
        found,
    };
    parser.items(scope, tokens.len())
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Word,
    Open,
    Close,
    Other,
}

#[derive(Debug, Clone)]
struct Token {
    kind: Kind,
    text: String,
    line: usize,
}

impl Token {
    fn is(&self, text: &str) -> bool {
        self.text == text
    }

    fn is_word(&self) -> bool {
        self.kind == Kind::Word
    }
}

/// Splits source text into tokens, without comments.
/// `text` as the scanner writes a clause: its tokens, with single spaces.
pub fn spaced(text: &str) -> String {
    lex(text)
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn lex(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut line = 1;
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        if c == '\n' {
            line += 1;
            at += 1;
        } else if c.is_whitespace() {
            at += 1;
        } else if c == '/' && chars.get(at + 1) == Some(&'/') {
            while at < chars.len() && chars[at] != '\n' {
                at += 1;
            }
        } else if c == '/' && chars.get(at + 1) == Some(&'*') {
            let mut depth = 1;
            at += 2;
            while at < chars.len() && depth > 0 {
                if chars[at] == '/' && chars.get(at + 1) == Some(&'*') {
                    depth += 1;
                    at += 2;
                } else if chars[at] == '*' && chars.get(at + 1) == Some(&'/') {
                    depth -= 1;
                    at += 2;
                } else {
                    if chars[at] == '\n' {
                        line += 1;
                    }
                    at += 1;
                }
            }
        } else if let Some(end) = raw_string_end(&chars, at) {
            let started = line;
            line += chars[at..end].iter().filter(|c| **c == '\n').count();
            tokens.push(Token {
                kind: Kind::Other,
                text: chars[at..end].iter().collect(),
                line: started,
            });
            at = end;
        } else if c == '"' {
            let started = line;
            let start = at;
            at += 1;
            while at < chars.len() && chars[at] != '"' {
                if chars[at] == '\\' {
                    at += 1;
                }
                if chars.get(at) == Some(&'\n') {
                    line += 1;
                }
                at += 1;
            }
            at = (at + 1).min(chars.len());
            tokens.push(Token {
                kind: Kind::Other,
                text: chars[start..at].iter().collect(),
                line: started,
            });
        } else if c == '\'' {
            let start = at;
            if chars.get(at + 1) == Some(&'\\') {
                // An escaped character literal, such as '\n' or '\''.
                at += 3;
                while at < chars.len() && chars[at] != '\'' {
                    at += 1;
                }
                at = (at + 1).min(chars.len());
            } else if chars.get(at + 2) == Some(&'\'') {
                at += 3;
            } else {
                // A lifetime or a label.
                at += 1;
                while at < chars.len() && is_word_char(chars[at]) {
                    at += 1;
                }
            }
            tokens.push(Token {
                kind: Kind::Other,
                text: chars[start..at.min(chars.len())].iter().collect(),
                line,
            });
        } else if c.is_alphanumeric() || c == '_' {
            let start = at;
            while at < chars.len() && is_word_char(chars[at]) {
                at += 1;
            }
            tokens.push(Token {
                kind: if c.is_numeric() {
                    Kind::Other
                } else {
                    Kind::Word
                },
                text: chars[start..at].iter().collect(),
                line,
            });
        } else {
            let kind = match c {
                '(' | '[' | '{' => Kind::Open,
                ')' | ']' | '}' => Kind::Close,
                _ => Kind::Other,
            };
            tokens.push(Token {
                kind,
                text: c.to_string(),
                line,
            });
            at += 1;
        }
    }
    tokens
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The end of a raw or byte string that starts at `at`, if one does.
fn raw_string_end(chars: &[char], at: usize) -> Option<usize> {
    let mut next = at;
    if chars.get(next) == Some(&'b') {
        next += 1;
    }
    let raw = chars.get(next) == Some(&'r');
    if raw {
        next += 1;
    }
    if next == at {
        return None;
    }
    let mut hashes = 0;
    while raw && chars.get(next) == Some(&'#') {
        hashes += 1;
        next += 1;
    }
    if chars.get(next) != Some(&'"') {
        return None;
    }
    next += 1;
    if !raw {
        while next < chars.len() && chars[next] != '"' {
            if chars[next] == '\\' {
                next += 1;
            }
            next += 1;
        }
        return Some((next + 1).min(chars.len()));
    }
    while next < chars.len() {
        if chars[next] == '"' && (1..=hashes).all(|i| chars.get(next + i) == Some(&'#')) {
            return Some(next + 1 + hashes);
        }
        next += 1;
    }
    Some(chars.len())
}

/// The clause keywords of Rattle's reference, under "Each clause".
const CLAUSES: [&str; 8] = [
    "ensures",
    "requires",
    "panics_only_if",
    "total_if",
    "canceled",
    "always",
    "spec",
    "ghost",
];

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    file: &'a Path,
    is_root: bool,
    features: &'a [String],
    found: &'a mut Found,
}

/// What the attributes before an item say.
#[derive(Default)]
struct Marks {
    skip: bool,
    total: bool,
    partial: bool,
    test: bool,
}

impl Parser<'_> {
    fn peek(&self, ahead: usize) -> Option<&Token> {
        self.tokens.get(self.at + ahead)
    }

    fn here(&self, text: &str) -> bool {
        self.peek(0).is_some_and(|token| token.is(text))
    }

    /// With `self.at` on an opening bracket, the index just past its partner.
    fn group_end(&self, open: usize) -> usize {
        let mut depth = 0usize;
        let mut at = open;
        while at < self.tokens.len() {
            match self.tokens[at].kind {
                Kind::Open => depth += 1,
                Kind::Close => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return at + 1;
                    }
                }
                _ => {}
            }
            at += 1;
        }
        self.tokens.len()
    }

    fn join(&self, from: usize, to: usize) -> String {
        let texts: Vec<&str> = self.tokens[from..to]
            .iter()
            .map(|token| token.text.as_str())
            .collect();
        texts.join(" ")
    }

    /// Reads items until `end`, which is the end of a file or of a block.
    fn items(&mut self, mut scope: Scope, end: usize) -> Result<(), String> {
        while self.at < end {
            let marks = self.attributes(&mut scope, end);
            if self.at >= end {
                break;
            }
            let start = self.at;
            let public = self.visibility();
            self.qualifiers();
            let Some(token) = self.peek(0).cloned() else {
                break;
            };
            if token.is("fn") {
                self.function(&scope, &marks, public, end);
            } else if token.is("impl") {
                self.implementation(&scope, &marks, end)?;
            } else if token.is("mod") {
                self.module(&scope, &marks, public, end)?;
            } else if token.is("struct") || token.is("enum") || token.is("union") {
                if let Some(name) = self.peek(1).filter(|name| name.is_word())
                    && public
                    && !marks.skip
                {
                    self.found.types.push((
                        name.text.clone(),
                        scope.module.clone(),
                        scope.reachable,
                    ));
                }
                self.skip_item(end);
            } else if token.is("use") && public && !marks.skip {
                self.reexport(end);
            } else {
                self.at = start;
                self.skip_item(end);
            }
        }
        self.at = end;
        Ok(())
    }

    /// Reads `#[..]` and `#![..]`. Inner attributes change the scope.
    fn attributes(&mut self, scope: &mut Scope, end: usize) -> Marks {
        let mut marks = Marks::default();
        while self.at < end && self.here("#") {
            let inner = self.peek(1).is_some_and(|token| token.is("!"));
            let open = self.at + 1 + usize::from(inner);
            if !self.tokens.get(open).is_some_and(|token| token.is("[")) {
                break;
            }
            let close = self.group_end(open);
            let words: Vec<&str> = self.tokens[open + 1..close - 1]
                .iter()
                .map(|token| token.text.as_str())
                .collect();
            self.at = close;
            match words.as_slice() {
                ["total"] if inner => scope.total = true,
                ["partial"] if inner => scope.total = false,
                ["dialect", "(", "Rust", ")"] if inner => scope.rust_dialect = true,
                ["dialect", "(", "Rattle", ")"] if inner => scope.rust_dialect = false,
                ["total"] => marks.total = true,
                ["partial"] => marks.partial = true,
                ["test"] => marks.test = true,
                ["cfg", "(", rest @ .., ")"] if !inner && !holds(rest, self.features) => {
                    marks.skip = true;
                }
                _ => {}
            }
        }
        marks
    }

    /// Reads `pub` or `pub(..)`. Only a plain `pub` is public.
    fn visibility(&mut self) -> bool {
        if !self.here("pub") {
            return false;
        }
        self.at += 1;
        if self.here("(") {
            self.at = self.group_end(self.at);
            return false;
        }
        true
    }

    /// Skips `const`, `unsafe`, `async` and `extern ".."` before `fn`.
    fn qualifiers(&mut self) {
        let start = self.at;
        while let Some(token) = self.peek(0) {
            if token.is("const") || token.is("unsafe") || token.is("async") || token.is("default") {
                self.at += 1;
            } else if token.is("extern") {
                self.at += 1;
                if self
                    .peek(0)
                    .is_some_and(|token| token.text.starts_with('"'))
                {
                    self.at += 1;
                }
            } else {
                break;
            }
        }
        // `const NAME: ..`, `unsafe impl ..` and the like are other items.
        if !self.here("fn") && !self.here("impl") {
            self.at = start;
        }
    }

    /// Skips an item that is not read: to a `;`, or past a block in braces.
    fn skip_item(&mut self, end: usize) {
        while self.at < end {
            let token = &self.tokens[self.at];
            if token.is(";") {
                self.at += 1;
                return;
            }
            if token.kind == Kind::Open {
                let brace = token.is("{");
                self.at = self.group_end(self.at).min(end);
                if brace {
                    return;
                }
            } else if token.kind == Kind::Close {
                // A stray bracket: stop here and let the caller's bound end it.
                self.at += 1;
                return;
            } else {
                self.at += 1;
            }
        }
    }

    /// Skips `<..>` after a name, where `->` does not close it.
    fn generics(&mut self, end: usize) {
        if !self.here("<") {
            return;
        }
        let mut depth = 0usize;
        while self.at < end {
            let token = &self.tokens[self.at];
            if token.kind == Kind::Open {
                self.at = self.group_end(self.at).min(end);
                continue;
            }
            if token.is("<") {
                depth += 1;
            } else if token.is(">") && !(self.at > 0 && self.tokens[self.at - 1].is("-")) {
                depth -= 1;
                if depth == 0 {
                    self.at += 1;
                    return;
                }
            }
            self.at += 1;
        }
    }

    fn function(&mut self, scope: &Scope, marks: &Marks, public: bool, end: usize) {
        let line = self.tokens[self.at].line;
        self.at += 1;
        let Some(name) = self
            .peek(0)
            .filter(|token| token.is_word())
            .map(|token| token.text.clone())
        else {
            self.skip_item(end);
            return;
        };
        let signature_start = self.at;
        self.at += 1;
        self.generics(end);
        if self.here("(") {
            self.at = self.group_end(self.at).min(end);
        }
        // The tail: a result type, a `where`, clauses, and then the body.
        let mut clauses = Vec::new();
        let mut signature_end = None;
        let mut since = self.at;
        while self.at < end {
            let token = &self.tokens[self.at];
            if token.is(";") {
                self.at += 1;
                break;
            }
            if token.kind == Kind::Close {
                break;
            }
            if token.is("{") {
                let close = self.group_end(self.at).min(end);
                match self.clause_before(since, self.at) {
                    Some(keyword_at) => {
                        signature_end.get_or_insert(keyword_at);
                        clauses.push(Clause {
                            keyword: self.tokens[keyword_at].text.clone(),
                            label: self.join(keyword_at + 1, self.at),
                            text: self.join(self.at + 1, close - 1),
                        });
                        self.at = close;
                        since = close;
                    }
                    None => {
                        signature_end.get_or_insert(self.at);
                        self.at = close;
                        break;
                    }
                }
            } else if token.kind == Kind::Open {
                self.at = self.group_end(self.at).min(end);
            } else {
                self.at += 1;
            }
        }
        if marks.skip || marks.test {
            return;
        }
        let signature_end = signature_end.unwrap_or(self.at).max(signature_start);
        self.found.functions.push(Function {
            name,
            owner: scope.owner.clone(),
            of_trait: scope.of_trait.clone(),
            public,
            total: !marks.partial && (marks.total || scope.total),
            rust_dialect: scope.rust_dialect,
            clauses,
            signature: self.join(signature_start, signature_end),
            module: scope.module.clone(),
            reachable: scope.reachable,
            file: self.file.to_path_buf(),
            line,
        });
    }

    /// Whether the brace at `brace` opens a clause. If so, where its keyword is.
    fn clause_before(&self, since: usize, brace: usize) -> Option<usize> {
        let is_keyword =
            |at: usize| at >= since && CLAUSES.contains(&self.tokens[at].text.as_str());
        // `ensures {`, `ensures name {`, `ensures* {`, `ghost name: {`.
        if brace >= 1 && is_keyword(brace - 1) {
            return Some(brace - 1);
        }
        if brace >= 2 && is_keyword(brace - 2) {
            let between = &self.tokens[brace - 1];
            if between.is_word() || between.is("*") {
                return Some(brace - 2);
            }
        }
        if brace >= 3
            && is_keyword(brace - 3)
            && self.tokens[brace - 3].is("ghost")
            && self.tokens[brace - 1].is(":")
        {
            return Some(brace - 3);
        }
        None
    }

    fn implementation(&mut self, scope: &Scope, marks: &Marks, end: usize) -> Result<(), String> {
        self.at += 1;
        self.generics(end);
        let header_start = self.at;
        while self.at < end && !self.here("{") && !self.here(";") {
            if self.tokens[self.at].kind == Kind::Open {
                self.at = self.group_end(self.at).min(end);
            } else {
                self.at += 1;
            }
        }
        let header_end = self.at;
        if !self.here("{") {
            self.at = (self.at + 1).min(end);
            return Ok(());
        }
        let close = self.group_end(self.at).min(end);
        if marks.skip {
            self.at = close;
            return Ok(());
        }
        let split = self.top_level(header_start, header_end, "for");
        let (of_trait, type_start) = match split {
            Some(at) => (self.type_name(header_start, at), at + 1),
            None => (None, header_start),
        };
        let owner = self.type_name(type_start, header_end);
        let inner = Scope {
            owner: owner.clone(),
            of_trait: if split.is_some() {
                Some(of_trait.unwrap_or_else(|| "?".to_string()))
            } else {
                None
            },
            ..scope.clone()
        };
        self.at += 1;
        if owner.is_some() {
            self.items(inner, close - 1)?;
        }
        self.at = close;
        Ok(())
    }

    /// The first `word` between `from` and `to` that is outside every `<..>`.
    fn top_level(&self, from: usize, to: usize, word: &str) -> Option<usize> {
        let mut depth = 0usize;
        for at in from..to {
            let token = &self.tokens[at];
            if token.is("<") {
                depth += 1;
            } else if token.is(">") && !self.tokens[at - 1].is("-") {
                depth = depth.saturating_sub(1);
            } else if depth == 0 && token.is(word) {
                return Some(at);
            }
        }
        None
    }

    /// The last name of the path that starts a type: `ArrayVec` in `a::ArrayVec<T, CAP>`.
    fn type_name(&self, from: usize, to: usize) -> Option<String> {
        let mut name = None;
        for token in &self.tokens[from..to] {
            if token.is("<") || token.is("where") || token.kind == Kind::Open {
                break;
            }
            if token.is_word() && !token.is("mut") && !token.is("dyn") && !token.is("const") {
                name = Some(token.text.clone());
            }
        }
        name
    }

    /// Reads a `pub use`, and keeps what it gives out.
    fn reexport(&mut self, end: usize) {
        while self.at < end && !self.here(";") {
            let token = &self.tokens[self.at];
            if token.is("*") && self.at >= 3 && self.tokens[self.at - 3].is_word() {
                self.found
                    .reexported_whole
                    .push(self.tokens[self.at - 3].text.clone());
            } else if token.is_word() {
                self.found.reexported.push(token.text.clone());
            }
            self.at += 1;
        }
        self.at = (self.at + 1).min(end);
    }

    fn module(
        &mut self,
        scope: &Scope,
        marks: &Marks,
        public: bool,
        end: usize,
    ) -> Result<(), String> {
        self.at += 1;
        let Some(name) = self
            .peek(0)
            .filter(|token| token.is_word())
            .map(|token| token.text.clone())
        else {
            self.skip_item(end);
            return Ok(());
        };
        self.at += 1;
        let scope = &Scope {
            module: Some(name.clone()),
            reachable: scope.reachable && public,
            ..scope.clone()
        };
        if self.here("{") {
            let close = self.group_end(self.at).min(end);
            if !marks.skip {
                self.at += 1;
                self.items(scope.clone(), close - 1)?;
            }
            self.at = close;
            return Ok(());
        }
        self.skip_item(end);
        if marks.skip {
            return Ok(());
        }
        let Some(path) = self.module_file(&name) else {
            return Err(format!(
                "{}: `mod {name};` names no file",
                self.file.display()
            ));
        };
        // A `.rs` file is in the Rust dialect, and that covers the file alone:
        // a `.rt` file below it is plain Rattle. `#![dialect(Rust)]` in a
        // `.rt` file covers the files below it too.
        let rust = |file: &Path| file.extension().is_some_and(|extension| extension == "rs");
        let child = Scope {
            owner: None,
            of_trait: None,
            rust_dialect: rust(&path) || (scope.rust_dialect && !rust(self.file)),
            ..scope.clone()
        };
        scan_file(&path, false, child, self.features, self.found)
    }

    /// The file of `mod name;`, beside this one or in its folder. A `.rt` file
    /// and a `.rs` file can each name a module of the other kind.
    fn module_file(&self, name: &str) -> Option<PathBuf> {
        let folder = self.file.parent()?;
        let extension = self.file.extension()?.to_str()?;
        let other = if extension == "rs" { "rt" } else { "rs" };
        let stem = self.file.file_stem()?.to_str()?;
        let mut folders = vec![folder.to_path_buf()];
        if !self.is_root && stem != "mod" {
            folders.insert(0, folder.join(stem));
        }
        for folder in folders {
            for extension in [extension, other] {
                for candidate in [
                    folder.join(format!("{name}.{extension}")),
                    folder.join(name).join(format!("mod.{extension}")),
                ] {
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
        None
    }
}

/// Whether a `cfg` holds: tests are off, the given features are on, and
/// anything this does not know is taken to hold.
fn holds(words: &[&str], features: &[String]) -> bool {
    match words {
        ["test"] => false,
        ["feature", "=", name] => features
            .iter()
            .any(|feature| format!("\"{feature}\"") == *name),
        ["not", "(", rest @ .., ")"] => !holds(rest, features),
        ["all", "(", rest @ .., ")"] => split_commas(rest).iter().all(|part| holds(part, features)),
        ["any", "(", rest @ .., ")"] => split_commas(rest).iter().any(|part| holds(part, features)),
        _ => true,
    }
}

fn split_commas<'a>(words: &'a [&'a str]) -> Vec<&'a [&'a str]> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (at, word) in words.iter().enumerate() {
        match *word {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                parts.push(&words[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    if start < words.len() {
        parts.push(&words[start..]);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Scans `text` as a crate's root file with the given name.
    fn scan(name: &str, text: &str) -> Found {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!(
            "sistrum-scan-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(name), text).unwrap();
        let found = scan_crate(&folder.join(name), &["std".to_string()]).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        found
    }

    fn function<'a>(found: &'a Found, unit: &str) -> &'a Function {
        found
            .functions
            .iter()
            .find(|function| function.unit() == unit)
            .unwrap_or_else(|| panic!("no {unit}"))
    }

    #[test]
    fn clauses_are_read_with_their_names_and_the_body_is_not_one() {
        let found = scan(
            "lib.rt",
            r#"
            impl<T, const CAP: usize> ArrayVec<T, CAP> {
                pub fn try_insert(&mut self, index: usize, element: T) -> Result<(), CapacityError<T>>
                where
                    T: Drop,
                    ensures in_bounds { index ≤ length self.old }
                    ensures fits { length self.old < CAP → (result ≡ Ok tt) × (self.new ≡ specs.insert_at self.old index element) }
                    requires* { specs.bytes_at place size }
                    ghost limit: { ℕ }
                    panics_only_if { length self.old < index }
                {
                    if index > len { panic!() }
                    Ok(())
                }
            }
            "#,
        );
        let function = function(&found, "ArrayVec::try_insert");
        let keywords: Vec<&str> = function
            .clauses
            .iter()
            .map(|clause| clause.keyword.as_str())
            .collect();
        assert_eq!(
            keywords,
            ["ensures", "ensures", "requires", "ghost", "panics_only_if"]
        );
        assert_eq!(function.clauses[0].label, "in_bounds");
        assert_eq!(function.clauses[0].text, "index ≤ length self . old");
        assert_eq!(function.clauses[2].label, "*");
        assert!(function.signature.starts_with("try_insert ( & mut self"));
        assert!(function.signature.ends_with("T : Drop ,"));
        assert!(function.has_ensures());
    }

    #[test]
    fn comments_and_strings_hold_no_clauses_and_no_functions() {
        let found = scan(
            "lib.rt",
            r##"
            // pub fn ghost_one() ensures { ⊤ } {}
            /* pub fn ghost_two() {} /* nested */ pub fn ghost_three() {} */
            pub fn real() -> &'static str {
                let brace = '{';
                let quote = '\'';
                let raw = r#"pub fn inside() ensures { ⊤ } {}"#;
                "ensures { ⊤ } }"
            }
            pub fn after() {}
            "##,
        );
        let names: Vec<String> = found.functions.iter().map(Function::unit).collect();
        assert_eq!(names, ["real", "after"]);
        assert!(!function(&found, "real").has_ensures());
    }

    #[test]
    fn total_and_dialect_follow_the_attributes() {
        let found = scan(
            "lib.rt",
            r#"
            #![total]
            pub fn by_default() {}
            #[partial]
            pub fn opted_out() {}
            mod inner {
                #![dialect(Rust)]
                pub fn in_rust() {}
                mod deeper {
                    #![dialect(Rattle)]
                    #![partial]
                    #[total]
                    pub fn marked() {}
                    pub fn unmarked() {}
                }
            }
            pub fn after_the_module() {}
            "#,
        );
        let facts = |unit: &str| {
            let function = function(&found, unit);
            (function.total, function.rust_dialect)
        };
        assert_eq!(facts("by_default"), (true, false));
        assert_eq!(facts("opted_out"), (false, false));
        assert_eq!(facts("in_rust"), (true, true));
        assert_eq!(facts("marked"), (true, false));
        assert_eq!(facts("unmarked"), (false, false));
        assert_eq!(facts("after_the_module"), (true, false));
    }

    #[test]
    fn a_rust_file_is_in_the_rust_dialect() {
        let found = scan("lib.rs", "pub fn plain() {}");
        assert!(function(&found, "plain").rust_dialect);
    }

    /// Scans a crate of several files, whose root is the first.
    fn scan_files(files: &[(&str, &str)]) -> Found {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!(
            "sistrum-scan-files-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        for (name, text) in files {
            let file = folder.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let found = scan_crate(&folder.join(files[0].0), &[]).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        found
    }

    #[test]
    fn a_module_may_be_a_file_of_the_other_kind() {
        let found = scan_files(&[
            ("lib.rt", "mod old; mod plain; pub fn root() {}"),
            ("old.rs", "mod below; pub fn copied() {}"),
            ("old/below.rt", "pub fn rewritten() {}"),
            (
                "plain.rt",
                "#![dialect(Rust)] mod inner; pub fn marked() {}",
            ),
            ("plain/inner.rt", "pub fn inherits() {}"),
        ]);
        let dialect = |unit| function(&found, unit).rust_dialect;
        assert!(!dialect("root"));
        assert!(dialect("copied"));
        assert!(!dialect("rewritten"));
        assert!(dialect("marked"));
        assert!(dialect("inherits"));
    }

    #[test]
    fn units_are_what_the_crate_exports() {
        let found = scan(
            "lib.rs",
            r#"
            mod hidden {
                pub struct Kept;
                impl Kept { pub fn shown(&self) {} fn unseen(&self) {} }
                pub struct Dropped;
                impl Dropped { pub fn never(&self) {} }
                pub fn free_kept() {}
                pub fn free_dropped() {}
            }
            mod whole {
                pub fn all_of_it() {}
            }
            pub mod open {
                pub fn reachable() {}
                pub(crate) fn restricted() {}
            }
            pub use hidden::{Kept, free_kept};
            pub use whole::*;

            pub struct Top<T>(T);
            impl<T: Clone, F: Fn(u8) -> u8> Top<(T, F)> {
                pub const fn fixed() -> usize { 0 }
                pub unsafe fn raw(&self) {}
            }
            impl<T> core::fmt::Debug for Top<T> {
                fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { Ok(()) }
            }
            #[cfg(feature = "std")]
            pub fn with_std() {}
            #[cfg(not(feature = "std"))]
            pub fn without_std() {}
            #[cfg(all(feature = "std", any(test, feature = "serde")))]
            pub fn with_serde() {}
            #[test]
            pub fn a_test() {}
            "#,
        );
        assert_eq!(
            found.units(),
            [
                "Kept::shown",
                "Top::fixed",
                "Top::raw",
                "all_of_it",
                "free_kept",
                "reachable",
                "with_std"
            ]
        );
        let debug = found
            .functions
            .iter()
            .find(|function| function.name == "fmt")
            .unwrap();
        assert_eq!(debug.unit(), "<Top as Debug>::fmt");
    }
}
