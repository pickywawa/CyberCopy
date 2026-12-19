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
            .with_inner_size(LogicalSize::new(442., 632.))
            .with_visible(false)
            .with_active(false)
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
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
                    .with_alpha_size(8)
                    .with_transparency(true)
                    .with_depth_size(0)
                    .with_stencil_size(0),
                // Prefer a surface with alpha so the window corners stay round.
                |configs| {
                    configs
                        .reduce(|best, next| {
                            if next.supports_transparency().unwrap_or(false)
                                && !best.supports_transparency().unwrap_or(false)
                            {
                                next
                            } else {
                                best
                            }
                        })
                        .expect("OpenGL requis")
                },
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
        gui.egui_ctx.set_fonts(crate::theme::fonts());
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
        for (page, enabled, prefs, pane, theme) in [
            ("history", true, false, 0, "Nuit"),
            ("history-clair", true, false, 0, "Clair"),
            ("history-ocean", true, false, 0, "Océan"),
            ("history-papier", true, false, 0, "Papier"),
            ("permission", true, false, 0, "Nuit"),
            ("permission-clair", true, false, 0, "Clair"),
            ("settings", true, true, 0, "Nuit"),
            ("settings-clair", true, true, 0, "Clair"),
            ("settings-themes", true, true, 0, "Nuit"),
            ("settings-new-theme", true, true, 0, "Forêt"),
            ("settings-capture", true, true, 1, "Nuit"),
            ("settings-privacy", true, true, 2, "Nuit"),
            ("settings-storage", true, true, 3, "Nuit"),
            ("welcome", false, false, 0, "Nuit"),
            ("image", true, false, 0, "Nuit"),
            ("image-clair", true, false, 0, "Clair"),
        ] {
            popup.reset();
            egui::Popup::close_all(&self.gui.egui_ctx);
            popup.prefs = prefs;
            popup.pane = pane;
            popup.open_theme_menu = page == "settings-themes";
            popup.screen_permission = if page.starts_with("permission") {
                crate::ui::ScreenAccess::Missing
            } else {
                crate::ui::ScreenAccess::Granted
            };
            popup.warning = page.starts_with("permission").then(|| {
                "Impossible d’enregistrer les réglages. Vérifie l’espace disque puis réessaie."
                    .into()
            });
            if page == "settings-new-theme" {
                let mut draft = crate::theme::builtins()[3].clone();
                draft.name = "Mon thème".into();
                popup.start_draft(draft);
            }
            if page.starts_with("image") {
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
                theme: Some(theme.into()),
                ..Default::default()
            };
            for _ in 0..6 {
                // Let popups finish fading in.
                std::thread::sleep(std::time::Duration::from_millis(40));
                self.gui.run(&self.window, |ctx| {
                    popup.draw(ctx, &mut s);
                });
                self.clear();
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
    fn clear(&self) {
        let size: [u32; 2] = self.window.inner_size().into();
        self.gui.painter.clear(size, [0., 0., 0., 0.]);
    }
    pub fn draw(&mut self, render: impl FnMut(&egui::Context)) {
        self.gui.run(&self.window, render);
        self.clear();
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
