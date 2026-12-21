//! The Settings dialog, built from telaio's settings pieces, in the order and words of ted and
//! Postino (#85, designs F7 and F8): Appearance (language, interface theme, mode, window),
//! Terminal (font, cursor, tabs, input), Colors, Profiles and About. Every change applies and
//! saves at once, as in every app on telaio.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::ColorTheme;
use telaio_ui::components::{
    InlineMessage, InlineMessageKind, LabeledRow, NumberStepper, OpenOnClickExt as _,
    SearchableSelect, SecondaryButton, SectionHeading, SegmentedControl, SegmentedItem,
    SelectHandle, SelectOption, SettingsCategory, SettingsLayout, Slider, SliderEvent, SliderState,
    ThemeCard, ThemePicker, menu_choice_item, on_pick, select_label_row, select_state,
    select_trigger, settings_dialog, switch_halo,
};

use crate::state::locale::{LANGUAGES, LanguageChoice};
use crate::state::settings::{
    BackgroundBlur, CursorChoice, FONT_SIZE_RANGE, FONT_SIZE_STEP, NewTabsIn, OPACITY_RANGE,
    OPACITY_STEP, Settings, ThemeChoice, path_label, settings_path,
};
use crate::theme::metrics::CONTROL_HEIGHT;
use crate::theme::{Palette, PaletteExt as _};

use super::root::AppView;

/// Width of the font select.
const FONT_SELECT_WIDTH: f32 = 232.0;

/// Width of the opacity slider (F4).
const SLIDER_WIDTH: f32 = 160.0;

/// Width of the opacity's value next to the slider, wide enough for "100 %".
const SLIDER_VALUE_WIDTH: f32 = 48.0;

/// Size of the icon in About.
const ABOUT_LOGO_SIZE: f32 = 44.0;

/// The categories, in the order of the navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Category {
    /// Language, interface theme, mode, window (#85, design F7).
    #[default]
    Appearance,
    /// Font, cursor, tabs, pasting (#85, design F8).
    Terminal,
    /// The terminal's colors (#30).
    Colors,
    /// Detected and own profiles.
    Profiles,
    /// Version and links.
    About,
}

impl Category {
    const ALL: [Category; 5] = [
        Category::Appearance,
        Category::Terminal,
        Category::Colors,
        Category::Profiles,
        Category::About,
    ];

    /// The page of a `TTERM_OPEN` value: `settings`, `settings-appearance`, `settings-terminal`,
    /// `settings-colors`, `settings-profiles`, `settings-about`.
    pub fn from_hook(value: &str) -> Option<Self> {
        match value.trim() {
            "settings" | "settings-appearance" => Some(Category::Appearance),
            "settings-terminal" => Some(Category::Terminal),
            "settings-colors" => Some(Category::Colors),
            "settings-profiles" => Some(Category::Profiles),
            "settings-about" => Some(Category::About),
            _ => None,
        }
    }

    fn label(self) -> String {
        match self {
            Category::Appearance => t!("settings.appearance"),
            Category::Terminal => t!("settings.category.terminal"),
            Category::Colors => t!("settings.category.colors"),
            Category::Profiles => t!("settings.category.profiles"),
            Category::About => t!("settings.category.about"),
        }
        .into_owned()
    }
}

/// Opens the Settings dialog, unless one is already open. The caller prepares it first
/// ([`AppView::prepare_settings`]): `AppView` may be the entity being updated.
pub fn open(weak: WeakEntity<AppView>, window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    window.open_dialog(cx, move |dialog, window, _| {
        let weak = weak.clone();
        settings_dialog(dialog, window, move |_, cx| render(weak.clone(), cx))
    });
}

/// The whole dialog, rebuilt on every frame from the view's current settings.
fn render(weak: WeakEntity<AppView>, cx: &mut App) -> AnyElement {
    let Some(view) = weak.upgrade() else {
        return div().into_any_element();
    };
    let view = view.read(cx);
    let settings = view.settings.clone();
    let category = view.settings_category;
    let palette = cx.palette();
    let mono_font = cx.theme().mono_font_family.clone();
    let categories = Category::ALL.map(|category| {
        let icon = match category {
            Category::Appearance => IconName::Sun,
            Category::Terminal => IconName::SquareTerminal,
            Category::Colors => IconName::Palette,
            Category::Profiles => IconName::Layers,
            Category::About => IconName::Info,
        };
        SettingsCategory::new(icon, category.label())
    });
    let selected = Category::ALL
        .iter()
        .position(|candidate| *candidate == category)
        .unwrap_or(0);
    let sections = match category {
        Category::Appearance => vec![
            language_section(weak.clone(), settings.language),
            interface_theme_section(weak.clone(), settings.interface_theme),
            mode_section(weak.clone(), settings.theme),
            window_section(weak.clone(), view, &settings, &palette),
        ],
        Category::Terminal => vec![
            font_section(weak.clone(), view, &settings),
            cursor_section(weak.clone(), &settings, &palette),
            tabs_section(weak.clone(), view, &settings, &palette, &mono_font, cx),
            input_section(weak.clone(), &settings, &palette),
        ],
        Category::Colors => vec![super::settings_colors::colors_section(weak.clone(), cx)],
        Category::Profiles => vec![super::settings_profiles::profiles_section(weak.clone(), cx)],
        Category::About => {
            let updates = super::update::updater(cx).read(cx).enabled();
            let mut sections = vec![about_section(updates, &palette, &mono_font)];
            if updates {
                sections.push(updates_section(
                    weak.clone(),
                    settings.check_updates,
                    &palette,
                ));
            }
            sections
        }
    };
    let path = settings_path()
        .map(|path| path_label(&path, std::env::home_dir().as_deref()))
        .unwrap_or_default();
    let select = weak.clone();
    SettingsLayout::new("settings")
        .title(t!("settings.title"))
        .categories(categories)
        .selected(selected)
        .on_select(move |index, _, cx| {
            if let Some(&category) = Category::ALL.get(index) {
                let _ = select.update(cx, |view, cx| {
                    view.settings_category = category;
                    cx.notify();
                });
            }
        })
        .nav_footer(
            v_flex()
                .child(t!("settings.saved_to"))
                .child(div().font_family(mono_font).child(path)),
        )
        .heading(category.label())
        .sections(sections)
        .footer(t!("settings.applied"), div())
        .into_any_element()
}

/// Changes the settings through `change` and applies them.
fn update(
    weak: &WeakEntity<AppView>,
    window: &mut Window,
    cx: &mut App,
    change: impl FnOnce(&mut Settings),
) {
    let _ = weak.update(cx, |view, cx| {
        let mut settings = view.settings.clone();
        change(&mut settings);
        view.apply_settings(settings, window, cx);
    });
}

/// "Theme" (#86): telaio's theme picker, the colors of the interface. The terminal's are in Colors.
fn interface_theme_section(weak: WeakEntity<AppView>, current: ColorTheme) -> AnyElement {
    v_flex()
        .gap(px(10.0))
        .child(
            SectionHeading::new(t!("settings.interface_theme.title"))
                .description(t!("settings.interface_theme.description")),
        )
        .child(
            ThemePicker::new("settings-interface-theme", current).on_select(
                move |theme, window, cx| {
                    update(&weak, window, cx, |settings| {
                        settings.interface_theme = theme
                    })
                },
            ),
        )
        .into_any_element()
}

/// "Mode": the three theme mode cards, as ted and Postino (#85).
fn mode_section(weak: WeakEntity<AppView>, current: ThemeChoice) -> AnyElement {
    let cards = ThemeChoice::ALL.map(|choice| {
        let id = match choice {
            ThemeChoice::System => "settings-theme-system",
            ThemeChoice::Light => "settings-theme-light",
            ThemeChoice::Dark => "settings-theme-dark",
        };
        let weak = weak.clone();
        ThemeCard::new(id, choice.into())
            .selected(choice == current)
            .on_click(move |_, window, cx| {
                update(&weak, window, cx, |settings| settings.theme = choice)
            })
    });
    v_flex()
        .gap(px(10.0))
        .child(
            SectionHeading::new(t!("settings.theme.title"))
                .description(t!("settings.theme.description")),
        )
        .child(h_flex().gap(px(12.0)).children(cards))
        .into_any_element()
}

/// "Font": the terminal font and its size.
fn font_section(weak: WeakEntity<AppView>, view: &AppView, settings: &Settings) -> AnyElement {
    // The searchable list of the bundled and installed fonts (T2), created when the dialog opens.
    let font_select = match view.font_select.as_ref() {
        Some((select, _)) => SearchableSelect::new("settings-font", select)
            .width(FONT_SELECT_WIDTH)
            .mono(settings.font.clone())
            .into_any_element(),
        None => div().into_any_element(),
    };
    let font_size = NumberStepper::new("settings-font-size", settings.font_size)
        .step(FONT_SIZE_STEP)
        .range(*FONT_SIZE_RANGE.start(), *FONT_SIZE_RANGE.end())
        .on_change(move |size, window, cx| {
            update(&weak, window, cx, |settings| settings.font_size = size)
        });
    v_flex()
        .gap(px(14.0))
        .child(SectionHeading::new(t!("settings.font.title")))
        .child(
            LabeledRow::new(t!("settings.font.mono"), font_select)
                .description(t!("settings.font.mono_description")),
        )
        .child(LabeledRow::new(t!("settings.font.size"), font_size))
        .into_any_element()
}

/// "Cursor": its shape and whether it blinks.
fn cursor_section(weak: WeakEntity<AppView>, settings: &Settings, palette: &Palette) -> AnyElement {
    let mut cursor = SegmentedControl::new("settings-cursor");
    for choice in CursorChoice::ALL {
        let weak = weak.clone();
        let label = match choice {
            CursorChoice::Block => t!("settings.cursor.block"),
            CursorChoice::Bar => t!("settings.cursor.bar"),
            CursorChoice::Underline => t!("settings.cursor.underline"),
        };
        cursor = cursor.item(
            SegmentedItem::new(label)
                .selected(choice == settings.cursor)
                .on_click(move |window, cx| {
                    update(&weak, window, cx, |settings| settings.cursor = choice)
                }),
        );
    }
    let blink_weak = weak.clone();
    let blink = switch_halo(
        "settings-cursor-blink-halo",
        Switch::new("settings-cursor-blink")
            .checked(settings.cursor_blink)
            .on_click(move |checked, window, cx| {
                let checked = *checked;
                update(&blink_weak, window, cx, |settings| {
                    settings.cursor_blink = checked
                })
            }),
        palette,
    );
    v_flex()
        .gap(px(14.0))
        .child(SectionHeading::new(t!("settings.cursor.title")))
        .child(
            LabeledRow::new(t!("settings.cursor.shape"), cursor)
                .description(t!("settings.cursor.shape_description")),
        )
        .child(
            LabeledRow::new(t!("settings.cursor_blink.label"), blink)
                .description(t!("settings.cursor_blink.description")),
        )
        .into_any_element()
}

/// "Window": the rounded corners on Linux (#84), the terminal's opacity (#63), the blur behind it
/// (a Windows 11 material on Windows, a switch elsewhere) and whether the cells with their own
/// background follow the opacity. The tab bar stays opaque.
fn window_section(
    weak: WeakEntity<AppView>,
    view: &AppView,
    settings: &Settings,
    palette: &Palette,
) -> AnyElement {
    let corners_weak = weak.clone();
    let corners = switch_halo(
        "settings-rounded-corners-halo",
        Switch::new("settings-rounded-corners")
            .checked(settings.rounded_corners)
            .on_click(move |checked, window, cx| {
                let checked = *checked;
                update(&corners_weak, window, cx, |settings| {
                    settings.rounded_corners = checked
                })
            }),
        palette,
    );
    let slider = match view.opacity_slider.as_ref() {
        Some((state, _)) => Slider::new(state)
            .accessibility_label(t!("settings.opacity.label"))
            .into_any_element(),
        None => div().into_any_element(),
    };
    let opacity = h_flex()
        .gap(px(10.0))
        .h(px(CONTROL_HEIGHT))
        .child(div().w(px(SLIDER_WIDTH)).child(slider))
        .child(
            div()
                .w(px(SLIDER_VALUE_WIDTH))
                .text_right()
                .child(format!("{:.0} %", settings.background_opacity * 100.0)),
        );
    let blur = if cfg!(target_os = "windows") {
        let mut materials = SegmentedControl::new("settings-background-blur");
        for choice in BackgroundBlur::WINDOWS {
            let weak = weak.clone();
            let label = match choice {
                BackgroundBlur::None => t!("settings.blur.none"),
                BackgroundBlur::Blur => t!("settings.blur.acrylic"),
                BackgroundBlur::Mica => t!("settings.blur.mica"),
                BackgroundBlur::MicaAlt => t!("settings.blur.mica_alt"),
            };
            materials = materials.item(
                SegmentedItem::new(label)
                    .selected(choice == settings.background_blur)
                    .on_click(move |window, cx| {
                        update(&weak, window, cx, |settings| {
                            settings.background_blur = choice
                        })
                    }),
            );
        }
        materials.into_any_element()
    } else {
        let blur_weak = weak.clone();
        switch_halo(
            "settings-background-blur-halo",
            Switch::new("settings-background-blur")
                .checked(settings.background_blur != BackgroundBlur::None)
                .on_click(move |checked, window, cx| {
                    let blur = if *checked {
                        BackgroundBlur::Blur
                    } else {
                        BackgroundBlur::None
                    };
                    update(&blur_weak, window, cx, |settings| {
                        settings.background_blur = blur
                    })
                }),
            palette,
        )
        .into_any_element()
    };
    let blur_description = if cfg!(target_os = "windows") {
        t!("settings.blur.description_windows")
    } else {
        t!("settings.blur.description")
    };
    let cells_weak = weak.clone();
    let cells = switch_halo(
        "settings-cell-background-opacity-halo",
        Switch::new("settings-cell-background-opacity")
            .checked(settings.cell_background_opacity)
            .on_click(move |checked, window, cx| {
                let checked = *checked;
                update(&cells_weak, window, cx, |settings| {
                    settings.cell_background_opacity = checked
                })
            }),
        palette,
    );
    v_flex()
        .gap(px(14.0))
        .child(SectionHeading::new(t!("settings.window.title")))
        .when(cfg!(target_os = "linux"), |section| {
            section.child(
                LabeledRow::new(t!("settings.window.corners"), corners)
                    .description(t!("settings.window.corners_description")),
            )
        })
        .child(
            LabeledRow::new(t!("settings.opacity.label"), opacity)
                .description(t!("settings.opacity.description")),
        )
        .child(LabeledRow::new(t!("settings.blur.label"), blur).description(blur_description))
        .child(
            LabeledRow::new(t!("settings.cell_opacity.label"), cells)
                .description(t!("settings.cell_opacity.description")),
        )
        .when(cfg!(target_os = "linux"), |section| {
            section.child(InlineMessage::new(
                InlineMessageKind::Info,
                t!("settings.blur.linux_note"),
            ))
        })
        .into_any_element()
}

/// "Default profile", a row of Tabs: what Ctrl+Shift+T and the + button open (F).
fn default_profile_row(
    weak: WeakEntity<AppView>,
    view: &AppView,
    palette: &Palette,
    cx: &App,
) -> AnyElement {
    let names: Vec<String> = view.profiles.list.iter().map(|p| p.name.clone()).collect();
    let current = view
        .profiles
        .default_profile()
        .map(|profile| profile.name.clone())
        .unwrap_or_default();
    let label = current.clone();
    let select = select_trigger("settings-default-profile", palette, cx)
        .w(px(FONT_SELECT_WIDTH))
        .text_color(palette.fg)
        .child(select_label_row(div().child(label), palette))
        .open_on_click()
        .dropdown_menu(move |menu: PopupMenu, _, _| {
            let mut menu = menu;
            for name in &names {
                let weak = weak.clone();
                let picked = name.clone();
                menu = menu.item(menu_choice_item(
                    name.clone(),
                    None,
                    *name == current,
                    move |window, cx| {
                        let picked = picked.clone();
                        update(&weak, window, cx, |settings| {
                            settings.default_profile = Some(picked)
                        })
                    },
                ));
            }
            menu
        });
    LabeledRow::new(t!("settings.profile.default"), select)
        .description(t!("settings.profile.default_description"))
        .into_any_element()
}

/// "Tabs" (#28, design F8): the start folder of a window's first tab, where new tabs open and
/// their profile.
fn tabs_section(
    weak: WeakEntity<AppView>,
    view: &AppView,
    settings: &Settings,
    palette: &Palette,
    mono_font: &SharedString,
    cx: &App,
) -> AnyElement {
    let profile = default_profile_row(weak.clone(), view, palette, cx);
    let folder = settings
        .start_folder
        .clone()
        .unwrap_or_else(|| "~".to_string());
    let choose_weak = weak.clone();
    let reset_weak = weak.clone();
    let start = h_flex()
        .gap(px(8.0))
        .h(px(CONTROL_HEIGHT))
        .child(
            div()
                .w(px(FONT_SELECT_WIDTH))
                .h(px(CONTROL_HEIGHT))
                .px(px(10.0))
                .flex()
                .items_center()
                .rounded(px(7.0))
                .border_1()
                .border_color(palette.border_strong)
                .bg(palette.raised)
                .font_family(mono_font.clone())
                .text_size(px(12.5))
                .text_color(palette.fg)
                .child(div().min_w_0().truncate().child(folder)),
        )
        .child(
            SecondaryButton::new(
                "settings-start-folder-choose",
                t!("settings.start_folder.choose"),
            )
            .icon(IconName::FolderOpen)
            .on_click(move |_, window, cx| {
                let _ = choose_weak.update(cx, |view, cx| view.choose_start_folder(window, cx));
            }),
        )
        .when(settings.start_folder.is_some(), |row| {
            row.child(
                Button::new("settings-start-folder-reset")
                    .ghost()
                    .small()
                    .icon(IconName::X)
                    .tooltip(t!("settings.start_folder.reset"))
                    .on_click(move |_, window, cx| {
                        update(&reset_weak, window, cx, |settings| {
                            settings.start_folder = None
                        })
                    }),
            )
        });
    let mut new_tabs = SegmentedControl::new("settings-new-tabs-in");
    for choice in NewTabsIn::ALL {
        let weak = weak.clone();
        let label = match choice {
            NewTabsIn::ActiveTab => t!("settings.new_tabs_in.active_tab"),
            NewTabsIn::StartFolder => t!("settings.new_tabs_in.start_folder"),
        };
        new_tabs = new_tabs.item(
            SegmentedItem::new(label)
                .selected(choice == settings.new_tabs_in)
                .on_click(move |window, cx| {
                    update(&weak, window, cx, |settings| settings.new_tabs_in = choice)
                }),
        );
    }
    v_flex()
        .gap(px(14.0))
        .child(SectionHeading::new(t!("settings.tabs")))
        .child(
            LabeledRow::new(t!("settings.start_folder.label"), start)
                .description(t!("settings.start_folder.description")),
        )
        .child(
            LabeledRow::new(t!("settings.new_tabs_in.label"), new_tabs)
                .description(t!("settings.new_tabs_in.description")),
        )
        .child(profile)
        .into_any_element()
}

impl AppView {
    /// Creates what the dialog keeps between frames, before it opens: the font list (read from
    /// the system once per opening) and the color picker of the Colors page.
    pub(crate) fn prepare_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_color_editor(window, cx);
        let installed = cx.text_system().all_font_names();
        let options = crate::theme::fonts::select_fonts(&installed, &self.settings.font)
            .into_iter()
            .map(|name| {
                let label = if crate::theme::fonts::BUNDLED.contains(&name.as_str()) {
                    t!("settings.font.bundled", name = name.as_str()).into_owned()
                } else {
                    name.clone()
                };
                SelectOption::new(name, label)
            })
            .collect();
        let select: SelectHandle =
            select_state(options, Some(&self.settings.font), true, window, cx);
        let subscription = on_pick(&select, window, cx, |view, font, window, cx| {
            let mut settings = view.settings.clone();
            settings.font = font.to_string();
            view.apply_settings(settings, window, cx);
        });
        self.font_select = Some((select, subscription));
        let opacity = cx.new(|_| {
            SliderState::new()
                .min(*OPACITY_RANGE.start())
                .max(*OPACITY_RANGE.end())
                .step(OPACITY_STEP)
                .default_value(self.settings.background_opacity)
        });
        let subscription = cx.subscribe_in(
            &opacity,
            window,
            |view, _, event: &SliderEvent, window, cx| {
                if let SliderEvent::Change(value) = event {
                    let mut settings = view.settings.clone();
                    settings.background_opacity =
                        crate::state::settings::round_opacity(value.start());
                    view.apply_settings(settings, window, cx);
                }
            },
        );
        self.opacity_slider = Some((opacity, subscription));
    }

    /// Asks for the start folder with the system's folder dialog (#28) and saves it, under `~`
    /// when it is in the home folder.
    fn choose_start_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("settings.start_folder.choose").into_owned().into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let home = std::env::home_dir();
            let folder = crate::state::tabs::home_path(&path, home.as_deref());
            view.update_in(cx, |view, window, cx| {
                let mut settings = view.settings.clone();
                settings.start_folder = Some(folder);
                view.apply_settings(settings, window, cx);
            })
            .ok();
        })
        .detach();
    }
}

fn input_section(weak: WeakEntity<AppView>, settings: &Settings, palette: &Palette) -> AnyElement {
    let images = switch_halo(
        "settings-paste-images-halo",
        Switch::new("settings-paste-images")
            .checked(settings.paste_images)
            .on_click(move |checked, window, cx| {
                let checked = *checked;
                update(&weak, window, cx, |settings| {
                    settings.paste_images = checked
                })
            }),
        palette,
    );
    v_flex()
        .gap(px(14.0))
        .child(SectionHeading::new(t!("settings.input")))
        .child(
            LabeledRow::new(t!("settings.paste_images.label"), images)
                .description(t!("settings.paste_images.description")),
        )
        .into_any_element()
}

fn language_section(weak: WeakEntity<AppView>, current: LanguageChoice) -> AnyElement {
    let mut choices = vec![(
        LanguageChoice::Auto,
        t!(
            "settings.language.auto",
            language = crate::state::locale::resolve(LanguageChoice::Auto).native_name()
        )
        .into_owned(),
    )];
    for language in LANGUAGES {
        let choice = match language.code() {
            "es" => LanguageChoice::Es,
            _ => LanguageChoice::En,
        };
        choices.push((choice, language.native_name().to_string()));
    }
    let mut control = SegmentedControl::new("settings-language");
    for (choice, label) in choices {
        let weak = weak.clone();
        control = control.item(
            SegmentedItem::new(label)
                .selected(choice == current)
                .on_click(move |window, cx| {
                    update(&weak, window, cx, |settings| settings.language = choice);
                    // The font list says which ones are bundled, in the language.
                    let _ = weak.update(cx, |view, cx| view.prepare_settings(window, cx));
                }),
        );
    }
    v_flex()
        .gap(px(14.0))
        .child(SectionHeading::new(t!("settings.language.title")))
        .child(LabeledRow::new(t!("settings.language.label"), control))
        .into_any_element()
}

fn about_section(updates: bool, palette: &Palette, mono_font: &SharedString) -> AnyElement {
    let platform = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    v_flex()
        .gap(px(14.0))
        .child(telaio_app::about::header_with_notes(
            &tterm_cli::display_identity(),
            &platform,
            palette,
            mono_font,
            super::logo::logo(ABOUT_LOGO_SIZE).into_any_element(),
            |window, cx| {
                // What's new takes the place of Settings: one dialog at a time.
                window.close_dialog(cx);
                super::whats_new::open(window, cx);
            },
        ))
        .child(LabeledRow::new(
            t!("settings.about.engine"),
            div()
                .font_family(mono_font.clone())
                .text_color(palette.fg_muted)
                .child(format!("libghostty-vt {}", tterm_term::ghostty_version())),
        ))
        .child(div().text_color(palette.fg_muted).child(if updates {
            t!("settings.about.privacy_updater")
        } else {
            t!("settings.about.privacy")
        }))
        .into_any_element()
}

/// The Updates section of About (design R): the check after startup and a check now. Only in a
/// copy that has the in-app updater.
fn updates_section(weak: WeakEntity<AppView>, check: bool, palette: &Palette) -> AnyElement {
    let toggle = switch_halo(
        "settings-check-updates-halo",
        Switch::new("settings-check-updates")
            .checked(check)
            .on_click({
                let weak = weak.clone();
                move |checked, window, cx| {
                    let checked = *checked;
                    update(&weak, window, cx, |settings| {
                        settings.check_updates = checked
                    })
                }
            }),
        palette,
    );
    let now = SecondaryButton::new("settings-check-updates-now", t!("update.setting.check_now"))
        .icon(Icon::new(IconName::RefreshCw))
        .on_click(move |_, window, cx| {
            super::update::updater(cx).update(cx, |updater, cx| updater.check_manually(window, cx));
        });
    v_flex()
        .gap(px(14.0))
        .child(SectionHeading::new(t!("update.setting.title")))
        .child(
            LabeledRow::new(t!("update.setting.check"), toggle)
                .description(t!("update.setting.check_description")),
        )
        .child(LabeledRow::new(t!("update.setting.check_for_updates"), now))
        .into_any_element()
}
