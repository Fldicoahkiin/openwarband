//! What a picture shows, apart from the game and from the renderer.

use crate::surfaces::Painted;
use openwarband_render::{
    EffectValues, Frame, Light, Over, Previous, Renderer, Report, Result, SheetId, TargetId,
    Visuals,
};
use openwarband_stage::{Sprites, stage::Moment};

/// A picture before it is drawn. Nothing changes it while the game goes on.
pub(crate) struct Sketch {
    /// How it is lit and what is done to it. What belongs to that in lists stands below.
    frame: Frame<'static>,
    lights: Vec<Light>,
    visuals: Option<(Visuals<'static>, Vec<EffectValues>)>,
    /// Some lights only shine on one thing each, see [`Frame::only_light`].
    has_own_lights: bool,
    has_previous: bool,
    pub moment: Moment,
    pub painted: Painted,
    pub sprites: Vec<Sprites>,
    pub sheets: Vec<SheetId>,
}

impl Sketch {
    /// Of a frame that shows a moment.
    pub fn new(frame: &Frame) -> Self {
        let Frame { lights, only_light, previous, visuals, .. } = *frame;
        let visuals = visuals.map(|Visuals { steps, effects, lamps, brightest, still, room }| {
            (Visuals { steps, effects: &[], lamps, brightest, still, room }, effects.to_vec())
        });
        Self {
            frame: frame.bare(),
            lights: lights.to_vec(),
            visuals,
            has_own_lights: !only_light.is_empty(),
            has_previous: previous.is_some(),
            moment: Moment::default(),
            painted: Painted::default(),
            sprites: vec![],
            sheets: vec![],
        }
    }

    pub fn draw(&self, renderer: &mut Renderer, target: TargetId) -> Result<Report> {
        let moment = &self.moment;
        let previous =
            Previous { transforms: &moment.transforms_before, joints: &moment.joints_before };
        let values = self.painted.values();
        let visuals = self.visuals.as_ref();
        let frame = Frame {
            lights: &self.lights,
            joints: &moment.joints,
            draws: &moment.draws,
            crowd: moment.crowd(),
            only_light: if self.has_own_lights { &moment.only_light } else { &[] },
            values: &values,
            previous: self.has_previous.then_some(previous),
            visuals: visuals.map(|(own, effects)| Visuals { effects, ..*own }),
            ..self.frame
        };
        let strokes: Vec<_> = self.sprites.iter().map(Sprites::stroke).collect();
        renderer.render_over(target, &frame, Over { strokes: &strokes, sheets: &self.sheets })
    }
}
