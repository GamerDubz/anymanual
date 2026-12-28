//! What a file, or the person who made the model, says about how parts belong together: named joints, and the order.

use crate::json::Json;
use crate::load::{Part, V, dot, norm};

/// How a part moves on another in the finished thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Joint {
    pub name: String,
    /// revolute, continuous, prismatic, fixed or free.
    pub kind: String,
    /// The parts that move, and those they move on.
    pub child: Vec<usize>,
    pub on: Vec<usize>,
    pub at: V,
    pub axis: Option<V>,
    /// Degrees, or mm for a slide.
    pub range: Option<[f32; 2]>,
}

#[derive(Clone, Debug, Default)]
pub struct Rules {
    pub joints: Vec<Joint>,
    /// The first parts must be in place before the second.
    pub before: Vec<(Vec<usize>, Vec<usize>)>,
    /// Built apart, and put on as one.
    pub together: Vec<Vec<usize>>,
    /// mm that surfaces may run into each other and still count as fitting; 0 leaves it to the size of the parts.
    pub slack: f32,
}

pub const KINDS: [&str; 5] = ["revolute", "continuous", "prismatic", "fixed", "free"];

/// "Leg.001" and "Leg (2)" are both a leg.
fn short(s: &str) -> &str {
    s.trim_end_matches(|c: char| c.is_ascii_digit() || " ._-()#:".contains(c))
}

impl Rules {
    /// Reads a file of rules, which names parts as the model does.
    pub fn read(&mut self, text: &str, parts: &[Part]) -> Result<(), String> {
        let j = Json::parse(text.trim_start_matches('\u{FEFF}').trim()).ok_or("the rules are not valid JSON")?;
        let Json::Map(_) = j else { return Err("the rules must be a JSON object".into()) };
        // One name or a list of them. A name without its number means all that share it.
        let find = |v: &Json| -> Result<Vec<usize>, String> {
            let names: Vec<&str> = v.str().map_or_else(|| v.list().iter().filter_map(|n| n.str()).collect(), |s| vec![s]);
            let mut o = vec![];
            for n in &names {
                let mut hit: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].name == *n).collect();
                if hit.is_empty() {
                    hit = (0..parts.len()).filter(|&i| short(&parts[i].name) == *n).collect();
                }
                if hit.is_empty() {
                    return Err(format!("the rules name {n}, which is not a part of the model"));
                }
                o.extend(hit);
            }
            o.sort();
            o.dedup();
            if o.is_empty() { Err("the rules leave out the name of a part".into()) } else { Ok(o) }
        };
        let vec = |v: &Json| -> Option<V> { let l: Vec<f32> = v.list().iter().filter_map(|n| n.num()).map(|n| n as f32).collect(); l.try_into().ok().filter(|v: &V| v.iter().all(|c| c.is_finite())) };
        for r in j.get("joints").list() {
            let name = r.get("name").str().ok_or("a joint in the rules has no name")?.to_string();
            let kind = r.get("kind").str().unwrap_or("revolute").to_string();
            if !KINDS.contains(&kind.as_str()) {
                return Err(format!("joint {name}: kind {kind} is none of {}", KINDS.join(", ")));
            }
            let (child, on) = (find(r.get("child"))?, find(r.get("on"))?);
            if child.iter().any(|c| on.contains(c)) {
                return Err(format!("joint {name}: a part cannot move on itself"));
            }
            let axis = vec(r.get("axis")).filter(|a| dot(*a, *a) > 1e-12).map(norm);
            let at = vec(r.get("at"));
            if !matches!(kind.as_str(), "free" | "fixed") && axis.is_none() {
                return Err(format!("joint {name}: a {kind} joint needs an axis, such as [0,0,1]"));
            }
            if matches!(kind.as_str(), "revolute" | "continuous") && at.is_none() {
                return Err(format!("joint {name}: a {kind} joint needs at, a point on its axis in mm"));
            }
            let range = r.get("range").list();
            let range = match range {
                [a, b] => Some([a.num().unwrap_or(0.0) as f32, b.num().unwrap_or(0.0) as f32]),
                _ => None,
            };
            self.joints.retain(|j| j.name != name);
            self.joints.push(Joint { name, kind, child, on, at: at.unwrap_or_default(), axis, range });
        }
        for r in j.get("before").list() {
            let [a, b] = r.list() else { return Err("each entry of before in the rules is a pair: what goes in first, then what goes in later".into()) };
            let (a, b) = (find(a)?, find(b)?);
            if a.iter().any(|i| b.contains(i)) {
                return Err("the rules put a part before itself".into());
            }
            self.before.push((a, b));
        }
        for r in j.get("together").list() {
            self.together.push(find(r)?);
        }
        if let Some(s) = j.get("slack_mm").num() {
            if !(0.0..=5.0).contains(&s) {
                return Err("slack_mm in the rules must be from 0 to 5".into());
            }
            self.slack = s as f32;
        }
        Ok(())
    }
    /// Does a rule want one of `off` in place before one of `stay`?
    pub fn early(&self, off: &dyn Fn(usize) -> bool, stay: &dyn Fn(usize) -> bool) -> bool {
        self.before.iter().any(|(a, b)| a.iter().any(|&i| off(i)) && b.iter().any(|&i| stay(i)))
    }
}
