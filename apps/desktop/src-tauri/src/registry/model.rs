use super::*;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Data {
    pub kind: u32,
    pub bytes: Vec<u8>,
}
impl Data {
    pub fn number(&self) -> Option<u32> {
        if self.kind != 4 {
            return None;
        }
        Some(u32::from_le_bytes(self.bytes.as_slice().try_into().ok()?))
    }
    pub fn parse(kind: u32, s: &str) -> R<Self> {
        if s.len() > 16384 || s.contains('\0') {
            return Err("Invalid or oversized data.".into());
        }
        let bytes = match kind {
            1 | 2 | 7 => {
                let mut text = s.to_owned();
                if kind == 7 {
                    if s.lines().any(str::is_empty) {
                        return Err("Use one nonempty string per line.".into());
                    }
                    text = s.lines().collect::<Vec<_>>().join("\0");
                    text.push('\0');
                }
                text.encode_utf16()
                    .chain([0])
                    .flat_map(u16::to_le_bytes)
                    .collect()
            }
            4 => s
                .parse::<u32>()
                .map_err(|_| "Enter an unsigned 32-bit decimal number.")?
                .to_le_bytes()
                .to_vec(),
            11 => s
                .parse::<u64>()
                .map_err(|_| "Enter an unsigned 64-bit decimal number.")?
                .to_le_bytes()
                .to_vec(),
            3 => {
                let hex: String = s.split_whitespace().collect();
                if !hex.is_ascii() || !hex.len().is_multiple_of(2) {
                    return Err("Use pairs of hexadecimal digits.".into());
                }
                (0..hex.len())
                    .step_by(2)
                    .map(|i| {
                        u8::from_str_radix(&hex[i..i + 2], 16)
                            .map_err(|_| "Invalid hexadecimal data.".to_string())
                    })
                    .collect::<R<_>>()?
            }
            _ => return Err("Unsupported value type.".into()),
        };
        Ok(Self { kind, bytes })
    }
    pub fn show(&self) -> String {
        match self.kind {
            1 | 2 | 7 => {
                let words: Vec<_> = self
                    .bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|x| u16::from_le_bytes([x[0], x[1]]))
                    .collect();
                let text = String::from_utf16_lossy(&words);
                format!(
                    "{} {:?}",
                    match self.kind {
                        1 => "String",
                        2 => "Expandable",
                        _ => "List",
                    },
                    text.trim_end_matches('\0').replace('\0', "\n")
                )
            }
            4 if self.number().is_some() => format!("DWORD {}", self.number().unwrap()),
            11 if self.bytes.len() == 8 => format!(
                "QWORD {}",
                u64::from_le_bytes(self.bytes.as_slice().try_into().unwrap())
            ),
            k => format!(
                "Type {k} · {}",
                self.bytes
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<String>()
            ),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Node {
    pub acl: Vec<u8>,
    pub values: BTreeMap<String, Data>,
}
pub type Tree = BTreeMap<String, Node>;
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Request {
    pub op: String,
    pub path: String,
    pub name: String,
    pub kind: u32,
    pub data: String,
    pub to: String,
    pub id: String,
    pub conflicts: bool,
    pub token: String,
    pub confirm: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Scope {
    pub roots: Vec<String>,
    pub name: Option<String>,
}
impl Scope {
    pub fn from_request(q: &Request) -> R<Self> {
        let path = policy::path(&q.path)?;
        let name = match q.op.as_str() {
            "inspect" | "set" | "remove" => Some(q.name.clone()),
            "create" | "move" | "delete" => None,
            _ => return Err("Unknown Registry operation.".into()),
        };
        policy::check(&path, name.as_deref(), q.op != "inspect")?;
        let mut roots = vec![path];
        if q.op == "move" {
            let to = policy::path(&q.to)?;
            policy::check(&to, None, true)?;
            let a = format!("{}\\", roots[0].to_ascii_lowercase());
            let b = format!("{}\\", to.to_ascii_lowercase());
            if a.starts_with(&b) || b.starts_with(&a) || a[..4] != b[..4] {
                return Err("Choose a separate destination in the same hive.".into());
            }
            roots.push(to);
        }
        Ok(Self { roots, name })
    }
    pub fn check(&self) -> R<()> {
        if !(1..=2).contains(&self.roots.len()) || (self.name.is_some() && self.roots.len() != 1) {
            return Err("Invalid scope.".into());
        }
        for p in &self.roots {
            if policy::path(p)? != *p {
                return Err("Invalid root.".into());
            }
            policy::check(p, self.name.as_deref(), true)?;
        }
        Ok(())
    }
    pub fn advanced(&self) -> bool {
        self.name.is_none() || policy::service(&self.roots[0])
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Plan {
    pub scope: Scope,
    pub before: Tree,
    pub after: Tree,
    pub action: String,
    pub conflicts: Vec<String>,
    pub overwrite: bool,
}
fn key_name(node: &Node, name: &str) -> String {
    node.values
        .keys()
        .find(|n| n.eq_ignore_ascii_case(name))
        .cloned()
        .unwrap_or_else(|| name.into())
}
impl Plan {
    pub fn edit(q: &Request, scope: Scope, before: Tree) -> R<Self> {
        let mut after = before.clone();
        let path = &scope.roots[0];
        match q.op.as_str() {
            "set" | "remove" => {
                let node = after.get_mut(path).ok_or("Key missing. Create it first.")?;
                let name = key_name(node, &q.name);
                if q.op == "remove" {
                    node.values.remove(&name);
                } else {
                    node.values.insert(name, Data::parse(q.kind, &q.data)?);
                }
            }
            "create" => {
                if !before.is_empty() {
                    return Err("This key already exists.".into());
                }
                after.insert(path.clone(), Node::default());
            }
            "delete" | "move" => {
                if !before.contains_key(path) {
                    return Err("Source key missing.".into());
                }
                after.clear();
                if q.op == "move" {
                    let to = &scope.roots[1];
                    if before.contains_key(to) {
                        return Err("Destination already exists.".into());
                    }
                    for (p, node) in &before {
                        after.insert(format!("{to}{}", &p[path.len()..]), node.clone());
                    }
                }
            }
            _ => return Err("Unknown edit.".into()),
        }
        Ok(Self {
            scope,
            before,
            after,
            action: q.op.clone(),
            conflicts: vec![],
            overwrite: false,
        })
    }
    pub fn validate(&self) -> R<()> {
        self.scope.check()?;
        if self.after == self.before {
            return Err("No changes to apply.".into());
        }
        for tree in [&self.before, &self.after] {
            for (path, node) in tree {
                if policy::path(path)? != *path
                    || !self.scope.roots.iter().any(|r| {
                        r == path
                            || (self.scope.name.is_none() && path.starts_with(&format!("{r}\\")))
                    })
                {
                    return Err("Unreviewed destination.".into());
                }
                policy::check(path, self.scope.name.as_deref(), true)?;
                for (name, data) in &node.values {
                    if self
                        .scope
                        .name
                        .as_ref()
                        .is_some_and(|s| !s.eq_ignore_ascii_case(name))
                    {
                        return Err("Unexpected value.".into());
                    }
                    policy::validate_data(path, name, data)?;
                }
            }
        }
        if self.scope.name.is_some()
            && (self.before.keys().ne(self.after.keys()) || self.before.len() != 1)
        {
            return Err("A value edit cannot replace a key.".into());
        }
        Ok(())
    }
    pub fn restore(&self, current: Tree, overwrite: bool) -> R<Self> {
        let mut desired = current.clone();
        let mut conflicts = vec![];
        // A key recreated by an app may have new permissions. Never replace them.
        let paths: BTreeSet<_> = self.before.keys().chain(self.after.keys()).collect();
        for path in paths.into_iter().rev() {
            let original = self.before.get(path);
            let verified = self.after.get(path);
            let live = current.get(path);
            if live == original {
                continue;
            }
            if verified.is_some() && live.is_none() {
                conflicts.push(format!("{path} was removed"));
                if !overwrite || self.scope.name.is_some() {
                    continue;
                }
            }
            if let (Some(v), Some(l)) = (verified, live)
                && v.acl != l.acl
            {
                conflicts.push(format!("Permissions changed at {path}. Skipped."));
                continue;
            }
            if let (None, Some(original)) = (live, original) {
                desired.insert(path.clone(), original.clone());
                continue;
            }
            let Some(node) = desired.get_mut(path) else {
                continue;
            };
            let names: BTreeSet<_> = original
                .into_iter()
                .chain(verified)
                .flat_map(|n| n.values.keys())
                .collect();
            for name in names {
                let old = original.and_then(|n| n.values.get(name));
                let written = verified.and_then(|n| n.values.get(name));
                let actual = key_name(node, name);
                let now = node.values.get(&actual);
                if old == written || old == now {
                    continue;
                }
                if now != written {
                    conflicts.push(format!(
                        "{path} · {name} · backup {} · Duskie {} · now {}",
                        display(old),
                        display(written),
                        display(now)
                    ));
                    if !overwrite {
                        continue;
                    }
                }
                if let Some(data) = old {
                    node.values.insert(actual, data.clone());
                } else {
                    node.values.remove(&actual);
                }
            }
            if original.is_none()
                && node.values.is_empty()
                && !desired.keys().any(|p| p.starts_with(&format!("{path}\\")))
            {
                desired.remove(path);
            }
        }
        // Keep the destination copy if the original cannot be recovered in
        // full. Removing it would lose the only live copy of a skipped value.
        if self.action == "move" && self.scope.roots.len() == 2 {
            let source = &self.scope.roots[0];
            let target = &self.scope.roots[1];
            let under = |p: &str, root: &str| p == root || p.starts_with(&format!("{root}\\"));
            let missing = self
                .before
                .iter()
                .filter(|(p, _)| under(p, source))
                .any(|(p, old)| {
                    desired.get(p).is_none_or(|live| {
                        old.values
                            .iter()
                            .any(|(n, v)| live.values.get(&key_name(live, n)) != Some(v))
                    })
                });
            if missing {
                for (p, node) in current.iter().filter(|(p, _)| under(p, target)) {
                    desired.insert(p.clone(), node.clone());
                }
                conflicts.push("Move destination retained because some original values could not be restored. Skipped.".into());
            }
        }
        Ok(Self {
            scope: self.scope.clone(),
            before: current,
            after: desired,
            action: "restore".into(),
            conflicts,
            overwrite,
        })
    }
}
fn display(d: Option<&Data>) -> String {
    d.map(Data::show).unwrap_or_else(|| "absent".into())
}
pub fn describe(scope: &Scope, tree: &Tree) -> String {
    if tree.is_empty() {
        return "Key absent".into();
    }
    let mut rows = vec![];
    for (p, n) in tree {
        rows.push(p.clone());
        for (k, d) in &n.values {
            rows.push(format!(
                "  {} = {}",
                if k.is_empty() { "(Default)" } else { k },
                d.show()
            ));
        }
        if scope.name.is_some() && n.values.is_empty() {
            rows.push("  Value absent".into());
        }
    }
    rows.join("\n")
}
