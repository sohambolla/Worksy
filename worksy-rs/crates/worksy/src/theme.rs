//! The one token layer (#57): every colour, line width and shadow the app draws comes from
//! here. Four Catppuccin flavours, with the official palette values hard-coded
//! (github.com/catppuccin/palette, `palette.json`), a rune-kit [`Kit`] built from each, and the
//! app's own [`Tokens`] on top: table lines, the selected row, day shades, status colours and the
//! soft-depth shadow pairs.

use rune::color::hex;
use rune::{Anim, Color, Curve, Easing, Family, Shadow};
use rune_kit::{ButtonMetrics, FieldMetrics, Kit, Radius, StateColors, Type};
pub use worksy_core::Theme;

/// One flavour's 26 colours, named as Catppuccin names them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub rosewater: Color,
    pub flamingo: Color,
    pub pink: Color,
    pub mauve: Color,
    pub red: Color,
    pub maroon: Color,
    pub peach: Color,
    pub yellow: Color,
    pub green: Color,
    pub teal: Color,
    pub sky: Color,
    pub sapphire: Color,
    pub blue: Color,
    pub lavender: Color,
    pub text: Color,
    pub subtext1: Color,
    pub subtext0: Color,
    pub overlay2: Color,
    pub overlay1: Color,
    pub overlay0: Color,
    pub surface2: Color,
    pub surface1: Color,
    pub surface0: Color,
    pub base: Color,
    pub mantle: Color,
    pub crust: Color,
}

/// `palette.json`'s hex values, in its order (rosewater to crust).
const LATTE: [&str; 26] = [
    "#dc8a78", "#dd7878", "#ea76cb", "#8839ef", "#d20f39", "#e64553", "#fe640b", "#df8e1d",
    "#40a02b", "#179299", "#04a5e5", "#209fb5", "#1e66f5", "#7287fd", "#4c4f69", "#5c5f77",
    "#6c6f85", "#7c7f93", "#8c8fa1", "#9ca0b0", "#acb0be", "#bcc0cc", "#ccd0da", "#eff1f5",
    "#e6e9ef", "#dce0e8",
];
const FRAPPE: [&str; 26] = [
    "#f2d5cf", "#eebebe", "#f4b8e4", "#ca9ee6", "#e78284", "#ea999c", "#ef9f76", "#e5c890",
    "#a6d189", "#81c8be", "#99d1db", "#85c1dc", "#8caaee", "#babbf1", "#c6d0f5", "#b5bfe2",
    "#a5adce", "#949cbb", "#838ba7", "#737994", "#626880", "#51576d", "#414559", "#303446",
    "#292c3c", "#232634",
];
const MACCHIATO: [&str; 26] = [
    "#f4dbd6", "#f0c6c6", "#f5bde6", "#c6a0f6", "#ed8796", "#ee99a0", "#f5a97f", "#eed49f",
    "#a6da95", "#8bd5ca", "#91d7e3", "#7dc4e4", "#8aadf4", "#b7bdf8", "#cad3f5", "#b8c0e0",
    "#a5adcb", "#939ab7", "#8087a2", "#6e738d", "#5b6078", "#494d64", "#363a4f", "#24273a",
    "#1e2030", "#181926",
];
const MOCHA: [&str; 26] = [
    "#f5e0dc", "#f2cdcd", "#f5c2e7", "#cba6f7", "#f38ba8", "#eba0ac", "#fab387", "#f9e2af",
    "#a6e3a1", "#94e2d5", "#89dceb", "#74c7ec", "#89b4fa", "#b4befe", "#cdd6f4", "#bac2de",
    "#a6adc8", "#9399b2", "#7f849c", "#6c7086", "#585b70", "#45475a", "#313244", "#1e1e2e",
    "#181825", "#11111b",
];

pub fn palette(theme: Theme) -> Palette {
    let h = match theme {
        Theme::Latte => LATTE,
        Theme::Frappe => FRAPPE,
        Theme::Macchiato => MACCHIATO,
        Theme::Mocha => MOCHA,
    }
    .map(|s| hex(s).expect("a palette hex"));
    Palette {
        rosewater: h[0],
        flamingo: h[1],
        pink: h[2],
        mauve: h[3],
        red: h[4],
        maroon: h[5],
        peach: h[6],
        yellow: h[7],
        green: h[8],
        teal: h[9],
        sky: h[10],
        sapphire: h[11],
        blue: h[12],
        lavender: h[13],
        text: h[14],
        subtext1: h[15],
        subtext0: h[16],
        overlay2: h[17],
        overlay1: h[18],
        overlay0: h[19],
        surface2: h[20],
        surface1: h[21],
        surface0: h[22],
        base: h[23],
        mantle: h[24],
        crust: h[25],
    }
}

/// `c` in OKLCH with its chroma scaled by `k`: the same hue, more saturated.
fn saturate(c: Color, k: f32) -> Color {
    let [l, a, b, alpha] = c.to_oklab();
    Color::from_oklab([l, a * k, b * k, alpha])
}

/// The colours the app draws with. The dark flavours keep their own backgrounds and surfaces,
/// but their text, accent and status colours are raised to Tokyo Night's brightness (its
/// values where Catppuccin's look washed out next to them, else Catppuccin's hue more
/// saturated). Latte is Catppuccin's as is.
pub fn colours(theme: Theme) -> Palette {
    let p = palette(theme);
    if theme == Theme::Latte {
        return p;
    }
    let tn = |s: &str| hex(s).expect("a Tokyo Night hex");
    Palette {
        text: tn("#c0caf5"),
        subtext1: tn("#a9b1d6"),
        blue: tn("#7aa2f7"),
        green: tn("#9ece6a"),
        // On site stays green-blue and HDPL cyan, so the two read apart.
        teal: saturate(p.teal, 1.6),
        sapphire: tn("#0db9d7"),
        mauve: tn("#bb9af7"),
        lavender: tn("#ad8ee6"),
        red: tn("#f7768e"),
        peach: tn("#ff9e64"),
        yellow: tn("#e0af68"),
        pink: saturate(p.pink, 2.2),
        ..p
    }
}

/// The one font family embedded in the binary and used for every text style (#99).
pub const FONT_FAMILY: &str = "JetBrainsMono Nerd Font Propo";

/// The flavour's name as the picker shows it.
pub fn name(theme: Option<Theme>) -> &'static str {
    match theme {
        None => "System",
        Some(Theme::Mocha) => "Mocha",
        Some(Theme::Macchiato) => "Macchiato",
        Some(Theme::Frappe) => "Frappé",
        Some(Theme::Latte) => "Latte",
    }
}

/// `t` of the way from `a` to `b` in OKLab: an opaque blend, so text contrast on it is exact.
fn mix(a: Color, b: Color, t: f32) -> Color {
    let (a, b) = (a.to_oklab(), b.to_oklab());
    Color::from_oklab(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
}

/// `c` with its OKLab lightness moved by `dl`.
fn lighten(c: Color, dl: f32) -> Color {
    let [l, a, b, alpha] = c.to_oklab();
    Color::from_oklab([(l + dl).clamp(0.0, 1.0), a, b, alpha])
}

/// One flavour's soft-depth tuning, set by eye: how far the highlight and the shade step from
/// the base colour (OKLab lightness), how opaque each is, and the larger and smaller offsets.
struct Depth {
    light: f32,
    light_alpha: f32,
    dark: f32,
    dark_alpha: f32,
    /// Panels: offset and blur.
    far: (f32, f32),
    /// Buttons and fields: offset and blur.
    near: (f32, f32),
}

fn depth(theme: Theme) -> Depth {
    match theme {
        // On dark flavours the highlight stays subtle and the shade goes deep.
        Theme::Mocha => Depth {
            light: 0.07,
            light_alpha: 0.55,
            dark: -0.12,
            dark_alpha: 0.9,
            far: (5.0, 12.0),
            near: (2.0, 5.0),
        },
        Theme::Macchiato => Depth {
            light: 0.07,
            light_alpha: 0.5,
            dark: -0.12,
            dark_alpha: 0.85,
            far: (5.0, 12.0),
            near: (2.0, 5.0),
        },
        Theme::Frappe => Depth {
            light: 0.07,
            light_alpha: 0.45,
            dark: -0.13,
            dark_alpha: 0.8,
            far: (5.0, 12.0),
            near: (2.0, 5.0),
        },
        // Latte: a white highlight and a soft grey shade.
        Theme::Latte => Depth {
            light: 0.08,
            light_alpha: 1.0,
            dark: -0.14,
            dark_alpha: 0.7,
            far: (5.0, 12.0),
            near: (2.0, 5.0),
        },
    }
}

/// The status colours, by name: one Catppuccin colour each, the same in the day view, the
/// grid and the dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Present,
    OnSite,
    HalfDay,
    PaidLeave,
    HalfDayPl,
    CompOff,
    HalfDayCo,
    WeeklyOff,
    Holiday,
    Absent,
    LossOfPay,
    Unmarked,
}

impl Tone {
    #[cfg(test)]
    pub const ALL: [Tone; 12] = [
        Tone::Present,
        Tone::OnSite,
        Tone::HalfDay,
        Tone::PaidLeave,
        Tone::HalfDayPl,
        Tone::CompOff,
        Tone::HalfDayCo,
        Tone::WeeklyOff,
        Tone::Holiday,
        Tone::Absent,
        Tone::LossOfPay,
        Tone::Unmarked,
    ];
}

/// No fill: a working day's column, the rows' own selection layer.
pub const NONE: Color = Color::TRANSPARENT;

/// Table and panel line width, in points (zoom scales it).
pub const LINE: f32 = 2.0;
/// The rule under a table's header.
pub const HEADER_RULE: f32 = 3.0;
/// A panel's corner radius.
pub const PANEL_RADIUS: f32 = 16.0;
/// The gap between a panel and its footer of file actions on the page under it (#117): clear
/// of the panel's raised shadow.
pub const PANEL_FOOTER_GAP: f32 = 16.0;

/// The app's tokens on top of the kit's.
#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    pub theme: Theme,
    /// [`colours`]: the flavour's palette as drawn.
    pub p: Palette,
    /// Primary buttons, the focus ring, the selected row and accent text.
    pub accent: Color,
    /// The page and panels.
    pub page: Color,
    /// The sidebar.
    pub sidebar: Color,
    /// Table, panel and control edges.
    pub border: Color,
    /// The rule between table rows.
    pub divider: Color,
    /// The rule under a table's header.
    pub header_rule: Color,
    pub row: Color,
    /// Every other table row.
    pub stripe: Color,
    pub header_bg: Color,
    pub selected: Color,
    /// A weekly-off or holiday column in a day grid.
    pub off_day: Color,
    /// Today's column in a day grid.
    pub today: Color,
    /// The highlight (top left) and shade (bottom right) of the soft-depth pair.
    pub light: Color,
    pub shade: Color,
    far: (f32, f32),
    near: (f32, f32),
}

impl Tokens {
    fn pair(&self, (off, blur): (f32, f32), inset: bool) -> [Shadow; 2] {
        let s = |d: f32, color| Shadow {
            x: d,
            y: d,
            blur,
            color,
            inset,
            ..Shadow::default()
        };
        if inset {
            // Pressed in: the shade falls inside the top left edge.
            [s(off, self.shade), s(-off, self.light)]
        } else {
            [s(-off, self.light), s(off, self.shade)]
        }
    }

    /// Panels and cards.
    pub fn raised(&self) -> [Shadow; 2] {
        self.pair(self.far, false)
    }

    /// Buttons and the sidebar's active item.
    pub fn raised_small(&self) -> [Shadow; 2] {
        self.pair(self.near, false)
    }

    /// Fields, pressed buttons and selected segments.
    pub fn inset(&self) -> [Shadow; 2] {
        self.pair((self.near.0 * 0.75, self.near.1), true)
    }

    /// `under` tinted as the selected row is: the monthly grid's crosshair over a cell's own
    /// fill (#78). Opaque, so text contrast on it is exact and no renderer's blending changes it.
    pub fn select(&self, under: Color) -> Color {
        mix(under, self.accent, SELECTED)
    }

    /// The crosshair's selected cell over `under`: tinted further than [`Self::select`].
    pub fn cross(&self, under: Color) -> Color {
        mix(under, self.accent, CROSS)
    }

    /// A status's own colour (dots and swatches).
    pub fn hue(&self, tone: Tone) -> Color {
        let p = &self.p;
        match tone {
            Tone::Present => p.green,
            Tone::OnSite => p.teal,
            Tone::HalfDay => p.peach,
            Tone::PaidLeave => p.blue,
            Tone::HalfDayPl => p.sapphire,
            Tone::CompOff => p.mauve,
            Tone::HalfDayCo => p.lavender,
            Tone::WeeklyOff => p.overlay2,
            Tone::Holiday => p.pink,
            Tone::Absent | Tone::LossOfPay => p.red,
            Tone::Unmarked => p.yellow,
        }
    }

    /// A status chip's fill and ink. Dark flavours fill it with the status's own colour and
    /// write in crust, the darkest; Latte keeps a pastel tint under its text colour.
    pub fn chip(&self, tone: Tone) -> (Color, Color) {
        if self.theme == Theme::Latte {
            (mix(self.p.base, self.hue(tone), 0.3), self.p.text)
        } else {
            (self.hue(tone), self.p.crust)
        }
    }
}

/// How far the selected row (and the grid's selected column) is tinted towards the accent.
const SELECTED: f32 = 0.3;
/// How far the monthly grid's selected cell is.
const CROSS: f32 = 0.5;

pub fn tokens_of(theme: Theme) -> Tokens {
    let p = colours(theme);
    let d = depth(theme);
    let dark = theme != Theme::Latte;
    let accent = if dark { p.blue } else { p.mauve };
    Tokens {
        theme,
        p,
        accent,
        page: p.base,
        sidebar: p.mantle,
        border: if dark { p.overlay1 } else { p.overlay0 },
        divider: p.overlay0,
        header_rule: p.overlay2,
        row: p.base,
        stripe: mix(p.base, p.mantle, 0.4),
        header_bg: p.mantle,
        selected: mix(p.base, accent, SELECTED),
        off_day: mix(p.base, p.overlay1, 0.14),
        today: mix(p.base, p.yellow, 0.16),
        light: lighten(p.base, d.light).alpha(d.light_alpha),
        shade: lighten(p.base, d.dark).alpha(d.dark_alpha),
        far: d.far,
        near: d.near,
    }
}

/// The kit's flavour: the one whose base its page is.
pub fn theme_of(k: &Kit) -> Theme {
    Theme::ALL
        .into_iter()
        .find(|&t| palette(t).base == k.c.page)
        .unwrap_or_default()
}

/// The app's tokens for the kit's flavour.
pub fn tokens(k: &Kit) -> Tokens {
    tokens_of(theme_of(k))
}

/// The kit with its primary button in green, for the step that goes ahead (#81). Latte's green
/// is darkened until the button's text reaches 4.5:1 on it.
pub fn go(k: &Kit) -> Kit {
    let t = tokens(k);
    let mut go = k.clone();
    go.c.bg_contrast = match t.theme {
        Theme::Latte => lighten(t.p.green, -0.12),
        _ => t.p.green,
    };
    go
}

/// The rune-kit tokens for a flavour: its surfaces, text and accent; raised buttons and
/// inset fields; pill buttons; an offset 2.5 point focus ring; a 150 ms press.
pub fn kit(theme: Theme) -> Kit {
    let t = tokens_of(theme);
    let p = t.p;
    let dark = theme != Theme::Latte;
    let mut k = Kit::neutral(dark);
    let state = |hue: Color| StateColors {
        bg: mix(p.base, hue, 0.26),
        fg: hue,
        border: mix(p.base, hue, 0.5),
        icon: hue,
    };
    let c = &mut k.c;
    c.page = p.base;
    // Fields, selects, table headers and the selected segment sit in mantle: sunk below the page.
    c.bg_base = p.mantle;
    c.bg_deep = p.crust;
    // Dialogs, toasts and popovers float in base.
    c.layer_01 = p.base;
    c.layer_02 = p.surface0;
    c.layer_03 = p.surface1;
    c.layer_04 = p.surface2;
    c.bg_inverse = p.text;
    c.bg_contrast = t.accent;
    c.bg_button_neutral = p.base;
    c.bg_icon_button_contrast = t.accent;
    c.bg_accent = t.accent;
    c.submit_highlight = NONE;
    c.submit_fg = p.base;
    c.submit_icon = p.base;
    c.text_base = p.text;
    // subtext1 keeps 4.5:1 on base and mantle in every flavour; subtext0 doesn't in Latte.
    c.text_muted = p.subtext1;
    c.text_faint = p.subtext1;
    c.text_inverse = p.base;
    c.text_contrast = p.base;
    c.text_accent = t.accent;
    c.icon_base = p.text;
    c.icon_muted = p.subtext1;
    c.icon_faint = p.overlay2;
    c.icon_inverse = p.base;
    c.icon_contrast = p.base;
    c.icon_accent = t.accent;
    c.border_muted = p.surface0;
    c.border_base = p.surface1;
    c.border_strong = p.surface2;
    c.border_focus = t.accent;
    c.hover = p.text.alpha(if dark { 0.06 } else { 0.05 });
    c.pressed = t.shade.alpha(0.35);
    c.contrast_hover = p.base.alpha(0.12);
    c.contrast_pressed = t.shade.alpha(0.3);
    c.scrim = p.crust.alpha(0.6);
    c.knob = p.text;
    c.knob_on = p.base;
    c.success = state(p.green);
    // Latte's peach is too bright for text on layer_01; darken it to keep >= 4.5:1.
    let warning = if dark {
        p.peach
    } else {
        lighten(p.peach, -0.16)
    };
    c.warning = state(warning);
    c.danger = state(p.red);
    c.info = state(p.blue);
    c.surface_base = p.surface0;
    c.surface_weak = p.mantle;
    c.surface_hover = c.hover;
    c.surface_raised = p.base;
    c.surface_raised_base = p.base;
    c.surface_raised_hover = p.surface0;
    c.surface_float = p.text;
    c.surface_disabled = p.surface0;
    c.border_weak = t.border;
    c.border_hover = p.overlay0;
    c.border_active = t.accent;
    c.border_disabled = p.surface1;
    c.text_strong = p.text;
    c.text_weak = p.subtext1;
    c.text_invert_strong = p.base;
    c.icon_weaker = p.overlay2;
    c.std_border = t.border;
    c.std_icon = p.subtext1;
    c.std_icon_invert = p.base;
    c.std_icon_strong = p.text;
    c.std_text = p.text;
    let ring = |w: f32| Shadow {
        spread: w,
        color: t.border,
        ..Shadow::default()
    };
    let drop = |y: f32, blur: f32| Shadow {
        y,
        blur,
        color: t.shade,
        ..Shadow::default()
    };
    let e = &mut k.elevation;
    e.raised = t.raised().to_vec();
    e.floating = vec![drop(6.0, 16.0), ring(LINE)];
    e.overlay = vec![drop(10.0, 28.0), ring(LINE)];
    // CSS order: the first layer paints on top, so the edge ring comes first.
    e.button_neutral = [ring(1.0)].into_iter().chain(t.raised_small()).collect();
    e.button_contrast = t.raised_small().to_vec();
    e.elements = vec![ring(1.0)];
    e.md = vec![drop(4.0, 10.0)];
    e.knob = vec![drop(1.0, 3.0)];
    k.elevation = k.elevation.clone().with_input(
        [ring(LINE)]
            .into_iter()
            .chain(t.inset())
            .collect::<Vec<_>>(),
    );
    k.radius = Radius {
        xs: 4.0,
        sm: 8.0,
        md: 10.0,
        lg: 14.0,
        xl: 18.0,
    };
    // A short ease into and out of the pressed look; Rune drops it under Reduce Motion.
    let press = Curve::tween(0.15, Easing::EASE_OUT);
    k.motion = k
        .motion
        .press_motion(press, press)
        .hover_motion(Anim::INSTANT, motion::exit());
    k.motion.control = motion::MOVE;
    k.motion.overlay = motion::MOVE;
    k.motion.disclosure = motion::MOVE;
    // Buttons are pills.
    let mut buttons = ButtonMetrics::kit(&k);
    for m in [
        &mut buttons.mini,
        &mut buttons.small,
        &mut buttons.regular,
        &mut buttons.large,
        &mut buttons.extra_large,
    ] {
        m.radius = m.height / 2.0;
    }
    k.metrics.button = Some(buttons);
    k.metrics.field = Some(FieldMetrics {
        focus_width: 2.5,
        focus_offset: 2.0,
        ..FieldMetrics::kit(&k)
    });
    k.metrics.divider_thickness = Some(LINE);
    let font = Family::Named(FONT_FAMILY);
    k.ty = Type {
        ui: k.ty.ui.family(font),
        ui_medium: k.ty.ui_medium.family(font),
        ui_compact: k.ty.ui_compact.family(font),
        small: k.ty.small.family(font),
        small_medium: k.ty.small_medium.family(font),
        body: k.ty.body.family(font),
        body_medium: k.ty.body_medium.family(font),
        text_small: k.ty.text_small.family(font),
        text_small_medium: k.ty.text_small_medium.family(font),
        text_xsmall: k.ty.text_xsmall.family(font),
        text_xsmall_medium: k.ty.text_xsmall_medium.family(font),
        mono: k.ty.mono.family(font),
    };
    k
}

/// Motion (#65): short enough never to hold up the keyboard, and all of it off under Reduce
/// Motion. Nothing but the dashboard's count-up runs longer than [`motion::MAX`].
pub mod motion {
    use rune::{Anim, Beat, Curve, Easing, Sequence, Spring};

    /// The longest anything moves, in seconds: the motion tests hold every animation but the
    /// dashboard's count-up to it.
    #[cfg(test)]
    pub const MAX: f64 = 0.2;
    /// Layout and colour changes.
    pub const MOVE: Spring = Spring::new(0.12, 0.0);
    /// The dashboard's KPI count-up and attendance bar fill on its first load after a sign-in,
    /// in seconds: slow enough to see settle (#84). The one motion past 200 ms. It runs on app
    /// state, so keys act at once.
    pub const COUNT: f64 = 0.9;

    /// How much of a count-up `t` of the way through (0 to 1) shows.
    pub fn count(t: f32) -> f32 {
        Easing::EASE_OUT.eval(t.clamp(0.0, 1.0))
    }

    /// How a closing dialog or toast fades.
    pub fn exit() -> Anim {
        Curve::tween(0.12, Easing::EASE_IN).into()
    }

    /// The selection highlight sliding to the next row.
    pub fn slide() -> Anim {
        Curve::tween(0.12, Easing::EASE_OUT).into()
    }

    const POP: &[Beat] = &[
        Beat::new(0.0).opacity(0.0).scale(0.96),
        Beat::new(0.18).easing(Easing::cubic(0.34, 1.4, 0.64, 1.0)),
    ];
    /// A dialog springing in: up from 96% with a slight overshoot.
    pub fn pop() -> Sequence {
        Sequence::new(POP)
    }

    const FADE: &[Beat] = &[
        Beat::new(0.0).opacity(0.0),
        Beat::new(0.16).easing(Easing::EASE_OUT),
    ];
    /// The dimmed backdrop behind a dialog.
    pub fn fade() -> Sequence {
        Sequence::new(FADE)
    }

    const RISE: &[Beat] = &[
        Beat::new(0.0).opacity(0.0).translate(0.0, 6.0),
        Beat::new(0.14).easing(Easing::EASE_OUT),
    ];
    /// A new page under the sidebar: a short fade up.
    pub fn rise() -> Sequence {
        Sequence::new(RISE)
    }

    const SLIDE_IN: &[Beat] = &[
        Beat::new(0.0).opacity(0.0).translate(0.0, 16.0),
        Beat::new(0.18).easing(Easing::EASE_OUT),
    ];
    /// A toast sliding up into its corner.
    pub fn slide_in() -> Sequence {
        Sequence::new(SLIDE_IN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far apart two colours look: their distance in OKLab.
    fn apart(a: Color, b: Color) -> f32 {
        let (a, b) = (a.to_oklab(), b.to_oklab());
        (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()
    }

    /// #78: on a plain or striped row, in a plain, weekly-off/holiday or today column, each
    /// part of the monthly grid's crosshair (the selected row, the selected column and their
    /// intersection) looks apart from every day shade, and the intersection from the rest of
    /// the crosshair, in every flavour.
    #[test]
    fn crosshair_stands_apart_from_day_shades() {
        // A clear step: about three times the smallest difference OKLab can show.
        const MIN: f32 = 0.06;
        let mut failures = Vec::new();
        for theme in Theme::ALL {
            let t = tokens_of(theme);
            for (row_name, bg) in [("row", t.row), ("stripe", t.stripe)] {
                let shades = [("plain", bg), ("off day", t.off_day), ("today", t.today)];
                for (name, cell) in shades {
                    // As the grid draws them: a plain cell shows the row's band.
                    let row = if cell == bg {
                        t.selected
                    } else {
                        t.select(cell)
                    };
                    let (column, cross) = (t.select(cell), t.cross(cell));
                    let mut pairs: Vec<_> = [("row", row), ("column", column), ("cross", cross)]
                        .into_iter()
                        .flat_map(|part| shades.map(|other| (part, other)))
                        .collect();
                    pairs.push((("cross", cross), ("row", row)));
                    pairs.push((("cross", cross), ("column", column)));
                    for ((part, a), (other, b)) in pairs {
                        let d = apart(a, b);
                        if d < MIN {
                            failures.push(format!(
                                "{theme:?} {row_name}, {name} column: {part} vs {other} is {d:.3}"
                            ));
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (a.luminance(), b.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Every text token on every surface it is drawn on reaches WCAG AA (4.5:1), in every
    /// flavour.
    #[test]
    fn text_meets_aa_on_its_surfaces() {
        let mut failures = Vec::new();
        for theme in Theme::ALL {
            let k = kit(theme);
            let t = tokens(&k);
            let c = &k.c;
            let mut pairs = vec![
                ("text", c.text_base, "page", t.page),
                ("text", c.text_base, "sidebar", t.sidebar),
                ("text", c.text_base, "field", c.bg_base),
                ("text", c.text_base, "dialog", c.layer_01),
                ("text", c.text_base, "stripe", t.stripe),
                ("text", c.text_base, "header", t.header_bg),
                ("text", c.text_base, "selected", t.selected),
                ("text", c.text_base, "today", t.today),
                ("text", c.text_base, "off day", t.off_day),
                // A day header under the crosshair, shaded or not (#114).
                ("text", c.text_base, "tinted header", t.select(t.row)),
                ("muted", c.text_muted, "page", t.page),
                ("muted", c.text_muted, "sidebar", t.sidebar),
                ("muted", c.text_muted, "field", c.bg_base),
                ("muted", c.text_muted, "stripe", t.stripe),
                ("faint", c.text_faint, "field", c.bg_base),
                ("accent", c.text_accent, "page", t.page),
                ("danger", c.danger.fg, "page", t.page),
                ("danger", c.danger.fg, "stripe", t.stripe),
                ("danger", c.danger.fg, "dialog", c.layer_01),
                ("warning", c.warning.fg, "page", t.page),
                ("warning", c.warning.fg, "stripe", t.stripe),
                ("warning", c.warning.fg, "dialog", c.layer_01),
                ("tooltip", c.text_invert_strong, "tooltip", c.surface_float),
                ("primary", c.text_contrast, "primary", c.bg_contrast),
                ("danger chip", c.text_base, "danger chip", c.danger.bg),
                ("warning chip", c.text_base, "warning chip", c.warning.bg),
                ("go", c.text_contrast, "go", go(&k).c.bg_contrast),
            ];
            for tone in Tone::ALL {
                let (fill, ink) = t.chip(tone);
                pairs.push(("chip ink", ink, "status chip", fill));
            }
            for (ink_name, ink, bg_name, bg) in pairs {
                let r = contrast(ink, bg);
                if r < 4.5 {
                    failures.push(format!("{theme:?}: {ink_name} on {bg_name} is {r:.2}"));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn a_kit_knows_its_flavour() {
        for theme in Theme::ALL {
            assert_eq!(theme_of(&kit(theme)), theme);
        }
    }

    /// The official values, spot-checked against palette.json.
    #[test]
    fn palettes_are_catppuccins() {
        assert_eq!(palette(Theme::Mocha).base, hex("#1e1e2e").unwrap());
        assert_eq!(palette(Theme::Macchiato).mauve, hex("#c6a0f6").unwrap());
        assert_eq!(palette(Theme::Frappe).crust, hex("#232634").unwrap());
        assert_eq!(palette(Theme::Latte).text, hex("#4c4f69").unwrap());
    }

    #[test]
    fn every_type_token_uses_embedded_font() {
        for theme in Theme::ALL {
            let k = kit(theme);
            let want = Family::Named(FONT_FAMILY);
            for (name, style) in [
                ("ui", k.ty.ui),
                ("ui_medium", k.ty.ui_medium),
                ("ui_compact", k.ty.ui_compact),
                ("small", k.ty.small),
                ("small_medium", k.ty.small_medium),
                ("body", k.ty.body),
                ("body_medium", k.ty.body_medium),
                ("text_small", k.ty.text_small),
                ("text_small_medium", k.ty.text_small_medium),
                ("text_xsmall", k.ty.text_xsmall),
                ("text_xsmall_medium", k.ty.text_xsmall_medium),
                ("mono", k.ty.mono),
                ("caption", k.ty.caption()),
            ] {
                assert_eq!(
                    style.family, want,
                    "{theme:?}: ty.{name} uses {:?}, expected {want:?}",
                    style.family
                );
            }
        }
    }
}
