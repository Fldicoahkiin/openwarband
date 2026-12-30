//! From the function of an author to a whole shader.

use crate::file::{Image, ImageFormat};
use naga::{Expression, Module, Scalar, Span, Statement, TypeInner, VectorSize};
use openwarband_surface::{
    Answer, Costs, LONGEST, MOST_BYTES, MOST_CODE, PREFIX, Parameter, Piece, SurfaceProblem, Token,
    bound_to, declared, line_of, not_renamed, plain, renamed, slope_where_none_is, tokens,
    too_deep, validate, within,
};
use openwarband_table::{Words, meant, say};
use std::{collections::BTreeSet, fmt::Write, ops::Range};

const STEPS: &str = include_str!("steps.wgsl");
/// Steps that all loops of one step take together for a pixel. With this, a chain of the most steps that can be
/// keeps a small graphics card busy for a second, and not for ever.
pub const LOOPS: u32 = 20_000;
/// Values of an effect, and numbers in all of them.
const MOST_VALUES: usize = 32;
const MOST_NUMBERS: usize = 64;

/// What a shader finds under a name of the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Binding {
    /// `View` of `steps.wgsl`.
    View,
    /// Numbers of all values of the effect, four to a vector.
    Values,
    /// `Lamps` of `lamps.wgsl`.
    Lamps,
    LampMaps,
    LampMapsMoving,
    SunMaps,
    /// An image of the engine or of the pack.
    Image(String),
    /// What an image held in the picture before.
    Before(String),
    /// A level of an image that a compute shader writes.
    Store(String, u32),
    /// Straight between four pixels and between two levels, and held at the edges.
    Smooth,
    /// The same, repeating.
    Repeating,
    Shadow,
}

/// Names of the engine that need something bound to them.
fn bound_names() -> [(&'static str, &'static str, Binding); 8] {
    [
        ("view", "var<uniform> view: View", Binding::View),
        ("lamps", "var<uniform> lamps: Lamps", Binding::Lamps),
        ("lamp_maps", "var lamp_maps: texture_depth_2d_array", Binding::LampMaps),
        (
            "lamp_maps_moving",
            "var lamp_maps_moving: texture_depth_2d_array",
            Binding::LampMapsMoving,
        ),
        ("sun_maps", "var sun_maps: texture_depth_2d_array", Binding::SunMaps),
        ("smooth_sampler", "var smooth_sampler: sampler", Binding::Smooth),
        ("repeating_sampler", "var repeating_sampler: sampler", Binding::Repeating),
        ("shadow_sampler", "var shadow_sampler: sampler_comparison", Binding::Shadow),
    ]
}

/// Images that the engine makes, which every step can read once they are there.
pub const ENGINES: [&str; 7] =
    ["depth", "normal", "motion", "color", "open", "lamps_first", "lamps_second"];
/// Those of them that steps can write.
pub(crate) const WRITABLE: [&str; 4] = ["color", "open", "lamps_first", "lamps_second"];

/// How a step is run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// `whole` and `main` fill images like a picture.
    Picture,
    /// `main` writes images in groups of 8 by 8 pixels.
    Compute,
}

/// A shader made for one step.
#[derive(Clone, Debug)]
pub struct Source {
    pub text: String,
    /// Where the author's part lies in it, in bytes.
    pub own: Range<usize>,
    pub shape: Shape,
    /// What to bind, in the order of the bindings of group 0.
    pub bindings: Vec<Binding>,
}

impl Source {
    /// Puts an end to the loops of the author.
    pub fn bound(&self, module: &mut Module) {
        bound_to(LOOPS, module, &self.own);
    }

    /// Images that it reads.
    pub fn reads(&self) -> impl Iterator<Item = &str> {
        self.bindings.iter().filter_map(|binding| match binding {
            Binding::Image(name) => Some(&**name),
            _ => None,
        })
    }
}

/// Something that a text declares outside of functions.
struct Item<'t> {
    name: &'t str,
    /// From its first word to its end.
    at: Range<usize>,
    words: BTreeSet<&'t str>,
}

/// What a text declares, and what each of it names.
fn items<'t>(text: &'t str, tokens: &[Piece]) -> Vec<Item<'t>> {
    let word = |n: usize| tokens.get(n).map_or("", |(_, range)| &text[range.clone()]);
    let (mut out, mut n) = (vec![], 0);
    while n < tokens.len() {
        let kind = word(n);
        if !matches!(kind, "fn" | "struct" | "const" | "alias" | "var") {
            n += 1;
            continue;
        }
        let first = n;
        let name = if kind == "var" { word(n + 4) } else { word(n + 1) };
        let blocks = matches!(kind, "fn" | "struct");
        let mut depth = 0;
        while n < tokens.len() {
            match tokens[n].0 {
                Token::Sign(b'{') => depth += 1,
                Token::Sign(b'}') => {
                    depth -= 1;
                    if depth <= 0 && blocks {
                        break;
                    }
                }
                Token::Sign(b';') if depth == 0 => break,
                _ => {}
            }
            n += 1;
        }
        let last = n.min(tokens.len() - 1);
        let names = tokens[first..=last].iter().filter(|(token, _)| *token == Token::Name);
        let words = names.map(|(_, range)| &text[range.clone()]).collect();
        out.push(Item { name, at: tokens[first].1.start..tokens[last].1.end, words });
        n += 1;
    }
    out
}

/// Adds to `wanted` everything that something in it needs.
fn follow<'t>(items: &[Item<'t>], wanted: &mut BTreeSet<&'t str>) {
    let mut open: Vec<&str> = wanted.iter().copied().collect();
    while let Some(name) = open.pop() {
        for item in items.iter().filter(|item| item.name == name) {
            open.extend(item.words.iter().filter(|word| wanted.insert(word)));
        }
    }
}

/// The text of an effect, read once for all of its steps.
pub(crate) struct Author {
    /// With a prefix in front of all names that are the author's.
    text: String,
    pub parameters: Vec<Parameter>,
    functions: BTreeSet<String>,
}

impl Author {
    pub fn read(text: &str, images: &[Image]) -> Answer<Self> {
        if text.len() > MOST_BYTES {
            let (size, most) = (text.len(), MOST_BYTES);
            let what = say!(
                "the file has {size} bytes, and {most} are the most",
                "文件有 {size} 字节，最多 {most}"
            );
            return Err(SurfaceProblem::new(0, what));
        }
        // Some editors put a mark of the encoding at the start. Lines stay where they are.
        let start = text.len() - text.strip_prefix('\u{feff}').unwrap_or(text).len();
        let text = &text[start..];
        if let Some(place) = text.bytes().position(|b| b == 0) {
            let what = say!("a zero byte", "有一个零字节");
            return Err(SurfaceProblem::new(line_of(text, place), what));
        }
        let parameters = values(text, start)?;
        let tokens =
            tokens(text).map_err(|(at, what)| SurfaceProblem::new(line_of(text, at), what))?;
        if let Some((at, what)) = too_deep(text, &tokens) {
            return Err(SurfaceProblem::new(line_of(text, at), what));
        }
        let declared = declared(text, &tokens)?;
        for (name, line) in &declared {
            if let Some(known) = parameters.iter().find(|known| known.name == *name) {
                let first = known.line;
                let what = say!(
                    "{name} is the value from line {first}, and cannot be declared again",
                    "{name} 是第 {first} 行的数值，不能再声明一次"
                );
                return Err(SurfaceProblem::new(*line, what));
            }
            if images.iter().any(|image| image.named(name)) {
                let what = say!(
                    "{name} is an image from visuals.lua, and cannot be declared again",
                    "{name} 是 visuals.lua 里的图，不能再声明一次"
                );
                return Err(SurfaceProblem::new(*line, what));
            }
        }
        let own: BTreeSet<&str> = declared.iter().map(|(name, _)| *name).collect();
        let mine = |name: &str| {
            own.contains(name)
                || parameters.iter().any(|parameter| parameter.name == name)
                || images.iter().any(|image| image.named(name))
        };
        let functions = declared.iter().map(|(name, _)| (*name).to_owned()).collect();
        let text = renamed(text, &tokens, mine);
        Ok(Self { text, parameters, functions })
    }

    /// The shader of a step. `writes` are the images that it fills.
    pub fn step(&self, run: &str, writes: &[&Written], images: &[Image]) -> Answer<Source> {
        // A local variable may have the name of an image that the step has no use for.
        let source = self.with(run, writes, images, &BTreeSet::new())?;
        let unused = self.check(&source, run, writes)?;
        if unused.is_empty() {
            return Ok(source);
        }
        let source = self.with(run, writes, images, &unused)?;
        self.check(&source, run, writes)?;
        Ok(source)
    }

    /// Puts the shader of a step together. Nothing is bound to names in `unused`.
    fn with(
        &self,
        run: &str,
        writes: &[&Written],
        images: &[Image],
        unused: &BTreeSet<String>,
    ) -> Answer<Source> {
        if !self.functions.contains(run) {
            let run = run.chars().take(LONGEST).collect::<String>();
            let hint = meant(&run, self.functions.iter().map(String::as_str));
            let what = say!("the file has no function `{run}`", "文件里没有函数 `{run}`");
            return Err(SurfaceProblem::new(0, what).hint(Words::same(hint)));
        }
        let own_tokens = tokens(&self.text).map_err(|(_, what)| SurfaceProblem::new(0, what))?;
        let own = items(&self.text, &own_tokens);
        let function = format!("{PREFIX}{run}");
        let shape = match gives(&self.text, &own_tokens, &function) {
            true => Shape::Picture,
            false => Shape::Compute,
        };

        let engine = [STEPS, crate::LAMPS].concat();
        let engine_tokens = tokens(&engine).map_err(|(_, what)| SurfaceProblem::new(0, what))?;
        let engine_items = items(&engine, &engine_tokens);
        // Whatever the function needs, and what stands around it.
        let mut wanted: BTreeSet<&str> = [&*function, "Pixel", "view", "View"].into();
        if writes.iter().any(|written| written.name == "color") {
            wanted.insert("held_for");
        }
        follow(&own, &mut wanted);
        follow(&engine_items, &mut wanted);
        // What is bound has a type, which only the engine names.
        if wanted.contains("lamps") && wanted.insert("Lamps") {
            follow(&engine_items, &mut wanted);
        }

        let mut head = String::new();
        let mut bindings = vec![];
        for item in engine_items.iter().filter(|item| wanted.contains(item.name)) {
            head += &engine[item.at.clone()];
            head += "\n";
        }
        let mut bind = |declaration: String, binding: Binding| {
            let n = bindings.len();
            // Writing into a text cannot fail.
            let _ = writeln!(head, "@group(0) @binding({n}) {declaration};");
            bindings.push(binding);
        };
        for (name, declaration, binding) in bound_names() {
            if wanted.contains(name) && !unused.contains(name) {
                bind(declaration.into(), binding);
            }
        }
        // An image of the engine has its own name, and one of the pack has the prefix.
        let engines = ENGINES.iter().map(|name| ((*name).to_owned(), (*name).to_owned()));
        let own_images =
            images.iter().map(|image| (image.name.clone(), format!("{PREFIX}{}", image.name)));
        for (name, word) in engines.chain(own_images) {
            let stored =
                shape == Shape::Compute && writes.iter().any(|written| written.name == name);
            if !stored && wanted.contains(&*word) && !unused.contains(&word) {
                bind(format!("var {word}: texture_2d<f32>"), Binding::Image(name.clone()));
            }
            let before = format!("{word}_before");
            if wanted.contains(&*before) && !unused.contains(&before) {
                bind(format!("var {before}: texture_2d<f32>"), Binding::Before(name));
            }
        }
        if shape == Shape::Compute {
            for written in writes {
                for (level, word) in written.words() {
                    let format = written.format.wgsl();
                    bind(
                        format!("var {word}: texture_storage_2d<{format}, write>"),
                        Binding::Store(written.name.clone(), level),
                    );
                }
            }
        }
        let used =
            |parameter: &&Parameter| wanted.contains(&*format!("{PREFIX}{}", parameter.name));
        let numbers: usize = self.parameters.iter().map(|p| p.start.len()).sum();
        let any = self.parameters.iter().any(|parameter| used(&parameter));
        if any {
            let vectors = numbers.div_ceil(4);
            bind(format!("var<uniform> stored_values: array<vec4f, {vectors}>"), Binding::Values);
        }
        let mut load = String::from("fn load_values() {\n");
        let mut place = 0;
        for parameter in &self.parameters {
            if used(&parameter) {
                let (name, kind) = (&parameter.name, parameter.kind());
                let value = parameter.read(place, |n| format!("stored_values[{n}]"));
                let _ = writeln!(head, "var<private> {PREFIX}{name}: {kind};");
                let _ = writeln!(load, "    {PREFIX}{name} = {value};");
            }
            place += parameter.start.len();
        }
        load += "}\n";
        head += &load;
        if shape == Shape::Picture && writes.len() > 1 {
            head += "struct Written {\n";
            for written in writes {
                let _ = writeln!(head, "    {}: vec4f,", written.name);
            }
            head += "}\n";
        }

        // Everything else that the author wrote goes, but not its lines, by which mistakes are named.
        let mut part = self.text.clone().into_bytes();
        for item in own.iter().filter(|item| !wanted.contains(item.name)) {
            part[item.at.clone()].iter_mut().filter(|b| **b != b'\n').for_each(|b| *b = b' ');
        }
        // Blanks take the place of whole items, so the text stays one.
        let part = String::from_utf8_lossy(&part).into_owned();
        let own = head.len()..head.len() + part.len();
        let text = format!("{head}{part}{}", tail(&function, shape, writes));
        Ok(Source { text, own, shape, bindings })
    }

    /// Compiles a shader, and says what is wrong in the words of the author. Gives names that something is bound to
    /// and that nothing uses.
    fn check(&self, source: &Source, run: &str, writes: &[&Written]) -> Answer<BTreeSet<String>> {
        let Source { text, own, shape, .. } = source;
        let first = line_of(text, own.start) - 1;
        let last = self.text.matches('\n').count() as u32 + 1;
        let place = |span: Option<Span>| {
            let line = span.and_then(|span| span.to_range()).map(|r| line_of(text, r.start));
            line.filter(|line| (first + 1..=first + last).contains(line)).map_or(0, |l| l - first)
        };
        let told = |line, parts: Vec<String>| {
            SurfaceProblem::new(line, Words::same(plain(&parts.join(": "))))
        };
        // The function first, since a wrong call of it would be a mistake of nobody.
        let (fits, wanted) = takes(run, *shape, writes);
        let parse = |text: &str| {
            naga::front::wgsl::parse_str(text).map_err(|error| {
                let labels: Vec<(Span, String)> =
                    error.labels().map(|(span, text)| (span, text.to_owned())).collect();
                let line = labels.iter().map(|(span, _)| place(Some(*span))).find(|line| *line > 0);
                let labels = labels.into_iter().map(|(_, text)| text).filter(|t| !t.is_empty());
                let known = |text: &String| !error.message().contains(text.as_str());
                let parts =
                    [error.message().to_owned()].into_iter().chain(labels.filter(known).take(1));
                told(line.unwrap_or(0), parts.collect())
            })
        };
        let alone = parse(&text[..own.end])?;
        if !fits(&alone) {
            let full = format!("fn {PREFIX}{run}");
            let line = self.text.find(&full).map_or(0, |place| line_of(&self.text, place));
            let what = say!("`{run}` takes or gives something else", "`{run}` 的参数或结果不对");
            return Err(SurfaceProblem::new(line, what)
                .hint(say!("Write `{wanted}`.", "写成 `{wanted}`。")));
        }
        if let Some(span) = not_renamed(&alone, own) {
            let what = say!(
                "something is declared here that the engine cannot tell from its own",
                "这里声明的东西，引擎分不清是不是自己的"
            );
            return Err(SurfaceProblem::new(place(Some(span)), what));
        }
        let module = parse(text)?;
        let info = validate(&module).map_err(|error| {
            let spans: Vec<Span> = error.spans().map(|(span, _)| *span).collect();
            let line = spans.into_iter().map(|span| place(Some(span))).find(|line| *line > 0);
            // The innermost cause says the most.
            let mut parts = vec![];
            let mut cause: Option<&dyn std::error::Error> = Some(error.as_inner());
            while let Some(this) = cause {
                parts.push(this.to_string());
                cause = this.source();
            }
            let tail = parts.split_off(parts.len().saturating_sub(2));
            told(line.unwrap_or(0), tail)
        })?;
        if let Some((span, what)) = slope_where_none_is(&module) {
            return Err(SurfaceProblem::new(place(Some(span)), what).hint(say!(
                "Read images with textureLoad or textureSampleLevel there.",
                "在这里用 textureLoad 或 textureSampleLevel 读图。"
            )));
        }
        if let Some(span) = changes_one_of(&module, own) {
            let what = say!(
                "Direct3D 11 cannot change one of several numbers by a place that is worked out",
                "Direct3D 11 不能用算出来的位置去改几个数里的一个"
            );
            return Err(SurfaceProblem::new(place(Some(span)), what).hint(say!(
                "Write `numbers = put(numbers, n, value);` in place of `numbers[n] = value;`.",
                "把 `numbers[n] = value;` 写成 `numbers = put(numbers, n, value);`。"
            )));
        }
        let costs = Costs::of(&module);
        let name = format!("{PREFIX}{run}");
        let cost = module.functions.iter().zip(&costs.functions);
        let cost = cost.filter(|((_, f), _)| f.name.as_deref() == Some(&*name));
        if let Some(cost) = cost.map(|(_, cost)| *cost).find(|cost| *cost > MOST_CODE) {
            let what = say!(
                "`{run}` has {cost} steps with everything that it calls, and {MOST_CODE} are the most",
                "`{run}` 连同它调用的一共 {cost} 步，最多 {MOST_CODE} 步"
            );
            return Err(SurfaceProblem::new(0, what).hint(say!(
                "Every call counts in full. Call things less often, or keep what they return.",
                "每次调用都算全部的步数。少调用几次，或者把结果存下来再用。"
            )));
        }
        let entries = || (0..module.entry_points.len()).map(|n| info.get_entry_point(n));
        let bound = module.global_variables.iter().filter(|(_, global)| global.binding.is_some());
        let idle = bound.filter(|(handle, _)| entries().all(|entry| entry[*handle].is_empty()));
        Ok(idle.filter_map(|(_, global)| global.name.clone()).collect())
    }
}

/// An image that a step fills.
pub(crate) struct Written {
    pub name: String,
    pub format: ImageFormat,
    pub levels: u32,
    pub size: [u32; 2],
    pub fixed: bool,
    /// Of the engine, whose names have no prefix.
    pub engine: bool,
}

impl Written {
    /// What a compute shader calls each level of it.
    fn words(&self) -> Vec<(u32, String)> {
        let word = if self.engine { self.name.clone() } else { format!("{PREFIX}{}", self.name) };
        match self.levels {
            1 => vec![(0, word)],
            levels => (0..levels).map(|level| (level, format!("{word}_{level}"))).collect(),
        }
    }
}

/// `//!` lines with the values of an effect.
fn values(text: &str, start: usize) -> Answer<Vec<Parameter>> {
    let place = |part: &str| start + part.as_ptr() as usize - text.as_ptr() as usize;
    let mut out = Vec::<Parameter>::new();
    for (n, line) in (1..).zip(text.lines()) {
        let Some(rest) = line.trim_start().strip_prefix("//!") else { continue };
        let Some(new) = openwarband_surface::parameter(n, rest, place(rest))? else { continue };
        if let Some(old) = out.iter().find(|old| old.name == new.name) {
            let (name, first) = (&new.name, old.line);
            let what =
                say!("{name} is there in line {first} already", "第 {first} 行已经有 {name}");
            return Err(SurfaceProblem::new(n, what));
        }
        if new.name == "on" {
            let what = say!(
                "`on` is there by itself: it switches the whole effect",
                "`on` 不用写，每个效果都自带，用来开关整个效果"
            );
            return Err(SurfaceProblem::new(n, what));
        }
        out.push(new);
        let numbers: usize = out.iter().map(|p| p.start.len()).sum();
        if out.len() > MOST_VALUES || numbers > MOST_NUMBERS {
            let what = say!(
                "an effect has at most {MOST_VALUES} values with {MOST_NUMBERS} numbers",
                "一个效果最多 {MOST_VALUES} 个数值、{MOST_NUMBERS} 个数字"
            );
            return Err(SurfaceProblem::new(n, what));
        }
    }
    Ok(out)
}

/// Where an author changes a part of a vector by a place that is not known before.
fn changes_one_of(module: &Module, own: &Range<usize>) -> Option<Span> {
    fn stores(block: &naga::Block, found: &mut Vec<naga::Handle<Expression>>) {
        for statement in block.iter() {
            match statement {
                Statement::Store { pointer, .. } => found.push(*pointer),
                Statement::Block(block) => stores(block, found),
                Statement::If { accept, reject, .. } => {
                    stores(accept, found);
                    stores(reject, found);
                }
                Statement::Switch { cases, .. } => {
                    cases.iter().for_each(|case| stores(&case.body, found));
                }
                Statement::Loop { body, continuing, .. } => {
                    stores(body, found);
                    stores(continuing, found);
                }
                _ => {}
            }
        }
    }
    module.functions.iter().find_map(|(handle, function)| {
        if !within(module.functions.get_span(handle), own) {
            return None;
        }
        let mut found = vec![];
        stores(&function.body, &mut found);
        found.into_iter().find_map(|pointer| {
            let Expression::Access { base, .. } = function.expressions[pointer] else {
                return None;
            };
            let Expression::LocalVariable(local) = function.expressions[base] else { return None };
            let ty = function.local_variables[local].ty;
            let vector = matches!(module.types[ty].inner, TypeInner::Vector { .. });
            vector.then(|| function.expressions.get_span(pointer))
        })
    })
}

/// Whether a function returns anything.
fn gives(text: &str, tokens: &[Piece], name: &str) -> bool {
    let word = |n: usize| tokens.get(n).map_or("", |(_, range)| &text[range.clone()]);
    let Some(first) = (0..tokens.len()).find(|n| word(*n) == "fn" && word(n + 1) == name) else {
        return false;
    };
    let body = (first..tokens.len()).find(|n| tokens[*n].0 == Token::Sign(b'{'));
    (first..body.unwrap_or(first)).any(|n| word(n) == "-" && word(n + 1) == ">")
}

/// Whether a function takes and gives what the engine expects, and how it is written.
fn takes<'a>(
    run: &'a str,
    shape: Shape,
    writes: &'a [&Written],
) -> (impl Fn(&Module) -> bool + 'a, String) {
    let result = match (shape, writes.len()) {
        (Shape::Compute, _) => "",
        (Shape::Picture, 1) => " -> vec4f",
        (Shape::Picture, _) => " -> Written",
    };
    let fits = move |module: &Module| {
        let full = format!("{PREFIX}{run}");
        let found = module.functions.iter().find(|(_, f)| f.name.as_deref() == Some(&*full));
        let Some((_, function)) = found else { return false };
        let name = |ty| module.types[ty].name.as_deref();
        let four = TypeInner::Vector { size: VectorSize::Quad, scalar: Scalar::F32 };
        let gives = match (&function.result, shape, writes.len()) {
            (None, Shape::Compute, _) => true,
            (Some(result), Shape::Picture, 1) => module.types[result.ty].inner == four,
            (Some(result), Shape::Picture, _) => name(result.ty) == Some("Written"),
            _ => false,
        };
        matches!(&function.arguments[..], [one] if name(one.ty) == Some("Pixel")) && gives
    };
    (fits, format!("fn {run}(p: Pixel){result}"))
}

/// What calls the function of the author.
fn tail(function: &str, shape: Shape, writes: &[&Written]) -> String {
    let first = writes[0];
    let [x, y] = first.size;
    // As large as the engine makes the image.
    let size = match first.fixed {
        true => format!("vec2f({x}.0, {y}.0)"),
        false => format!("ceil(view.size / {x}.0)"),
    };
    let held = |written: &Written, value: String| match written.name.as_str() {
        "color" => format!("vec4f(held_for({value}.rgb), {value}.a)"),
        _ => value,
    };
    match shape {
        Shape::Compute => format!(
            "\n@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) id: vec3u) {{\n\
             \x20   let size = {size};\n\
             \x20   if f32(id.x) >= size.x || f32(id.y) >= size.y {{\n        return;\n    }}\n\
             \x20   load_values();\n\
             \x20   {function}(Pixel(vec2i(id.xy), (vec2f(id.xy) + 0.5) / size, size));\n}}\n"
        ),
        Shape::Picture => {
            let results = match writes {
                [one] => format!("Targets({})", held(one, "result".into())),
                many => {
                    let each = many.iter().map(|w| held(w, format!("result.{}", w.name)));
                    format!("Targets({})", each.collect::<Vec<_>>().join(", "))
                }
            };
            let mut text = String::from("\nstruct Targets {\n");
            for n in 0..writes.len() {
                let _ = writeln!(text, "    @location({n}) image_{n}: vec4f,");
            }
            text += "}\n";
            text += &format!(
                "@vertex fn whole(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {{\n\
                 \x20   let corner = vec2f(f32((index << 1u) & 2u), f32(index & 2u));\n\
                 \x20   return vec4f(corner * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);\n}}\n\
                 @fragment fn main(@builtin(position) at: vec4f) -> Targets {{\n\
                 \x20   let size = {size};\n\
                 \x20   load_values();\n\
                 \x20   let result = {function}(Pixel(vec2i(at.xy), at.xy / size, size));\n\
                 \x20   return {results};\n}}\n"
            );
            text
        }
    }
}
