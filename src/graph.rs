//! Lays a repository out as a subway map: the main branch is the top line,
//! branches curve down from where they split off, and branches that were
//! combined curve back up into main where they joined. Time flows left → right.

use crate::git::{Commit, Snapshot};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeKind {
    OnGitHub,
    OnlyHere,
    NotSaved,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub col: usize,
    pub lane: usize,
    pub kind: NodeKind,
    /// None for the "not saved yet" node.
    pub commit: Option<Commit>,
}

#[derive(Clone, Debug)]
pub struct Lane {
    pub branch: String,
    pub row: usize,
    pub is_main: bool,
    pub is_current: bool,
    pub remote_only: bool,
    /// Already combined into main (drawn as a loop off the main line).
    pub merged: bool,
    /// Column of the split point on the main line (negative when off-screen to the left).
    pub fork_col: Option<f32>,
    /// Column on the main line where it was combined back in.
    pub merge_col: Option<f32>,
    pub first_col: Option<usize>,
    pub last_col: Option<usize>,
    pub tip: Commit,
    pub own_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Map {
    pub lanes: Vec<Lane>,
    pub nodes: Vec<Node>,
    pub cols: usize,
    pub rows: usize,
}

impl Map {
    /// Changes only when the shape changes (new saves, new branches), not on every edit.
    pub fn signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for l in &self.lanes {
            l.branch.hash(&mut h);
            l.row.hash(&mut h);
        }
        for n in &self.nodes {
            if let Some(c) = &n.commit {
                c.sha.hash(&mut h);
            }
        }
        h.finish()
    }
}

pub const MAX_MAIN: usize = 18;
pub const MAX_OWN: usize = 10;
pub const MAX_LANES: usize = 10;

pub fn build(snap: &Snapshot) -> Map {
    let mut map = Map::default();
    if !snap.is_repo || snap.empty {
        if snap.is_repo && !snap.changes.is_empty() {
            map.lanes.push(Lane {
                branch: snap.current.clone().unwrap_or_else(|| "main".into()),
                row: 0,
                is_main: true,
                is_current: true,
                remote_only: false,
                merged: false,
                fork_col: None,
                merge_col: None,
                first_col: Some(0),
                last_col: Some(0),
                tip: Commit::default(),
                own_count: 0,
            });
            map.nodes.push(Node { col: 0, lane: 0, kind: NodeKind::NotSaved, commit: None });
            map.cols = 1;
            map.rows = 1;
        }
        return map;
    }

    let main: Vec<&Commit> = snap.mainline.iter().take(MAX_MAIN).collect();
    let in_main = |sha: &str| main.iter().any(|c| c.sha == sha);
    let merged: Vec<_> = snap.merged.iter().filter(|m| in_main(&m.merge)).collect();
    let others: Vec<_> = snap.branches.iter().filter(|b| !b.is_default).take(MAX_LANES).collect();

    // Lane ids: 0 = main, 1..=merged, then live branches.
    let live0 = 1 + merged.len();
    let mut all: Vec<(i64, usize, &Commit)> = vec![];
    for c in main.iter() {
        all.push((c.time, 0, c));
    }
    for (i, m) in merged.iter().enumerate() {
        for c in m.commits.iter() {
            all.push((c.time, 1 + i, c));
        }
    }
    for (i, b) in others.iter().enumerate() {
        for c in b.own.iter().take(MAX_OWN) {
            all.push((c.time, live0 + i, c));
        }
    }
    all.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    // A merge save must sit to the right of everything it brought in.
    let mut cols_order: Vec<(usize, &Commit)> = all.iter().map(|(_, l, c)| (*l, *c)).collect();
    for m in merged.iter() {
        if let Some(mpos) = cols_order.iter().position(|(l, c)| *l == 0 && c.sha == m.merge) {
            let last = cols_order.iter().rposition(|(_, c)| m.commits.iter().any(|x| x.sha == c.sha));
            if let Some(last) = last.filter(|l| *l > mpos) {
                let item = cols_order.remove(mpos);
                cols_order.insert(last, item);
            }
        }
    }
    let mut col_of: HashMap<(usize, &str), usize> = HashMap::new();
    for (col, (lane, c)) in cols_order.iter().enumerate() {
        col_of.insert((*lane, c.sha.as_str()), col);
    }
    let main_col: HashMap<&str, usize> = main.iter().filter_map(|c| col_of.get(&(0, c.sha.as_str())).map(|col| (c.sha.as_str(), *col))).collect();
    map.cols = cols_order.len();

    // Main.
    let main_branch = snap.branches.iter().find(|b| b.is_default);
    let main_tip = main_branch.map(|b| b.tip.clone()).or_else(|| main.first().map(|c| (*c).clone()));
    if let Some(tip) = main_tip {
        let cols: Vec<usize> = main.iter().filter_map(|c| main_col.get(c.sha.as_str()).copied()).collect();
        map.lanes.push(Lane {
            branch: snap.default_branch.clone(),
            row: 0,
            is_main: true,
            is_current: main_branch.map(|b| b.is_current).unwrap_or(false),
            remote_only: main_branch.map(|b| b.remote_only).unwrap_or(false),
            merged: false,
            fork_col: None,
            merge_col: None,
            first_col: cols.iter().min().copied(),
            last_col: cols.iter().max().copied(),
            tip,
            own_count: main.len(),
        });
    }

    // Combined branches share rows when they don't overlap in time.
    let mut row_ends: Vec<f32> = vec![];
    for (i, m) in merged.iter().enumerate() {
        let lane = 1 + i;
        let cols: Vec<usize> = m.commits.iter().filter_map(|c| col_of.get(&(lane, c.sha.as_str())).copied()).collect();
        let fork_col = m.fork.as_deref().map(|f| main_col.get(f).map(|c| *c as f32).unwrap_or(-0.8)).or(Some(-0.8));
        let merge_col = main_col.get(m.merge.as_str()).map(|c| *c as f32);
        let start = fork_col.unwrap_or(-1.);
        let end = merge_col.unwrap_or(map.cols as f32);
        let r = match row_ends.iter().position(|e| *e + 0.5 < start) {
            Some(r) => {
                row_ends[r] = end;
                r
            }
            None => {
                row_ends.push(end);
                row_ends.len() - 1
            }
        };
        map.lanes.push(Lane {
            branch: m.name.clone(),
            row: 1 + r,
            is_main: false,
            is_current: false,
            remote_only: false,
            merged: true,
            fork_col,
            merge_col,
            first_col: cols.iter().min().copied(),
            last_col: cols.iter().max().copied(),
            tip: m.commits.first().cloned().unwrap_or_default(),
            own_count: m.commits.len(),
        });
    }
    let live_row0 = 1 + row_ends.len();

    for (i, b) in others.iter().enumerate() {
        let lane = live0 + i;
        let cols: Vec<usize> = b.own.iter().take(MAX_OWN).filter_map(|c| col_of.get(&(lane, c.sha.as_str())).copied()).collect();
        let fork_col = b.fork.as_deref().map(|f| main_col.get(f).map(|c| *c as f32).unwrap_or(-0.8));
        map.lanes.push(Lane {
            branch: b.name.clone(),
            row: live_row0 + i,
            is_main: false,
            is_current: b.is_current,
            remote_only: b.remote_only,
            merged: false,
            fork_col,
            merge_col: None,
            first_col: cols.iter().min().copied(),
            last_col: cols.iter().max().copied(),
            tip: b.tip.clone(),
            own_count: b.own.len(),
        });
    }

    for (col, (lane, c)) in cols_order.iter().enumerate() {
        map.nodes.push(Node {
            col,
            lane: *lane,
            kind: if c.on_remote { NodeKind::OnGitHub } else { NodeKind::OnlyHere },
            commit: Some((*c).clone()),
        });
    }

    // Unsaved work sits one step past the newest column, on your lane.
    if !snap.changes.is_empty() {
        let lane = map.lanes.iter().position(|l| l.is_current).unwrap_or(0);
        let col = map.cols;
        map.cols += 1;
        let l = &mut map.lanes[lane];
        if l.first_col.is_none() && !l.is_main && l.fork_col.is_none() {
            l.fork_col = Some(-0.8);
        }
        l.last_col = Some(col);
        if l.first_col.is_none() {
            l.first_col = Some(col);
        }
        map.nodes.push(Node { col, lane, kind: NodeKind::NotSaved, commit: None });
    }
    map.rows = map.lanes.iter().map(|l| l.row + 1).max().unwrap_or(0);
    map
}
