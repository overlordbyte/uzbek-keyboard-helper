//! The settings window, built with egui.

use std::{path::PathBuf, sync::Arc};

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, Response, RichText, Sense,
    Stroke, TextStyle, TextureHandle, Ui, ViewportCommand, pos2, vec2,
};

use uzbek_keyboard_helper::{
    icon,
    rules::Rule,
    settings::Settings,
    shared::{Command, Shared},
};

use crate::win::{self, autostart, hook::HookThread};

const ACCENT: Color32 = Color32::from_rgb(0x00, 0x99, 0xB5);
const GREEN: Color32 = Color32::from_rgb(0x1E, 0xB5, 0x3A);
const RED: Color32 = Color32::from_rgb(0xCE, 0x11, 0x26);
const BACKGROUND: Color32 = Color32::from_rgb(0xF4, 0xF6, 0xF8);
const CARD: Color32 = Color32::WHITE;
const BORDER: Color32 = Color32::from_rgb(0xE1, 0xE5, 0xEA);
const TEXT: Color32 = Color32::from_rgb(0x1C, 0x21, 0x28);
const MUTED: Color32 = Color32::from_rgb(0x6A, 0x73, 0x7D);
const KEYCAP: Color32 = Color32::from_rgb(0xEE, 0xF1, 0xF4);
const SWITCH_OFF: Color32 = Color32::from_rgb(0xC5, 0xCB, 0xD3);

const GUIDE_URL: &str = "https://overlordbyte.github.io/uzbek-keyboard-helper";
const SITE_URL: &str = "https://hihi.uz";

/// Inputs the window needs at start-up.
pub struct Startup {
    pub settings: Settings,
    pub settings_path: Option<PathBuf>,
    pub shared: Arc<Shared>,
}

pub struct App {
    shared: Arc<Shared>,
    settings: Settings,
    settings_path: Option<PathBuf>,
    hook: Option<HookThread>,
    logo: TextureHandle,
    autostart: bool,
    new_app: String,
    playground: String,
    error: Option<String>,
    quitting: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, startup: Startup) -> Self {
        let ctx = &cc.egui_ctx;
        install_system_fonts(ctx);
        apply_style(ctx);

        let waker = ctx.clone();
        startup.shared.set_waker(move || waker.request_repaint());

        let (hook, error) = match HookThread::spawn(startup.shared.clone()) {
            Ok(hook) => (Some(hook), None),
            Err(e) => (None, Some(format!("Klaviaturani kuzatib bo'lmadi: {e}"))),
        };

        let logo = ctx.load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied([64, 64], &icon::rgba(64, true)),
            egui::TextureOptions::LINEAR,
        );

        App {
            shared: startup.shared,
            settings: startup.settings,
            settings_path: startup.settings_path,
            hook,
            logo,
            autostart: autostart::is_enabled(),
            new_app: String::new(),
            playground: String::new(),
            error,
            quitting: false,
        }
    }

    /// Publishes, persists and announces a settings change.
    fn commit(&mut self) {
        self.shared.apply(&self.settings);
        if let Some(hook) = &self.hook {
            hook.notify_settings_changed();
        }
        if let Some(path) = &self.settings_path
            && let Err(e) = self.settings.save(path)
        {
            self.error = Some(format!("Sozlamalarni saqlab bo'lmadi: {e}"));
        }
    }

    fn handle_commands(&mut self, ctx: &egui::Context) {
        for command in self.shared.take_commands() {
            match command {
                Command::ShowWindow => {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                Command::ToggleEnabled => {
                    self.settings.enabled = !self.settings.enabled;
                    self.commit();
                }
                Command::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    fn header(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(vec2(40.0, 40.0)));
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("O'zbek Keyboard Helper")
                        .text_style(TextStyle::Heading)
                        .color(TEXT),
                );
                ui.label(RichText::new("Yangi alifbo harflarini o'zi yozib beradi").color(MUTED));
            });
        });
    }

    fn status_card(&mut self, ui: &mut Ui) {
        let mut changed = false;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    let (text, color) = if self.settings.enabled {
                        ("Faol", GREEN)
                    } else {
                        ("To'xtatilgan", MUTED)
                    };
                    ui.label(RichText::new(text).size(20.0).strong().color(color));
                    ui.label(
                        RichText::new(format!("{} ta almashtirish", self.shared.conversions()))
                            .color(MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    changed = switch(ui, &mut self.settings.enabled, 1.5).changed();
                });
            });
        });
        if changed {
            self.commit();
        }
    }

    fn rules_card(&mut self, ui: &mut Ui) {
        section_title(ui, "Qoidalar");
        let mut changed = false;
        card(ui, |ui| {
            for (i, rule) in Rule::ALL.into_iter().enumerate() {
                if i > 0 {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
                let mut on = self.settings.rule_set().contains(rule);
                ui.horizontal(|ui| {
                    keycap(ui, rule.first());
                    ui.label(RichText::new("+").color(MUTED));
                    keycap(ui, rule.second());
                    ui.label(RichText::new("→").color(MUTED));
                    ui.label(
                        RichText::new(format!("{} {}", rule.output(false), rule.output(true)))
                            .size(18.0)
                            .strong()
                            .color(ACCENT),
                    );
                    ui.add_space(6.0);
                    ui.label(RichText::new(example(rule)).color(MUTED).small());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if switch(ui, &mut on, 1.0).changed() {
                            self.settings.set_rule(rule, on);
                            changed = true;
                        }
                    });
                });
            }
        });
        if changed {
            self.commit();
        }
    }

    fn options_card(&mut self, ui: &mut Ui) {
        section_title(ui, "Sozlamalar");
        let mut undo_changed = false;
        let mut autostart_changed = false;
        card(ui, |ui| {
            undo_changed = option_row(
                ui,
                &mut self.settings.undo_with_backspace,
                "Backspace bilan bekor qilish",
                "Almashtirishdan keyin darhol Backspace bossangiz, yozganingiz qaytadi (masalan, \"shop\" uchun).",
            );
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
            autostart_changed = option_row(
                ui,
                &mut self.autostart,
                "Windows bilan birga ishga tushish",
                "Kompyuter yonganda dastur fonda o'zi ishga tushadi.",
            );
        });
        if undo_changed {
            self.commit();
        }
        if autostart_changed && let Err(e) = autostart::set_enabled(self.autostart) {
            self.autostart = autostart::is_enabled();
            self.error = Some(format!(
                "Avtomatik ishga tushirishni o'zgartirib bo'lmadi: {e}"
            ));
        }
    }

    fn exclusions_card(&mut self, ui: &mut Ui) {
        section_title(ui, "Istisno dasturlar");
        let mut changed = false;
        card(ui, |ui| {
            ui.label(
                RichText::new("Bu dasturlarda harflar almashtirilmaydi (masalan, terminal, o'yinlar, parol menejeri).")
                    .color(MUTED)
                    .small(),
            );
            ui.add_space(6.0);

            let mut remove = None;
            for (i, app) in self.settings.excluded_apps.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(app).monospace().color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Olib tashlash").clicked() {
                            remove = Some(i);
                        }
                    });
                });
            }
            if let Some(i) = remove {
                self.settings.excluded_apps.remove(i);
                changed = true;
            }

            ui.horizontal(|ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.new_app)
                        .hint_text("masalan: code.exe")
                        .desired_width(180.0),
                );
                let submitted = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("Qo'shish").clicked() || submitted)
                    && self.settings.add_excluded_app(&self.new_app)
                {
                    self.new_app.clear();
                    changed = true;
                }
            });

            let last = self.shared.last_foreign_app();
            if !last.is_empty() && !self.settings.excluded_apps.contains(&last) {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Oxirgi ochilgan dastur:")
                            .color(MUTED)
                            .small(),
                    );
                    if ui.small_button(format!("+ {last}")).clicked() {
                        changed |= self.settings.add_excluded_app(&last);
                    }
                });
            }
        });
        if changed {
            self.commit();
        }
    }

    fn playground_card(&mut self, ui: &mut Ui) {
        section_title(ui, "Sinab ko'ring");
        card(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut self.playground)
                    .hint_text("Shu yerda yozing: shahar, choy, o'zbek, tog'...")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
        });
    }

    fn footer(&self, ui: &mut Ui) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                    .color(MUTED)
                    .small(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.link("hihi.uz").clicked() {
                    win::open_url(SITE_URL);
                }
                if ui.link("Qo'llanma").clicked() {
                    win::open_url(GUIDE_URL);
                }
            });
        });
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_commands(ctx);

        // Closing the window keeps the program running in the tray, unless
        // the tray is unavailable or the user chose "Chiqish".
        if ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && let Some(hook) = &self.hook
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            hook.notify_hidden_to_tray();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BACKGROUND).inner_margin(Margin::same(16)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        self.header(ui);
                        ui.add_space(12.0);
                        if let Some(error) = &self.error {
                            ui.label(RichText::new(error).color(RED));
                            ui.add_space(8.0);
                        }
                        self.status_card(ui);
                        self.rules_card(ui);
                        self.options_card(ui);
                        self.exclusions_card(ui);
                        self.playground_card(ui);
                        self.footer(ui);
                    });
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Unhooks the keyboard and removes the tray icon.
        self.hook.take();
    }
}

fn example(rule: Rule) -> &'static str {
    match rule {
        Rule::Sh => "shahar → şahar",
        Rule::Ch => "choy → çoy",
        Rule::OApostrophe => "o'zbek → özbek",
        Rule::GApostrophe => "tog' → toğ",
    }
}

/// Uses the fonts that ship with Windows (Segoe UI, Consolas) instead of
/// embedding fonts in the executable, which keeps it about a megabyte smaller
/// and makes the window look native.
fn install_system_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions, FontFamily};

    let fonts_dir = std::env::var_os("WINDIR")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("Fonts");
    let mut defs = FontDefinitions::empty();
    let mut load = |name: &str, candidates: &[&str]| {
        let data = candidates
            .iter()
            .find_map(|file| std::fs::read(fonts_dir.join(file)).ok())?;
        defs.font_data
            .insert(name.to_owned(), Arc::new(FontData::from_owned(data)));
        Some(name.to_owned())
    };
    let ui_font = load("ui", &["segoeui.ttf", "arial.ttf", "tahoma.ttf"]);
    let mono_font = load("mono", &["consola.ttf", "cour.ttf"]);

    defs.families
        .insert(FontFamily::Proportional, ui_font.iter().cloned().collect());
    defs.families.insert(
        FontFamily::Monospace,
        mono_font.into_iter().chain(ui_font).collect(),
    );
    ctx.set_fonts(defs);
}

fn apply_style(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::light());
    ctx.all_styles_mut(|style| {
        use egui::FontFamily::{Monospace, Proportional};
        style.text_styles = [
            (TextStyle::Heading, FontId::new(19.0, Proportional)),
            (TextStyle::Body, FontId::new(14.0, Proportional)),
            (TextStyle::Button, FontId::new(14.0, Proportional)),
            (TextStyle::Small, FontId::new(12.0, Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, Monospace)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 4.0);
        let v = &mut style.visuals;
        v.panel_fill = BACKGROUND;
        v.window_fill = CARD;
        v.override_text_color = Some(TEXT);
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = ACCENT.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.extreme_bg_color = BACKGROUND; // text field background
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER); // separators
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    });
}

fn section_title(ui: &mut Ui, title: &str) {
    ui.add_space(14.0);
    ui.label(
        RichText::new(title.to_uppercase())
            .small()
            .strong()
            .color(MUTED),
    );
    ui.add_space(4.0);
}

fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn keycap(ui: &mut Ui, key: char) {
    Frame::new()
        .fill(KEYCAP)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 1))
        .show(ui, |ui| {
            ui.label(
                RichText::new(key.to_string())
                    .monospace()
                    .strong()
                    .color(TEXT),
            );
        });
}

/// A title and description with a switch on the right. Returns whether the
/// value changed.
fn option_row(ui: &mut Ui, value: &mut bool, title: &str, description: &str) -> bool {
    const SWITCH_SPACE: f32 = 56.0;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - SWITCH_SPACE).max(120.0));
            ui.label(RichText::new(title).color(TEXT));
            ui.label(RichText::new(description).small().color(MUTED));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            switch(ui, value, 1.0).changed()
        })
        .inner
    })
    .inner
}

/// An animated on/off switch.
fn switch(ui: &mut Ui, on: &mut bool, scale: f32) -> Response {
    let size = vec2(2.0, 1.0) * ui.spacing().interact_size.y * scale;
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(response.id, *on);
        let radius = rect.height() / 2.0;
        let mut fill = mix(SWITCH_OFF, ACCENT, t);
        if response.hovered() {
            fill = fill.gamma_multiply(0.9);
        }
        ui.painter().rect_filled(rect, radius, fill);
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
        ui.painter()
            .circle_filled(pos2(x, rect.center().y), radius * 0.75, Color32::WHITE);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let ch = |x: u8, y: u8| egui::lerp(f32::from(x)..=f32::from(y), t).round() as u8;
    Color32::from_rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
}
