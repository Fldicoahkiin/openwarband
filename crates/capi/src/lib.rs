//! The renderer as a C library: one exported function that hands out a table of the others, and one that
//! tells which version this is.
//!
//! Everything that comes in is checked here once. Nothing panics across the boundary.

#![allow(non_camel_case_types, reason = "these are the names in the C header")]

mod convert;
mod types;
mod versions;

pub use types::*;

use convert::{Failure, Input, array, bytes, text, write_text};
use openwarband_render::{
    Api, Bloom, Indices, MaterialId, MeshData, MeshId, Renderer, TargetId, TextureId, adapters,
    from_highlight,
};
use std::{
    cell::RefCell,
    ffi::{CString, c_char, c_void},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::OnceLock,
    thread::{self, ThreadId},
};

/// Version of the interface: the upper 16 bits change when a program has to be built again, the
/// lower 16 when something is added.
pub const OPENWARBAND_VERSION: u32 = 1 << 16 | 2;

/// A renderer. All calls for it come from the thread that created it.
pub struct openwarband_renderer {
    thread: ThreadId,
    /// Something went wrong halfway through a call.
    broken: bool,
    renderer: Renderer,
}

/// The functions of the library. Newer versions add to the end.
#[repr(C)]
pub struct openwarband_api {
    /// Size of this table.
    pub size: u32,
    pub version: u32,

    /// Details of the latest call on this thread that failed. UTF-8, valid until the next call.
    pub last_error: extern "C" fn() -> *const c_char,

    /// Names of the graphics cards that an API can use. Writes at most `capacity` of them, and how
    /// many there are to `count`.
    pub adapters: unsafe extern "C" fn(
        api: u32,
        names: *mut openwarband_name,
        capacity: u32,
        count: *mut u32,
    ) -> openwarband_result,

    pub default_options:
        unsafe extern "C" fn(options: *mut openwarband_options) -> openwarband_result,
    /// Opens the device and compiles every shader. This takes about a second.
    pub create_renderer: unsafe extern "C" fn(
        options: *const openwarband_options,
        renderer: *mut *mut openwarband_renderer,
    ) -> openwarband_result,
    /// Waits for the graphics card, and frees everything. NULL does nothing.
    pub destroy_renderer:
        unsafe extern "C" fn(renderer: *mut openwarband_renderer) -> openwarband_result,
    pub adapter: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        adapter: *mut openwarband_adapter,
    ) -> openwarband_result,
    /// Takes the messages of the validation layer, one per line. What does not fit is lost.
    pub messages: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        text: *mut c_char,
        capacity: u32,
    ) -> openwarband_result,

    /// Resources copy what they are given and reach the graphics card with the next frame, so
    /// their creation can be spread over as many frames as needed.
    pub create_mesh: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        data: *const openwarband_mesh_data,
        mesh: *mut openwarband_mesh,
    ) -> openwarband_result,
    /// Replaces the vertices of a dynamic mesh from the next frame on. The count stays the same.
    pub update_mesh: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        mesh: openwarband_mesh,
        vertices: *const openwarband_vertex,
        vertex_count: u32,
    ) -> openwarband_result,
    pub destroy_mesh: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        mesh: openwarband_mesh,
    ) -> openwarband_result,
    pub create_texture: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        data: *const openwarband_texture_data,
        texture: *mut openwarband_texture,
    ) -> openwarband_result,
    /// The image goes when the last material that uses it is destroyed.
    pub destroy_texture: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        texture: openwarband_texture,
    ) -> openwarband_result,
    pub default_material:
        unsafe extern "C" fn(data: *mut openwarband_material_data) -> openwarband_result,
    /// Reflectance and roughness for a classic highlight: `color` times the cosine between normal
    /// and half vector to the power of `exponent`, next to a diffuse term of albedo times cosine.
    /// `color` and `reflectance` are 3 floats each.
    pub material_from_highlight: unsafe extern "C" fn(
        exponent: f32,
        color: *const f32,
        reflectance: *mut f32,
        roughness: *mut f32,
    ) -> openwarband_result,
    pub create_material: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        data: *const openwarband_material_data,
        material: *mut openwarband_material,
    ) -> openwarband_result,
    pub destroy_material: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        material: openwarband_material,
    ) -> openwarband_result,

    /// An image to draw into.
    pub create_target: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        data: *const openwarband_target_data,
        target: *mut openwarband_target,
    ) -> openwarband_result,
    /// A texture that another Direct3D 11 device on the same adapter created as a render target
    /// with D3D11_RESOURCE_MISC_SHARED, by the handle from IDXGIResource::GetSharedHandle.
    pub open_target: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        handle: *mut c_void,
        target: *mut openwarband_target,
    ) -> openwarband_result,
    /// For ID3D11Device::OpenSharedResource on another device. Do not close it.
    pub shared_handle: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        target: openwarband_target,
        handle: *mut *mut c_void,
    ) -> openwarband_result,
    pub target_size: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        target: openwarband_target,
        width: *mut u32,
        height: *mut u32,
    ) -> openwarband_result,
    pub destroy_target: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        target: openwarband_target,
    ) -> openwarband_result,

    /// An empty frame with black surroundings and every effect on.
    pub default_frame: unsafe extern "C" fn(frame: *mut openwarband_frame) -> openwarband_result,
    /// Submits one image, and returns while the graphics card may still be drawing. `report` may
    /// be NULL. Another device that reads a shared target has to `wait` first.
    pub render: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        target: openwarband_target,
        frame: *const openwarband_frame,
        report: *mut openwarband_report,
    ) -> openwarband_result,
    /// Blocks until the graphics card has finished every frame.
    pub wait: unsafe extern "C" fn(renderer: *mut openwarband_renderer) -> openwarband_result,
    /// Milliseconds that the graphics card spent on each pass of the latest frame known to have
    /// finished. Writes at most `capacity` of them, and how many there are to `count`.
    pub pass_times: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        times: *mut openwarband_pass_time,
        capacity: u32,
        count: *mut u32,
    ) -> openwarband_result,
    /// Copies an image of the latest frame, top row first, without gaps. Blocks. Writes its size in
    /// bytes to `size`, also when `capacity` is too small for it.
    pub read_target: unsafe extern "C" fn(
        renderer: *mut openwarband_renderer,
        target: openwarband_target,
        layer: u32,
        data: *mut c_void,
        capacity: u64,
        size: *mut u64,
    ) -> openwarband_result,
}

/// A function that fills in a structure.
type Default<T> = unsafe extern "C" fn(*mut T) -> openwarband_result;

static API: openwarband_api =
    table(OPENWARBAND_VERSION, default_options, default_material, default_frame);
/// For programs whose structures end where those of older versions did.
static API_1_0: openwarband_api = older::<0>();
static API_1_1: openwarband_api = older::<1>();

const fn older<const MINOR: u32>() -> openwarband_api {
    let version = 1 << 16 | MINOR;
    table(version, default_in::<_, MINOR>, default_in::<_, MINOR>, default_in::<_, MINOR>)
}

const fn table(
    version: u32,
    default_options: Default<openwarband_options>,
    default_material: Default<openwarband_material_data>,
    default_frame: Default<openwarband_frame>,
) -> openwarband_api {
    openwarband_api {
        size: size_of::<openwarband_api>() as u32,
        version,
        last_error,
        adapters: list_adapters,
        default_options,
        create_renderer,
        destroy_renderer,
        adapter,
        messages,
        create_mesh,
        update_mesh,
        destroy_mesh,
        create_texture,
        destroy_texture,
        default_material,
        material_from_highlight,
        create_material,
        destroy_material,
        create_target,
        open_target,
        shared_handle,
        target_size,
        destroy_target,
        default_frame,
        render,
        wait,
        pass_times,
        read_target,
    }
}

/// The table of functions, or NULL if the library cannot serve a program built for `version`,
/// which is OPENWARBAND_VERSION of its header.
#[unsafe(no_mangle)]
pub extern "C" fn openwarband_get_api(version: u32) -> *const openwarband_api {
    match version {
        OPENWARBAND_VERSION => &raw const API,
        0x1_0000 => &raw const API_1_0,
        0x1_0001 => &raw const API_1_1,
        _ => std::ptr::null(),
    }
}

/// The version of the library and the commit that it was built from, such as `0.1.0 (1234567)`. Name it
/// when you report a problem. A program gets it also if there is no table for it. UTF-8, valid as long
/// as the library is loaded.
#[unsafe(no_mangle)]
pub extern "C" fn openwarband_build() -> *const c_char {
    static TEXT: OnceLock<CString> = OnceLock::new();
    TEXT.get_or_init(|| CString::new(openwarband_version::VERSION).unwrap_or_default()).as_ptr()
}

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::default();
}

type Outcome<T = ()> = Result<T, Failure>;

/// Runs the body of a function. Failures become a code and a text, and so do panics.
fn guard(body: impl FnOnce() -> Outcome) -> openwarband_result {
    let failure = match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(())) => return OPENWARBAND_OK,
        Ok(Err(failure)) => failure,
        Err(panic) => {
            let text = panic.downcast_ref::<String>().map(String::as_str);
            let text = text.or(panic.downcast_ref::<&str>().copied()).unwrap_or("unknown");
            Failure::new(OPENWARBAND_ERROR_INTERNAL, format!("internal error: {text}"))
        }
    };
    let text = failure.text.replace('\0', " ");
    // The text has no 0 left, and a thread that is ending has no use for it.
    let _ = LAST_ERROR.try_with(|last| *last.borrow_mut() = CString::new(text).unwrap_or_default());
    failure.code
}

/// Runs the body of a function with its renderer.
unsafe fn with(
    renderer: *mut openwarband_renderer,
    body: impl FnOnce(&mut Renderer) -> Outcome,
) -> openwarband_result {
    // SAFETY: the caller passes a renderer from `create_renderer` that it has not destroyed, and
    // the thread check keeps two calls from overlapping.
    let Some(this) = (unsafe { renderer.as_mut() }) else {
        return guard(|| Err(Failure::invalid("the renderer is NULL")));
    };
    if this.thread != thread::current().id() {
        let text = "the renderer belongs to another thread";
        return guard(|| Err(Failure::new(OPENWARBAND_ERROR_THREAD, text)));
    }
    if this.broken {
        let text = "the renderer broke in an earlier call";
        return guard(|| Err(Failure::new(OPENWARBAND_ERROR_INTERNAL, text)));
    }
    let code = guard(|| body(&mut this.renderer));
    this.broken = code == OPENWARBAND_ERROR_INTERNAL;
    code
}

/// Writes a result through a pointer from the caller.
unsafe fn put<T>(pointer: *mut T, value: T, name: &str) -> Outcome {
    if pointer.is_null() {
        return Err(Failure::invalid(format!("{name} is NULL")));
    }
    // SAFETY: the caller passes a place for the result. On 32-bit Windows it may lie at a multiple of 4
    // bytes, even for 64-bit numbers.
    unsafe { pointer.write_unaligned(value) };
    Ok(())
}

/// Writes as many items as fit, and how many there are.
unsafe fn put_list<T: Copy>(items: &[T], out: *mut T, capacity: u32, count: *mut u32) -> Outcome {
    // SAFETY: the caller passes room for `capacity` items, and a place for the count.
    unsafe {
        put(count, items.len() as u32, "count")?;
        let fitting = items.len().min(capacity as usize);
        if fitting > 0 {
            if out.is_null() {
                return Err(Failure::invalid("the list is NULL"));
            }
            std::ptr::copy_nonoverlapping(items.as_ptr(), out, fitting);
        }
    }
    Ok(())
}

extern "C" fn last_error() -> *const c_char {
    LAST_ERROR.try_with(|last| last.borrow().as_ptr()).unwrap_or(c"".as_ptr())
}

unsafe extern "C" fn list_adapters(
    api: u32,
    names: *mut openwarband_name,
    capacity: u32,
    count: *mut u32,
) -> openwarband_result {
    guard(|| {
        let found = adapters(convert::api(api)?)?;
        let found: Vec<_> =
            found.iter().map(|name| openwarband_name { text: write_text(name) }).collect();
        // SAFETY: as the header asks of the caller.
        unsafe { put_list(&found, names, capacity, count) }
    })
}

unsafe extern "C" fn default_options(options: *mut openwarband_options) -> openwarband_result {
    // SAFETY: as the header asks of the caller. The same holds for the functions below.
    guard(|| unsafe { put(options, openwarband_options::DEFAULT, "options") })
}

unsafe extern "C" fn create_renderer(
    options: *const openwarband_options,
    renderer: *mut *mut openwarband_renderer,
) -> openwarband_result {
    guard(|| unsafe {
        put(renderer, std::ptr::null_mut(), "renderer")?;
        let options = openwarband_options::read(options)?;
        let made = Renderer::new(&convert::options(&options)?)?;
        let thread = thread::current().id();
        let made = Box::new(openwarband_renderer { thread, broken: false, renderer: made });
        put(renderer, Box::into_raw(made), "renderer")
    })
}

unsafe extern "C" fn destroy_renderer(renderer: *mut openwarband_renderer) -> openwarband_result {
    guard(|| unsafe {
        let Some(this) = renderer.as_ref() else { return Ok(()) };
        if this.thread != thread::current().id() {
            let text = "the renderer belongs to another thread";
            return Err(Failure::new(OPENWARBAND_ERROR_THREAD, text));
        }
        drop(Box::from_raw(renderer));
        Ok(())
    })
}

unsafe extern "C" fn adapter(
    renderer: *mut openwarband_renderer,
    adapter: *mut openwarband_adapter,
) -> openwarband_result {
    unsafe { with(renderer, |r| put(adapter, convert::adapter(r.adapter()), "adapter")) }
}

unsafe extern "C" fn messages(
    renderer: *mut openwarband_renderer,
    text: *mut c_char,
    capacity: u32,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            if text.is_null() || capacity == 0 {
                return Err(Failure::invalid("there is no room for messages"));
            }
            let lines = r.messages().join("\n").replace('\0', " ");
            let mut length = lines.len().min(capacity as usize - 1);
            while !lines.is_char_boundary(length) {
                length -= 1;
            }
            std::ptr::copy_nonoverlapping(lines.as_ptr(), text.cast(), length);
            text.add(length).write(0);
            Ok(())
        })
    }
}

unsafe extern "C" fn create_mesh(
    renderer: *mut openwarband_renderer,
    data: *const openwarband_mesh_data,
    mesh: *mut openwarband_mesh,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            put(mesh, 0, "mesh")?;
            let data = openwarband_mesh_data::read(data)?;
            if data.vertex_size as usize != size_of::<openwarband_vertex>() {
                return Err(Failure::invalid("vertex_size is not sizeof(openwarband_vertex)"));
            }
            let indices = match data.index_size {
                2 => Indices::U16(array(data.indices.cast(), data.index_count, "indices")?),
                4 => Indices::U32(array(data.indices.cast(), data.index_count, "indices")?),
                size => return Err(Failure::invalid(format!("indices of {size} bytes"))),
            };
            let made = r.create_mesh(&MeshData {
                vertices: array(data.vertices.cast(), data.vertex_count, "vertices")?,
                indices,
                dynamic: data.dynamic != 0,
            })?;
            put(mesh, made.0, "mesh")
        })
    }
}

unsafe extern "C" fn update_mesh(
    renderer: *mut openwarband_renderer,
    mesh: openwarband_mesh,
    vertices: *const openwarband_vertex,
    vertex_count: u32,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            let vertices = array(vertices.cast(), vertex_count, "vertices")?;
            Ok(r.update_mesh(MeshId(mesh), vertices)?)
        })
    }
}

unsafe extern "C" fn destroy_mesh(
    renderer: *mut openwarband_renderer,
    mesh: openwarband_mesh,
) -> openwarband_result {
    unsafe { with(renderer, |r| Ok(r.destroy_mesh(MeshId(mesh))?)) }
}

unsafe extern "C" fn create_texture(
    renderer: *mut openwarband_renderer,
    data: *const openwarband_texture_data,
    texture: *mut openwarband_texture,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            put(texture, 0, "texture")?;
            let data = openwarband_texture_data::read(data)?;
            let usage = convert::usage(data.usage)?;
            let made = match data.source {
                OPENWARBAND_TEXTURE_FILE => {
                    let path = text(data.path, "path")?;
                    r.create_texture(openwarband_render::TextureSource::File(path.as_ref()), usage)?
                }
                OPENWARBAND_TEXTURE_DDS => {
                    let data = bytes(data.data, data.data_size, "data")?;
                    r.create_texture(openwarband_render::TextureSource::Dds(data), usage)?
                }
                OPENWARBAND_TEXTURE_PIXELS => {
                    let mut levels = vec![];
                    if data.levels.is_null() && data.level_count > 0 {
                        return Err(Failure::invalid("levels is NULL"));
                    }
                    for i in 0..data.level_count as usize {
                        // They hold 64-bit numbers, and lie as `put` says.
                        let level = data.levels.add(i).read_unaligned();
                        levels.push(bytes(level.data, level.size, "a level's data")?);
                    }
                    let source = openwarband_render::TextureSource::Pixels {
                        size: [data.width, data.height],
                        format: convert::pixels(data.format)?,
                        levels: &levels,
                    };
                    r.create_texture(source, usage)?
                }
                other => return Err(Failure::invalid(format!("texture source {other}"))),
            };
            put(texture, made.0, "texture")
        })
    }
}

unsafe extern "C" fn destroy_texture(
    renderer: *mut openwarband_renderer,
    texture: openwarband_texture,
) -> openwarband_result {
    unsafe { with(renderer, |r| Ok(r.destroy_texture(TextureId(texture))?)) }
}

unsafe extern "C" fn default_material(data: *mut openwarband_material_data) -> openwarband_result {
    guard(|| unsafe { put(data, openwarband_material_data::DEFAULT, "data") })
}

/// Fills in as much of a structure as version 1.`MINOR` had.
unsafe extern "C" fn default_in<T: Input, const MINOR: u32>(data: *mut T) -> openwarband_result {
    guard(|| unsafe {
        if data.is_null() {
            return Err(Failure::invalid(format!("{} is NULL", T::NAME)));
        }
        let (default, size) = (T::DEFAULT, T::size_in(MINOR));
        std::ptr::copy_nonoverlapping((&raw const default).cast::<u8>(), data.cast(), size);
        // Every input starts with its size.
        data.cast::<u32>().write(size as u32);
        Ok(())
    })
}

unsafe extern "C" fn material_from_highlight(
    exponent: f32,
    color: *const f32,
    reflectance: *mut f32,
    roughness: *mut f32,
) -> openwarband_result {
    guard(|| unsafe {
        let color = array(color, 3, "color")?;
        let made = from_highlight(exponent, [color[0], color[1], color[2]]);
        put(reflectance.cast::<[f32; 3]>(), made.0, "reflectance")?;
        put(roughness, made.1, "roughness")
    })
}

unsafe extern "C" fn create_material(
    renderer: *mut openwarband_renderer,
    data: *const openwarband_material_data,
    material: *mut openwarband_material,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            put(material, 0, "material")?;
            let data = openwarband_material_data::read(data)?;
            let made = r.create_material(&convert::material(&data)?)?;
            put(material, made.0, "material")
        })
    }
}

unsafe extern "C" fn destroy_material(
    renderer: *mut openwarband_renderer,
    material: openwarband_material,
) -> openwarband_result {
    unsafe { with(renderer, |r| Ok(r.destroy_material(MaterialId(material))?)) }
}

unsafe extern "C" fn create_target(
    renderer: *mut openwarband_renderer,
    data: *const openwarband_target_data,
    target: *mut openwarband_target,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            put(target, 0, "target")?;
            let data = openwarband_target_data::read(data)?;
            let made = r.create_target(&convert::target(&data)?)?;
            put(target, made.0, "target")
        })
    }
}

unsafe extern "C" fn open_target(
    renderer: *mut openwarband_renderer,
    handle: *mut c_void,
    target: *mut openwarband_target,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            put(target, 0, "target")?;
            let made = r.open_target(handle.expose_provenance() as u64)?;
            put(target, made.0, "target")
        })
    }
}

unsafe extern "C" fn shared_handle(
    renderer: *mut openwarband_renderer,
    target: openwarband_target,
    handle: *mut *mut c_void,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            let made = r.shared_handle(TargetId(target))? as usize;
            put(handle, std::ptr::with_exposed_provenance_mut(made), "handle")
        })
    }
}

unsafe extern "C" fn target_size(
    renderer: *mut openwarband_renderer,
    target: openwarband_target,
    width: *mut u32,
    height: *mut u32,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            let size = r.target_size(TargetId(target))?;
            put(width, size[0], "width")?;
            put(height, size[1], "height")
        })
    }
}

unsafe extern "C" fn destroy_target(
    renderer: *mut openwarband_renderer,
    target: openwarband_target,
) -> openwarband_result {
    unsafe { with(renderer, |r| Ok(r.destroy_target(TargetId(target))?)) }
}

unsafe extern "C" fn default_frame(frame: *mut openwarband_frame) -> openwarband_result {
    // Frames of older versions have no bloom, so what a frame leaves out has none either.
    let Bloom { strength: bloom_strength, spread: bloom_spread } = Bloom::default();
    let made = openwarband_frame { bloom_strength, bloom_spread, ..openwarband_frame::DEFAULT };
    guard(|| unsafe { put(frame, made, "frame") })
}

unsafe extern "C" fn render(
    renderer: *mut openwarband_renderer,
    target: openwarband_target,
    frame: *const openwarband_frame,
    report: *mut openwarband_report,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            let frame = openwarband_frame::read(frame)?;
            let lights = convert::lights(array(frame.lights, frame.light_count, "lights")?)?;
            let made = r.render(TargetId(target), &convert::frame(&frame, &lights)?)?;
            convert::write_report(&made, report)
        })
    }
}

unsafe extern "C" fn wait(renderer: *mut openwarband_renderer) -> openwarband_result {
    unsafe { with(renderer, |r| Ok(r.wait()?)) }
}

unsafe extern "C" fn pass_times(
    renderer: *mut openwarband_renderer,
    times: *mut openwarband_pass_time,
    capacity: u32,
    count: *mut u32,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            let time = |&(name, milliseconds): &(&str, f32)| openwarband_pass_time {
                name: write_text(name),
                milliseconds,
            };
            let made: Vec<_> = r.gpu_times().iter().map(time).collect();
            put_list(&made, times, capacity, count)
        })
    }
}

unsafe extern "C" fn read_target(
    renderer: *mut openwarband_renderer,
    target: openwarband_target,
    layer: u32,
    data: *mut c_void,
    capacity: u64,
    size: *mut u64,
) -> openwarband_result {
    unsafe {
        with(renderer, |r| {
            let pixels = r.read_layer(TargetId(target), convert::layer(layer)?)?;
            if !size.is_null() {
                size.write_unaligned(pixels.len() as u64);
            }
            if data.is_null() || capacity < pixels.len() as u64 {
                let text = format!("the image takes {} bytes, not {capacity}", pixels.len());
                return Err(Failure::invalid(text));
            }
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), data.cast(), pixels.len());
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    fn error() -> String {
        // SAFETY: the text is valid until the next call on this thread.
        unsafe { CStr::from_ptr(last_error()) }.to_str().unwrap().to_owned()
    }

    #[test]
    fn a_panic_becomes_an_error() {
        assert_eq!(guard(|| panic!("no {}", "way")), OPENWARBAND_ERROR_INTERNAL);
        assert_eq!(error(), "internal error: no way");
    }

    #[test]
    fn older_programs_of_the_same_major_version_are_served() {
        assert!(!openwarband_get_api(OPENWARBAND_VERSION).is_null());
        assert!(!openwarband_get_api(1 << 16).is_null());
        assert!(!openwarband_get_api(1 << 16 | 1).is_null());
        assert!(openwarband_get_api(OPENWARBAND_VERSION + 1).is_null());
        assert!(openwarband_get_api(OPENWARBAND_VERSION + (1 << 16)).is_null());
    }

    /// Lets a function of an older version fill in a structure, and looks at the bytes behind what
    /// that version had. Then reads the structure as such a program passes it.
    fn check_older<T: Input>(
        name: &str,
        first: usize,
        fill: unsafe extern "C" fn(*mut T) -> openwarband_result,
    ) {
        let mut room = std::mem::MaybeUninit::<T>::uninit();
        // SAFETY: there is room for the whole structure, and every byte of it is set. All that is in
        // it are numbers and pointers.
        let (result, bytes, read) = unsafe {
            let bytes = |place: *const T| {
                std::slice::from_raw_parts(place.cast::<u8>(), size_of::<T>()).to_vec()
            };
            room.as_mut_ptr().write_bytes(0xa5, 1);
            let result = fill(room.as_mut_ptr());
            let read = T::read(room.as_ptr()).map(|read| bytes(&raw const read));
            (result, bytes(room.as_ptr()), read)
        };
        assert_eq!(result, OPENWARBAND_OK, "{name}");
        assert!(
            bytes[first..].iter().all(|b| *b == 0xa5),
            "{name} is written beyond {first} bytes"
        );
        assert_eq!(bytes[..4], (first as u32).to_ne_bytes(), "{name} says another size");
        // What it does not have gets its default, and nothing of what lies behind it.
        let read = read.map(|bytes| bytes[first..].to_vec());
        let default = T::DEFAULT;
        // SAFETY: as above. The structures have no gaps.
        let default = unsafe {
            std::slice::from_raw_parts((&raw const default).cast::<u8>(), size_of::<T>())
        };
        assert_eq!(read.ok().as_deref(), Some(&default[first..]), "{name} of an older version");
    }

    #[test]
    fn nothing_is_written_beyond_the_shorter_structure_of_an_older_program() {
        // As C compilers say of the headers of those versions.
        let here = |wide, narrow| if cfg!(target_pointer_width = "64") { wide } else { narrow };
        for (version, options, material, frame) in [
            (1 << 16, here(40, 32), 76, here(280, 260)),
            (1 << 16 | 1, here(48, 40), 188, here(296, 276)),
        ] {
            // SAFETY: the table is valid for as long as the library is loaded.
            let old = unsafe { &*openwarband_get_api(version) };
            assert_eq!(old.version, version);
            check_older("openwarband_options", options, old.default_options);
            check_older("openwarband_material_data", material, old.default_material);
            check_older("openwarband_frame", frame, old.default_frame);
        }
    }

    #[test]
    fn structures_may_lie_at_any_multiple_of_four_bytes() {
        // In one of these places every number of 64 bits is off by 4.
        let mut room = [[0u32; size_of::<openwarband_options>() / 4 + 2]; 2];
        let places = [room[0].as_mut_ptr(), room[1][1..].as_mut_ptr()];
        let read = places.map(|place| {
            let options =
                openwarband_options { adapter_luid: 1 << 40, ..openwarband_options::DEFAULT };
            // SAFETY: there is room for the structure at both places.
            unsafe {
                put(place.cast(), options, "options").ok();
                openwarband_options::read(place.cast_const().cast())
                    .map(|read| read.adapter_luid)
                    .ok()
            }
        });
        assert_eq!(read, [Some(1 << 40); 2]);
    }

    #[test]
    fn missing_pointers_and_wrong_sizes_are_named() {
        // SAFETY: every pointer is NULL or valid.
        unsafe {
            assert_eq!(wait(std::ptr::null_mut()), OPENWARBAND_ERROR_INVALID);
            let mut renderer = std::ptr::null_mut();
            assert_eq!(create_renderer(std::ptr::null(), &mut renderer), OPENWARBAND_ERROR_INVALID);
            assert!(error().contains("openwarband_options"), "{}", error());
            let options = openwarband_options { struct_size: 3, ..openwarband_options::DEFAULT };
            assert_eq!(create_renderer(&options, &mut renderer), OPENWARBAND_ERROR_INVALID);
            assert!(error().contains("struct_size"), "{}", error());
        }
    }

    #[test]
    fn unknown_choices_are_errors() {
        assert!(convert::api(7).is_err());
        assert!(
            convert::material(&openwarband_material_data { alpha: 9, ..Input::DEFAULT }).is_err()
        );
    }
}
