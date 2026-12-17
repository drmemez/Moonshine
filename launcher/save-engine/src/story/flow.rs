//! Moving a story along offline. The state is what the save keeps: the steps
//! that are running (with how many times each was started) and the steps
//! recorded as finished. Steps that wait on something in the world stay
//! running, as they would in a save; the game picks them up on load.
//!
//! A jump plans the cheapest way from the running steps to a target, passing
//! only the waits and missions the target needs, then plays that plan through.
//! Plans repeat until the target is running, since a step passed on the way
//! can start more steps that the next plan uses.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use anyhow::{bail, Result};

use super::graph::{Graph, DONE};

const INF: u64 = u64::MAX;
/// What an input no running step leads to yet costs: far more than any real
/// route, but not impossible, since passing other steps can open it up.
const FAR: u64 = 1 << 50;
const MAX_ROUNDS: usize = 200;
const MAX_DELIVERIES: usize = 2_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Add(u32),
    Remove(u32),
}

#[derive(Clone, Default)]
pub struct State {
    /// step -> (times started, result bits)
    pub active: BTreeMap<u32, (u32, u32)>,
    pub finished: BTreeSet<u32>,
    pub tags: Vec<Tag>,
    /// Missions passed, in order, with the port each ended through.
    pub passed: Vec<(u32, Option<u32>)>,
    pub unlocked: Vec<u32>,
}

type Plan = HashMap<u32, BTreeSet<u32>>;

impl State {
    pub fn new_game(g: &Graph) -> Result<Self> {
        let mut st = Self::default();
        st.run(g, &HashSet::new(), &Plan::new(), &[g.start])?;
        Ok(st)
    }

    fn costs(&self, g: &Graph) -> HashMap<u32, u64> {
        let mut cost: HashMap<u32, u64> = HashMap::new();
        for &x in self.active.keys() {
            if !g.is_gate(x) {
                cost.insert(x, 0);
            }
        }
        let have = |x: u32| self.active.get(&x).map_or(0, |a| a.0);
        let node_cost = |cost: &HashMap<u32, u64>, x: u32| -> u64 {
            let Some(ps) = g.preds.get(&x) else { return INF };
            if self.finished.contains(&x) {
                return INF;
            }
            let mut cs: Vec<u64> = ps.iter().map(|(p, _)| cost.get(p).map_or(FAR, |c| (c + 1).min(FAR))).collect();
            cs.sort_unstable();
            if g.is_gate(x) {
                let k = g.needed(x).saturating_sub(have(x)) as usize;
                cs.iter().take(k).fold(0u64, |a, c| a.saturating_add(*c)).min(INF - 1)
            } else {
                cs[0]
            }
        };
        let mut work: Vec<u32> = cost.keys().copied().collect();
        while !work.is_empty() {
            let mut next = HashSet::new();
            for x in work {
                for &t in g.succs.get(&x).into_iter().flatten() {
                    let c = node_cost(&cost, t);
                    if c < *cost.get(&t).unwrap_or(&INF) {
                        cost.insert(t, c);
                        next.insert(t);
                    }
                }
            }
            work = next.into_iter().collect();
        }
        cost
    }

    /// Which ports to fire on which steps to start the cheapest target.
    fn plan(&self, g: &Graph, targets: &HashSet<u32>) -> Option<Plan> {
        let cost = self.costs(g);
        let at = |x: u32| *cost.get(&x).unwrap_or(&INF);
        let best = targets.iter().copied().min_by_key(|&t| (at(t), t))?;
        if at(best) >= INF {
            return None;
        }
        let mut plan = Plan::new();
        let mut seen = HashSet::new();
        let mut stack = vec![best];
        while let Some(x) = stack.pop() {
            if !seen.insert(x) {
                continue;
            }
            if self.active.contains_key(&x) && !g.is_gate(x) {
                continue;
            }
            let mut ps = g.preds.get(&x).cloned().unwrap_or_default();
            ps.sort_by_key(|&(p, port)| (at(p), p, port));
            let k = if g.is_gate(x) {
                g.needed(x).saturating_sub(self.active.get(&x).map_or(0, |a| a.0)) as usize
            } else {
                1
            };
            for (p, port) in ps.into_iter().take(k) {
                plan.entry(p).or_default().insert(port);
                stack.push(p);
            }
        }
        Some(plan)
    }

    /// Ends a running step the way another step's stop link does.
    pub fn stop(&mut self, g: &Graph, t: u32) {
        if self.active.remove(&t).is_some() {
            if let Some(&tag) = g.tag_while.get(&t) {
                self.tags.push(Tag::Remove(tag));
            }
        }
        self.finished.insert(t);
    }

    fn complete(&mut self, g: &Graph, x: u32, port: Option<u32>, record: bool, queue: &mut VecDeque<u32>) {
        self.active.remove(&x);
        if record {
            self.finished.insert(x);
        }
        if g.is_content(x) {
            self.passed.push((x, port));
        }
        if g.is_unlock(x) {
            self.unlocked.push(x);
        }
        if let Some(&tag) = g.tag_set.get(&x) {
            self.tags.push(Tag::Add(tag));
        }
        let Some(port) = port.and_then(|p| g.port(x, p)) else { return };
        for &t in &port.stop {
            self.stop(g, t);
        }
        queue.extend(port.start.iter().copied());
    }

    fn deliver(&mut self, g: &Graph, t: u32, targets: &HashSet<u32>, plan: &Plan, queue: &mut VecDeque<u32>) {
        if self.finished.contains(&t) || !g.nodes.contains_key(&t) {
            return;
        }
        if g.is_gate(t) {
            let (c, r) = self.active.get(&t).copied().unwrap_or((0, 0));
            if c + 1 >= g.needed(t) {
                self.complete(g, t, Some(DONE), true, queue);
            } else {
                self.active.insert(t, (c + 1, r));
            }
            return;
        }
        if let (Some(ports), false) = (plan.get(&t), targets.contains(&t)) {
            for &p in ports {
                self.complete(g, t, Some(p), false, queue);
            }
            return;
        }
        if let Some(&tag) = g.tag_while.get(&t) {
            self.tags.push(Tag::Add(tag));
        }
        let live: Vec<u32> = g.nodes[&t]
            .ports
            .iter()
            .filter(|p| !p.start.is_empty() || !p.stop.is_empty())
            .map(|p| p.id)
            .collect();
        if g.waits(t) || targets.contains(&t) || live.len() > 1 {
            let (c, r) = self.active.get(&t).copied().unwrap_or((0, 0));
            self.active.insert(t, (c + 1, r));
        } else {
            self.complete(g, t, live.first().copied(), false, queue);
        }
    }

    fn run(&mut self, g: &Graph, targets: &HashSet<u32>, plan: &Plan, seed: &[u32]) -> Result<()> {
        let mut queue: VecDeque<u32> = seed.iter().copied().collect();
        let ready: Vec<u32> = self.active.keys().copied().filter(|x| plan.contains_key(x) && !g.is_gate(*x)).collect();
        for x in ready {
            for &p in &plan[&x] {
                self.complete(g, x, Some(p), false, &mut queue);
            }
        }
        let mut n = 0;
        while let Some(t) = queue.pop_front() {
            self.deliver(g, t, targets, plan, &mut queue);
            n += 1;
            if n > MAX_DELIVERIES {
                bail!("The story did not settle; it may loop forever from here.");
            }
        }
        Ok(())
    }

    /// Plays the story forward until one of `targets` is running. False when
    /// no target can be reached from here.
    pub fn jump(&mut self, g: &Graph, targets: &HashSet<u32>) -> Result<bool> {
        for _ in 0..MAX_ROUNDS {
            if targets.iter().any(|t| self.active.contains_key(t)) {
                return Ok(true);
            }
            let Some(plan) = self.plan(g, targets) else { return Ok(false) };
            self.run(g, targets, &plan, &[])?;
        }
        Ok(targets.iter().any(|t| self.active.contains_key(t)))
    }

    /// Passes a running mission through `port` (its normal pass by default).
    pub fn pass(&mut self, g: &Graph, x: u32, port: Option<u32>) -> Result<bool> {
        if !self.active.contains_key(&x) || !g.is_content(x) {
            return Ok(false);
        }
        let port = port.or_else(|| g.pass_port(x));
        let mut queue = VecDeque::new();
        self.complete(g, x, port, false, &mut queue);
        let seed: Vec<u32> = queue.into_iter().collect();
        self.run(g, &HashSet::new(), &Plan::new(), &seed)?;
        Ok(true)
    }

    /// Missions running right now, in id order.
    pub fn running_missions(&self, g: &Graph) -> Vec<u32> {
        self.active.keys().copied().filter(|&x| g.is_content(x)).collect()
    }

    /// The tags this state's events leave on top of `base`, in the order the
    /// game would have added them.
    pub fn apply_tags(&self, base: &[u32]) -> Vec<u32> {
        let mut out = base.to_vec();
        for t in &self.tags {
            match *t {
                Tag::Add(tag) if !out.contains(&tag) => out.push(tag),
                Tag::Remove(tag) => out.retain(|&x| x != tag),
                _ => {}
            }
        }
        out
    }
}
