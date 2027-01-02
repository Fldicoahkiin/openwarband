// Puts many people together whom others move: blends their poses, puts everything that they wear and hold where it
// belongs, and chooses how finely it is drawn.

// Row-major affine transform. The fourth component of each row is the translation.
struct Affine { x: vec4f, y: vec4f, z: vec4f }

struct Settings {
    // xyz where the eye is, w size on the picture of something a metre large and a metre away
    eye: vec4f,
    // x how much smaller than usual things look before coarser levels take over, y what is smaller than this is not drawn
    detail: vec4f,
    // x members, y parts, z pieces of news about parts, w pieces of news about poses
    counts: vec4u,
    // x joints that each member has room for
    sizes: vec4u,
}

struct Member {
    place: Affine,
    place_before: Affine,
    // Where its joints begin, and how many there are. None if nobody is there.
    first_joint: u32,
    joints: u32,
    // A bit for each of its pieces that is not to be seen
    hidden: vec2u,
    // The poses between which it is, by their places in `poses`, each as wide as the room for joints
    poses: vec2u,
    // How far it is from the one to the other
    share: f32,
    // The level at which everything is drawn, from 1 on, or 0
    level: u32,
    // Where the matrices from the space of the model at rest to that of each bone begin
    rest: u32,
    // 1 if it was not in the picture before
    is_new: u32,
    pad: vec2u,
}

// A mesh that a member wears or holds, at one level of detail.
struct Part {
    // Where it is, as seen from the skeleton at rest
    offset: Affine,
    color: vec4f,
    // Around the mesh: xyz middle, w radius
    sphere: vec4f,
    uv_offset: vec2f,
    // It is drawn from this size on the picture on, and below that one
    sizes: vec2f,
    member: u32,
    // The joint that it hangs from, or NONE for the whole skeleton
    joint: u32,
    // The levels for which it stands: x from, and below y << 8. The level at which it is always drawn, << 16
    levels: u32,
    piece: u32,
    // The finest parts of the same piece: the first of them and how many
    finest: u32,
    finest_count: u32,
    // Spheres around what each joint moves, for a mesh that bends. No count for one that does not
    reach: u32,
    reach_count: u32,
}

struct Reach {
    center: vec3f,
    radius: f32,
    joint: u32,
    pad_a: u32,
    pad_b: u32,
    pad_c: u32,
}

struct Instance {
    place: Affine,
    color: vec4f,
    uv_offset: vec2f,
    first_joint: u32,
    light: u32,
}

// What a part takes up. w of the middle is 1 if it is drawn.
struct Room { center: vec4f, extent: vec4f }

struct PartNews { part: Part, slot: u32, pad_a: u32, pad_b: u32, pad_c: u32 }
// Where a pose goes to, and where its bones begin and how many there are
struct PoseNews { slot: u32, first: u32, count: u32, pad: u32 }

const NONE: u32 = 0xffffffffu;
const RIGID: u32 = 0xffffffffu;
const EVERY_LIGHT: u32 = 0xffffffffu;

@group(0) @binding(0) var<uniform> settings: Settings;
@group(0) @binding(1) var<storage, read> members: array<Member>;

fn times(a: Affine, b: Affine) -> Affine {
    return Affine(row(a.x, b), row(a.y, b), row(a.z, b));
}

fn row(a: vec4f, b: Affine) -> vec4f {
    return b.x * a.x + b.y * a.y + b.z * a.z + vec4f(0.0, 0.0, 0.0, a.w);
}

fn point(m: Affine, p: vec3f) -> vec3f {
    let v = vec4f(p, 1.0);
    return vec3f(dot(m.x, v), dot(m.y, v), dot(m.z, v));
}
