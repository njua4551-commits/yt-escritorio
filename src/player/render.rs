use anyhow::{Context, Result, ensure};
use eframe::{
    egui,
    glow::{self, HasContext},
};
use mpv::{
    Mpv,
    render::{OpenGLInitParams, RenderContext, RenderParam, RenderParamApiType},
};
use std::{
    ffi::{CString, c_void},
    sync::Arc,
};
self_cell::self_cell! {
    pub struct Core { owner:Mpv, #[covariant] dependent:RenderContext, }
}
fn proc(lib: &libloading::Library, name: &str) -> *mut c_void {
    let Ok(sym) = CString::new(name) else {
        return std::ptr::null_mut();
    };
    unsafe {
        if let Ok(f) =
            lib.get::<unsafe extern "C" fn(*const i8) -> *mut c_void>(b"eglGetProcAddress\0")
        {
            return f(sym.as_ptr());
        }
        lib.get::<*mut c_void>(sym.as_bytes_with_nul())
            .map(|p| *p)
            .unwrap_or(std::ptr::null_mut())
    }
}
pub struct Surface {
    pub core: Core,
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
        let lib = unsafe {
            libloading::Library::new(if cfg!(target_os = "macos") {
                "/System/Library/Frameworks/OpenGL.framework/OpenGL"
            } else {
                "libEGL.so.1"
            })?
        };
        let core = Core::try_new(mpv, move |m| {
            let mut r = m.create_render_context([
                RenderParam::ApiType(RenderParamApiType::OpenGl),
                RenderParam::InitParams(OpenGLInitParams {
                    get_proc_address: proc,
                    ctx: lib,
                }),
            ])?;
            r.set_update_callback(move || ctx.request_repaint());
            Ok::<_, mpv::Error>(r)
        })?;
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
                core,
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
                ensure!(
                    self.gl.check_framebuffer_status(glow::FRAMEBUFFER)
                        == glow::FRAMEBUFFER_COMPLETE,
                    "Superficie OpenGL incompleta"
                );
                self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                self.size = size;
            }
            let render = self.core.borrow_dependent();
            let flags = render.update()?;
            if resized || flags & libmpv2_sys::mpv_render_update_flag_MPV_RENDER_UPDATE_FRAME != 0 {
                render.render::<()>(self.fbo.0.get() as i32, size[0], size[1], false)?;
                self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            }
        }
        ui.painter().image(
            self.id,
            r,
            egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
            egui::Color32::WHITE,
        );
        Ok(())
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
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
