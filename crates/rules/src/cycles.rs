//! Import cycles between files: one finding per strongly connected group, with its shortest cycle.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use archagent_core::finding::{Location, Metric};
use archagent_core::{Finding, Level, Policy};

use crate::Target;
use crate::graph::Graph;

const MODULE: &str = "cycles";

type Adjacency<'a> = BTreeMap<&'a str, Vec<(&'a str, u32)>>;

/// A Rust module nests in its parent and the crate root, so using what they define is no cycle edge.
fn uses_ancestor(from: &str, to: &str) -> bool {
    if !from.ends_with(".rs") || !to.ends_with(".rs") {
        return false;
    }
    let dir = match to.rsplit_once('/') {
        Some((d, "lib.rs" | "main.rs" | "mod.rs")) => d,
        None if matches!(to, "lib.rs" | "main.rs" | "mod.rs") => "",
        _ => to.trim_end_matches(".rs"),
    };
    dir.is_empty() || from.starts_with(&format!("{dir}/"))
}

fn adjacency<'a>(graph: &'a Graph, live: impl Fn(&str) -> bool) -> Adjacency<'a> {
    let mut adj = Adjacency::new();
    for (from, edges) in &graph.imports {
        if !live(from) {
            continue;
        }
        let next = edges.iter().filter_map(|(t, line)| match t {
            Target::File(to) if live(to) && !uses_ancestor(from, to) => Some((to.as_str(), *line)),
            _ => None,
        });
        adj.insert(from.as_str(), next.collect());
    }
    adj
}

/// Tarjan's strongly connected components, without recursion. Only groups of two or more files.
fn components<'a>(adj: &Adjacency<'a>) -> Vec<Vec<&'a str>> {
    let mut t = Tarjan::default();
    for &root in adj.keys() {
        if !t.seen.contains_key(root) {
            t.walk(adj, root);
        }
    }
    t.out
}

#[derive(Default)]
struct Tarjan<'a> {
    /// File → (visit order, lowest order reachable).
    seen: HashMap<&'a str, (usize, usize)>,
    stack: Vec<&'a str>,
    on_stack: BTreeSet<&'a str>,
    out: Vec<Vec<&'a str>>,
}

impl<'a> Tarjan<'a> {
    fn walk(&mut self, adj: &Adjacency<'a>, root: &'a str) {
        let mut work = vec![];
        self.open(root, &mut work);
        while let Some((v, i)) = work.pop() {
            let Some(&(w, _)) = adj.get(v).and_then(|s| s.get(i)) else {
                if let Some(&(p, _)) = work.last() {
                    self.lower(p, self.seen[v].1);
                }
                self.close(v);
                continue;
            };
            work.push((v, i + 1));
            match self.seen.get(w) {
                None => self.open(w, &mut work),
                Some(&(wi, _)) if self.on_stack.contains(w) => self.lower(v, wi),
                _ => {}
            }
        }
    }

    fn open(&mut self, v: &'a str, work: &mut Vec<(&'a str, usize)>) {
        let n = self.seen.len();
        self.seen.insert(v, (n, n));
        self.stack.push(v);
        self.on_stack.insert(v);
        work.push((v, 0));
    }

    fn lower(&mut self, v: &str, to: usize) {
        let low = &mut self.seen.get_mut(v).unwrap().1;
        *low = (*low).min(to);
    }

    fn close(&mut self, v: &str) {
        let (order, low) = self.seen[v];
        if order != low {
            return;
        }
        let at = self.stack.iter().rposition(|&s| s == v).unwrap();
        let group: Vec<&str> = self.stack.drain(at..).collect();
        group.iter().for_each(|s| _ = self.on_stack.remove(s));
        if group.len() > 1 {
            self.out.push(group);
        }
    }
}

/// The shortest cycle through `start` inside `group`, as (file, line of its import of the next file).
fn shortest_cycle<'a>(adj: &Adjacency<'a>, group: &BTreeSet<&'a str>, start: &'a str) -> Vec<(&'a str, u32)> {
    let mut prev: HashMap<&str, (&str, u32)> = HashMap::new();
    let mut queue = VecDeque::from([start]);
    while let Some(v) = queue.pop_front() {
        for &(w, line) in adj.get(v).into_iter().flatten() {
            if !group.contains(w) || prev.contains_key(w) {
                continue;
            }
            prev.insert(w, (v, line));
            if w == start {
                let mut path = vec![(v, line)];
                while path.last().unwrap().0 != start {
                    path.push(prev[path.last().unwrap().0]);
                }
                path.reverse();
                return path;
            }
            queue.push_back(w);
        }
    }
    vec![]
}

/// The deepest directory holding every member, `.` at the root. It stays when a cycle gains or loses a file there.
fn common_dir(members: &BTreeSet<&str>) -> String {
    let dir = |p: &str| p.rsplit_once('/').map_or(String::new(), |(d, _)| d.to_string());
    let (first, last) = (dir(members.first().unwrap()), dir(members.last().unwrap()));
    let shared = first.split('/').zip(last.split('/')).take_while(|(a, b)| a == b).map(|(a, _)| a);
    let joined = shared.collect::<Vec<_>>().join("/");
    if joined.is_empty() { ".".into() } else { joined }
}

/// Keyed by common directory, so a growing cycle reads as worsened; the first file breaks a tie between groups.
fn keys(groups: &[BTreeSet<&str>]) -> Vec<String> {
    let dirs: Vec<String> = groups.iter().map(common_dir).collect();
    let shared = |d: &String| dirs.iter().filter(|x| *x == d).count() > 1;
    let key = |(d, g): (&String, &BTreeSet<&str>)| {
        if shared(d) { format!("{MODULE}:{d}:{}", g.first().unwrap()) } else { format!("{MODULE}:{d}") }
    };
    dirs.iter().zip(groups).map(key).collect()
}

#[hotpath::measure]
pub fn check(graph: &Graph, policy: &Policy) -> Vec<Finding> {
    let live = |p: &str| policy.effective(MODULE, p, Level::Warn).level != Level::Off;
    let adj = adjacency(graph, live);
    let groups: Vec<BTreeSet<&str>> = components(&adj).into_iter().map(|g| g.into_iter().collect()).collect();
    let mut out = Vec::new();
    for (members, key) in groups.iter().zip(keys(&groups)) {
        let anchor = *members.first().unwrap();
        let cycle = shortest_cycle(&adj, members, anchor);
        let Some(&(_, line)) = cycle.first() else { continue };
        let chain = cycle.iter().map(|(f, _)| *f).chain([anchor]).collect::<Vec<_>>().join(" → ");
        let mut message = format!("Import cycle: {chain}");
        if members.len() > cycle.len() {
            message.push_str(&format!(" ({} files import each other in this group)", members.len()));
        }
        let next = |i: usize| cycle.get(i + 1).map_or(anchor, |c| c.0);
        let related = cycle.iter().enumerate().skip(1).map(|(i, &(path, line))| Location {
            path: path.into(),
            line,
            note: Some(format!("imports {}", next(i))),
        });
        let eff = policy.effective(MODULE, anchor, Level::Warn);
        out.push(Finding {
            module: MODULE.into(),
            key,
            path: anchor.into(),
            line,
            symbol: None,
            message,
            fix: Some(
                "Move what both sides need into a module neither imports, or invert one import behind an interface."
                    .into(),
            ),
            metric: Some(Metric { name: "files".into(), value: members.len() as f64, budget: 1.0 }),
            related: related.collect(),
            level: eff.level,
            views: eff.views.clone(),
        });
    }
    out
}
