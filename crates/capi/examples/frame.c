// Draws one frame through openwarband.h, from a program that has a Direct3D 11 device of its own.
//
//     frame <openwarband_c.dll> <vulkan|d3d11> <own|open|share> <scene> <picture>
//
// own     The renderer makes the target, and the program reads it back.
// open    The program makes a shared texture on its device, and the renderer draws into it.
// share   The renderer makes a shared target, and the program opens it on its device.
//
// <scene> holds the frame's resources and draws one after another, as read_scene() reads them.
// <picture> receives the pixels, four bytes each, top row first.

#define COBJMACROS
#define _CRT_SECURE_NO_WARNINGS
#include <d3d11.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <openwarband.h>

#define FRAMES 3

static const openwarband_api *openwarband;

static void fail(const char *what) {
    fprintf(stderr, "%s: %s\n", what, openwarband ? openwarband->last_error() : "");
    exit(1);
}

static void check(openwarband_result result, const char *what) {
    if (result != OPENWARBAND_OK) fail(what);
}

static void check_windows(HRESULT result, const char *what) {
    if (FAILED(result)) {
        fprintf(stderr, "%s: %#lx\n", what, (unsigned long)result);
        exit(1);
    }
}

static void read_bytes(FILE *file, void *to, size_t size) {
    if (fread(to, 1, size, file) != size) fail("the scene is cut off");
}

static uint32_t read_count(FILE *file) {
    uint32_t count;
    read_bytes(file, &count, sizeof count);
    return count;
}

static void *allocate(uint32_t count, size_t size) {
    void *array = calloc((size_t)count + 1, size);
    if (!array) fail("out of memory");
    return array;
}

static void *read_array(FILE *file, uint32_t count, size_t size) {
    void *array = allocate(count, size);
    read_bytes(file, array, count * size);
    return array;
}

typedef struct {
    uint32_t width, height;
    openwarband_frame frame;
} scene;

// Creates the resources in the file, and a frame that draws them. The frame's arrays stay until
// the program ends.
static scene read_scene(openwarband_renderer *renderer, const char *path) {
    FILE *file = fopen(path, "rb");
    if (!file) fail(path);
    scene out;
    out.width = read_count(file);
    out.height = read_count(file);
    check(openwarband->default_frame(&out.frame), "default_frame");
    read_bytes(file, &out.frame.camera, sizeof out.frame.camera);
    read_bytes(file, out.frame.sky, sizeof out.frame.sky);
    read_bytes(file, out.frame.ground, sizeof out.frame.ground);
    out.frame.light_count = read_count(file);
    out.frame.lights = read_array(file, out.frame.light_count, sizeof(openwarband_light));

    // Resources refer to each other by their position in the file, counted from 1.
    uint32_t count = read_count(file);
    openwarband_texture *textures = allocate(count, sizeof *textures);
    for (uint32_t i = 1; i <= count; i++) {
        openwarband_texture_data data = {sizeof data};
        data.source = OPENWARBAND_TEXTURE_DDS;
        data.usage = read_count(file);
        uint32_t size = read_count(file);
        void *bytes = read_array(file, size, 1);
        data.data = bytes;
        data.data_size = size;
        check(openwarband->create_texture(renderer, &data, &textures[i]), "create_texture");
        // Resources copy what they are given.
        free(bytes);
    }
    count = read_count(file);
    openwarband_material *materials = allocate(count, sizeof *materials);
    for (uint32_t i = 1; i <= count; i++) {
        openwarband_material_data data;
        read_bytes(file, &data, sizeof data);
        data.base_color = textures[data.base_color];
        data.normal = textures[data.normal];
        data.specular = textures[data.specular];
        check(openwarband->create_material(renderer, &data, &materials[i]), "create_material");
    }
    count = read_count(file);
    openwarband_mesh *meshes = allocate(count, sizeof *meshes);
    for (uint32_t i = 1; i <= count; i++) {
        openwarband_mesh_data data = {sizeof data, sizeof(openwarband_vertex)};
        data.vertex_count = read_count(file);
        openwarband_vertex *vertices = read_array(file, data.vertex_count, sizeof *vertices);
        data.index_count = read_count(file);
        uint32_t *indices = read_array(file, data.index_count, sizeof *indices);
        data.vertices = vertices;
        data.indices = indices;
        data.index_size = sizeof *indices;
        // Every other mesh takes the way of one whose vertices change.
        data.dynamic = i % 2;
        check(openwarband->create_mesh(renderer, &data, &meshes[i]), "create_mesh");
        if (data.dynamic) {
            check(
                openwarband->update_mesh(renderer, meshes[i], vertices, data.vertex_count), "update_mesh");
        }
        free(vertices);
        free(indices);
    }
    out.frame.joint_count = read_count(file);
    out.frame.joints = read_array(file, out.frame.joint_count, sizeof(openwarband_affine));
    out.frame.draw_count = read_count(file);
    openwarband_draw *draws = read_array(file, out.frame.draw_count, sizeof *draws);
    openwarband_affine *before = allocate(out.frame.draw_count, sizeof *before);
    for (uint32_t i = 0; i < out.frame.draw_count; i++) {
        draws[i].mesh = meshes[draws[i].mesh];
        draws[i].material = materials[draws[i].material];
        before[i] = draws[i].transform;
    }
    out.frame.draws = draws;
    // Nothing moves in this scene.
    out.frame.previous_transforms = before;
    out.frame.previous_joints = out.frame.joints;
    fclose(file);
    return out;
}

static void render(openwarband_renderer *renderer, openwarband_target target, openwarband_frame frame) {
    const openwarband_affine *before = frame.previous_transforms;
    for (uint32_t i = 0; i < FRAMES; i++) {
        frame.index = i;
        // There is no frame before the first.
        frame.previous_transforms = i == 0 ? NULL : before;
        openwarband_report report = {sizeof report};
        check(openwarband->render(renderer, target, &frame, &report), "render");
        printf("frame %u: %u calls, %.3f ms\n", i, report.calls, report.cpu);
    }
    // What another device reads has to be finished.
    check(openwarband->wait(renderer), "wait");
}

// The program's own device, on the adapter that the renderer uses. Handles only work there.
static ID3D11Device *create_device(uint64_t luid, ID3D11DeviceContext **context) {
    IDXGIFactory1 *factory;
    check_windows(CreateDXGIFactory1(&IID_IDXGIFactory1, (void **)&factory), "CreateDXGIFactory1");
    IDXGIAdapter1 *adapter;
    for (UINT i = 0; IDXGIFactory1_EnumAdapters1(factory, i, &adapter) == S_OK; i++) {
        DXGI_ADAPTER_DESC1 desc;
        IDXGIAdapter1_GetDesc1(adapter, &desc);
        if (memcmp(&desc.AdapterLuid, &luid, sizeof luid) == 0) {
            ID3D11Device *device;
            check_windows(
                D3D11CreateDevice(
                    (IDXGIAdapter *)adapter, D3D_DRIVER_TYPE_UNKNOWN, NULL, 0, NULL, 0,
                    D3D11_SDK_VERSION, &device, NULL, context),
                "D3D11CreateDevice");
            return device;
        }
        IDXGIAdapter1_Release(adapter);
    }
    fail("no adapter has the renderer's LUID");
    return NULL;
}

static void copy_out(
    ID3D11Device *device, ID3D11DeviceContext *context, ID3D11Texture2D *texture, uint8_t *pixels) {
    D3D11_TEXTURE2D_DESC desc;
    ID3D11Texture2D_GetDesc(texture, &desc);
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.MiscFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    ID3D11Texture2D *copy;
    check_windows(ID3D11Device_CreateTexture2D(device, &desc, NULL, &copy), "CreateTexture2D");
    ID3D11DeviceContext_CopyResource(context, (ID3D11Resource *)copy, (ID3D11Resource *)texture);
    D3D11_MAPPED_SUBRESOURCE mapped;
    check_windows(
        ID3D11DeviceContext_Map(context, (ID3D11Resource *)copy, 0, D3D11_MAP_READ, 0, &mapped),
        "Map");
    for (UINT y = 0; y < desc.Height; y++) {
        const uint8_t *row = (const uint8_t *)mapped.pData + (size_t)y * mapped.RowPitch;
        memcpy(pixels + (size_t)y * desc.Width * 4, row, (size_t)desc.Width * 4);
    }
    ID3D11DeviceContext_Unmap(context, (ID3D11Resource *)copy, 0);
}

int main(int count, char **arguments) {
    if (count != 6) {
        fprintf(stderr, "frame <library> <vulkan|d3d11> <own|open|share> <scene> <picture>\n");
        return 2;
    }
    const char *mode = arguments[3];
    HMODULE library = LoadLibraryA(arguments[1]);
    if (!library) fail("the library does not load");
    openwarband_get_api_function get =
        (openwarband_get_api_function)(void *)GetProcAddress(library, "openwarband_get_api");
    openwarband_build_function build = (openwarband_build_function)(void *)GetProcAddress(library, "openwarband_build");
    if (build) printf("OpenWarband %s\n", build());
    openwarband = get ? get(OPENWARBAND_VERSION) : NULL;
    if (!openwarband) fail("the library does not serve this version");

    openwarband_options options;
    check(openwarband->default_options(&options), "default_options");
    options.api = strcmp(arguments[2], "vulkan") == 0 ? OPENWARBAND_API_VULKAN : OPENWARBAND_API_D3D11;
    options.validation = 1;
    options.steady = 1;
    openwarband_renderer *renderer;
    check(openwarband->create_renderer(&options, &renderer), "create_renderer");
    openwarband_adapter adapter;
    check(openwarband->adapter(renderer, &adapter), "adapter");
    printf("%s, %s, validation %u\n", adapter.name, adapter.version, adapter.validation);
    ID3D11DeviceContext *context;
    ID3D11Device *device = create_device(adapter.luid, &context);

    scene scene = read_scene(renderer, arguments[4]);
    uint32_t size = scene.width * scene.height * 4;
    uint8_t *pixels = allocate(size, 1);

    openwarband_target target;
    if (strcmp(mode, "open") == 0) {
        D3D11_TEXTURE2D_DESC desc = {0};
        desc.Width = scene.width;
        desc.Height = scene.height;
        desc.MipLevels = 1;
        desc.ArraySize = 1;
        desc.Format = DXGI_FORMAT_B8G8R8A8_UNORM;
        desc.SampleDesc.Count = 1;
        desc.BindFlags = D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE;
        desc.MiscFlags = D3D11_RESOURCE_MISC_SHARED;
        ID3D11Texture2D *texture;
        check_windows(
            ID3D11Device_CreateTexture2D(device, &desc, NULL, &texture), "CreateTexture2D");
        IDXGIResource *resource;
        check_windows(
            ID3D11Texture2D_QueryInterface(texture, &IID_IDXGIResource, (void **)&resource),
            "IDXGIResource");
        HANDLE handle;
        check_windows(IDXGIResource_GetSharedHandle(resource, &handle), "GetSharedHandle");
        check(openwarband->open_target(renderer, handle, &target), "open_target");
        render(renderer, target, scene.frame);
        copy_out(device, context, texture, pixels);
    } else {
        int share = strcmp(mode, "share") == 0;
        openwarband_target_data data = {sizeof data, scene.width, scene.height, OPENWARBAND_TARGET_BGRA8};
        data.shared = (uint32_t)share;
        check(openwarband->create_target(renderer, &data, &target), "create_target");
        render(renderer, target, scene.frame);
        if (share) {
            void *handle;
            check(openwarband->shared_handle(renderer, target, &handle), "shared_handle");
            ID3D11Texture2D *texture;
            check_windows(
                ID3D11Device_OpenSharedResource(
                    device, handle, &IID_ID3D11Texture2D, (void **)&texture),
                "OpenSharedResource");
            copy_out(device, context, texture, pixels);
        } else {
            uint32_t layer = OPENWARBAND_LAYER_PICTURE;
            check(
                openwarband->read_target(renderer, target, layer, pixels, size, NULL), "read_target");
        }
    }

    char messages[4096];
    check(openwarband->messages(renderer, messages, sizeof messages), "messages");
    if (messages[0]) {
        fprintf(stderr, "%s\n", messages);
        return 1;
    }
    check(openwarband->destroy_renderer(renderer), "destroy_renderer");
    FILE *file = fopen(arguments[5], "wb");
    if (!file || fwrite(pixels, 1, size, file) != size || fclose(file)) fail(arguments[5]);
    return 0;
}
