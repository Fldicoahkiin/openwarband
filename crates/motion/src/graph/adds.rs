//! Small movements that are put on top of whatever a figure does.

use super::{Amount, Checked, Checker, MOST_RULES, Play, Rule};
use openwarband_table::{Kind, Problem, Table, Value, Words, say, short};
use std::collections::HashMap;

const MOST_ADDS: usize = 100;
/// Bones that one of them bends.
const MOST_BENT: usize = 64;
/// Seconds that a bend lasts, and radians that it goes at most, if the graph does not say it.
const OVER: f32 = 0.35;
const MOST: f32 = 0.6;

#[derive(Clone, Debug, PartialEq)]
pub struct Add {
    pub name: String,
    pub what: Added,
    /// How much of it is added.
    pub share: Amount,
    /// Seconds until nothing is left of it. A movement lasts as long as it is, without this.
    pub over: Option<f32>,
    /// It goes on all the time, because no rule begins it.
    pub always: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Added {
    /// Bones, and how many radians each one bends for a push of one metre. None of them bends more than
    /// `most`, however many come at once.
    Bend { bones: Vec<(usize, f32)>, most: f32 },
    /// What movements have changed since their first moment, for some of the bones.
    Play { play: Play, moves: Vec<bool> },
}

impl Checker<'_> {
    pub(super) fn adds(&mut self, value: &Value) -> Checked<Vec<Add>> {
        let table = self.table(value, "adds")?;
        self.few(value.line, say!("additions", "叠加的动作"), table.named.len(), MOST_ADDS)?;
        let mut adds = vec![];
        for (name, value) in &table.named {
            if let Ok(add) = self.add(name, value) {
                adds.push(add);
            }
        }
        Ok(adds)
    }

    fn add(&mut self, name: &str, value: &Value) -> Checked<Add> {
        let line = value.line;
        let table = self.table(value, name)?;
        let place = say!("`{name}`", "`{name}`", name = Words::same(short(name)));
        self.names(table, &place, &["bend", "play", "bones", "share", "over", "most"]);
        let what = match (table.get("bend"), table.get("play")) {
            (Some(bend), None) => {
                self.useless(table, "bones", "play");
                let most = match table.get("most") {
                    Some(value) => self.number(value, "most", 0.0, std::f32::consts::PI)?,
                    None => MOST,
                };
                Added::Bend { bones: self.bent(bend)?, most }
            }
            (None, Some(play)) => {
                self.useless(table, "most", "bend");
                Added::Play { play: self.play(play)?, moves: self.moved(table)? }
            }
            _ => {
                let hint = say!(
                    "`bend = {{ chest = 0.1, head = 0.2 }}` lets the engine bend these bones, `play = \"shot\"` takes a movement of the model.",
                    "`bend = {{ chest = 0.1, head = 0.2 }}` 让引擎弯这几根骨头，`play = \"shot\"` 用模型里的一个动作。"
                );
                let what = say!(
                    "`{name}` needs either `bend` or `play`",
                    "`{name}` 要写 `bend` 或 `play` 中的一个",
                    name = Words::same(short(name))
                );
                return self.refuse(line, what, hint);
            }
        };
        let share = match table.get("share") {
            Some(value) => self.amount(value, "share", 0.0, 1.0)?,
            None => Amount::Fixed(1.0),
        };
        let over = match table.get("over") {
            Some(value) => Some(self.number(value, "over", 0.02, 10.0)?),
            None => matches!(what, Added::Bend { .. }).then_some(OVER),
        };
        Ok(Add { name: name.to_owned(), what, share, over, always: false })
    }

    /// Notes a field that only means something together with another one.
    fn useless(&mut self, table: &Table, name: &str, without: &str) {
        if let Some(value) = table.get(name) {
            let what = say!(
                "`{name}` does nothing without `{without}`",
                "没有 `{without}`，`{name}` 不起作用"
            );
            self.note(Problem::new(value.line, what));
        }
    }

    fn bent(&mut self, value: &Value) -> Checked<Vec<(usize, f32)>> {
        let table = self.table(value, "bend")?;
        self.few(value.line, say!("bones in `bend`", "要弯的骨头"), table.named.len(), MOST_BENT)?;
        let mut bones = vec![];
        for (name, value) in &table.named {
            let bend = self.number(value, name, 0.0, std::f32::consts::PI)?;
            bones.push((self.above_hips(value.line, name)?, bend));
        }
        if bones.is_empty() {
            let hint =
                say!("Such as `bend = {{ chest = 0.1 }}`.", "例如 `bend = {{ chest = 0.1 }}`。");
            return self.refuse(value.line, say!("`bend` has no bones", "`bend` 里没有骨头"), hint);
        }
        bones.sort_by_key(|(bone, _)| *bone);
        Ok(bones)
    }

    /// The bones that a movement may move: one, with everything that hangs on it.
    fn moved(&mut self, table: &Table) -> Checked<Vec<bool>> {
        let figure = self.figure;
        let from = match table.get("bones") {
            Some(value) => {
                let name = self.text(value, "bones")?;
                self.above_hips(value.line, name)?
            }
            // Without a spine there is nothing but the hips, and nothing moves.
            None => figure.spine.first().copied().unwrap_or(figure.bones.len()),
        };
        Ok((0..figure.bones.len()).map(|bone| figure.is_below(bone, from)).collect())
    }

    /// Feet stay where they are, and so do the hips that they carry.
    fn above_hips(&mut self, line: u32, name: &str) -> Checked<usize> {
        let figure = self.figure;
        let bone = self.bone(line, name)?;
        let leg = figure.legs.iter().any(|leg| figure.is_below(bone, leg.thigh));
        if leg || figure.is_below(figure.hips, bone) {
            let hint = say!(
                "Hips and legs stay where the feet need them. Name a bone of the spine, the head or an arm.",
                "髋部和腿要让脚留在原处。写脊柱、头或手臂的骨头。"
            );
            let what = say!(
                "`{name}` cannot be moved by an addition",
                "叠加的动作不能动 `{name}`",
                name = Words::same(short(name))
            );
            return self.refuse(line, what, hint);
        }
        Ok(bone)
    }

    pub(super) fn add_named(
        &mut self,
        value: &Value,
        adds: &HashMap<String, usize>,
    ) -> Checked<usize> {
        let text = self.text(value, "add")?;
        if let Some(add) = adds.get(text) {
            return Ok(*add);
        }
        let mut names: Vec<&str> = adds.keys().map(String::as_str).collect();
        names.sort_unstable();
        let hint = self.meant(text, names);
        let what = say!(
            "`adds` has no `{text}`",
            "`adds` 里没有 `{text}`",
            text = Words::same(short(text))
        );
        self.refuse(value.line, what, hint)
    }

    /// Whether a rule lets the layers go on that it would stop.
    pub(super) fn stays(&mut self, table: &Table, stops: Option<bool>) -> Checked<bool> {
        let Some(value) = table.get("layers") else { return Ok(false) };
        if !matches!(&value.kind, Kind::Text(text) if text == "stay") {
            let hint = say!("Write `layers = \"stay\"`.", "写成 `layers = \"stay\"`。");
            let what = say!("`layers` can only be \"stay\" here", "`layers` 在这里只能是 \"stay\"");
            return self.refuse(value.line, what, hint);
        }
        match stops {
            Some(true) => Ok(true),
            Some(false) => {
                let hint = say!(
                    "Rules from \"any\" stop the layers, and those that lead to a state with `push`.",
                    "会停下层的，是 `from = \"any\"` 的规则，和去往带 `push` 的状态的规则。"
                );
                let what = say!("this rule stops no layers", "这条规则不会停下任何层");
                self.refuse(value.line, what, hint)
            }
            None => {
                let hint = say!(
                    "Physics moves the whole body, so nothing is left for them to move.",
                    "物理管的是全身，层没有东西可动。"
                );
                let what =
                    say!("layers cannot stay when physics takes over", "交给物理时，层不能留下");
                self.refuse(value.line, what, hint)
            }
        }
    }
}

/// Finds out which additions go on all the time: movements without an end that no rule begins. Any other
/// one that nobody begins is a mistake.
pub(super) fn begin(checker: &mut Checker, adds: &mut [Add], rules: &[Rule], lines: &[u32]) {
    debug_assert!(rules.len() <= MOST_RULES);
    for (n, add) in adds.iter_mut().enumerate() {
        if rules.iter().any(|rule| rule.add == Some(n)) {
            continue;
        }
        add.always = match &add.what {
            Added::Play { play, .. } => {
                play.movements().iter().all(|movement| checker.figure.movements[*movement].loops)
            }
            Added::Bend { .. } => false,
        };
        if !add.always {
            let name = short(&add.name);
            let hint = say!(
                "`{{ from = \"any\", add = \"{name}\", on = \"struck\" }}` does. Only a movement that loops goes on by itself.",
                "例如 `{{ from = \"any\", add = \"{name}\", on = \"struck\" }}`。只有循环的动作才会自己一直放。"
            );
            let what = say!("no rule begins `{name}`", "没有规则用到 `{name}`");
            checker.note(Problem::new(lines[n], what).hint(hint));
        }
    }
}
