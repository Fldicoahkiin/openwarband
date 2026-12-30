//! What stands in a table.

use std::{borrow::Cow, fmt};

/// A word or a line. Modules are written in many encodings, so it is kept as bytes.
#[derive(Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Text(pub Box<[u8]>);

impl Text {
    /// For people. Bytes that are no UTF-8 become a replacement character.
    pub fn show(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.0)
    }

    pub fn is(&self, text: &str) -> bool {
        *self.0 == *text.as_bytes()
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self(text.as_bytes().into())
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.show().fmt(f)
    }
}

/// A number with digits behind the point, and how it was written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Real {
    pub value: f64,
    pub digits: u8,
    /// Digits of the power of ten, as in `1.5E+10`. 0 if there is none.
    pub power: u8,
}

impl From<f64> for Real {
    fn from(value: f64) -> Self {
        Self { value, digits: 6, power: 0 }
    }
}

impl fmt::Display for Real {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self { value, digits, power } = *self;
        let digits = usize::from(digits);
        if power == 0 {
            return write!(f, "{value:.digits$}");
        }
        let text = format!("{value:.digits$E}");
        let (number, ten) = text.split_once('E').unwrap_or((&text, "0"));
        let (sign, ten) = ten.strip_prefix('-').map_or(('+', ten), |ten| ('-', ten));
        let wide = usize::from(power);
        write!(f, "{number}E{sign}{ten:0>wide$}")
    }
}

/// An operation: its code with the flags in it, and which of the block's values belong to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    pub code: u32,
    first: u32,
    count: u32,
}

/// Operations one after the other. Their values lie in one piece, since a module has some hundred
/// thousand of them.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Block {
    operations: Vec<Operation>,
    values: Vec<i64>,
}

impl Block {
    pub fn len(&self) -> usize {
        self.operations.len()
    }

    pub fn is_empty(&self) -> bool {
        self.operations.is_empty()
    }

    pub fn push(&mut self, code: u32, values: impl IntoIterator<Item = i64>) {
        let first = self.values.len();
        self.values.extend(values);
        let count = (self.values.len() - first) as u32;
        self.operations.push(Operation { code, first: first as u32, count });
    }

    /// The code of each operation, and its values.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (u32, &[i64])> {
        self.operations.iter().map(|operation| {
            let first = operation.first as usize;
            (operation.code, &self.values[first..first + operation.count as usize])
        })
    }
}

impl fmt::Debug for Block {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Whole(i64),
    /// A whole number that is too large for the one above. Some flags are.
    Large(u64),
    Real(Real),
    /// Also a whole number that fits into neither of the two above, which is a slip of its author.
    Text(Text),
    Block(Block),
    Rows(Vec<Row>),
}

/// Values by their names, in the order of the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row(pub Vec<(&'static str, Value)>);

impl Row {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.iter().find(|(known, _)| *known == name).map(|(_, value)| value)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Value> {
        self.0.iter_mut().find(|(known, _)| *known == name).map(|(_, value)| value)
    }

    pub fn whole(&self, name: &str) -> Option<i64> {
        match self.get(name)? {
            Value::Whole(value) => Some(*value),
            // The same bits, as the operations of scripts see them.
            Value::Large(value) => Some(*value as i64),
            _ => None,
        }
    }

    pub fn real(&self, name: &str) -> Option<f64> {
        match self.get(name)? {
            Value::Real(real) => Some(real.value),
            _ => None,
        }
    }

    pub fn text(&self, name: &str) -> Option<&Text> {
        match self.get(name)? {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn block(&self, name: &str) -> Option<&Block> {
        match self.get(name)? {
            Value::Block(block) => Some(block),
            _ => None,
        }
    }

    /// Every block of operations in this row, also in the lists of it.
    pub fn blocks_mut(&mut self, visit: &mut dyn FnMut(&mut Block)) {
        for (_, value) in &mut self.0 {
            match value {
                Value::Block(block) => visit(block),
                Value::Rows(rows) => rows.iter_mut().for_each(|row| row.blocks_mut(visit)),
                _ => {}
            }
        }
    }

    /// The rows of a list. None if there is no such list.
    pub fn rows(&self, name: &str) -> &[Row] {
        match self.get(name) {
            Some(Value::Rows(rows)) => rows,
            _ => &[],
        }
    }
}
