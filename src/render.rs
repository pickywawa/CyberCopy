use anyhow::{Result, anyhow};
use egui_glow::{EguiGlow, glow};
use glutin::{
    config::ConfigTemplateBuilder,
    context::{ContextAttributesBuilder, PossiblyCurrentContext},
    display::GetGlDisplay,
    prelude::*,
    surface::{Surface, SurfaceAttributesBuilder, WindowSurface},
};
use std::{ffi::CString, num::NonZeroU32, sync::Arc};
use winit::{
    dpi::LogicalSize,
    event_loop::ActiveEventLoop,
    raw_window_handle::HasWindowHandle,
    window::{Window, WindowLevel},
};

pub struct Renderer {
    pub gui: EguiGlow,
    context: PossiblyCurrentContext,
    surface: Surface<WindowSurface>,
    pub window: Window,
}

impl Renderer {
    pub fn new(el: &ActiveEventLoop) -> Result<Self> {
        let attrs = Window::default_attributes()
            .with_title("CyberCopy")
            .with_inner_size(LogicalSize::new(442., 548.))
            .with_visible(false)
            .with_active(false)
            .with_resizable(false)
            .with_decorations(false)
            .with_window_level(WindowLevel::AlwaysOnTop);
        #[cfg(target_os = "windows")]
        let attrs = {
            use winit::platform::windows::WindowAttributesExtWindows;
            attrs.with_skip_taskbar(true)
        };
        let (window, config) = glutin_winit::DisplayBuilder::new()
            .with_window_attributes(Some(attrs.clone()))
            .build(
                el,
                ConfigTemplateBuilder::new()
                    .with_depth_size(0)
                    .with_stencil_size(0),
                |mut configs| configs.next().expect("OpenGL requis"),
            )
            .map_err(|e| anyhow!("{e}"))?;
        let window = match window {
            Some(w) => w,
            None => glutin_winit::finalize_window(el, attrs, &config)?,
        };
        let display = config.display();
        let handle = window.window_handle()?.as_raw();
        let size = window.inner_size();
        let surface_attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(
            handle,
            nz(size.width),
            nz(size.height),
        );
        // The GL context, surface and native handle all refer to this window.
        // Renderer owns the window until the GL resources have been released.
        let (context, surface, gl) = unsafe {
            let surface = display.create_window_surface(&config, &surface_attrs)?;
            let context = display
                .create_context(
                    &config,
                    &ContextAttributesBuilder::new().build(Some(handle)),
                )?
                .make_current(&surface)?;
            let gl = glow::Context::from_loader_function(|name| {
                display.get_proc_address(&CString::new(name).unwrap())
            });
            (context, surface, gl)
        };
        let gui = EguiGlow::new(
            el,
            Arc::new(gl),
            None,
            Some(window.scale_factor() as f32),
            true,
        );
        let mut fonts = egui::FontDefinitions::default();
        egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
        gui.egui_ctx.set_fonts(fonts);
        gui.egui_ctx
            .options_mut(|opt| opt.zoom_with_keyboard = false);
        Ok(Self {
            gui,
            context,
            surface,
            window,
        })
    }
    pub fn resize(&self) {
        let size = self.window.inner_size();
        self.surface
            .resize(&self.context, nz(size.width), nz(size.height));
    }
    pub fn previews(&mut self, popup: &mut crate::ui::Popup) -> Result<()> {
        assert!(popup.demo);
        std::fs::create_dir_all("target/previews")?;
        popup.login = Some(true);
        for (page, enabled, prefs, dark) in [
            ("history", true, false, false),
            ("settings", true, true, false),
            ("welcome", false, false, false),
            ("dark", true, false, true),
            ("image", true, false, false),
        ] {
            popup.prefs = prefs;
            if page == "image" {
                let item = popup
                    .entries
                    .iter()
                    .find(|e| e.thumb.is_some())
                    .ok_or_else(|| anyhow!("Image de démonstration absente"))?
                    .clone();
                let _ = popup.open_preview(&item);
                let image = crate::worker::preview_image(crate::worker::demo_image()?)?;
                popup.receive_preview(&self.gui.egui_ctx, item.id, Some(image));
            }
            let mut s = crate::history::Settings {
                enabled,
                dark: Some(dark),
                ..Default::default()
            };
            for _ in 0..3 {
                self.gui.run(&self.window, |ctx| {
                    popup.draw(ctx, &mut s);
                });
                self.gui.paint(&self.window);
            }
            let size = self.window.inner_size();
            let img = self.gui.painter.read_screen_rgba(size.into());
            let data: Vec<_> = img.pixels.into_iter().flat_map(|p| p.to_array()).collect();
            image::save_buffer(
                format!("target/previews/{page}.png"),
                &data,
                size.width,
                size.height,
                image::ColorType::Rgba8,
            )?;
        }
        Ok(())
    }
    pub fn draw(&mut self, render: impl FnMut(&egui::Context)) {
        self.gui.run(&self.window, render);
        self.gui.paint(&self.window);
        let _ = self.surface.swap_buffers(&self.context);
    }
}
impl Drop for Renderer {
    fn drop(&mut self) {
        self.gui.destroy();
    }
}
fn nz(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap_or(NonZeroU32::MIN)
}
