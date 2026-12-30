//! Dictionaries and arrays that scripts make, and their numbers.

use crate::{machine::Machine, state::Position, text::within};
use openwarband_words::say;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Numbers are given out in lots of this size, the last one of them first.
const LOT: usize = 16;

/// Bytes that all of them may have together.
const MOST_BYTES: usize = 1 << 28;

/// What an entry of a dictionary takes beside its texts.
const ENTRY: usize = 64;

/// The most dimensions of an array.
pub(crate) const MOST_SIZES: usize = 14;

/// Something that stands in an array.
pub(crate) trait Element: Clone + Default {
    /// Bytes that it has beside its own size.
    fn more(&self) -> usize {
        0
    }
}

impl Element for i64 {}
impl Element for Position {}
impl Element for String {
    fn more(&self) -> usize {
        self.len()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Array<T> {
    /// How many there are in each dimension. The first one can be 0.
    pub sizes: Vec<usize>,
    /// The last dimension comes one after the other.
    pub elements: Vec<T>,
}

fn product(sizes: &[usize]) -> Option<usize> {
    sizes.iter().try_fold(1usize, |all, size| all.checked_mul(*size))
}

impl<T: Element> Array<T> {
    /// An array of empty elements, unless the sizes make no sense or it is too large.
    pub(crate) fn new(sizes: Vec<usize>) -> Option<Self> {
        let count = product(&sizes).filter(|count| count * size_of::<T>() <= MOST_BYTES)?;
        let is_fine = (1..=MOST_SIZES).contains(&sizes.len()) && !sizes[1..].contains(&0);
        is_fine.then(|| Self { sizes, elements: vec![T::default(); count] })
    }

    fn is_whole(&self) -> bool {
        (1..=MOST_SIZES).contains(&self.sizes.len())
            && !self.sizes[1..].contains(&0)
            && product(&self.sizes) == Some(self.elements.len())
    }

    fn bytes(&self) -> usize {
        size_of::<T>() * self.elements.len() + self.elements.iter().map(T::more).sum::<usize>()
    }

    /// How many elements stand behind each index of the first dimension.
    pub(crate) fn stride(&self) -> usize {
        self.sizes[1..].iter().product()
    }

    /// Where the element with these indices is.
    pub(crate) fn place(&self, indices: &[i64]) -> Option<usize> {
        if indices.len() != self.sizes.len() {
            return None;
        }
        indices.iter().zip(&self.sizes).try_fold(0, |at, (index, size)| {
            let index = usize::try_from(*index).ok().filter(|index| index < size)?;
            Some(at * size + index)
        })
    }

    fn resize(&mut self, which: usize, size: usize) {
        let inner: usize = self.sizes[which + 1..].iter().product();
        let (old, new) = (self.sizes[which] * inner, size * inner);
        let before = std::mem::take(&mut self.elements);
        // An array without anything in it has nothing to keep.
        let blocks = if old == 0 { product(&self.sizes[..which]).unwrap_or(0) } else { 0 };
        let mut elements = Vec::with_capacity(before.len() / old.max(1) * new);
        let mut before = before.into_iter().peekable();
        while before.peek().is_some() {
            let start = elements.len();
            elements.extend(before.by_ref().take(old).take(new));
            let taken = elements.len() - start;
            // What the block had beyond its new size.
            before.by_ref().take(old - taken).for_each(drop);
            elements.resize(start + new, T::default());
        }
        elements.resize(elements.len() + blocks * new, T::default());
        self.sizes[which] = size;
        self.elements = elements;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Object {
    Dictionary(BTreeMap<String, String>),
    Numbers(Array<i64>),
    Texts(Array<String>),
    Places(Array<Position>),
}

/// Does the same with an array of any kind.
macro_rules! with_array {
    ($object:expr, $array:ident => $what:expr, _ => $none:expr) => {
        match $object {
            Object::Numbers($array) => $what,
            Object::Texts($array) => $what,
            Object::Places($array) => $what,
            Object::Dictionary(_) => $none,
        }
    };
}
pub(crate) use with_array;

impl Object {
    fn bytes(&self) -> usize {
        match self {
            Self::Dictionary(entries) => entries.iter().map(entry).sum(),
            other => with_array!(other, array => array.bytes(), _ => 0),
        }
    }

    /// The number that scripts have for the kind of an array.
    pub(crate) fn kind(&self) -> i64 {
        match self {
            Self::Numbers(_) => 0,
            Self::Texts(_) => 1,
            Self::Places(_) => 2,
            Self::Dictionary(_) => -1,
        }
    }

    pub(crate) fn sizes(&self) -> &[usize] {
        with_array!(self, array => &array.sizes, _ => &[])
    }
}

fn entry((key, value): (&String, &String)) -> usize {
    ENTRY + key.len() + value.len()
}

/// There is no room for more.
pub(crate) struct Full;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Objects {
    list: Vec<Option<Object>>,
    /// Numbers that nothing has, the next one last.
    free: Vec<usize>,
    #[serde(skip)]
    bytes: usize,
}

impl Objects {
    pub(crate) fn get(&self, number: i64) -> Option<&Object> {
        self.list.get(usize::try_from(number).ok()?)?.as_ref()
    }

    /// How many there are.
    pub fn count(&self) -> usize {
        self.list.iter().flatten().count()
    }

    fn check(&self, more: usize) -> Result<(), Full> {
        if self.bytes.saturating_add(more) > MOST_BYTES { Err(Full) } else { Ok(()) }
    }

    /// Adds something, and gives its number.
    pub(crate) fn add(&mut self, object: Object) -> Result<i64, Full> {
        // An empty one takes some room as well.
        self.check(object.bytes() + ENTRY)?;
        if self.free.is_empty() {
            let count = self.list.len();
            self.free.extend(count..count + LOT);
            self.list.resize(count + LOT, None);
        }
        let number = self.free.pop().expect("there is a lot of new numbers");
        self.bytes += object.bytes() + ENTRY;
        self.list[number] = Some(object);
        Ok(number as i64)
    }

    pub(crate) fn remove(&mut self, number: i64) -> Option<Object> {
        let at = usize::try_from(number).ok()?;
        let object = self.list.get_mut(at)?.take()?;
        self.bytes -= object.bytes() + ENTRY;
        self.free.push(at);
        Some(object)
    }

    /// Changes something, and gives what the change gives. If there is no room for what has come of it, the
    /// thing is gone: whoever wants more than there is gets stopped anyway.
    pub(crate) fn change<T>(
        &mut self,
        number: i64,
        change: impl FnOnce(&mut Object) -> T,
    ) -> Option<Result<T, Full>> {
        let at = usize::try_from(number).ok()?;
        let mut object = self.list.get_mut(at)?.take()?;
        let old = object.bytes();
        let answer = change(&mut object);
        self.bytes = self.bytes - old + object.bytes();
        let fits = self.check(0);
        if fits.is_ok() {
            self.list[at] = Some(object);
        } else {
            self.bytes -= object.bytes() + ENTRY;
            self.free.push(at);
        }
        Some(fits.map(|()| answer))
    }

    pub(crate) fn dictionary(&self, number: i64) -> Option<&BTreeMap<String, String>> {
        match self.get(number)? {
            Object::Dictionary(entries) => Some(entries),
            _ => None,
        }
    }

    /// Writes one entry of a dictionary. False if there is no such dictionary.
    pub(crate) fn write(&mut self, number: i64, key: String, value: String) -> Result<bool, Full> {
        let found = usize::try_from(number).ok().and_then(|at| self.list.get_mut(at));
        let Some(Some(Object::Dictionary(entries))) = found else { return Ok(false) };
        let old = entries.get_key_value(&key).map_or(0, entry);
        let new = entry((&key, &value));
        if self.bytes - old + new > MOST_BYTES {
            return Err(Full);
        }
        self.bytes = self.bytes - old + new;
        entries.insert(key, value);
        Ok(true)
    }

    /// Takes an entry out of a dictionary.
    pub(crate) fn erase(&mut self, number: i64, key: &str) {
        let found = usize::try_from(number).ok().and_then(|at| self.list.get_mut(at));
        let Some(Some(Object::Dictionary(entries))) = found else { return };
        if let Some(gone) = entries.remove_entry(key) {
            self.bytes -= entry((&gone.0, &gone.1));
        }
    }

    /// Writes one element of an array. `more` is what the new element has beside its size, and the old one
    /// had.
    pub(crate) fn put<T: Element>(
        &mut self,
        number: i64,
        of: fn(&mut Object) -> Option<&mut Array<T>>,
        indices: &[i64],
        value: T,
    ) -> Result<bool, Full> {
        let found = usize::try_from(number).ok().and_then(|at| self.list.get_mut(at));
        let array = found.and_then(Option::as_mut).and_then(of);
        let Some((array, place)) = array.and_then(|a| a.place(indices).map(|place| (a, place)))
        else {
            return Ok(false);
        };
        let (old, new) = (array.elements[place].more(), value.more());
        if self.bytes - old + new > MOST_BYTES {
            return Err(Full);
        }
        self.bytes = self.bytes - old + new;
        array.elements[place] = value;
        Ok(true)
    }

    /// Adds one element at the end of an array with one dimension.
    pub(crate) fn push<T: Element>(
        &mut self,
        number: i64,
        of: fn(&mut Object) -> Option<&mut Array<T>>,
        value: T,
    ) -> Result<bool, Full> {
        let more = size_of::<T>() + value.more();
        self.check(more)?;
        let found = usize::try_from(number).ok().and_then(|at| self.list.get_mut(at));
        let array = found.and_then(Option::as_mut).and_then(of);
        let Some(array) = array.filter(|array| array.sizes.len() == 1) else { return Ok(false) };
        array.elements.push(value);
        array.sizes[0] += 1;
        self.bytes += more;
        Ok(true)
    }

    /// Takes the last element off an array with one dimension.
    pub(crate) fn pop<T: Element>(
        &mut self,
        number: i64,
        of: fn(&mut Object) -> Option<&mut Array<T>>,
    ) -> Option<T> {
        let array = self.list.get_mut(usize::try_from(number).ok()?)?.as_mut().and_then(of)?;
        let value = (array.sizes.len() == 1).then(|| array.elements.pop())??;
        array.sizes[0] -= 1;
        self.bytes -= size_of::<T>() + value.more();
        Some(value)
    }

    /// Changes how many there are in one dimension. False if there is no such dimension.
    pub(crate) fn resize(&mut self, number: i64, which: i64, size: i64) -> Result<bool, Full> {
        let sizes = self.get(number).map_or(&[][..], Object::sizes);
        let which = usize::try_from(which).ok().filter(|which| *which < sizes.len());
        let (Some(which), Ok(size @ 1..)) = (which, usize::try_from(size)) else {
            return Ok(false);
        };
        let mut wanted = sizes.to_vec();
        wanted[which] = size;
        let wide = size_of::<Position>().max(size_of::<String>());
        let bytes = product(&wanted).and_then(|count| count.checked_mul(wide)).ok_or(Full)?;
        self.check(bytes)?;
        let resized = self.change(
            number,
            |object| with_array!(object, array => array.resize(which, size), _ => ()),
        );
        resized.transpose().map(|done| done.is_some())
    }

    /// Puts right what a file has wrong, so that nothing leads nowhere.
    pub(crate) fn repair(&mut self) {
        for place in &mut self.list {
            let is_whole =
                |object: &Object| with_array!(object, array => array.is_whole(), _ => true);
            if !place.as_ref().is_none_or(is_whole) {
                *place = None;
            }
        }
        self.bytes = self.list.iter().flatten().map(|object| object.bytes() + ENTRY).sum();
        let mut waits: Vec<_> = self.list.iter().map(Option::is_none).collect();
        self.free.retain(|at| waits.get_mut(*at).is_some_and(std::mem::take));
        let rest = waits.iter().enumerate().filter(|(_, waits)| **waits).map(|(at, _)| at);
        self.free.splice(0..0, rest.collect::<Vec<_>>());
    }
}

pub(crate) fn numbers(object: &mut Object) -> Option<&mut Array<i64>> {
    if let Object::Numbers(array) = object { Some(array) } else { None }
}

pub(crate) fn texts(object: &mut Object) -> Option<&mut Array<String>> {
    if let Object::Texts(array) = object { Some(array) } else { None }
}

pub(crate) fn places(object: &mut Object) -> Option<&mut Array<Position>> {
    if let Object::Places(array) = object { Some(array) } else { None }
}

impl Machine {
    /// Stops the script because its arrays and dictionaries take too much.
    pub(crate) fn full(&mut self) -> bool {
        let mb = MOST_BYTES >> 20;
        self.stop_for(say!(
            "arrays and dictionaries take more than {mb} MB",
            "数组和字典占了超过 {mb} MB"
        ))
    }

    /// Gives the number of something new to a variable.
    pub(crate) fn keep(&mut self, given: crate::machine::Given, object: Object) -> bool {
        match self.state.objects.add(object) {
            Ok(number) => {
                self.put(given, 0, number);
                true
            }
            Err(Full) => self.full(),
        }
    }
}

/// A key or value that a file has brought, no longer than texts may be.
pub(crate) fn fitting(text: &str) -> String {
    within(text, crate::text::MOST_TEXT).to_owned()
}
