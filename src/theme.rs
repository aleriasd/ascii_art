use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, Stroke, Vec2};

// Palet Industrial Dark Studio (4 tingkat netral + 1 aksen amber)
pub const BG_VOID: Color32 = Color32::from_rgb(13, 14, 17);       // panggung canvas preview
pub const BG_BASE: Color32 = Color32::from_rgb(20, 22, 27);       // top bar & status bar
pub const BG_PANEL: Color32 = Color32::from_rgb(25, 28, 35);      // inspector rail
pub const BG_ELEVATED: Color32 = Color32::from_rgb(33, 37, 46);   // input / tombol idle
pub const BG_HOVER: Color32 = Color32::from_rgb(42, 47, 58);      // hover control
pub const BG_ACTIVE: Color32 = Color32::from_rgb(51, 57, 70);     // pressed / active

pub const BORDER: Color32 = Color32::from_rgb(41, 46, 57);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(62, 69, 84);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(232, 235, 240);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(154, 162, 177);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(106, 114, 130);

pub const ACCENT: Color32 = Color32::from_rgb(224, 159, 62);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(240, 179, 84);
pub const ACCENT_INK: Color32 = Color32::from_rgb(17, 19, 23);
pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(54, 39, 18, 255);

pub const STATUS_OK: Color32 = Color32::from_rgb(68, 189, 118);
pub const STATUS_WARN: Color32 = Color32::from_rgb(224, 159, 62);
pub const STATUS_ERR: Color32 = Color32::from_rgb(224, 82, 82);

pub fn install(ctx: &egui::Context) {
    // Load font bawaan Windows (Segoe UI untuk UI, Consolas untuk angka/ramp)
    let mut fonts = FontDefinitions::default();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert("segoe".to_owned(), FontData::from_owned(bytes).into());
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe".to_owned());
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts.font_data.insert("consolas".to_owned(), FontData::from_owned(bytes).into());
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "consolas".to_owned());
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::ThemePreference::Dark);

    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        s.spacing.interact_size = Vec2::new(36.0, 24.0);
        s.spacing.slider_width = 150.0;
        s.spacing.window_margin = Margin::same(10);

        let v = &mut s.visuals;
        v.dark_mode = true;
        v.panel_fill = BG_PANEL;
        v.window_fill = BG_PANEL;
        v.faint_bg_color = BG_ELEVATED;
        v.extreme_bg_color = BG_VOID;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_corner_radius = CornerRadius::same(6);
        v.menu_corner_radius = CornerRadius::same(4);
        v.override_text_color = None;
        v.selection.bg_fill = ACCENT_SOFT;
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;

        v.widgets.noninteractive.bg_fill = BG_PANEL;
        v.widgets.noninteractive.weak_bg_fill = BG_PANEL;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);
        v.widgets.noninteractive.corner_radius = CornerRadius::same(4);

        v.widgets.inactive.bg_fill = BG_ELEVATED;
        v.widgets.inactive.weak_bg_fill = BG_ELEVATED;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
        v.widgets.inactive.corner_radius = CornerRadius::same(4);

        v.widgets.hovered.bg_fill = BG_HOVER;
        v.widgets.hovered.weak_bg_fill = BG_HOVER;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
        v.widgets.hovered.corner_radius = CornerRadius::same(4);

        v.widgets.active.bg_fill = BG_ACTIVE;
        v.widgets.active.weak_bg_fill = BG_ACTIVE;
        v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
        v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        v.widgets.active.corner_radius = CornerRadius::same(4);

        v.widgets.open.bg_fill = BG_HOVER;
        v.widgets.open.weak_bg_fill = BG_HOVER;
        v.widgets.open.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
        v.widgets.open.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
        v.widgets.open.corner_radius = CornerRadius::same(4);
    });
}

/// Hairline horizontal divider antar grup kontrol (tanpa nested card)
pub fn divider(ui: &mut egui::Ui) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, BORDER);
    ui.add_space(8.0);
}

/// Label judul grup di inspector
pub fn section_title(ui: &mut egui::Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .size(11.0)
            .strong()
            .color(TEXT_MUTED),
    );
    ui.add_space(3.0);
}

/// Tombol aksi utama (amber solid + teks gelap kontras tinggi)
pub fn primary_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        egui::RichText::new(label).size(12.5).strong().color(ACCENT_INK),
    )
    .fill(ACCENT)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(4))
    .min_size(Vec2::new(0.0, 26.0));
    let resp = ui.add(btn);
    if resp.hovered() && resp.enabled() {
        ui.painter().rect_filled(resp.rect, CornerRadius::same(4), ACCENT_HOVER);
        ui.painter().text(
            resp.rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.5),
            ACCENT_INK,
        );
    }
    resp
}

/// Tombol chip segmen datar untuk pilihan mode/preset
pub fn chip_button(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let fill = if selected { ACCENT_SOFT } else { BG_ELEVATED };
    let stroke = if selected { Stroke::new(1.0, ACCENT) } else { Stroke::new(1.0, BORDER) };
    let fg = if selected { ACCENT_HOVER } else { TEXT_SECONDARY };
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(11.5).color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(4))
            .min_size(Vec2::new(0.0, 23.0)),
    )
}

/// Slider rapi dengan readout monospace rata kanan
pub fn slider_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    decimals: usize,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(12.0).color(TEXT_SECONDARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let txt = format!("{value:.decimals$}{suffix}");
            ui.label(egui::RichText::new(txt).monospace().size(11.5).color(TEXT_PRIMARY));
        });
    });
    ui.add_space(-2.0);
    let resp = ui.add_sized(
        [ui.available_width(), 18.0],
        egui::Slider::new(value, range).show_value(false),
    );
    if resp.changed() {
        changed = true;
    }
    ui.add_space(3.0);
    changed
}

pub fn slider_row_u32(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(12.0).color(TEXT_SECONDARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let txt = format!("{value}{suffix}");
            ui.label(egui::RichText::new(txt).monospace().size(11.5).color(TEXT_PRIMARY));
        });
    });
    ui.add_space(-2.0);
    let resp = ui.add_sized(
        [ui.available_width(), 18.0],
        egui::Slider::new(value, range).show_value(false),
    );
    if resp.changed() {
        changed = true;
    }
    ui.add_space(3.0);
    changed
}
