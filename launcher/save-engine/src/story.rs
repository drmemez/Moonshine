//! The story: where a save stands and moving it to another mission, worked
//! out from the player's own game files (the story graph, the content
//! database and the English text). Nothing read here is kept or shipped.

pub mod flow;
mod graph;
pub mod jsav;
pub mod text;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use anyhow::{ensure, Context, Result};
use serde::Serialize;

use crate::gamedata::{self, cipher::Ciphers, pso, Archive, Exe};
use flow::State;
use graph::Graph;
use jsav::Jsav;
use text::Text;

const STORY: &str = "pack/story000/story000.rpf";
const SCRIPT: &str = "pack/story000/story000_script.rpf";
const DATA: &str = "data.rpf";
/// The table of where each mission and activity starts in the world.
const STARTS_ARCHIVE: u64 = 0x2d62_fc3c_0ed1_c8f0;
const STARTS: u64 = 0x24d8_a811_d6e1_dab7;
const FLOW_ARCHIVE: u64 = 0x98b2_64c8_80a6_3667;
const FLOW_GRAPH: u64 = 0xa47f_f4c9_87bc_8103;
const FLOW_ROOT: u32 = 0xbddc_5950;
const CONTENT_ARCHIVE: u64 = 0x7f57_d08a_a7bc_5701;
const CONTENT_DB: u64 = 0x2df2_f920_4443_fc32;
const TEXT_ARCHIVE: u64 = 0x8410_e9bb_60b9_8d7e;
const TEXT_FILE: u64 = 0x0691_1816_43ba_ce08;

/// Content of this kind is a main story mission; the rest are side stories,
/// odd jobs and activities that the story also runs.
const MAIN: u32 = 809_201_189;
/// The game counts a main mission as 0.99% and anything else as half that,
/// rounded to two places. Checked against every save to hand.
const MAIN_WEIGHT: f64 = 0.99;

pub const fn joaat(s: &[u8]) -> u32 {
    let mut h: u32 = 0;
    let mut i = 0;
    while i < s.len() {
        h = h.wrapping_add(s[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// Missions whose content name is not also their title key: the title key
/// each one uses instead. 0 hides a step that has no title of its own.
const TITLE_KEYS: [(u32, u32); 14] = [
    (0x2b2c_a2c9, 0x1e1c_a283),
    (0xbbbb_ebf6, 0xc943_252b),
    (0xfe5b_fe97, 0xedab_fe9d),
    (0x0044_803f, 0x2454_805a),
    (0x5184_743f, 0xe5dc_741b),
    (0xb68c_cbec, 0x1ca4_cbb3),
    (0x4344_9fd5, 0xd5c3_9cb8),
    (0x641c_4974, 0x814c_492f),
    (0x5f04_e6e1, 0x3a44_e6c8),
    (0x6934_2474, 0xab74_2478),
    (0xd244_cb70, joaat(b"prog_ft_kmodshp")),
    (0x145c_5b23, joaat(b"prog_ft_motel_shop")),
    (0x5cb7_db5c, joaat(b"prog_ft_amuco")),
    (0xd1e3_e73e, 0),
];

/// Content kinds of the small tasks between missions, as opposed to the
/// missions, races and activities that stay open.
const TASK_KINDS: [u32; 3] = [0x0357_4a55, 0xcbde_051f, 0xaef8_ab2c];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mission {
    pub id: String,
    pub title: String,
    /// 0 is the prologue.
    pub chapter: u32,
    /// Place in its chapter, from 1.
    pub order: u32,
    /// A side story the main story runs, rather than a main mission.
    pub optional: bool,
    #[serde(skip)]
    nodes: Vec<u32>,
}

pub struct Story {
    graph: Graph,
    text: Text,
    missions: Vec<Mission>,
    chapter_tags: Vec<(u32, u32)>,
    chapter_done: Vec<(u32, u32)>,
    /// Content name -> where it starts in the world.
    starts: HashMap<u32, [f32; 3]>,
    /// (content the step follows, character, schedule) in story order; no content
    /// means a new game already has it.
    schedules: Vec<(Option<u32>, u32, u32)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub chapter: u32,
    pub up_next: Vec<String>,
    pub done: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// Make the mission the one up next.
    To,
    /// Pass the mission that is up next.
    Skip,
}

pub struct Moved {
    pub jsav: Vec<u8>,
    /// The mission whose start the player now loads in at.
    pub placed_at: Option<String>,
    pub title: String,
    pub percent: f32,
    pub passed: Vec<String>,
    pub rebuilt: bool,
    pub position: Position,
}

fn cache() -> &'static Mutex<HashMap<PathBuf, Arc<Story>>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<Story>>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// The story of the game in `game`, read once per run.
pub fn load(game: &Path) -> Result<Arc<Story>> {
    ensure!(!game.as_os_str().is_empty(), "Set the game folder first.");
    if let Some(s) = cache().lock().unwrap().get(game) {
        return Ok(s.clone());
    }
    let story = Arc::new(Story::read(game)?);
    cache().lock().unwrap().insert(game.to_path_buf(), story.clone());
    Ok(story)
}

fn nested(c: &Ciphers, game: &Path, archive: &str, chain: u64, file: u64) -> Result<Vec<u8>> {
    let a = Archive::open(c, &game.join(archive)).with_context(|| format!("Opening {archive}"))?;
    a.nested(chain)
        .and_then(|n| n.read(file))
        .with_context(|| format!("Reading the story data in {archive}"))
}

/// Where each mission and activity starts in the world, from the game's table
/// of them: 16-byte aligned records holding the content's name twice, its
/// kind, and its start as three floats 32 bytes in.
/// The nearest content step `step` follows, if any.
fn content_before(g: &Graph, step: u32) -> Option<u32> {
    let mut queue = std::collections::VecDeque::from([step]);
    let mut seen = HashSet::from([step]);
    while let Some(x) = queue.pop_front() {
        for &(p, _) in g.preds.get(&x).into_iter().flatten() {
            if g.content.contains_key(&p) {
                return Some(p);
            }
            if seen.insert(p) {
                queue.push_back(p);
            }
        }
    }
    None
}

fn read_starts(raw: &[u8], g: &Graph) -> HashMap<u32, [f32; 3]> {
    let kinds: HashMap<u32, u32> = g.content.values().map(|c| (c.name, c.kind)).collect();
    let word = |at: usize| u32::from_le_bytes(raw[at..at + 4].try_into().unwrap());
    let float = |at: usize| f32::from_le_bytes(raw[at..at + 4].try_into().unwrap());
    let mut out = HashMap::new();
    for at in (0..raw.len().saturating_sub(48)).step_by(16) {
        let name = word(at);
        if word(at + 8) != name || kinds.get(&name) != Some(&word(at + 12)) {
            continue;
        }
        let p = [float(at + 32), float(at + 36), float(at + 40)];
        let on_map = p.iter().all(|v| v.is_finite())
            && p[0].abs() < 20_000.0
            && p[1].abs() < 20_000.0
            && (-200.0..2_000.0).contains(&p[2])
            && (p[0], p[1]) != (0.0, 0.0);
        if on_map {
            out.entry(name).or_insert(p);
        }
    }
    out
}

impl Story {
    fn read(game: &Path) -> Result<Self> {
        let exe = Exe::open(&gamedata::exe_path(game)).context("Reading the game executable")?;
        exe.require_supported()?;
        let ciphers = Ciphers::load(&exe)?;
        let raw = nested(&ciphers, game, STORY, FLOW_ARCHIVE, FLOW_GRAPH)?;
        let root = pso::Doc::parse(&raw)?.root(FLOW_ROOT)?;
        let db = nested(&ciphers, game, SCRIPT, CONTENT_ARCHIVE, CONTENT_DB)?;
        let graph = Graph::build(&root, &db)?;
        let text = Text::parse(&nested(&ciphers, game, DATA, TEXT_ARCHIVE, TEXT_FILE)?)?;
        let starts = nested(&ciphers, game, STORY, STARTS_ARCHIVE, STARTS).map(|raw| read_starts(&raw, &graph)).unwrap_or_default();
        let mut story = Self::from_parts(graph, text)?;
        story.starts = starts;
        Ok(story)
    }

    fn from_parts(graph: Graph, text: Text) -> Result<Self> {
        let chapter_tags: Vec<(u32, u32)> =
            (1..=9).map(|n| (joaat(format!("flowchapter{n}").as_bytes()), n)).collect();
        let chapter_done: Vec<(u32, u32)> =
            (1..=9).map(|n| (joaat(format!("flowchapter{n}complete").as_bytes()), n)).collect();
        let schedules = graph.schedules.iter().map(|&(step, who, what)| (content_before(&graph, step), who, what)).collect();
        let mut story = Self { graph, text, missions: Vec::new(), chapter_tags, chapter_done, starts: HashMap::new(), schedules };
        story.missions = story.catalog()?;
        ensure!(!story.missions.is_empty(), "No story missions were found in the game files.");
        Ok(story)
    }

    pub fn missions(&self) -> &[Mission] {
        &self.missions
    }

    /// The content name hash of a story step (joaat of the mission id), which the game's discovery and
    /// stats messages for a passed mission are keyed on.
    /// The steps from `from` to `to` by the shortest chain of start links, each with the exit it leaves by toward the
    /// next. `to` itself is not in it.
    pub fn route(&self, from: u32, to: u32) -> Option<Vec<(u32, u32)>> {
        let g = &self.graph;
        let mut prev = HashMap::from([(from, from)]);
        let mut queue = std::collections::VecDeque::from([from]);
        while let Some(x) = queue.pop_front() {
            if x == to {
                break;
            }
            for &y in g.succs.get(&x).into_iter().flatten() {
                if let std::collections::hash_map::Entry::Vacant(e) = prev.entry(y) {
                    e.insert(x);
                    queue.push_back(y);
                }
            }
        }
        prev.get(&to)?;
        let mut path = vec![to];
        while *path.last()? != from {
            path.push(prev[path.last()?]);
        }
        path.reverse();
        path.windows(2)
            .map(|w| g.preds.get(&w[1])?.iter().find(|&&(s, _)| s == w[0]).map(|&(_, port)| (w[0], port)))
            .collect()
    }

    /// Every step that has to finish for `to` to come on after `from`: the steps reachable from `from` that lead into
    /// `to`, joins' other branches included, each with the exits it leaves by into that set.
    pub fn needed(&self, from: u32, to: u32) -> Vec<(u32, Vec<u32>)> {
        let g = &self.graph;
        let mut reach = HashSet::from([from]);
        let mut queue = vec![from];
        while let Some(x) = queue.pop() {
            for &y in g.succs.get(&x).into_iter().flatten() {
                if reach.insert(y) {
                    queue.push(y);
                }
            }
        }
        let mut need = HashSet::from([to]);
        let mut queue = vec![to];
        while let Some(x) = queue.pop() {
            for &(source, _) in g.preds.get(&x).into_iter().flatten() {
                if reach.contains(&source) && need.insert(source) {
                    queue.push(source);
                }
            }
        }
        let mut out: Vec<(u32, Vec<u32>)> = need
            .iter()
            .filter(|&&n| n != to)
            .map(|&n| {
                let mut ports: Vec<u32> = g
                    .succs
                    .get(&n)
                    .into_iter()
                    .flatten()
                    .filter(|t| need.contains(t))
                    .flat_map(|t| g.preds[t].iter().filter(|&&(s, _)| s == n).map(|&(_, p)| p))
                    .collect();
                ports.sort_unstable();
                ports.dedup();
                (n, ports)
            })
            .collect();
        out.sort_unstable();
        out
    }

    pub fn content_name(&self, node: u32) -> Option<u32> {
        self.graph.content.get(&node).map(|c| c.name).filter(|&n| n != 0)
    }

    fn title_of(&self, x: u32) -> Option<String> {
        let c = self.graph.content.get(&x)?;
        let key = TITLE_KEYS.iter().find(|(n, _)| *n == c.name).map_or(c.name, |&(_, k)| k);
        if key == 0 {
            return None;
        }
        self.text.get(key).map(str::to_owned)
    }

    /// The chapter running, or the one after the last finished chapter when
    /// the story is between two.
    fn chapter(&self, tags: &[u32]) -> u32 {
        let running = self.chapter_tags.iter().filter(|(t, _)| tags.contains(t)).map(|&(_, n)| n).max();
        let finished = self.chapter_done.iter().filter(|(t, _)| tags.contains(t)).map(|&(_, n)| n).max();
        running.unwrap_or(0).max(finished.map_or(0, |n| n + 1))
    }

    /// The last step the main story finishes on: the one that marks the
    /// highest chapter complete.
    fn finale(&self) -> Option<u32> {
        self.chapter_done.iter().rev().find_map(|&(tag, _)| {
            self.graph.tag_set.iter().filter(|(_, t)| **t == tag).map(|(x, _)| *x).min()
        })
    }

    /// Every mission in play order: each main mission and each mission the
    /// main story passes through, placed by how many missions it takes to
    /// get there from a new game and the chapter running when it starts.
    fn catalog(&self) -> Result<Vec<Mission>> {
        let g = &self.graph;
        let fresh = State::new_game(g)?;
        let mut candidates: BTreeSet<u32> =
            g.content.iter().filter(|(_, c)| c.kind == MAIN).map(|(&x, _)| x).collect();
        if let Some(end) = self.finale() {
            let mut walk = fresh.clone();
            if walk.jump(g, &HashSet::from([end]))? {
                candidates.extend(walk.passed.iter().map(|(x, _)| *x));
            }
        }
        let mut placed = Vec::new();
        for x in candidates {
            let Some(title) = self.title_of(x) else { continue };
            let mut st = fresh.clone();
            if !st.jump(g, &HashSet::from([x]))? {
                continue;
            }
            let chapter = self.chapter(&st.apply_tags(&[]));
            let main = g.content.get(&x).is_some_and(|c| c.kind == MAIN);
            placed.push((chapter, st.passed.len(), x, title, main));
        }
        placed.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
        let mut out: Vec<Mission> = Vec::new();
        for (chapter, _, x, title, main) in placed {
            if let Some(m) = out.iter_mut().find(|m| m.chapter == chapter && m.title == title) {
                m.nodes.push(x);
                m.optional &= !main;
                continue;
            }
            let order = out.iter().filter(|m| m.chapter == chapter).count() as u32 + 1;
            out.push(Mission { id: format!("m{x}"), title, chapter, order, optional: !main, nodes: vec![x] });
        }
        Ok(out)
    }

    fn mission(&self, id: &str) -> Result<&Mission> {
        self.missions.iter().find(|m| m.id == id).context("That mission is not in this game's story.")
    }

    fn mission_of(&self, x: u32) -> Option<&Mission> {
        self.missions.iter().find(|m| m.nodes.contains(&x))
    }

    fn start_of(&self, m: &Mission) -> Option<[f32; 3]> {
        self.names(m).iter().find_map(|n| self.starts.get(n).copied())
    }

    /// Where to load the player in for `m`: its own start, else the nearest
    /// mission of its chapter that has one, earlier ones first. The prologue
    /// is left alone: it starts from a new game, which places the player.
    fn place_for(&self, m: &Mission) -> Option<(String, [f32; 3])> {
        if m.chapter == 0 {
            return None;
        }
        let at = self.index(&m.id);
        let chapter: Vec<&Mission> = self.missions.iter().filter(|x| x.chapter == m.chapter).collect();
        let here = chapter.iter().position(|x| x.id == m.id)?;
        std::iter::once(chapter[here])
            .chain(chapter[..here].iter().rev().copied())
            .chain(chapter[here + 1..].iter().copied())
            .filter(|x| self.index(&x.id) == at || !x.optional)
            .find_map(|x| Some((x.title.clone(), self.start_of(x)?)))
    }

    fn names(&self, m: &Mission) -> Vec<u32> {
        m.nodes.iter().filter_map(|x| self.graph.content.get(x).map(|c| c.name)).collect()
    }

    fn index(&self, id: &str) -> usize {
        self.missions.iter().position(|m| m.id == id).unwrap_or(usize::MAX)
    }

    /// Passes every side mission placed before `target` that the story can
    /// reach without passing `target` or anything after it. Ones that cannot
    /// are left as they are.
    fn pass_sides(&self, mut st: State, target: &Mission, known: &HashSet<u32>) -> Result<State> {
        let g = &self.graph;
        let at = self.index(&target.id);
        for side in self.missions[..at.min(self.missions.len())].iter().filter(|m| m.optional) {
            let done = side.nodes.iter().any(|x| st.finished.contains(x) || st.passed.iter().any(|(p, _)| p == x))
                || self.names(side).iter().any(|n| known.contains(n));
            if done {
                continue;
            }
            let mut trial = st.clone();
            let running = |t: &State| side.nodes.iter().copied().filter(|x| t.active.contains_key(x)).collect::<Vec<_>>();
            if running(&trial).is_empty() && !trial.jump(g, &side.nodes.iter().copied().collect())? {
                continue;
            }
            for x in running(&trial) {
                trial.pass(g, x, None)?;
            }
            let still = target.nodes.iter().any(|x| trial.active.contains_key(x));
            let in_order = trial.passed[st.passed.len()..]
                .iter()
                .all(|(x, _)| self.mission_of(*x).is_none_or(|m| m.id != target.id && self.index(&m.id) < at));
            if still && in_order {
                st = trial;
            }
        }
        Ok(st)
    }

    /// Ends the open tasks the missions before `target` handed out (go see
    /// someone, earn some cash, pick up a gun), as the game does once the
    /// story moves past them. A task that leads on to a mission from the
    /// target onwards stays open, since that mission may need it.
    /// Which characters are playable, and on what schedule, after the missions
    /// passed in `list`, the way the game's own schedule steps leave them.
    /// Characters no step names are left as the save has them.
    fn set_characters(&self, save: &mut Jsav, st: &State, list: &[(u32, u32)]) -> Result<()> {
        let Some(now) = save.schedules()? else { return Ok(()) };
        let passed = |x: u32| {
            st.finished.contains(&x)
                || st.passed.iter().any(|(n, _)| *n == x)
                || self.graph.content.get(&x).is_some_and(|c| list.iter().any(|(id, f)| *id == c.name && f & 1 != 0))
        };
        let order = |x: Option<u32>| x.map_or(0, |x| self.missions.iter().position(|m| m.nodes.contains(&x)).map_or(usize::MAX, |i| i + 1));
        let mut steps: Vec<&(Option<u32>, u32, u32)> = self.schedules.iter().collect();
        steps.sort_by_key(|(after, ..)| order(*after));
        let known: HashSet<u32> = steps.iter().map(|(_, who, _)| *who).collect();
        let mut want: Vec<(u32, u32)> = Vec::new();
        for &&(after, who, what) in &steps {
            if after.is_none_or(passed) {
                match want.iter_mut().find(|(w, _)| *w == who) {
                    Some(e) => e.1 = what,
                    None => want.push((who, what)),
                }
            }
        }
        let mut out: Vec<(u32, u32)> = now
            .iter()
            .filter_map(|&(who, what)| if known.contains(&who) { want.iter().find(|(w, _)| *w == who).copied() } else { Some((who, what)) })
            .collect();
        for w in want {
            if !out.iter().any(|(who, _)| *who == w.0) {
                out.push(w);
            }
        }
        if out != now {
            save.set_schedules(&out)?;
        }
        Ok(())
    }

    fn close_tasks(&self, mut st: State, target: &Mission) -> State {
        let g = &self.graph;
        let at = self.index(&target.id);
        let open: Vec<u32> = st
            .active
            .keys()
            .copied()
            .filter(|&x| g.content.get(&x).is_some_and(|c| TASK_KINDS.contains(&c.kind)) && self.mission_of(x).is_none())
            .collect();
        for x in open {
            if !self.leads_to_mission_from(x, at) {
                st.stop(g, x);
            }
        }
        st
    }

    fn leads_to_mission_from(&self, x: u32, at: usize) -> bool {
        let g = &self.graph;
        let mut seen = HashSet::from([x]);
        let mut queue: Vec<u32> = g.succs.get(&x).cloned().unwrap_or_default();
        while let Some(n) = queue.pop() {
            if !seen.insert(n) {
                continue;
            }
            if let Some(m) = self.mission_of(n) {
                if self.index(&m.id) >= at {
                    return true;
                }
                continue;
            }
            queue.extend(g.succs.get(&n).into_iter().flatten().copied());
        }
        false
    }

    pub fn position(&self, jsav: &[u8]) -> Result<Position> {
        let save = Jsav::parse(jsav.to_vec())?;
        let (st, _) = save.flow()?;
        let tags = save.tags()?;
        let records: HashSet<u32> = save.records()?.list.iter().map(|(id, _)| *id).collect();
        Ok(self.describe(&st, &tags, &records))
    }

    fn describe(&self, st: &State, tags: &[u32], records: &HashSet<u32>) -> Position {
        let mut up_next = Vec::new();
        for x in st.running_missions(&self.graph) {
            if let Some(m) = self.mission_of(x) {
                if !up_next.contains(&m.id) {
                    up_next.push(m.id.clone());
                }
            }
        }
        up_next.sort_by_key(|id| self.missions.iter().position(|m| &m.id == id));
        let done = self
            .missions
            .iter()
            .filter(|m| !up_next.contains(&m.id))
            .filter(|m| {
                self.names(m).iter().any(|n| records.contains(n)) || m.nodes.iter().any(|x| st.finished.contains(x))
            })
            .map(|m| m.id.clone())
            .collect();
        Position { chapter: self.chapter(tags), up_next, done }
    }

    fn percent(&self, records: &[(u32, u32)]) -> f32 {
        let main: HashSet<u32> = self.graph.content.values().filter(|c| c.kind == MAIN).map(|c| c.name).collect();
        let points: f64 = records.iter().map(|(id, _)| if main.contains(id) { 2.0 } else { 1.0 }).sum();
        let value = (points * MAIN_WEIGHT / 2.0).max(0.0);
        ((value * 100.0).round() / 100.0).min(100.0) as f32
    }

    /// Moves the story in a decrypted save. `title` and `percent` are the
    /// save's own header values.
    pub fn apply(&self, jsav: Vec<u8>, mission: &str, how: Move, sides: bool, title: &str, percent: Option<f32>) -> Result<Moved> {
        let g = &self.graph;
        let m = self.mission(mission)?.clone();
        let mut save = Jsav::parse(jsav)?;
        let (start, guids) = save.flow()?;
        let tags = save.tags()?;
        let records = save.records()?;
        let targets: HashSet<u32> = m.nodes.iter().copied().collect();
        let mut st = start.clone();
        st.tags.clear();
        st.passed.clear();
        st.unlocked.clear();
        let mut rebuilt = false;
        match how {
            Move::Skip => {
                let running = |st: &State| m.nodes.iter().copied().filter(|x| st.active.contains_key(x)).collect::<Vec<_>>();
                ensure!(!running(&st).is_empty(), "{} is not up next in this save, so it cannot be skipped.", m.title);
                // A mission in parts starts the next part as one ends; pass them all.
                for _ in 0..8 {
                    let now = running(&st);
                    if now.is_empty() {
                        break;
                    }
                    for x in now {
                        st.pass(g, x, None)?;
                    }
                }
            }
            Move::To => {
                ensure!(
                    sides || !m.nodes.iter().any(|x| st.active.contains_key(x)),
                    "{} is already up next in this save.",
                    m.title
                );
                let names = self.names(&m);
                let behind = names.iter().any(|n| records.list.iter().any(|(id, _)| id == n))
                    || m.nodes.iter().any(|x| st.finished.contains(x));
                if behind || !st.jump(g, &targets)? {
                    st = State::new_game(g)?;
                    ensure!(st.jump(g, &targets)?, "The story cannot reach {} from a new game.", m.title);
                    rebuilt = true;
                }
                if sides {
                    let known: HashSet<u32> = if rebuilt { HashSet::new() } else { records.list.iter().map(|(id, _)| *id).collect() };
                    st = self.pass_sides(st, &m, &known)?;
                }
                st = self.close_tasks(st, &m);
            }
        }

        let guid = |x: &u32| g.guid.get(x).cloned();
        let mut new_guids = if rebuilt { Vec::new() } else { guids };
        for g in st.unlocked.iter().filter_map(guid) {
            if !new_guids.contains(&g) {
                new_guids.push(g);
            }
        }
        save.set_flow(&st.active, &st.finished, &new_guids)?;

        let base: Vec<u32> = if rebuilt {
            let flow_tags = g.all_tags();
            tags.iter().copied().filter(|t| !flow_tags.contains(t)).collect()
        } else {
            tags
        };
        let new_tags = st.apply_tags(&base);
        save.set_tags(&new_tags)?;

        let passed_names: Vec<u32> = st.passed.iter().filter_map(|(x, _)| g.content.get(x).map(|c| c.name)).collect();
        let mut list = records.list.clone();
        if rebuilt {
            let all: HashSet<u32> = g.content.values().map(|c| c.name).collect();
            list.retain(|(id, _)| !all.contains(id) || passed_names.contains(id));
        }
        for n in &passed_names {
            match list.iter_mut().find(|(id, _)| id == n) {
                Some(r) => r.1 |= 1,
                None => list.push((*n, 1)),
            }
        }
        let new_percent = self.percent(&list);
        save.set_records(&jsav::Records { list: list.clone() })?;
        self.set_characters(&mut save, &st, &list)?;
        if let Some(old) = percent {
            save.set_progress(old, new_percent)?;
        }
        save.repad();

        let passed: Vec<String> = st.passed.iter().filter_map(|(x, _)| self.title_of(*x)).fold(Vec::new(), |mut v, t| {
            if v.last() != Some(&t) {
                v.push(t);
            }
            v
        });
        let name = passed.last().cloned().unwrap_or_else(|| m.title.clone());
        let prefix = title.find(") ").filter(|_| title.starts_with('(')).map(|i| &title[..i + 2]).unwrap_or("");
        let records_set: HashSet<u32> = list.iter().map(|(id, _)| *id).collect();
        let position = self.describe(&st, &new_tags, &records_set);
        if how == Move::To {
            ensure!(position.up_next.contains(&m.id), "The story stopped before {}.", m.title);
        }
        let place = match how {
            Move::To => self.place_for(&m),
            Move::Skip => {
                let next = position
                    .up_next
                    .iter()
                    .filter_map(|id| self.missions.iter().find(|x| &x.id == id))
                    .filter(|x| !x.optional)
                    .chain(self.missions[(self.index(&m.id) + 1).min(self.missions.len())..].iter().filter(|x| !x.optional));
                next.filter_map(|x| self.place_for(x)).next()
            }
        };
        let mut placed_at = None;
        if let Some((at, p)) = place {
            if save.set_position(p)? {
                save.repad();
                placed_at = Some(at);
            }
        }
        Ok(Moved {
            jsav: save.into_bytes(),
            placed_at,
            title: format!("{prefix}{name}"),
            percent: new_percent,
            passed,
            rebuilt,
            position,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joaat_matches_the_game() {
        assert_eq!(joaat(b"int_chase"), 0x03da_4607);
        assert_eq!(joaat(b"INT_CHASE"), 0x03da_4607);
    }

    fn game() -> Option<PathBuf> {
        std::env::var_os("MOONSHINE_GAME_DIR").map(PathBuf::from)
    }

    fn readable(b: &[u8]) {
        let body = b.windows(19).position(|w| w == b"{\"CodeSaveBlocks\":[").unwrap();
        let end = b.iter().rposition(|&c| c != 0).unwrap() + 1;
        serde_json::from_slice::<serde_json::Value>(&b[body..end]).unwrap();
        let pad = b.len() - end;
        assert!((2..=17).contains(&pad) && b.len() % 16 == 0, "padding {pad}, length {}", b.len());
    }

    fn jsav(var: &str) -> Option<Vec<u8>> {
        std::fs::read(std::env::var_os(var)?).ok()
    }

    /// MOONSHINE_GAME_DIR, and MOONSHINE_JSAV_EARLY / MOONSHINE_JSAV_LATER:
    /// decrypted saves at Gear Up and at Afternoon Delight.
    #[test]
    #[ignore = "needs the game files and decrypted saves"]
    fn moves_real_saves() {
        let Some(game) = game() else { return };
        let t = std::time::Instant::now();
        let story = load(&game).unwrap();
        eprintln!("loaded in {:?}: {} missions", t.elapsed(), story.missions.len());
        for m in &story.missions {
            eprintln!("  {} {:>2} {}{} {:?}", m.chapter, m.order, m.title, if m.optional { " (side)" } else { "" }, m.nodes);
        }
        let titles: Vec<&str> = story.missions.iter().map(|m| m.title.as_str()).collect();
        for t in ["Prologue", "Gone Fishing", "Gear Up", "Coffee Break", "The Cartel Heist", "The End of the Road"] {
            assert!(titles.contains(&t), "{t} missing");
        }
        let Some(early) = jsav("MOONSHINE_JSAV_EARLY") else { return };
        let pos = story.position(&early).unwrap();
        eprintln!("early save: {pos:?}");
        let gear = story.missions.iter().find(|m| m.title == "Gear Up").unwrap();
        assert!(pos.up_next.contains(&gear.id), "{pos:?}");
        assert_eq!(pos.chapter, 1);
        assert_eq!(story.percent(&Jsav::parse(early.clone()).unwrap().records().unwrap().list), 2.97);

        let coffee = story.missions.iter().find(|m| m.title == "Coffee Break").unwrap();
        let moved = story.apply(early.clone(), &coffee.id, Move::To, false, "Gone Fishing", Some(2.97)).unwrap();
        eprintln!("to Coffee Break: {} {}% passed {:?}", moved.title, moved.percent, moved.passed);
        assert!(!moved.rebuilt);
        assert!(moved.position.up_next.contains(&coffee.id));
        assert_eq!(moved.position.chapter, 2);
        readable(&moved.jsav);
        let again = story.position(&moved.jsav).unwrap();
        assert!(again.up_next.contains(&coffee.id));
        assert_eq!(moved.placed_at.as_deref(), Some("Coffee Break"));
        let at = Jsav::parse(moved.jsav.clone()).unwrap().position().unwrap().unwrap();
        let want = story.start_of(coffee).unwrap();
        assert!((0..3).all(|i| (at[i] - want[i]).abs() < 0.001), "{at:?} vs {want:?}");
        let (flow, _) = Jsav::parse(moved.jsav.clone()).unwrap().flow().unwrap();
        let open: Vec<u32> = flow
            .active
            .keys()
            .copied()
            .filter(|x| story.graph.content.get(x).is_some_and(|c| TASK_KINDS.contains(&c.kind)) && story.mission_of(*x).is_none())
            .collect();
        assert!(open.is_empty(), "tasks from before Coffee Break still open: {open:08x?}");

        let full = story.apply(early.clone(), &coffee.id, Move::To, true, "Gone Fishing", Some(2.97)).unwrap();
        let before: Vec<&Mission> = story.missions.iter().take_while(|m| m.id != coffee.id).filter(|m| m.optional).collect();
        let passed = before.iter().filter(|m| full.position.done.contains(&m.id)).count();
        eprintln!("with side missions: {}% {passed} of {} passed", full.percent, before.len());
        assert!(full.position.up_next.contains(&coffee.id));
        assert!(passed > 0 && full.percent > moved.percent);
        readable(&full.jsav);

        for chapter in 1..=5 {
            let first = story.missions.iter().find(|m| m.chapter == chapter && !m.optional).unwrap();
            let at = story.apply(early.clone(), &first.id, Move::To, false, "Gone Fishing", Some(2.97));
            let at = match at {
                Ok(at) => at,
                Err(e) if first.id == gear.id || pos.up_next.contains(&first.id) => { eprintln!("chapter {chapter}: {e}"); continue }
                Err(e) => panic!("chapter {chapter} ({}): {e:#}", first.title),
            };
            eprintln!("chapter {chapter} start {}: {}% chapter {}", first.title, at.percent, at.position.chapter);
            assert!(at.position.up_next.contains(&first.id));
            assert_eq!(at.position.chapter, chapter);
            readable(&at.jsav);
        }

        let skipped = story.apply(moved.jsav.clone(), &coffee.id, Move::Skip, false, &moved.title, Some(moved.percent)).unwrap();
        eprintln!("skip Coffee Break: {} {}% up next {:?}", skipped.title, skipped.percent, skipped.position.up_next);
        assert_eq!(skipped.title, "Coffee Break");
        assert!(skipped.position.done.contains(&coffee.id));

        let back = story.apply(skipped.jsav, &gear.id, Move::To, false, &skipped.title, Some(skipped.percent)).unwrap();
        eprintln!("back to Gear Up: {} {}% up next {:?}", back.title, back.percent, back.position.up_next);
        assert!(back.rebuilt);
        assert!(back.position.up_next.contains(&gear.id));
        assert_eq!(back.percent, 2.97);

        if let Some(later) = jsav("MOONSHINE_JSAV_LATER") {
            let pos = story.position(&later).unwrap();
            eprintln!("later save: {pos:?}");
            assert_eq!(pos.chapter, 2);
            assert_eq!(story.percent(&Jsav::parse(later.clone()).unwrap().records().unwrap().list), 34.65);
            let want = Jsav::parse(later.clone()).unwrap().schedules().unwrap().unwrap();
            let early_chars = Jsav::parse(early.clone()).unwrap().schedules().unwrap().unwrap();
            assert_ne!(want, early_chars);
            let next = story.missions.iter().find(|m| !m.optional && pos.up_next.contains(&m.id)).unwrap();
            let there = story.apply(early.clone(), &next.id, Move::To, false, "Gone Fishing", Some(2.97)).unwrap();
            let got = Jsav::parse(there.jsav).unwrap().schedules().unwrap().unwrap();
            eprintln!("characters at {}: {got:08x?} (real save {want:08x?})", next.title);
            assert_eq!(got, want);
            let back = story.apply(later, &gear.id, Move::To, false, "Afternoon Delight", Some(34.65)).unwrap();
            assert_eq!(Jsav::parse(back.jsav).unwrap().schedules().unwrap().unwrap(), early_chars);
        }
    }
}
