//! Cross-platform OpenGL 3.3+ GPU PBR renderer powered by `glow`.
//!
//! Renders GLB scenes with:
//! - Cook-Torrance GGX microfacet PBR (metallic/roughness/normal/AO/emissive)
//! - Procedural HDR studio/sci-fi environment IBL for metallic reflections
//! - 4x MSAA HDR (`RGBA16F`) render target + `DEPTH_COMPONENT32F`
//! - Additive camera-facing GPU billboards for `particle.ring@1`
//! - Two-scale separable HDR Gaussian bloom (half + quarter resolution)
//! - Vignette + ACES Fitted / Neutral tone mapping + linear-to-sRGB output

use glow::HasContext;
use std::collections::HashMap;
use std::ffi::CString;
use viz_contract::ToneMapping;
use viz_package::{AlphaMode, DecodedScene, LightKind, TextureRgba};

use crate::{mat4_mul, mat4_transform_dir, RingEmitter3D, LUX_PER_LINEAR_UNIT};

const MAX_LIGHTS: usize = 16;

#[cfg(windows)]
mod win_wgl {
    use std::ffi::{c_char, c_void};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PixelFormatDescriptor {
        n_size: u16,
        n_version: u16,
        dw_flags: u32,
        i_pixel_type: u8,
        c_color_bits: u8,
        c_red_bits: u8,
        c_red_shift: u8,
        c_green_bits: u8,
        c_green_shift: u8,
        c_blue_bits: u8,
        c_blue_shift: u8,
        c_alpha_bits: u8,
        c_alpha_shift: u8,
        c_accum_bits: u8,
        c_accum_red_bits: u8,
        c_accum_green_bits: u8,
        c_accum_blue_bits: u8,
        c_accum_alpha_bits: u8,
        c_depth_bits: u8,
        c_stencil_bits: u8,
        c_aux_buffers: u8,
        i_layer_type: u8,
        b_reserved: u8,
        dw_layer_mask: u32,
        dw_visible_mask: u32,
        dw_damage_mask: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowExA(
            ex_style: u32,
            class_name: *const c_char,
            window_name: *const c_char,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *mut c_void,
        ) -> *mut c_void;
        fn DestroyWindow(hwnd: *mut c_void) -> i32;
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn ChoosePixelFormat(hdc: *mut c_void, pfd: *const PixelFormatDescriptor) -> i32;
        fn SetPixelFormat(hdc: *mut c_void, format: i32, pfd: *const PixelFormatDescriptor) -> i32;
    }

    #[link(name = "opengl32")]
    extern "system" {
        fn wglCreateContext(hdc: *mut c_void) -> *mut c_void;
        fn wglDeleteContext(hglrc: *mut c_void) -> i32;
        fn wglMakeCurrent(hdc: *mut c_void, hglrc: *mut c_void) -> i32;
        fn wglGetCurrentDC() -> *mut c_void;
        fn wglGetCurrentContext() -> *mut c_void;
        fn wglGetProcAddress(name: *const c_char) -> *mut c_void;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(name: *const c_char) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    pub struct OffscreenGl {
        hwnd: *mut c_void,
        hdc: *mut c_void,
        hglrc: *mut c_void,
        gl_dll: *mut c_void,
    }

    unsafe impl Send for OffscreenGl {}
    unsafe impl Sync for OffscreenGl {}

    pub struct ContextGuard {
        prev_hdc: *mut c_void,
        prev_hglrc: *mut c_void,
    }

    impl Drop for ContextGuard {
        fn drop(&mut self) {
            unsafe {
                wglMakeCurrent(self.prev_hdc, self.prev_hglrc);
            }
        }
    }

    impl OffscreenGl {
        pub fn new() -> Option<Self> {
            unsafe {
                let prev_hdc = wglGetCurrentDC();
                let prev_hglrc = wglGetCurrentContext();
                let class = b"STATIC\0".as_ptr() as *const c_char;
                let title = b"viz-gl\0".as_ptr() as *const c_char;
                const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
                const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
                const WS_POPUP: u32 = 0x8000_0000;
                const WS_DISABLED: u32 = 0x0800_0000;
                let hwnd = CreateWindowExA(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    class,
                    title,
                    WS_POPUP | WS_DISABLED,
                    -32000,
                    -32000,
                    1,
                    1,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                if hwnd.is_null() {
                    return None;
                }
                let hdc = GetDC(hwnd);
                if hdc.is_null() {
                    DestroyWindow(hwnd);
                    return None;
                }
                let pfd = PixelFormatDescriptor {
                    n_size: std::mem::size_of::<PixelFormatDescriptor>() as u16,
                    n_version: 1,
                    dw_flags: 0x0000_0004 | 0x0000_0020 | 0x0000_0001, // DRAW_TO_WINDOW | SUPPORT_OPENGL | DOUBLEBUFFER
                    i_pixel_type: 0,                                    // RGBA
                    c_color_bits: 32,
                    c_red_bits: 0,
                    c_red_shift: 0,
                    c_green_bits: 0,
                    c_green_shift: 0,
                    c_blue_bits: 0,
                    c_blue_shift: 0,
                    c_alpha_bits: 8,
                    c_alpha_shift: 0,
                    c_accum_bits: 0,
                    c_accum_red_bits: 0,
                    c_accum_green_bits: 0,
                    c_accum_blue_bits: 0,
                    c_accum_alpha_bits: 0,
                    c_depth_bits: 24,
                    c_stencil_bits: 8,
                    c_aux_buffers: 0,
                    i_layer_type: 0,
                    b_reserved: 0,
                    dw_layer_mask: 0,
                    dw_visible_mask: 0,
                    dw_damage_mask: 0,
                };
                let fmt = ChoosePixelFormat(hdc, &pfd);
                if fmt == 0 || SetPixelFormat(hdc, fmt, &pfd) == 0 {
                    ReleaseDC(hwnd, hdc);
                    DestroyWindow(hwnd);
                    return None;
                }
                let hglrc = wglCreateContext(hdc);
                if hglrc.is_null() || wglMakeCurrent(hdc, hglrc) == 0 {
                    if !hglrc.is_null() {
                        wglDeleteContext(hglrc);
                    }
                    ReleaseDC(hwnd, hdc);
                    DestroyWindow(hwnd);
                    return None;
                }
                let gl_dll = GetModuleHandleA(b"opengl32.dll\0".as_ptr() as *const c_char);
                wglMakeCurrent(prev_hdc, prev_hglrc);
                Some(Self {
                    hwnd,
                    hdc,
                    hglrc,
                    gl_dll,
                })
            }
        }

        pub fn make_current(&self) -> ContextGuard {
            unsafe {
                let prev_hdc = wglGetCurrentDC();
                let prev_hglrc = wglGetCurrentContext();
                wglMakeCurrent(self.hdc, self.hglrc);
                ContextGuard {
                    prev_hdc,
                    prev_hglrc,
                }
            }
        }

        pub fn load_proc(&self, name: &str) -> *const c_void {
            let Ok(cstr) = std::ffi::CString::new(name) else {
                return std::ptr::null();
            };
            unsafe {
                let p = wglGetProcAddress(cstr.as_ptr());
                let p_val = p as usize;
                if p_val != 0 && p_val != 1 && p_val != 2 && p_val != 3 && p_val != usize::MAX {
                    return p;
                }
                if !self.gl_dll.is_null() {
                    return GetProcAddress(self.gl_dll, cstr.as_ptr());
                }
                std::ptr::null()
            }
        }
    }

    impl Drop for OffscreenGl {
        fn drop(&mut self) {
            unsafe {
                let prev_hdc = wglGetCurrentDC();
                let prev_hglrc = wglGetCurrentContext();
                if prev_hglrc == self.hglrc {
                    wglMakeCurrent(std::ptr::null_mut(), std::ptr::null_mut());
                } else {
                    wglMakeCurrent(prev_hdc, prev_hglrc);
                }
                wglDeleteContext(self.hglrc);
                ReleaseDC(self.hwnd, self.hdc);
                DestroyWindow(self.hwnd);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_egl {
    use std::ffi::{c_char, c_int, c_uint, c_void, CString};

    type EglDisplay = *mut c_void;
    type EglConfig = *mut c_void;
    type EglContext = *mut c_void;
    type EglSurface = *mut c_void;
    type EglNativeDisplayType = *mut c_void;
    type EglBoolean = c_uint;
    type EglEnum = c_uint;

    const EGL_DEFAULT_DISPLAY: EglNativeDisplayType = std::ptr::null_mut();
    const EGL_NO_DISPLAY: EglDisplay = std::ptr::null_mut();
    const EGL_NO_CONTEXT: EglContext = std::ptr::null_mut();
    const EGL_NO_SURFACE: EglSurface = std::ptr::null_mut();
    const EGL_FALSE: EglBoolean = 0;

    const EGL_NONE: c_int = 0x3038;
    const EGL_RED_SIZE: c_int = 0x3024;
    const EGL_GREEN_SIZE: c_int = 0x3023;
    const EGL_BLUE_SIZE: c_int = 0x3022;
    const EGL_ALPHA_SIZE: c_int = 0x3021;
    const EGL_DEPTH_SIZE: c_int = 0x3025;
    const EGL_SURFACE_TYPE: c_int = 0x3033;
    const EGL_PBUFFER_BIT: c_int = 0x0001;
    const EGL_RENDERABLE_TYPE: c_int = 0x3040;
    const EGL_OPENGL_BIT: c_int = 0x0008;
    const EGL_WIDTH: c_int = 0x3057;
    const EGL_HEIGHT: c_int = 0x3056;
    const EGL_DRAW: c_int = 0x3059;
    const EGL_READ: c_int = 0x305A;
    const EGL_OPENGL_API: EglEnum = 0x30A2;
    const EGL_CONTEXT_MAJOR_VERSION: c_int = 0x3098;
    const EGL_CONTEXT_MINOR_VERSION: c_int = 0x30FB;
    const EGL_CONTEXT_OPENGL_PROFILE_MASK: c_int = 0x30FD;
    const EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT: c_int = 0x00000001;

    #[link(name = "EGL")]
    extern "C" {
        fn eglGetDisplay(display_id: EglNativeDisplayType) -> EglDisplay;
        fn eglInitialize(display: EglDisplay, major: *mut c_int, minor: *mut c_int) -> EglBoolean;
        fn eglBindAPI(api: EglEnum) -> EglBoolean;
        fn eglChooseConfig(
            display: EglDisplay,
            attrib_list: *const c_int,
            configs: *mut EglConfig,
            config_size: c_int,
            num_config: *mut c_int,
        ) -> EglBoolean;
        fn eglCreatePbufferSurface(
            display: EglDisplay,
            config: EglConfig,
            attrib_list: *const c_int,
        ) -> EglSurface;
        fn eglCreateContext(
            display: EglDisplay,
            config: EglConfig,
            share_context: EglContext,
            attrib_list: *const c_int,
        ) -> EglContext;
        fn eglMakeCurrent(
            display: EglDisplay,
            draw: EglSurface,
            read: EglSurface,
            ctx: EglContext,
        ) -> EglBoolean;
        fn eglDestroyContext(display: EglDisplay, ctx: EglContext) -> EglBoolean;
        fn eglDestroySurface(display: EglDisplay, surface: EglSurface) -> EglBoolean;
        fn eglGetCurrentDisplay() -> EglDisplay;
        fn eglGetCurrentSurface(readdraw: c_int) -> EglSurface;
        fn eglGetCurrentContext() -> EglContext;
        fn eglGetProcAddress(procname: *const c_char) -> *const c_void;
    }

    pub struct ContextGuard {
        display: EglDisplay,
        prev_display: EglDisplay,
        prev_draw: EglSurface,
        prev_read: EglSurface,
        prev_ctx: EglContext,
    }

    impl Drop for ContextGuard {
        fn drop(&mut self) {
            unsafe {
                if self.prev_display != EGL_NO_DISPLAY {
                    eglMakeCurrent(
                        self.prev_display,
                        self.prev_draw,
                        self.prev_read,
                        self.prev_ctx,
                    );
                } else {
                    eglMakeCurrent(self.display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
                }
            }
        }
    }

    pub struct OffscreenGl {
        display: EglDisplay,
        surface: EglSurface,
        context: EglContext,
    }

    unsafe impl Send for OffscreenGl {}
    unsafe impl Sync for OffscreenGl {}

    impl OffscreenGl {
        pub fn new() -> Option<Self> {
            unsafe {
                let prev_display = eglGetCurrentDisplay();
                let prev_draw = eglGetCurrentSurface(EGL_DRAW);
                let prev_read = eglGetCurrentSurface(EGL_READ);
                let prev_ctx = eglGetCurrentContext();

                let display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
                if display == EGL_NO_DISPLAY {
                    eprintln!("EGL: eglGetDisplay returned EGL_NO_DISPLAY");
                    return None;
                }
                let (mut major, mut minor) = (0, 0);
                if eglInitialize(display, &mut major, &mut minor) == EGL_FALSE {
                    eprintln!("EGL: eglInitialize failed");
                    return None;
                }
                if eglBindAPI(EGL_OPENGL_API) == EGL_FALSE {
                    eprintln!("EGL: eglBindAPI(EGL_OPENGL_API) failed");
                    return None;
                }

                let config_attribs = [
                    EGL_SURFACE_TYPE,
                    EGL_PBUFFER_BIT,
                    EGL_RENDERABLE_TYPE,
                    EGL_OPENGL_BIT,
                    EGL_RED_SIZE,
                    8,
                    EGL_GREEN_SIZE,
                    8,
                    EGL_BLUE_SIZE,
                    8,
                    EGL_ALPHA_SIZE,
                    8,
                    EGL_DEPTH_SIZE,
                    24,
                    EGL_NONE,
                ];
                let mut config: EglConfig = std::ptr::null_mut();
                let mut num_config: c_int = 0;
                if eglChooseConfig(
                    display,
                    config_attribs.as_ptr(),
                    &mut config,
                    1,
                    &mut num_config,
                ) == EGL_FALSE
                    || num_config < 1
                    || config.is_null()
                {
                    eprintln!("EGL: eglChooseConfig failed (num_config={num_config})");
                    return None;
                }

                let pbuffer_attribs = [EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE];
                let surface = eglCreatePbufferSurface(display, config, pbuffer_attribs.as_ptr());
                if surface == EGL_NO_SURFACE {
                    eprintln!("EGL: eglCreatePbufferSurface failed");
                    return None;
                }

                let ctx_attribs_33 = [
                    EGL_CONTEXT_MAJOR_VERSION,
                    3,
                    EGL_CONTEXT_MINOR_VERSION,
                    3,
                    EGL_CONTEXT_OPENGL_PROFILE_MASK,
                    EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT,
                    EGL_NONE,
                ];
                let mut context =
                    eglCreateContext(display, config, EGL_NO_CONTEXT, ctx_attribs_33.as_ptr());
                if context == EGL_NO_CONTEXT {
                    let fallback_attribs = [EGL_NONE];
                    context =
                        eglCreateContext(display, config, EGL_NO_CONTEXT, fallback_attribs.as_ptr());
                }
                if context == EGL_NO_CONTEXT {
                    eglDestroySurface(display, surface);
                    return None;
                }

                if eglMakeCurrent(display, surface, surface, context) == EGL_FALSE {
                    eglDestroyContext(display, context);
                    eglDestroySurface(display, surface);
                    return None;
                }

                if prev_display != EGL_NO_DISPLAY {
                    eglMakeCurrent(prev_display, prev_draw, prev_read, prev_ctx);
                } else {
                    eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
                }

                Some(Self {
                    display,
                    surface,
                    context,
                })
            }
        }

        pub fn make_current(&self) -> ContextGuard {
            unsafe {
                let prev_display = eglGetCurrentDisplay();
                let prev_draw = eglGetCurrentSurface(EGL_DRAW);
                let prev_read = eglGetCurrentSurface(EGL_READ);
                let prev_ctx = eglGetCurrentContext();
                eglMakeCurrent(self.display, self.surface, self.surface, self.context);
                ContextGuard {
                    display: self.display,
                    prev_display,
                    prev_draw,
                    prev_read,
                    prev_ctx,
                }
            }
        }

        pub fn load_proc(&self, name: &str) -> *const c_void {
            let Ok(cstr) = CString::new(name) else {
                return std::ptr::null();
            };
            unsafe { eglGetProcAddress(cstr.as_ptr()) }
        }
    }

    impl Drop for OffscreenGl {
        fn drop(&mut self) {
            unsafe {
                if eglGetCurrentContext() == self.context {
                    eglMakeCurrent(self.display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
                }
                eglDestroyContext(self.display, self.context);
                eglDestroySurface(self.display, self.surface);
            }
        }
    }
}

#[cfg(windows)]
use win_wgl::OffscreenGl;
#[cfg(target_os = "linux")]
use linux_egl::OffscreenGl;

const PBR_VS: &str = r#"#version 330 core
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNormal;
layout(location = 2) in vec2 aUv;

uniform mat4 uViewProj;
uniform mat4 uModel;

out vec3 vWorldPos;
out vec3 vWorldNormal;
out vec2 vUv;

void main() {
    vec4 wp = uModel * vec4(aPos, 1.0);
    vWorldPos = wp.xyz;
    mat3 m3 = mat3(uModel[0].xyz, uModel[1].xyz, uModel[2].xyz);
    vec3 nRaw = m3 * aNormal;
    float nLen = length(nRaw);
    vWorldNormal = (nLen > 1e-6) ? (nRaw / nLen) : vec3(0.0, 1.0, 0.0);
    vUv = aUv;
    gl_Position = uViewProj * wp;
}
"#;

const PBR_FS: &str = r#"#version 330 core
in vec3 vWorldPos;
in vec3 vWorldNormal;
in vec2 vUv;

uniform vec3 uCamPos;
uniform int uLightCount;
uniform vec4 uLightPosDirKind[16];
uniform vec4 uLightColorIntensity[16];

uniform vec4 uBaseColor;
uniform vec3 uEmissive;
uniform float uMetallic;
uniform float uRoughness;
uniform float uOcclusionStrength;
uniform float uNormalScale;
uniform int uFlags; // 1=base, 2=em, 4=mr, 8=ao, 16=normal
uniform float uTime;
uniform vec4 uFlipbook; // x=cols, y=rows, z=fps, w=enabled (>0.5)
uniform int uUnlit;
uniform int uAlphaMode; // 0=opaque, 1=mask, 2=blend
uniform float uAlphaCutoff;

uniform sampler2D uBaseTex;
uniform sampler2D uEmTex;
uniform sampler2D uMrTex;
uniform sampler2D uAoTex;
uniform sampler2D uNormTex;

out vec4 FragColor;

const float PI = 3.14159265359;

float distributionGGX(float nDotH, float roughness) {
    float a = roughness * roughness;
    float a2 = a * a;
    float denom = nDotH * nDotH * (a2 - 1.0) + 1.0;
    return a2 / max(PI * denom * denom, 1e-6);
}

float geometrySchlickGGX(float nDotV, float roughness) {
    float r = roughness + 1.0;
    float k = (r * r) * 0.125;
    return nDotV / max(nDotV * (1.0 - k) + k, 1e-6);
}

float geometrySmith(float nDotV, float nDotL, float roughness) {
    return geometrySchlickGGX(nDotV, roughness) * geometrySchlickGGX(nDotL, roughness);
}

vec3 safePow(vec3 base, float exp) {
    return pow(max(base, vec3(1e-5)), vec3(exp));
}

float safePowF(float base, float exp) {
    return pow(max(base, 1e-5), exp);
}

vec3 safeColor(vec3 c) {
    if (any(isnan(c)) || any(isinf(c))) {
        return vec3(0.0);
    }
    return clamp(c, vec3(0.0), vec3(64.0));
}

vec3 fresnelSchlick(float cosTheta, vec3 F0) {
    return F0 + (vec3(1.0) - F0) * safePowF(clamp(1.0 - cosTheta, 0.0, 1.0), 5.0);
}

vec3 fresnelSchlickRoughness(float cosTheta, vec3 F0, float roughness) {
    return F0 + (max(vec3(1.0 - roughness), F0) - F0) * safePowF(clamp(1.0 - cosTheta, 0.0, 1.0), 5.0);
}

// Procedural HDR studio / sci-fi environment for crisp metallic reflections
vec3 sampleEnv(vec3 dir, float roughness) {
    float dl = length(dir);
    vec3 d = (dl > 1e-6) ? (dir / dl) : vec3(0.0, 1.0, 0.0);
    float sharp = safePowF(1.0 - clamp(roughness, 0.0, 0.999), 2.5);
    float up = clamp(d.y * 0.5 + 0.5, 0.0, 1.0);

    vec3 col = mix(vec3(0.016, 0.028, 0.052), vec3(0.09, 0.16, 0.28), up);

    // Overhead studio softbox
    float topLobe = smoothstep(0.50 - roughness * 0.45, 0.98, dot(d, normalize(vec3(0.2, 0.95, 0.25))));
    col += vec3(1.6, 1.8, 2.2) * topLobe * mix(0.35, 1.45, sharp);

    // Left cyan rim strip
    float leftLobe = smoothstep(0.55 - roughness * 0.45, 0.97, dot(d, normalize(vec3(-0.9, 0.2, 0.35))));
    col += vec3(0.20, 1.05, 1.85) * leftLobe * mix(0.25, 1.25, sharp);

    // Right cool-white accent strip
    float rightLobe = smoothstep(0.58 - roughness * 0.45, 0.97, dot(d, normalize(vec3(0.88, 0.32, -0.32))));
    col += vec3(0.65, 0.95, 1.6) * rightLobe * mix(0.2, 1.05, sharp);

    // Horizon specular band
    float horizon = exp(-abs(d.y) * mix(2.4, 13.0, sharp));
    col += vec3(0.14, 0.30, 0.48) * horizon * mix(0.22, 0.95, sharp);

    return col;
}

vec3 perturbNormal(vec3 n, vec3 wp, vec2 uv, vec3 mapN, float scale) {
    vec3 q0 = dFdx(wp);
    vec3 q1 = dFdy(wp);
    vec2 st0 = dFdx(uv);
    vec2 st1 = dFdy(uv);
    vec3 q1p = cross(q1, n);
    vec3 q0p = cross(n, q0);
    vec3 tRaw = q1p * st0.x + q0p * st1.x;
    vec3 bRaw = q1p * st0.y + q0p * st1.y;
    float invMax = inversesqrt(max(max(dot(tRaw, tRaw), dot(bRaw, bRaw)), 1e-10));
    vec3 tangent = tRaw * invMax;
    vec3 bitangent = bRaw * invMax;
    vec3 mn = vec3(mapN.x * scale, mapN.y * scale, mapN.z);
    return normalize(tangent * mn.x + bitangent * mn.y + n * mn.z);
}

vec4 sampleFlipbook(sampler2D tex, vec2 uv) {
    if (uFlipbook.w < 0.5) {
        return texture(tex, uv);
    }
    float cols = max(uFlipbook.x, 1.0);
    float rows = max(uFlipbook.y, 1.0);
    float total = cols * rows;
    float f = mod(max(uTime, 0.0) * uFlipbook.z, total);
    float i0 = floor(f);
    float i1 = mod(i0 + 1.0, total);
    float blend = fract(f);
    vec2 cell = clamp(uv, vec2(0.003), vec2(0.997));
    vec2 tile = vec2(1.0 / cols, 1.0 / rows);
    vec2 uv0 = (vec2(mod(i0, cols), floor(i0 / cols)) + cell) * tile;
    vec2 uv1 = (vec2(mod(i1, cols), floor(i1 / cols)) + cell) * tile;
    return mix(texture(tex, uv0), texture(tex, uv1), blend);
}

void main() {
    vec3 n = vec3(0.0, 1.0, 0.0);
    float nLen = length(vWorldNormal);
    if (nLen > 1e-6) {
        n = vWorldNormal / nLen;
    }
    if (!gl_FrontFacing) {
        n = -n;
    }
    if ((uFlags & 16) != 0) {
        vec3 mn = texture(uNormTex, vUv).xyz * 2.0 - vec3(1.0);
        n = perturbNormal(n, vWorldPos, vUv, mn, uNormalScale);
    }

    vec4 baseSample = vec4(1.0);
    if ((uFlags & 1) != 0) {
        baseSample = sampleFlipbook(uBaseTex, vUv);
    }
    vec3 albedo = uBaseColor.rgb * baseSample.rgb;
    float alpha = clamp(uBaseColor.a * baseSample.a, 0.0, 1.0);
    if (uAlphaMode == 1 && alpha < uAlphaCutoff) {
        discard;
    }

    vec3 em = uEmissive;
    if ((uFlags & 2) != 0) {
        vec4 emSample = sampleFlipbook(uEmTex, vUv);
        em *= emSample.rgb;
        if ((uFlags & 1) == 0) {
            alpha *= emSample.a;
        }
    }

    if (uUnlit != 0) {
        vec3 col = safeColor(albedo + em);
        if (uAlphaMode == 2 && alpha <= 0.002 && max(col.r, max(col.g, col.b)) <= 0.002) {
            discard;
        }
        FragColor = vec4(col, alpha);
        return;
    }

    float metallic = clamp(uMetallic, 0.0, 1.0);
    float roughness = clamp(uRoughness, 0.04, 1.0);
    if ((uFlags & 4) != 0) {
        vec4 mr = texture(uMrTex, vUv);
        roughness = clamp(roughness * mr.g, 0.04, 1.0);
        metallic = clamp(metallic * mr.b, 0.0, 1.0);
    }

    float ao = 1.0;
    if ((uFlags & 8) != 0) {
        float aoS = texture(uAoTex, vUv).r;
        ao = 1.0 + uOcclusionStrength * (aoS - 1.0);
    }

    vec3 v = normalize(uCamPos - vWorldPos);
    float nDotV = max(dot(n, v), 0.001);
    vec3 F0 = mix(vec3(0.04), albedo, metallic);

    vec3 lo = vec3(0.0);
    for (int i = 0; i < uLightCount; ++i) {
        vec4 pdk = uLightPosDirKind[i];
        vec4 ci = uLightColorIntensity[i];
        vec3 l;
        float att = ci.w;
        if (pdk.w < 0.5) {
            l = normalize(-pdk.xyz);
        } else {
            vec3 toL = pdk.xyz - vWorldPos;
            float d2 = max(dot(toL, toL), 0.25);
            l = toL * inversesqrt(d2);
            att /= d2;
        }
        float nDotL = max(dot(n, l), 0.0);
        if (nDotL <= 0.0) continue;

        vec3 h = normalize(v + l);
        float nDotH = max(dot(n, h), 0.0);
        float hDotV = max(dot(h, v), 0.0);

        float d = distributionGGX(nDotH, roughness);
        float g = geometrySmith(nDotV, nDotL, roughness);
        vec3 f = fresnelSchlick(hDotV, F0);
        vec3 spec = (d * g * f) / max(4.0 * nDotV * nDotL, 0.001);
        vec3 kd = (vec3(1.0) - f) * (1.0 - metallic);
        lo += (kd * albedo / PI + spec) * (ci.rgb * att) * nDotL;
    }

    vec3 r = reflect(-v, n);
    vec3 fIbl = fresnelSchlickRoughness(nDotV, F0, roughness);
    vec3 kdIbl = (vec3(1.0) - fIbl) * (1.0 - metallic);
    vec3 ambient = (kdIbl * albedo * sampleEnv(n, 0.92) + fIbl * sampleEnv(r, roughness) * clamp(1.0 - roughness * 0.45, 0.25, 1.0)) * ao;

    float rim = safePowF(clamp(1.0 - nDotV, 0.0, 1.0), 4.0) * 0.09 * (1.0 - roughness * 0.5);
    vec3 color = lo + ambient + vec3(0.25, 0.58, 0.95) * rim + em;
    FragColor = vec4(safeColor(color), alpha);
}
"#;

const PARTICLE_VS: &str = r#"#version 330 core
layout(location = 0) in vec4 aPosSize;
layout(location = 1) in vec4 aColorLife;

uniform mat4 uViewProj;
uniform vec3 uCamRight;
uniform vec3 uCamUp;

out vec2 vLocalUv;
out vec4 vColorLife;

void main() {
    vec2 corners[6] = vec2[6](
        vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0),
        vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0)
    );
    vec2 c = corners[gl_VertexID];
    vec3 wp = aPosSize.xyz + (uCamRight * c.x + uCamUp * c.y) * aPosSize.w;
    vLocalUv = c;
    vColorLife = aColorLife;
    gl_Position = uViewProj * vec4(wp, 1.0);
}
"#;

const PARTICLE_FS: &str = r#"#version 330 core
in vec2 vLocalUv;
in vec4 vColorLife;
out vec4 FragColor;

void main() {
    float d2 = dot(vLocalUv, vLocalUv);
    if (d2 > 1.0) discard;
    float falloff = pow(max(1.0 - d2, 1e-5), 1.8) * vColorLife.w;
    FragColor = vec4(vColorLife.rgb * falloff, 1.0);
}
"#;

const FS_VS: &str = r#"#version 330 core
out vec2 vUv;
void main() {
    vec2 pos[3] = vec2[3](vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    vec2 p = pos[gl_VertexID];
    vUv = p * 0.5 + 0.5;
    gl_Position = vec4(p, 0.0, 1.0);
}
"#;

const BRIGHT_FS: &str = r#"#version 330 core
in vec2 vUv;
uniform sampler2D uSrc;
uniform float uThreshold;
out vec4 FragColor;

void main() {
    vec3 c = texture(uSrc, vUv).rgb;
    if (any(isnan(c)) || any(isinf(c))) c = vec3(0.0);
    c = clamp(c, vec3(0.0), vec3(64.0));
    float luma = max(c.r, max(c.g, c.b));
    float knee = 0.5;
    float soft = clamp(luma - uThreshold + knee, 0.0, 2.0 * knee);
    float contrib = max(luma - uThreshold, soft * soft / max(4.0 * knee, 1e-4)) / max(luma, 1e-4);
    FragColor = vec4(c * clamp(contrib, 0.0, 4.0), 1.0);
}
"#;

const BLUR_FS: &str = r#"#version 330 core
in vec2 vUv;
uniform sampler2D uSrc;
uniform vec2 uStep;
out vec4 FragColor;

void main() {
    vec3 acc = texture(uSrc, vUv).rgb * 0.227027;
    acc += texture(uSrc, vUv + uStep * 1.0).rgb * 0.1945946;
    acc += texture(uSrc, vUv - uStep * 1.0).rgb * 0.1945946;
    acc += texture(uSrc, vUv + uStep * 2.0).rgb * 0.1216216;
    acc += texture(uSrc, vUv - uStep * 2.0).rgb * 0.1216216;
    acc += texture(uSrc, vUv + uStep * 3.0).rgb * 0.054054;
    acc += texture(uSrc, vUv - uStep * 3.0).rgb * 0.054054;
    acc += texture(uSrc, vUv + uStep * 4.0).rgb * 0.016216;
    acc += texture(uSrc, vUv - uStep * 4.0).rgb * 0.016216;
    if (any(isnan(acc)) || any(isinf(acc))) acc = vec3(0.0);
    FragColor = vec4(clamp(acc, vec3(0.0), vec3(64.0)), 1.0);
}
"#;

const COMPOSITE_FS: &str = r#"#version 330 core
in vec2 vUv;
uniform sampler2D uScene;
uniform sampler2D uBloomTight;
uniform sampler2D uBloomWide;
uniform float uExposure;
uniform float uBloomIntensity;
uniform int uBloomEnabled;
uniform int uToneMapping; // 0=ACES, 1=Neutral
out vec4 FragColor;

vec3 acesFitted(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3(0.0), vec3(1.0));
}

vec3 linearToSrgb(vec3 v) {
    vec3 c = clamp(v, vec3(0.0), vec3(1.0));
    vec3 low = c * 12.92;
    vec3 high = 1.055 * pow(max(c, vec3(1e-5)), vec3(1.0 / 2.4)) - 0.055;
    return mix(high, low, step(c, vec3(0.0031308)));
}

void main() {
    vec3 col = texture(uScene, vUv).rgb;
    if (any(isnan(col)) || any(isinf(col))) col = vec3(0.0);
    if (uBloomEnabled != 0) {
        vec3 bt = texture(uBloomTight, vUv).rgb;
        vec3 bw = texture(uBloomWide, vUv).rgb;
        if (any(isnan(bt)) || any(isinf(bt))) bt = vec3(0.0);
        if (any(isnan(bw)) || any(isinf(bw))) bw = vec3(0.0);
        col += (bt * 0.45 + bw * 0.55) * uBloomIntensity;
    }
    col *= uExposure;
    vec2 centered = vUv * 2.0 - vec2(1.0);
    float vig = clamp(1.0 - dot(centered, centered) * 0.07, 0.78, 1.0);
    col *= vig;
    vec3 mapped = (uToneMapping == 0) ? acesFitted(col) : clamp(col / (vec3(1.0) + col), vec3(0.0), vec3(1.0));
    FragColor = vec4(linearToSrgb(mapped), 1.0);
}
"#;

unsafe fn compile_program(gl: &glow::Context, vs_src: &str, fs_src: &str) -> Result<glow::Program, String> {
    let vs = gl.create_shader(glow::VERTEX_SHADER)?;
    gl.shader_source(vs, vs_src);
    gl.compile_shader(vs);
    if !gl.get_shader_compile_status(vs) {
        let log = gl.get_shader_info_log(vs);
        gl.delete_shader(vs);
        return Err(format!("VS compile error: {log}"));
    }
    let fs = gl.create_shader(glow::FRAGMENT_SHADER)?;
    gl.shader_source(fs, fs_src);
    gl.compile_shader(fs);
    if !gl.get_shader_compile_status(fs) {
        let log = gl.get_shader_info_log(fs);
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        return Err(format!("FS compile error: {log}"));
    }
    let prog = gl.create_program()?;
    gl.attach_shader(prog, vs);
    gl.attach_shader(prog, fs);
    gl.link_program(prog);
    gl.delete_shader(vs);
    gl.delete_shader(fs);
    if !gl.get_program_link_status(prog) {
        let log = gl.get_program_info_log(prog);
        gl.delete_program(prog);
        return Err(format!("Program link error: {log}"));
    }
    Ok(prog)
}

unsafe fn make_fbo_tex(
    gl: &glow::Context,
    w: i32,
    h: i32,
    internal: i32,
    fmt: u32,
    ty: u32,
) -> (glow::Framebuffer, glow::Texture) {
    let fbo = gl.create_framebuffer().unwrap();
    let tex = gl.create_texture().unwrap();
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.tex_image_2d(glow::TEXTURE_2D, 0, internal, w.max(1), h.max(1), 0, fmt, ty, glow::PixelUnpackData::Slice(None));
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    (fbo, tex)
}

unsafe fn upload_gl_tex(gl: &glow::Context, src: &TextureRgba, srgb: bool) -> Option<glow::Texture> {
    if src.width == 0 || src.height == 0 || src.pixels.is_empty() {
        return None;
    }
    let tex = gl.create_texture().ok()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    let internal = if srgb { glow::SRGB8_ALPHA8 as i32 } else { glow::RGBA8 as i32 };
    gl.tex_image_2d(
        glow::TEXTURE_2D,
        0,
        internal,
        src.width as i32,
        src.height as i32,
        0,
        glow::RGBA,
        glow::UNSIGNED_BYTE,
        glow::PixelUnpackData::Slice(Some(&src.pixels)),
    );
    gl.generate_mipmap(glow::TEXTURE_2D);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
    Some(tex)
}

fn mat4_perspective(yfov: f32, aspect: f32, znear: f32, zfar: f32) -> [[f32; 4]; 4] {
    let f = 1.0 / (yfov * 0.5).tan().max(1e-4);
    let nf = 1.0 / (znear - zfar).min(-1e-4);
    [
        [f / aspect.max(1e-4), 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, (zfar + znear) * nf, -1.0],
        [0.0, 0.0, (2.0 * zfar * znear) * nf, 0.0],
    ]
}

fn flatten_m4(m: [[f32; 4]; 4]) -> [f32; 16] {
    [
        m[0][0], m[0][1], m[0][2], m[0][3],
        m[1][0], m[1][1], m[1][2], m[1][3],
        m[2][0], m[2][1], m[2][2], m[2][3],
        m[3][0], m[3][1], m[3][2], m[3][3],
    ]
}

struct GlMeshDraw {
    node_idx: usize,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    index_count: i32,
    material_index: Option<usize>,
}

struct GlTargets {
    width: i32,
    height: i32,
    half_w: i32,
    half_h: i32,
    quarter_w: i32,
    quarter_h: i32,
    msaa_fbo: glow::Framebuffer,
    msaa_color: glow::Renderbuffer,
    msaa_depth: glow::Renderbuffer,
    hdr_fbo: glow::Framebuffer,
    hdr_tex: glow::Texture,
    bh_a_fbo: glow::Framebuffer,
    bh_a_tex: glow::Texture,
    bh_b_fbo: glow::Framebuffer,
    bh_b_tex: glow::Texture,
    bq_a_fbo: glow::Framebuffer,
    bq_a_tex: glow::Texture,
    bq_b_fbo: glow::Framebuffer,
    bq_b_tex: glow::Texture,
    out_fbo: glow::Framebuffer,
    out_tex: glow::Texture,
    flip_buf: Vec<u8>,
}

pub struct GlRenderer {
    #[cfg(any(windows, target_os = "linux"))]
    _ctx: OffscreenGl,
    gl: glow::Context,
    pbr_prog: glow::Program,
    particle_prog: glow::Program,
    bright_prog: glow::Program,
    blur_prog: glow::Program,
    composite_prog: glow::Program,
    fs_vao: glow::VertexArray,
    particle_vao: glow::VertexArray,
    particle_vbo: glow::Buffer,
    white_tex: glow::Texture,
    normal_tex: glow::Texture,
    scene_draws: Vec<GlMeshDraw>,
    srgb_textures: HashMap<usize, glow::Texture>,
    lin_textures: HashMap<usize, glow::Texture>,
    targets: Option<GlTargets>,
}

impl std::fmt::Debug for GlRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlRenderer")
            .field("draw_count", &self.scene_draws.len())
            .finish()
    }
}

impl GlRenderer {
    #[cfg(any(windows, target_os = "linux"))]
    pub fn try_new() -> Option<Self> {
        let offscreen = OffscreenGl::new()?;
        let _guard = offscreen.make_current();
        let gl = unsafe { glow::Context::from_loader_function(|name| offscreen.load_proc(name)) };
        drop(_guard);
        match Self::init(offscreen, gl) {
            Ok(r) => Some(r),
            Err(e) => {
                eprintln!("GlRenderer::init failed: {e}");
                None
            }
        }
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    pub fn try_new() -> Option<Self> {
        None
    }

    #[cfg(any(windows, target_os = "linux"))]
    fn init(ctx: OffscreenGl, gl: glow::Context) -> Result<Self, String> {
        let _guard = ctx.make_current();
        unsafe {
            let pbr_prog = compile_program(&gl, PBR_VS, PBR_FS)?;
            let particle_prog = compile_program(&gl, PARTICLE_VS, PARTICLE_FS)?;
            let bright_prog = compile_program(&gl, FS_VS, BRIGHT_FS)?;
            let blur_prog = compile_program(&gl, FS_VS, BLUR_FS)?;
            let composite_prog = compile_program(&gl, FS_VS, COMPOSITE_FS)?;

            // Bind constant sampler slots on PBR shader
            gl.use_program(Some(pbr_prog));
            for (slot, name) in [
                (0, "uBaseTex"),
                (1, "uEmTex"),
                (2, "uMrTex"),
                (3, "uAoTex"),
                (4, "uNormTex"),
            ] {
                if let Some(loc) = gl.get_uniform_location(pbr_prog, name) {
                    gl.uniform_1_i32(Some(&loc), slot);
                }
            }
            gl.use_program(Some(composite_prog));
            for (slot, name) in [(0, "uScene"), (1, "uBloomTight"), (2, "uBloomWide")] {
                if let Some(loc) = gl.get_uniform_location(composite_prog, name) {
                    gl.uniform_1_i32(Some(&loc), slot);
                }
            }

            let fs_vao = gl.create_vertex_array()?;
            let particle_vao = gl.create_vertex_array()?;
            let particle_vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(particle_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(particle_vbo));
            let stride = 8 * std::mem::size_of::<f32>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 4, glow::FLOAT, false, stride, 0);
            gl.vertex_attrib_divisor(0, 1);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 4, glow::FLOAT, false, stride, 16);
            gl.vertex_attrib_divisor(1, 1);
            gl.bind_vertex_array(None);

            let make_1x1 = |rgba: [u8; 4], srgb: bool| {
                let t = gl.create_texture().unwrap();
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                let internal = if srgb { glow::SRGB8_ALPHA8 as i32 } else { glow::RGBA8 as i32 };
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    internal,
                    1,
                    1,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(&rgba)),
                );
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
                t
            };
            let white_tex = make_1x1([255, 255, 255, 255], true);
            let normal_tex = make_1x1([128, 128, 255, 255], false);

            let _ = CString::new("");
            Ok(Self {
                _ctx: ctx,
                gl,
                pbr_prog,
                particle_prog,
                bright_prog,
                blur_prog,
                composite_prog,
                fs_vao,
                particle_vao,
                particle_vbo,
                white_tex,
                normal_tex,
                scene_draws: Vec::new(),
                srgb_textures: HashMap::new(),
                lin_textures: HashMap::new(),
                targets: None,
            })
        }
    }

    pub fn unload_scene(&mut self) {
        #[cfg(any(windows, target_os = "linux"))]
        let _guard = self._ctx.make_current();
        unsafe {
            for d in self.scene_draws.drain(..) {
                self.gl.delete_vertex_array(d.vao);
                self.gl.delete_buffer(d.vbo);
                self.gl.delete_buffer(d.ebo);
            }
            for (_, t) in self.srgb_textures.drain() {
                self.gl.delete_texture(t);
            }
            for (_, t) in self.lin_textures.drain() {
                self.gl.delete_texture(t);
            }
        }
    }

    pub fn upload_scene(&mut self, scene: &DecodedScene) {
        self.unload_scene();
        #[cfg(any(windows, target_os = "linux"))]
        let _guard = self._ctx.make_current();
        unsafe {
            for mat in &scene.materials {
                for idx in [mat.base_color_texture, mat.emissive_texture].into_iter().flatten() {
                    if !self.srgb_textures.contains_key(&idx) {
                        if let Some(tex) = scene.textures.get(idx) {
                            if let Some(id) = upload_gl_tex(&self.gl, tex, true) {
                                self.srgb_textures.insert(idx, id);
                            }
                        }
                    }
                }
                for idx in [
                    mat.metallic_roughness_texture,
                    mat.occlusion_texture,
                    mat.normal_texture,
                ]
                .into_iter()
                .flatten()
                {
                    if !self.lin_textures.contains_key(&idx) {
                        if let Some(tex) = scene.textures.get(idx) {
                            if let Some(id) = upload_gl_tex(&self.gl, tex, false) {
                                self.lin_textures.insert(idx, id);
                            }
                        }
                    }
                }
            }

            for (node_idx, node) in scene.nodes.iter().enumerate() {
                let Some(mesh_idx) = node.mesh_index else { continue };
                let Some(prims) = scene.meshes.get(mesh_idx) else { continue };
                for prim in prims {
                    if prim.positions.is_empty() || prim.indices.len() < 3 {
                        continue;
                    }
                    let mut verts = Vec::with_capacity(prim.positions.len() * 8);
                    for i in 0..prim.positions.len() {
                        let p = prim.positions[i];
                        let n = prim.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
                        let uv = prim.uvs.get(i).copied().unwrap_or([0.0, 0.0]);
                        verts.extend_from_slice(&[p[0], p[1], p[2], n[0], n[1], n[2], uv[0], uv[1]]);
                    }
                    let vao = self.gl.create_vertex_array().unwrap();
                    let vbo = self.gl.create_buffer().unwrap();
                    let ebo = self.gl.create_buffer().unwrap();
                    self.gl.bind_vertex_array(Some(vao));
                    self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
                    let vbytes = std::slice::from_raw_parts(
                        verts.as_ptr() as *const u8,
                        verts.len() * std::mem::size_of::<f32>(),
                    );
                    self.gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, vbytes, glow::STATIC_DRAW);
                    self.gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
                    let ibytes = std::slice::from_raw_parts(
                        prim.indices.as_ptr() as *const u8,
                        prim.indices.len() * std::mem::size_of::<u32>(),
                    );
                    self.gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, ibytes, glow::STATIC_DRAW);
                    let stride = 8 * std::mem::size_of::<f32>() as i32;
                    self.gl.enable_vertex_attrib_array(0);
                    self.gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
                    self.gl.enable_vertex_attrib_array(1);
                    self.gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
                    self.gl.enable_vertex_attrib_array(2);
                    self.gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, stride, 24);
                    self.gl.bind_vertex_array(None);
                    self.scene_draws.push(GlMeshDraw {
                        node_idx,
                        vao,
                        vbo,
                        ebo,
                        index_count: prim.indices.len() as i32,
                        material_index: prim.material_index,
                    });
                }
            }
        }
    }

    fn delete_targets(&mut self) {
        if let Some(t) = self.targets.take() {
            unsafe {
                self.gl.delete_framebuffer(t.msaa_fbo);
                self.gl.delete_renderbuffer(t.msaa_color);
                self.gl.delete_renderbuffer(t.msaa_depth);
                self.gl.delete_framebuffer(t.hdr_fbo);
                self.gl.delete_texture(t.hdr_tex);
                self.gl.delete_framebuffer(t.bh_a_fbo);
                self.gl.delete_texture(t.bh_a_tex);
                self.gl.delete_framebuffer(t.bh_b_fbo);
                self.gl.delete_texture(t.bh_b_tex);
                self.gl.delete_framebuffer(t.bq_a_fbo);
                self.gl.delete_texture(t.bq_a_tex);
                self.gl.delete_framebuffer(t.bq_b_fbo);
                self.gl.delete_texture(t.bq_b_tex);
                self.gl.delete_framebuffer(t.out_fbo);
                self.gl.delete_texture(t.out_tex);
            }
        }
    }

    fn ensure_targets(&mut self, w: i32, h: i32) {
        if self.targets.as_ref().is_some_and(|t| t.width == w && t.height == h) {
            return;
        }
        self.delete_targets();
        let half_w = (w / 2).max(1);
        let half_h = (h / 2).max(1);
        let quarter_w = (w / 4).max(1);
        let quarter_h = (h / 4).max(1);

        unsafe {
            let max_samples = self.gl.get_parameter_i32(glow::MAX_SAMPLES).clamp(1, 4);
            let msaa_fbo = self.gl.create_framebuffer().unwrap();
            let msaa_color = self.gl.create_renderbuffer().unwrap();
            let msaa_depth = self.gl.create_renderbuffer().unwrap();
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(msaa_fbo));
            self.gl.bind_renderbuffer(glow::RENDERBUFFER, Some(msaa_color));
            self.gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, max_samples, glow::RGBA16F, w, h);
            self.gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(msaa_color));
            self.gl.bind_renderbuffer(glow::RENDERBUFFER, Some(msaa_depth));
            self.gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, max_samples, glow::DEPTH_COMPONENT32F, w, h);
            self.gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(msaa_depth));

            let (hdr_fbo, hdr_tex) = make_fbo_tex(&self.gl, w, h, glow::RGBA16F as i32, glow::RGBA, glow::HALF_FLOAT);
            let (bh_a_fbo, bh_a_tex) = make_fbo_tex(&self.gl, half_w, half_h, glow::RGBA16F as i32, glow::RGBA, glow::HALF_FLOAT);
            let (bh_b_fbo, bh_b_tex) = make_fbo_tex(&self.gl, half_w, half_h, glow::RGBA16F as i32, glow::RGBA, glow::HALF_FLOAT);
            let (bq_a_fbo, bq_a_tex) = make_fbo_tex(&self.gl, quarter_w, quarter_h, glow::RGBA16F as i32, glow::RGBA, glow::HALF_FLOAT);
            let (bq_b_fbo, bq_b_tex) = make_fbo_tex(&self.gl, quarter_w, quarter_h, glow::RGBA16F as i32, glow::RGBA, glow::HALF_FLOAT);
            let (out_fbo, out_tex) = make_fbo_tex(&self.gl, w, h, glow::RGBA8 as i32, glow::RGBA, glow::UNSIGNED_BYTE);
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);

            self.targets = Some(GlTargets {
                width: w,
                height: h,
                half_w,
                half_h,
                quarter_w,
                quarter_h,
                msaa_fbo,
                msaa_color,
                msaa_depth,
                hdr_fbo,
                hdr_tex,
                bh_a_fbo,
                bh_a_tex,
                bh_b_fbo,
                bh_b_tex,
                bq_a_fbo,
                bq_a_tex,
                bq_b_fbo,
                bq_b_tex,
                out_fbo,
                out_tex,
                flip_buf: vec![0u8; (w * h * 4) as usize],
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_rgba(
        &mut self,
        scene: &DecodedScene,
        world: &[[[f32; 4]; 4]],
        cam_world: [[f32; 4]; 4],
        view: [[f32; 4]; 4],
        yfov: f32,
        znear: f32,
        zfar: f32,
        background_linear: [f32; 3],
        exposure_mult: f32,
        tone_mapping: ToneMapping,
        bloom_enabled: bool,
        bloom_intensity: f32,
        node_em_mults: &HashMap<usize, f32>,
        node_light_mults: &HashMap<usize, f32>,
        emitters: &[RingEmitter3D],
        audio_pulse: [f32; 4],
        window_kick_enabled: bool,
        time_seconds: f32,
        width: u32,
        height: u32,
        out: &mut [u8],
    ) -> Result<(), String> {
        #[cfg(any(windows, target_os = "linux"))]
        let _guard = self._ctx.make_current();
        let (w, h) = (width as i32, height as i32);
        self.ensure_targets(w, h);
        let t = self.targets.as_mut().unwrap();

        let [pulse_bass, pulse_kick, pulse_rms, pulse_high] = audio_pulse;
        let fov_zoom = if window_kick_enabled {
            1.0 - (pulse_bass * 0.055 + pulse_kick * 0.075).clamp(0.0, 0.16)
        } else {
            1.0
        };
        let dynamic_fov = (yfov * fov_zoom).clamp(0.25, 2.2);
        let aspect = width as f32 / height.max(1) as f32;
        let proj = mat4_perspective(dynamic_fov, aspect, znear.max(0.01), zfar.max(znear + 1.0));
        let view_proj = flatten_m4(mat4_mul(proj, view));

        let mut light_pdk = [0.0_f32; MAX_LIGHTS * 4];
        let mut light_ci = [0.0_f32; MAX_LIGHTS * 4];
        let mut light_count = 0usize;
        for (ni, node) in scene.nodes.iter().enumerate() {
            if light_count >= MAX_LIGHTS {
                break;
            }
            if let Some(li) = node.light_index {
                if let Some(light) = scene.lights.get(li) {
                    let mult = node_light_mults.get(&ni).copied().unwrap_or(1.0);
                    let m = world[ni];
                    let intensity = light.intensity * mult / LUX_PER_LINEAR_UNIT;
                    let base = light_count * 4;
                    match light.kind {
                        LightKind::Directional => {
                            let dir = mat4_transform_dir(&m, [0.0, 0.0, -1.0]);
                            light_pdk[base..base + 4].copy_from_slice(&[dir[0], dir[1], dir[2], 0.0]);
                        }
                        LightKind::Point | LightKind::Spot => {
                            light_pdk[base..base + 4].copy_from_slice(&[m[3][0], m[3][1], m[3][2], 1.0]);
                        }
                    }
                    light_ci[base..base + 4].copy_from_slice(&[light.color[0], light.color[1], light.color[2], intensity]);
                    light_count += 1;
                }
            }
        }
        if light_count == 0 {
            light_pdk[..4].copy_from_slice(&[-0.4, -0.7, -0.58, 0.0]);
            light_ci[..4].copy_from_slice(&[1.0, 0.98, 0.95, 2.4]);
            light_count = 1;
        }

        unsafe {
            let gl = &self.gl;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.msaa_fbo));
            gl.viewport(0, 0, w, h);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_mask(true);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.clear_color(background_linear[0], background_linear[1], background_linear[2], 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

            gl.use_program(Some(self.pbr_prog));
            if let Some(loc) = gl.get_uniform_location(self.pbr_prog, "uViewProj") {
                gl.uniform_matrix_4_f32_slice(Some(&loc), false, &view_proj);
            }
            if let Some(loc) = gl.get_uniform_location(self.pbr_prog, "uCamPos") {
                gl.uniform_3_f32(Some(&loc), cam_world[3][0], cam_world[3][1], cam_world[3][2]);
            }
            if let Some(loc) = gl.get_uniform_location(self.pbr_prog, "uLightCount") {
                gl.uniform_1_i32(Some(&loc), light_count as i32);
            }
            if let Some(loc) = gl.get_uniform_location(self.pbr_prog, "uLightPosDirKind") {
                gl.uniform_4_f32_slice(Some(&loc), &light_pdk);
            }
            if let Some(loc) = gl.get_uniform_location(self.pbr_prog, "uLightColorIntensity") {
                gl.uniform_4_f32_slice(Some(&loc), &light_ci);
            }

            let u_model = gl.get_uniform_location(self.pbr_prog, "uModel");
            let u_base = gl.get_uniform_location(self.pbr_prog, "uBaseColor");
            let u_em = gl.get_uniform_location(self.pbr_prog, "uEmissive");
            let u_met = gl.get_uniform_location(self.pbr_prog, "uMetallic");
            let u_rough = gl.get_uniform_location(self.pbr_prog, "uRoughness");
            let u_ao = gl.get_uniform_location(self.pbr_prog, "uOcclusionStrength");
            let u_ns = gl.get_uniform_location(self.pbr_prog, "uNormalScale");
            let u_flags = gl.get_uniform_location(self.pbr_prog, "uFlags");
            let u_time = gl.get_uniform_location(self.pbr_prog, "uTime");
            let u_flipbook = gl.get_uniform_location(self.pbr_prog, "uFlipbook");
            let u_unlit = gl.get_uniform_location(self.pbr_prog, "uUnlit");
            let u_alpha_mode = gl.get_uniform_location(self.pbr_prog, "uAlphaMode");
            let u_alpha_cut = gl.get_uniform_location(self.pbr_prog, "uAlphaCutoff");
            gl.uniform_1_f32(u_time.as_ref(), time_seconds);

            let mut opaque_draws = Vec::with_capacity(self.scene_draws.len());
            let mut blend_draws: Vec<(f32, &GlMeshDraw)> = Vec::new();
            for draw in &self.scene_draws {
                let mat = draw
                    .material_index
                    .and_then(|mi| scene.materials.get(mi));
                let is_blended = mat.is_some_and(|m| m.additive || m.alpha_mode == AlphaMode::Blend);
                if is_blended {
                    let mw = world.get(draw.node_idx).copied().unwrap_or(world[0]);
                    let wp = [mw[3][0], mw[3][1], mw[3][2]];
                    let view_z = view[0][2] * wp[0] + view[1][2] * wp[1] + view[2][2] * wp[2] + view[3][2];
                    blend_draws.push((view_z, draw));
                } else {
                    opaque_draws.push(draw);
                }
            }
            // Sort blended/additive meshes back-to-front (more negative view_z = further away)
            blend_draws.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

            let emit_draw = |draw: &GlMeshDraw| {
                let model = flatten_m4(world.get(draw.node_idx).copied().unwrap_or(world[0]));
                let em_mult = node_em_mults.get(&draw.node_idx).copied().unwrap_or(1.0);
                let mat = draw
                    .material_index
                    .and_then(|mi| scene.materials.get(mi))
                    .cloned()
                    .unwrap_or_default();
                let mut flags = 0i32;
                let bind_tex = |slot: u32, tex: Option<glow::Texture>, fallback: glow::Texture| {
                    gl.active_texture(glow::TEXTURE0 + slot);
                    gl.bind_texture(glow::TEXTURE_2D, Some(tex.unwrap_or(fallback)));
                };
                let b_tex = mat.base_color_texture.and_then(|i| self.srgb_textures.get(&i).copied());
                let e_tex = mat.emissive_texture.and_then(|i| self.srgb_textures.get(&i).copied());
                let m_tex = mat.metallic_roughness_texture.and_then(|i| self.lin_textures.get(&i).copied());
                let a_tex = mat.occlusion_texture.and_then(|i| self.lin_textures.get(&i).copied());
                let n_tex = mat.normal_texture.and_then(|i| self.lin_textures.get(&i).copied());
                if b_tex.is_some() { flags |= 1; }
                if e_tex.is_some() { flags |= 2; }
                if m_tex.is_some() { flags |= 4; }
                if a_tex.is_some() { flags |= 8; }
                if n_tex.is_some() { flags |= 16; }
                bind_tex(0, b_tex, self.white_tex);
                bind_tex(1, e_tex, self.white_tex);
                bind_tex(2, m_tex, self.white_tex);
                bind_tex(3, a_tex, self.white_tex);
                bind_tex(4, n_tex, self.normal_tex);

                gl.uniform_matrix_4_f32_slice(u_model.as_ref(), false, &model);
                gl.uniform_4_f32(u_base.as_ref(), mat.base_color[0], mat.base_color[1], mat.base_color[2], mat.base_color[3]);
                let em_kick = if window_kick_enabled { pulse_kick * 0.75 } else { 0.0 };
                let em_scale = 0.68 + pulse_rms * 0.65 + em_kick + pulse_bass * 0.40;
                gl.uniform_3_f32(
                    u_em.as_ref(),
                    mat.emissive[0] * em_mult * em_scale,
                    mat.emissive[1] * em_mult * em_scale,
                    mat.emissive[2] * em_mult * em_scale,
                );
                gl.uniform_1_f32(u_met.as_ref(), mat.metallic);
                gl.uniform_1_f32(u_rough.as_ref(), mat.roughness);
                gl.uniform_1_f32(u_ao.as_ref(), mat.occlusion_strength);
                gl.uniform_1_f32(u_ns.as_ref(), mat.normal_scale);
                gl.uniform_1_i32(u_flags.as_ref(), flags);
                if let Some(fb) = mat.flipbook {
                    gl.uniform_4_f32(u_flipbook.as_ref(), fb.cols as f32, fb.rows as f32, fb.fps, 1.0);
                } else {
                    gl.uniform_4_f32(u_flipbook.as_ref(), 1.0, 1.0, 1.0, 0.0);
                }
                gl.uniform_1_i32(u_unlit.as_ref(), if mat.unlit { 1 } else { 0 });
                let am = match mat.alpha_mode {
                    AlphaMode::Opaque => 0,
                    AlphaMode::Mask => 1,
                    AlphaMode::Blend => 2,
                };
                gl.uniform_1_i32(u_alpha_mode.as_ref(), am);
                gl.uniform_1_f32(u_alpha_cut.as_ref(), mat.alpha_cutoff);

                gl.bind_vertex_array(Some(draw.vao));
                gl.draw_elements(glow::TRIANGLES, draw.index_count, glow::UNSIGNED_INT, 0);
            };

            // Pass 1: Opaque & alpha-mask meshes (full depth write)
            for draw in opaque_draws {
                emit_draw(draw);
            }

            // Pass 2: Transparent & additive VFX meshes (sorted back-to-front, depth write OFF)
            if !blend_draws.is_empty() {
                gl.depth_mask(false);
                gl.enable(glow::BLEND);
                for (_, draw) in blend_draws {
                    let is_add = draw
                        .material_index
                        .and_then(|mi| scene.materials.get(mi))
                        .is_some_and(|m| m.additive);
                    if is_add {
                        gl.blend_func(glow::ONE, glow::ONE);
                    } else {
                        gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                    }
                    emit_draw(draw);
                }
                gl.disable(glow::BLEND);
                gl.depth_mask(true);
            }

            // Additive GPU ring particles
            let mut inst: Vec<f32> = Vec::new();
            for emitter in emitters {
                for p in &emitter.particles {
                    let life_t = (1.0 - p.age / p.life).clamp(0.0, 1.0);
                    inst.extend_from_slice(&[
                        p.pos[0], p.pos[1], p.pos[2], emitter.size * 1.4,
                        emitter.color[0], emitter.color[1], emitter.color[2], life_t * 2.8,
                    ]);
                }
            }
            if !inst.is_empty() {
                gl.depth_mask(false);
                gl.enable(glow::BLEND);
                gl.blend_func(glow::ONE, glow::ONE);
                gl.use_program(Some(self.particle_prog));
                if let Some(loc) = gl.get_uniform_location(self.particle_prog, "uViewProj") {
                    gl.uniform_matrix_4_f32_slice(Some(&loc), false, &view_proj);
                }
                if let Some(loc) = gl.get_uniform_location(self.particle_prog, "uCamRight") {
                    gl.uniform_3_f32(Some(&loc), cam_world[0][0], cam_world[0][1], cam_world[0][2]);
                }
                if let Some(loc) = gl.get_uniform_location(self.particle_prog, "uCamUp") {
                    gl.uniform_3_f32(Some(&loc), cam_world[1][0], cam_world[1][1], cam_world[1][2]);
                }
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.particle_vbo));
                let bytes = std::slice::from_raw_parts(
                    inst.as_ptr() as *const u8,
                    inst.len() * std::mem::size_of::<f32>(),
                );
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::DYNAMIC_DRAW);
                gl.bind_vertex_array(Some(self.particle_vao));
                gl.draw_arrays_instanced(glow::TRIANGLES, 0, 6, (inst.len() / 8) as i32);
                gl.disable(glow::BLEND);
                gl.depth_mask(true);
            }

            // Resolve MSAA -> hdr_fbo
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(t.msaa_fbo));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(t.hdr_fbo));
            gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, glow::COLOR_BUFFER_BIT, glow::NEAREST);

            gl.disable(glow::DEPTH_TEST);
            gl.bind_vertex_array(Some(self.fs_vao));

            // Two-scale separable HDR Bloom
            if bloom_enabled {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.bh_a_fbo));
                gl.viewport(0, 0, t.half_w, t.half_h);
                gl.use_program(Some(self.bright_prog));
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(t.hdr_tex));
                if let Some(loc) = gl.get_uniform_location(self.bright_prog, "uThreshold") {
                    let thr = if window_kick_enabled {
                        (1.15 - pulse_kick * 0.35).max(0.55)
                    } else {
                        1.15
                    };
                    gl.uniform_1_f32(Some(&loc), thr);
                }
                gl.draw_arrays(glow::TRIANGLES, 0, 3);

                gl.use_program(Some(self.blur_prog));
                let u_step = gl.get_uniform_location(self.blur_prog, "uStep");
                // Half-res H
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.bh_b_fbo));
                gl.bind_texture(glow::TEXTURE_2D, Some(t.bh_a_tex));
                gl.uniform_2_f32(u_step.as_ref(), 1.6 / t.half_w as f32, 0.0);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                // Half-res V
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.bh_a_fbo));
                gl.bind_texture(glow::TEXTURE_2D, Some(t.bh_b_tex));
                gl.uniform_2_f32(u_step.as_ref(), 0.0, 1.6 / t.half_h as f32);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                // Quarter-res downsample + H + V
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.bq_a_fbo));
                gl.viewport(0, 0, t.quarter_w, t.quarter_h);
                gl.bind_texture(glow::TEXTURE_2D, Some(t.bh_a_tex));
                gl.uniform_2_f32(u_step.as_ref(), 0.0, 0.0);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);

                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.bq_b_fbo));
                gl.bind_texture(glow::TEXTURE_2D, Some(t.bq_a_tex));
                gl.uniform_2_f32(u_step.as_ref(), 2.4 / t.quarter_w as f32, 0.0);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);

                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.bq_a_fbo));
                gl.bind_texture(glow::TEXTURE_2D, Some(t.bq_b_tex));
                gl.uniform_2_f32(u_step.as_ref(), 0.0, 2.4 / t.quarter_h as f32);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }

            // Final composite -> out_fbo
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.out_fbo));
            gl.viewport(0, 0, w, h);
            gl.use_program(Some(self.composite_prog));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(t.hdr_tex));
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(t.bh_a_tex));
            gl.active_texture(glow::TEXTURE2);
            gl.bind_texture(glow::TEXTURE_2D, Some(t.bq_a_tex));
            if let Some(loc) = gl.get_uniform_location(self.composite_prog, "uExposure") {
                let dyn_exp = if window_kick_enabled {
                    exposure_mult * (0.95 + pulse_rms * 0.25 + pulse_kick * 0.30)
                } else {
                    exposure_mult * (0.95 + pulse_rms * 0.22)
                };
                gl.uniform_1_f32(Some(&loc), dyn_exp);
            }
            if let Some(loc) = gl.get_uniform_location(self.composite_prog, "uBloomIntensity") {
                let dyn_bloom = if window_kick_enabled {
                    bloom_intensity.max(0.0) * (0.25 + pulse_bass * 1.1 + pulse_kick * 1.6 + pulse_high * 0.6)
                } else {
                    bloom_intensity.max(0.0) * (0.25 + pulse_bass * 0.8 + pulse_high * 0.45)
                };
                gl.uniform_1_f32(Some(&loc), dyn_bloom);
            }
            if let Some(loc) = gl.get_uniform_location(self.composite_prog, "uBloomEnabled") {
                gl.uniform_1_i32(Some(&loc), if bloom_enabled { 1 } else { 0 });
            }
            if let Some(loc) = gl.get_uniform_location(self.composite_prog, "uToneMapping") {
                gl.uniform_1_i32(Some(&loc), if tone_mapping == ToneMapping::AcesFitted { 0 } else { 1 });
            }
            gl.draw_arrays(glow::TRIANGLES, 0, 3);

            // Readback RGBA8 and flip vertically (GL bottom-left -> top-left)
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut t.flip_buf)));
            let row_bytes = (w * 4) as usize;
            for y in 0..h as usize {
                let src_y = h as usize - 1 - y;
                out[y * row_bytes..(y + 1) * row_bytes]
                    .copy_from_slice(&t.flip_buf[src_y * row_bytes..(src_y + 1) * row_bytes]);
            }
        }
        Ok(())
    }
}

impl Drop for GlRenderer {
    fn drop(&mut self) {
        self.unload_scene();
        #[cfg(any(windows, target_os = "linux"))]
        let _guard = self._ctx.make_current();
        self.delete_targets();
        unsafe {
            self.gl.delete_program(self.pbr_prog);
            self.gl.delete_program(self.particle_prog);
            self.gl.delete_program(self.bright_prog);
            self.gl.delete_program(self.blur_prog);
            self.gl.delete_program(self.composite_prog);
            self.gl.delete_vertex_array(self.fs_vao);
            self.gl.delete_vertex_array(self.particle_vao);
            self.gl.delete_buffer(self.particle_vbo);
            self.gl.delete_texture(self.white_tex);
            self.gl.delete_texture(self.normal_tex);
        }
    }
}
