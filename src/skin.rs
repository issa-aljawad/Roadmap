//! Makes Windows' controls (buttons, text boxes, menus, tips and dialogs) look like the
//! theme, with styles written in XAML and added to the app's resources.
//!
//! A control takes its style when it first appears, so what's on screen is made again
//! after a change of theme.

use crate::gfx::{Rgb, mix};
use crate::theme::{Palette, Theme};
use crate::xaml;
use std::cell::RefCell;
use std::fmt::Write;

/// What the next text box to appear is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Box {
    /// A box with an edge, in a panel or dialog.
    Field,
    /// Text being edited on a card filled with `on`; a title's is strong.
    Card { ink: Rgb, on: Rgb, strong: bool },
}

thread_local! {
    /// The theme and the kind of text box the app's resources are set for.
    static SET: RefCell<Option<(Theme, Box)>> = const { RefCell::new(None) };
}

fn hex((r, g, b): Rgb, a: f64) -> String {
    let byte = |v: f64| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        byte(a),
        byte(r),
        byte(g),
        byte(b)
    )
}

/// The theme's font as XAML names it: the file beside the program, or Windows' own when
/// it's missing.
pub fn font(t: Theme, strong: bool) -> String {
    format!(
        "ms-appx:///fonts/{}{}.ttf#{}, Segoe UI Variable Text",
        t.id(),
        if strong { "-strong" } else { "" },
        t.font()
    )
}

const HEAD: &str = "<ResourceDictionary \
    xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation' \
    xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'>";

/// Sets the app's resources for theme `p` and text boxes of kind `b`, when they aren't yet.
pub fn set(p: &Palette, b: Box) {
    let old = SET.with(|s| s.replace(Some((p.theme, b))));
    if old == Some((p.theme, b)) {
        return;
    }
    let done = || -> windows_core::Result<()> {
        let all = xaml::dictionaries()?;
        let boxes = xaml::read(&text_box(p, b))?;
        match old {
            None => {
                all.Append(&xaml::read(&controls(p))?)?;
                all.Append(&boxes)?;
            }
            Some((theme, _)) => {
                let n = all.Size()?;
                all.SetAt(n - 1, &boxes)?;
                if theme != p.theme {
                    all.SetAt(n - 2, &xaml::read(&controls(p))?)?;
                }
            }
        }
        Ok(())
    };
    if let Err(e) = done() {
        eprintln!("The theme’s controls couldn’t be set: {e:?}");
    }
}

/// A button: `key` is the style's name, or none for every button without one.
struct Button<'a> {
    key: &'a str,
    fill: String,
    ink: Rgb,
    edge: Option<(Rgb, f64)>,
    /// Put over it while it's pointed at, and while it's held down.
    over: String,
    down: String,
}

fn button(out: &mut String, p: &Palette, b: &Button) {
    let key = if b.key.is_empty() {
        String::new()
    } else {
        format!("x:Key='{}' ", b.key)
    };
    let (edge, w) = b
        .edge
        .map_or(("Transparent".into(), 0.0), |(c, w)| (hex(c, 1.0), w));
    let _ = write!(
        out,
        "<Style {key}TargetType='Button'>\
<Setter Property='Background' Value='{fill}'/>\
<Setter Property='Foreground' Value='{ink}'/>\
<Setter Property='BorderBrush' Value='{edge}'/>\
<Setter Property='BorderThickness' Value='{w}'/>\
<Setter Property='CornerRadius' Value='{r}'/>\
<Setter Property='Padding' Value='14,0'/>\
<Setter Property='MinHeight' Value='34'/>\
<Setter Property='FontFamily' Value='{font}'/>\
<Setter Property='FontSize' Value='{size}'/>\
<Setter Property='HorizontalAlignment' Value='Left'/>\
<Setter Property='VerticalAlignment' Value='Center'/>\
<Setter Property='UseSystemFocusVisuals' Value='True'/>\
<Setter Property='FocusVisualPrimaryBrush' Value='{focus}'/>\
<Setter Property='FocusVisualSecondaryBrush' Value='Transparent'/>\
<Setter Property='FocusVisualMargin' Value='-1'/>\
<Setter Property='Template'><Setter.Value><ControlTemplate TargetType='Button'>\
<Grid Background='{{TemplateBinding Background}}' CornerRadius='{{TemplateBinding CornerRadius}}' \
BorderBrush='{{TemplateBinding BorderBrush}}' BorderThickness='{{TemplateBinding BorderThickness}}'>\
<Border x:Name='Over' Background='{over}' Opacity='0'/>\
<ContentPresenter x:Name='ContentPresenter' Content='{{TemplateBinding Content}}' \
ContentTemplate='{{TemplateBinding ContentTemplate}}' Foreground='{{TemplateBinding Foreground}}' \
Padding='{{TemplateBinding Padding}}' \
HorizontalContentAlignment='{{TemplateBinding HorizontalContentAlignment}}' \
VerticalContentAlignment='{{TemplateBinding VerticalContentAlignment}}' \
AutomationProperties.AccessibilityView='Raw'/>\
<VisualStateManager.VisualStateGroups><VisualStateGroup x:Name='CommonStates'>\
<VisualState x:Name='Normal'/>\
<VisualState x:Name='PointerOver'><VisualState.Setters><Setter Target='Over.Opacity' Value='1'/></VisualState.Setters></VisualState>\
<VisualState x:Name='Pressed'><VisualState.Setters><Setter Target='Over.Opacity' Value='1'/>\
<Setter Target='Over.Background' Value='{down}'/></VisualState.Setters></VisualState>\
<VisualState x:Name='Disabled'><VisualState.Setters><Setter Target='ContentPresenter.Opacity' Value='0.35'/></VisualState.Setters></VisualState>\
</VisualStateGroup></VisualStateManager.VisualStateGroups>\
</Grid></ControlTemplate></Setter.Value></Setter></Style>",
        fill = b.fill,
        ink = hex(b.ink, 1.0),
        r = p.btn_radius,
        font = font(p.theme, false),
        size = size(p.theme, 14.0),
        focus = hex(p.select, 1.0),
        over = b.over,
        down = b.down,
    );
}

/// Small text's size in this theme.
pub fn size(t: Theme, at: f64) -> f64 {
    (at * t.scale()).round()
}

/// The styles of everything but text boxes.
fn controls(p: &Palette) -> String {
    let t = p.theme;
    let mut out = HEAD.to_string();
    let over = |c: Rgb, a: f64| hex(c, a);
    let (o, d) = if t == Theme::Bold {
        (hex(p.canvas, 0.9), hex(p.canvas, 1.0))
    } else {
        (over(p.fg, 0.07), over(p.fg, 0.12))
    };
    button(
        &mut out,
        p,
        &Button {
            key: "SubtleButtonStyle",
            fill: "Transparent".into(),
            ink: p.fg,
            edge: None,
            over: o,
            down: d,
        },
    );
    let solid = |key, fill: Rgb, ink: Rgb| Button {
        key,
        fill: hex(fill, 1.0),
        ink,
        edge: (t == Theme::Bold).then_some((p.fg, 3.0)),
        over: hex(ink, 0.12),
        down: hex(ink, 0.22),
    };
    button(&mut out, p, &solid("AccentButtonStyle", p.add, p.on_add));
    let plain = Button {
        edge: Some((p.panel_edge, p.edge_w)),
        ..solid("", mix(p.fg, p.panel, 0.06), p.fg)
    };
    button(&mut out, p, &plain);

    // What Windows' own templates look up by name.
    let brushes: [(&[&str], String); 14] = [
        (
            &["ButtonBackground"],
            hex(
                mix(p.fg, p.panel, if t == Theme::Bold { 0.0 } else { 0.07 }),
                1.0,
            ),
        ),
        (
            &["ButtonBackgroundPointerOver", "ButtonBackgroundPressed"],
            if t == Theme::Bold {
                hex(p.canvas, 1.0)
            } else {
                hex(mix(p.fg, p.panel, 0.14), 1.0)
            },
        ),
        (
            &[
                "ButtonBorderBrush",
                "ButtonBorderBrushPointerOver",
                "ButtonBorderBrushPressed",
                "AccentButtonBorderBrush",
                "AccentButtonBorderBrushPointerOver",
            ],
            hex(p.panel_edge, 1.0),
        ),
        (
            &[
                "ContentDialogBackground",
                "ContentDialogTopOverlay",
                "MenuFlyoutPresenterBackground",
                "ToolTipBackground",
                "ToolTipBackgroundBrush",
            ],
            hex(p.panel, 1.0),
        ),
        (
            &[
                "ContentDialogBorderBrush",
                "MenuFlyoutPresenterBorderBrush",
                "ToolTipBorderBrush",
            ],
            hex(p.panel_edge, 1.0),
        ),
        (&["ContentDialogSeparatorBorderBrush"], hex(p.fg, 0.0)),
        (
            &[
                "ContentDialogForeground",
                "ToolTipForeground",
                "MenuFlyoutItemForeground",
                "MenuFlyoutItemForegroundPointerOver",
                "MenuFlyoutItemForegroundPressed",
                "MenuFlyoutSubItemForeground",
                "MenuFlyoutSubItemForegroundPointerOver",
                "MenuFlyoutSubItemForegroundPressed",
                "MenuFlyoutSubItemForegroundSubMenuOpened",
            ],
            hex(p.fg, 1.0),
        ),
        (
            &[
                "MenuFlyoutItemBackgroundPointerOver",
                "MenuFlyoutItemBackgroundPressed",
                "MenuFlyoutSubItemBackgroundPointerOver",
                "MenuFlyoutSubItemBackgroundPressed",
                "MenuFlyoutSubItemBackgroundSubMenuOpened",
            ],
            if t == Theme::Bold {
                hex(p.canvas, 1.0)
            } else {
                hex(p.fg, 0.08)
            },
        ),
        (
            &[
                "MenuFlyoutSeparatorBackground",
                "MenuFlyoutSeparatorThemeBrush",
            ],
            hex(p.fg, if t == Theme::Bold { 1.0 } else { 0.12 }),
        ),
        (
            &[
                "MenuFlyoutSubItemChevron",
                "MenuFlyoutSubItemChevronPointerOver",
                "MenuFlyoutSubItemChevronSubMenuOpened",
            ],
            hex(p.quiet, 1.0),
        ),
        (
            &[
                "ContentDialogSmokeFill",
                "ContentDialogLightDismissOverlayBackground",
            ],
            hex((0.0, 0.0, 0.0), if p.dark { 0.55 } else { 0.35 }),
        ),
        (
            &[
                "AccentButtonBackground",
                "AccentButtonBackgroundPointerOver",
            ],
            hex(p.accent, 1.0),
        ),
        (
            &[
                "AccentButtonForeground",
                "AccentButtonForegroundPointerOver",
            ],
            hex(p.on_accent, 1.0),
        ),
        (
            &["TitleBarBackground", "TitleBarBackgroundBrush"],
            "Transparent".into(),
        ),
    ];
    for (keys, c) in &brushes {
        for k in *keys {
            let _ = write!(out, "<SolidColorBrush x:Key='{k}' Color='{c}'/>");
        }
    }
    let _ = write!(
        out,
        "<CornerRadius x:Key='OverlayCornerRadius'>{r}</CornerRadius>\
<CornerRadius x:Key='ControlCornerRadius'>{b}</CornerRadius>\
<Thickness x:Key='ContentDialogBorderWidth'>{w}</Thickness>\
<Thickness x:Key='ButtonBorderThemeThickness'>{w}</Thickness>\
<Thickness x:Key='MenuFlyoutPresenterBorderThemeThickness'>{w}</Thickness>\
<Thickness x:Key='MenuFlyoutPresenterThemePadding'>{pad}</Thickness>\
<FontFamily x:Key='ContentControlThemeFontFamily'>{font}</FontFamily>\
<x:Double x:Key='ControlContentThemeFontSize'>{text}</x:Double>\
<x:Double x:Key='TitleBarExpandedHeight'>{h}</x:Double>\
<x:Double x:Key='TitleBarCompactHeight'>{h}</x:Double>",
        r = p.radius,
        b = p.btn_radius.min(8.0),
        w = p.edge_w,
        pad = if t == Theme::Bold { "0" } else { "4" },
        font = font(t, false),
        h = bar_h(t),
        text = size(t, 14.0),
    );
    for kind in ["MenuFlyoutItem", "MenuFlyoutSubItem"] {
        let _ = write!(
            out,
            "<Style TargetType='{kind}'><Setter Property='FontFamily' Value='{f}'/>\
<Setter Property='FontSize' Value='{s}'/></Style>",
            f = font(t, false),
            s = size(t, 14.0),
        );
    }
    let _ = write!(
        out,
        "<Style TargetType='ToolTip'><Setter Property='FontFamily' Value='{f}'/>\
<Setter Property='FontSize' Value='{s}'/>\
<Setter Property='Background' Value='{bg}'/><Setter Property='Foreground' Value='{fg}'/>\
<Setter Property='BorderBrush' Value='{edge}'/><Setter Property='BorderThickness' Value='{w}'/>\
<Setter Property='CornerRadius' Value='{r}'/></Style></ResourceDictionary>",
        f = font(t, false),
        s = size(t, 12.0),
        bg = hex(p.panel, 1.0),
        fg = hex(p.fg, 1.0),
        edge = hex(p.panel_edge, 1.0),
        w = p.edge_w.min(2.0),
        r = p.btn_radius.min(6.0),
    );
    out
}

/// How tall the strip at the top of the window is.
pub fn bar_h(t: Theme) -> f64 {
    match t {
        Theme::Studio => 64.0,
        Theme::Nodes => 48.0,
        Theme::Sketch => 72.0,
        Theme::Bold => 56.0,
    }
}

/// What selected text is on. Windows draws the text white, and none of this if it's clear.
fn pick(p: &Palette) -> Rgb {
    match p.theme {
        Theme::Studio | Theme::Nodes => (0.18, 0.41, 0.82),
        Theme::Sketch | Theme::Bold => p.select,
    }
}

fn text_box(p: &Palette, b: Box) -> String {
    let field = b == Box::Field;
    let (ink, strong, under) = match b {
        Box::Field => (p.fg, false, p.panel),
        Box::Card { ink, on, strong } => (ink, strong, on),
    };
    let (fill, edge, w) = if field {
        (
            hex(mix(p.fg, p.panel, 0.05), 1.0),
            hex(p.panel_edge, 1.0),
            p.edge_w,
        )
    } else {
        // The card is this colour already, but the caret is white unless the box is drawn too.
        (hex(under, 1.0), "Transparent".into(), 0.0)
    };
    let on = if field {
        format!(
            "<Setter Target='Edge.BorderBrush' Value='{}'/>",
            hex(p.select, 1.0)
        )
    } else {
        String::new()
    };
    format!(
        "{HEAD}<Style TargetType='TextBox'>\
<Setter Property='Background' Value='{fill}'/>\
<Setter Property='Foreground' Value='{ink}'/>\
<Setter Property='BorderBrush' Value='{edge}'/>\
<Setter Property='BorderThickness' Value='{w}'/>\
<Setter Property='CornerRadius' Value='{r}'/>\
<Setter Property='Padding' Value='{pad}'/>\
<Setter Property='MinHeight' Value='0'/>\
<Setter Property='FontFamily' Value='{font}'/>\
<Setter Property='FontSize' Value='{size}'/>\
<Setter Property='SelectionHighlightColor' Value='{pick}'/>\
<Setter Property='Template'><Setter.Value><ControlTemplate TargetType='TextBox'><Grid>\
<Border x:Name='Edge' Background='{{TemplateBinding Background}}' \
BorderBrush='{{TemplateBinding BorderBrush}}' BorderThickness='{{TemplateBinding BorderThickness}}' \
CornerRadius='{{TemplateBinding CornerRadius}}'/>\
<ScrollViewer x:Name='ContentElement' Padding='{{TemplateBinding Padding}}' \
HorizontalScrollMode='{{TemplateBinding ScrollViewer.HorizontalScrollMode}}' \
HorizontalScrollBarVisibility='{{TemplateBinding ScrollViewer.HorizontalScrollBarVisibility}}' \
VerticalScrollMode='{{TemplateBinding ScrollViewer.VerticalScrollMode}}' \
VerticalScrollBarVisibility='{{TemplateBinding ScrollViewer.VerticalScrollBarVisibility}}' \
IsTabStop='False' ZoomMode='Disabled' AutomationProperties.AccessibilityView='Raw'/>\
<TextBlock x:Name='PlaceholderTextContentPresenter' Text='{{TemplateBinding PlaceholderText}}' \
Padding='{{TemplateBinding Padding}}' Foreground='{hint}' \
TextAlignment='{{TemplateBinding TextAlignment}}' TextWrapping='{{TemplateBinding TextWrapping}}' \
IsHitTestVisible='False'/>\
<VisualStateManager.VisualStateGroups><VisualStateGroup x:Name='CommonStates'>\
<VisualState x:Name='Normal'/><VisualState x:Name='PointerOver'/><VisualState x:Name='Disabled'/>\
<VisualState x:Name='Focused'><VisualState.Setters>{on}</VisualState.Setters></VisualState>\
</VisualStateGroup></VisualStateManager.VisualStateGroups>\
</Grid></ControlTemplate></Setter.Value></Setter></Style></ResourceDictionary>",
        ink = hex(ink, 1.0),
        r = p.btn_radius.min(8.0),
        pad = if field { "10,8" } else { "0" },
        font = font(p.theme, strong),
        size = if field { size(p.theme, 14.0) } else { 14.0 },
        pick = hex(pick(p), 1.0),
        hint = hex(ink, 0.62),
    )
}
