use anyhow::{Context, Result, ensure};
use eframe::{
    egui,
    glow::{self, HasContext},
};
use libmpv2_sys as sys;
use mpv::Mpv;
use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use std::{
    ffi::{CStr, c_char, c_void},
    ptr,
    sync::Arc,
};

struct Callbacks {
    library: libloading::Library,
    ui: egui::Context,
}
unsafe extern "C" fn proc(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    unsafe {
        let lib = &(*ctx.cast::<Callbacks>()).library;
        if let Ok(get) =
            lib.get::<unsafe extern "C" fn(*const c_char) -> *mut c_void>(b"eglGetProcAddress\0")
        {
            let symbol = get(name);
            if !symbol.is_null() {
                return symbol;
            }
        }
        lib.get::<*mut c_void>(CStr::from_ptr(name).to_bytes_with_nul())
            .map(|p| *p)
            .unwrap_or(ptr::null_mut())
    }
}
unsafe extern "C" fn repaint(ctx: *mut c_void) {
    unsafe { (*ctx.cast::<Callbacks>()).ui.request_repaint() }
}

const END: sys::mpv_render_param = sys::mpv_render_param {
    type_: sys::mpv_render_param_type_MPV_RENDER_PARAM_INVALID,
    data: ptr::null_mut(),
};

struct Renderer {
    handle: *mut sys::mpv_render_context,
    // Both C callbacks use this stable address until the context is freed.
    _callbacks: Box<Callbacks>,
}

impl Renderer {
    fn new(mpv: &Mpv, ui: egui::Context, frame: &eframe::Frame) -> Result<Self> {
        let library = unsafe {
            libloading::Library::new(if cfg!(target_os = "macos") {
                "/System/Library/Frameworks/OpenGL.framework/OpenGL"
            } else {
                "libEGL.so.1"
            })?
        };
        let mut callbacks = Box::new(Callbacks { library, ui });
        let ctx = ptr::from_mut(&mut *callbacks).cast();
        let mut init = sys::mpv_opengl_init_params {
            get_proc_address: Some(proc),
            get_proc_address_ctx: ctx,
        };
        // VA-API needs the same display as EGL to import a decoded frame directly.
        let display = match frame.display_handle().map(|h| h.as_raw()) {
            Ok(RawDisplayHandle::Wayland(d)) => sys::mpv_render_param {
                type_: sys::mpv_render_param_type_MPV_RENDER_PARAM_WL_DISPLAY,
                data: d.display.as_ptr(),
            },
            _ => END,
        };
        let mut params = [
            sys::mpv_render_param {
                type_: sys::mpv_render_param_type_MPV_RENDER_PARAM_API_TYPE,
                data: c"opengl".as_ptr().cast_mut().cast(),
            },
            sys::mpv_render_param {
                type_: sys::mpv_render_param_type_MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                data: ptr::from_mut(&mut init).cast(),
            },
            display,
            END,
        ];
        let mut handle = ptr::null_mut();
        unsafe {
            let rc =
                sys::mpv_render_context_create(&mut handle, mpv.ctx.as_ptr(), params.as_mut_ptr());
            ensure!(
                rc >= 0,
                "No se pudo crear el renderizador OpenGL: {}",
                mpv::Error::Raw(rc)
            );
            sys::mpv_render_context_set_update_callback(handle, Some(repaint), ctx);
        }
        Ok(Self {
            handle,
            _callbacks: callbacks,
        })
    }

    fn draw(&self, fbo: glow::Framebuffer, [w, h]: [i32; 2]) -> Result<()> {
        let mut target = sys::mpv_opengl_fbo {
            fbo: fbo.0.get() as i32,
            w,
            h,
            internal_format: glow::RGBA8 as i32,
        };
        let mut params = [
            sys::mpv_render_param {
                type_: sys::mpv_render_param_type_MPV_RENDER_PARAM_OPENGL_FBO,
                data: ptr::from_mut(&mut target).cast(),
            },
            END,
        ];
        let rc = unsafe { sys::mpv_render_context_render(self.handle, params.as_mut_ptr()) };
        ensure!(
            rc >= 0,
            "Error al dibujar el video: {}",
            mpv::Error::Raw(rc)
        );
        Ok(())
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            sys::mpv_render_context_set_update_callback(self.handle, None, ptr::null_mut());
            sys::mpv_render_context_free(self.handle);
        }
    }
}

fn prepare_gl(gl: &glow::Context) {
    // egui leaves blending, texture bindings and one-byte pixel alignment set.
    // libmpv expects standard GL state when uploading and drawing video planes.
    unsafe {
        gl.disable(glow::BLEND);
        gl.disable(glow::SCISSOR_TEST);
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.use_program(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
    }
}

pub struct Surface {
    // Drop the render context before its mpv handle and OpenGL library.
    renderer: Renderer,
    pub(super) mpv: Mpv,
    gl: Arc<glow::Context>,
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    id: egui::TextureId,
    size: [i32; 2],
}
impl Surface {
    pub fn new(
        mpv: Mpv,
        frame: &mut eframe::Frame,
        ctx: egui::Context,
        texture: &mut Option<super::VideoTexture>,
    ) -> Result<Self> {
        let gl = frame.gl().context("Falta el contexto OpenGL")?.clone();
        #[cfg(target_os = "linux")]
        {
            let renderer = unsafe { gl.get_parameter_string(glow::RENDERER) };
            if renderer.starts_with("llvmpipe") || renderer.starts_with("softpipe") {
                // Avoid intermediate GL passes that leave black tiles on software Mesa.
                mpv.set_property("gpu-dumb-mode", "yes")?;
                mpv.set_property("hwdec", "no")?;
            }
        }
        prepare_gl(&gl);
        let renderer = Renderer::new(&mpv, ctx, frame)?;
        unsafe {
            let (id, tex) = match *texture {
                Some(existing) => existing,
                None => {
                    let tex = gl.create_texture().map_err(anyhow::Error::msg)?;
                    let pair = (frame.register_native_glow_texture(tex), tex);
                    *texture = Some(pair);
                    pair
                }
            };
            let fbo = gl.create_framebuffer().map_err(anyhow::Error::msg)?;
            Ok(Self {
                renderer,
                mpv,
                gl,
                fbo,
                tex,
                id,
                size: [0, 0],
            })
        }
    }
    pub fn draw(&mut self, ui: &egui::Ui, r: egui::Rect) -> Result<()> {
        let size = [
            (r.width() * ui.ctx().pixels_per_point()).round().max(1.) as i32,
            (r.height() * ui.ctx().pixels_per_point()).round().max(1.) as i32,
        ];
        // libmpv renders into a dedicated texture, independent of egui's clip/viewport.
        unsafe {
            let resized = self.size != size;
            let flags = sys::mpv_render_context_update(self.renderer.handle);
            let redraw = resized
                || flags & u64::from(sys::mpv_render_update_flag_MPV_RENDER_UPDATE_FRAME) != 0;
            if redraw {
                prepare_gl(&self.gl);
            }
            if resized {
                self.gl.bind_texture(glow::TEXTURE_2D, Some(self.tex));
                self.gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MIN_FILTER,
                    glow::LINEAR as _,
                );
                self.gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_MAG_FILTER,
                    glow::LINEAR as _,
                );
                self.gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as _,
                    size[0],
                    size[1],
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
                self.gl.framebuffer_texture_2d(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::TEXTURE_2D,
                    Some(self.tex),
                    0,
                );
                let status = self.gl.check_framebuffer_status(glow::FRAMEBUFFER);
                self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                self.gl.bind_texture(glow::TEXTURE_2D, None);
                ensure!(
                    status == glow::FRAMEBUFFER_COMPLETE,
                    "Superficie OpenGL incompleta"
                );
                self.size = size;
            }
            if redraw {
                let result = self.renderer.draw(self.fbo, size);
                self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                result?;
            }
        }
        self.paint_frame(ui, r);
        Ok(())
    }
    pub(super) fn paint_frame(&self, ui: &egui::Ui, r: egui::Rect) {
        ui.painter().image(
            self.id,
            r,
            egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
            egui::Color32::WHITE,
        );
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        prepare_gl(&self.gl);
        unsafe {
            self.gl.delete_framebuffer(self.fbo);
            // eframe conserva el identificador; al salir del video soltamos sus píxeles.
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.tex));
            self.gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as _,
                1,
                1,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            self.gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }
}
