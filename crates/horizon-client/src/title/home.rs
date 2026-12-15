//! UGN's home screen. One layout supplies drawing, mouse hit boxes and keyboard navigation.
use super::*;
use crate::ui_theme::{Face, Ui};

const PACKS: u8 = 9;
const ABOUT: u8 = 10;
const HERO: &str = "ugn/home-hero";
const LOGO: &str = "ugn/home-logo";

struct Layout {
    scale: f32,
    x: f32,
    y: f32,
    width: f32,
    deck: f32,
    scene: Option<[f32; 4]>,
    utility_y: f32,
}

impl Layout {
    fn new(w: f32, h: f32, additions: usize) -> Self {
        let rows = (3 + additions).div_ceil(2);
        let design_height = 320.0 + rows as f32 * 40.0;
        let scale = (w / 620.0).min(h / design_height).max(0.05);
        let width = (w - 56.0 * scale).min(1040.0 * scale);
        let narrow = w < h * 1.45;
        let deck = if narrow {
            width.min(300.0 * scale)
        } else {
            252.0 * scale
        };
        let x = if narrow {
            (w - deck) / 2.0
        } else {
            (w - width) / 2.0
        };
        let y = ((h - design_height * scale) / 2.0).max(0.0);
        let scene_width = width - deck - 28.0 * scale;
        Self {
            scale,
            x,
            y,
            width: if narrow { deck } else { width },
            deck,
            scene: (!narrow && scene_width > 130.0 * scale).then_some([
                x + deck + 28.0 * scale,
                y + 29.0 * scale,
                scene_width,
                (design_height - 88.0) * scale,
            ]),
            utility_y: h - 43.0 * scale,
        }
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> [f32; 4] {
        [
            self.x + x * self.scale,
            self.y + y * self.scale,
            w * self.scale,
            h * self.scale,
        ]
    }
}

pub(super) fn buttons(title: &Title, w: f32, h: f32) -> Vec<Button> {
    let added = title.added_buttons();
    let layout = Layout::new(w, h, added.len());
    let make = |rect: [f32; 4], key: &str, fallback: &str, id: u8, agent: Option<&'static str>| {
        let [x, y, w, h] = rect;
        Button {
            x,
            y,
            w,
            h,
            label: lang::get_or(key, fallback),
            enabled: true,
            id,
            agent_id: agent,
            icon: None,
            trailing: None,
            action: None,
        }
    };
    let design_width = layout.deck / layout.scale;
    let mut out = vec![
        make(
            layout.rect(0.0, 164.0, design_width, 52.0),
            "menu.singleplayer",
            "Singleplayer",
            1,
            Some("singleplayer"),
        ),
        make(
            layout.rect(0.0, 224.0, design_width, 42.0),
            "menu.multiplayer",
            "Multiplayer",
            4,
            Some("multiplayer"),
        ),
    ];
    out[1].enabled = title.allows_multiplayer && !title.local_single_player;
    let mut secondary = vec![
        (
            3,
            "ugn.home.settings".to_owned(),
            "Settings".to_owned(),
            Some("options"),
        ),
        (
            PACKS,
            "ugn.home.packs".to_owned(),
            "Resource Packs".to_owned(),
            Some("resource-packs"),
        ),
    ];
    secondary.extend(added.into_iter().map(|(id, button)| {
        (
            id,
            button.label().to_owned(),
            lang::get(button.label()),
            (id == ADDED_BUTTON_BASE).then_some("mods"),
        )
    }));
    secondary.push((
        ABOUT,
        "ugn.title.about".into(),
        "About & Credits".into(),
        Some("not-affiliated-with-mojang-or-microsoft"),
    ));
    let cell_width = (design_width - 8.0) / 2.0;
    for (i, (id, key, fallback, agent)) in secondary.into_iter().enumerate() {
        let mut button = make(
            layout.rect(
                (i % 2) as f32 * (cell_width + 8.0),
                274.0 + (i / 2) as f32 * 40.0,
                cell_width,
                32.0,
            ),
            &key,
            &fallback,
            id,
            agent,
        );
        if id == 3 {
            button.action = Some(crate::widgets::Action::Options);
        }
        out.push(button);
    }
    let s = layout.scale;
    let mut quit = make(
        [layout.x, layout.utility_y, 67.0 * s, 20.0 * s],
        "ugn.home.quit",
        "Quit Game",
        2,
        Some("quit-game"),
    );
    quit.action = Some(crate::widgets::Action::Exit);
    out.push(quit);
    let utility = [
        (5, "gui.friends.open", "Friends", "friends", 60.0),
        (6, "options.language", "Language", "language", 65.0),
        (
            7,
            "ugn.home.accessibility",
            "Accessibility",
            "accessibility-settings",
            83.0,
        ),
    ];
    let show_friends = crate::net::joins_friends() && !title.local_single_player;
    let mut right = layout.x + layout.width;
    for (id, key, fallback, agent, width) in utility.into_iter().rev() {
        if id == 5 && !show_friends {
            continue;
        }
        right -= width * s;
        out.push(make(
            [right, layout.utility_y, width * s, 20.0 * s],
            key,
            fallback,
            id,
            Some(agent),
        ));
        right -= 6.0 * s;
    }
    out
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let a = ((a >> shift) & 255_u32) as f32;
        let b = ((b >> shift) & 255_u32) as f32;
        (a + (b - a) * t.clamp(0.0, 1.0)).round() as u32
    };
    channel(0) | channel(8) << 8 | channel(16) << 16 | channel(24) << 24
}

fn line(ui: &mut Ui, face: Face, size: f32, x: f32, y: f32, width: f32, color: u32, text: &str) {
    let size = ui.fit(face, size, text, width.max(1.0));
    ui.text(face, size, x, y, color, text);
}

fn icon(ui: &mut Ui, id: u8, x: f32, y: f32, s: f32, color: u32) {
    let mut bar = |x0: f32, y0: f32, w: f32, h: f32| {
        ui.rounded(x + x0 * s, y + y0 * s, w * s, h * s, s * 0.7, color)
    };
    match id {
        3 => {
            for row in 0..3 {
                bar(0.0, row as f32 * 4.0 + 1.0, 12.0, 1.2);
            }
            bar(3.0, 0.0, 2.2, 3.4);
            bar(7.0, 4.0, 2.2, 3.4);
            bar(2.0, 8.0, 2.2, 3.4);
        }
        PACKS => {
            bar(0.0, 0.0, 4.8, 4.8);
            bar(7.0, 0.0, 4.8, 4.8);
            bar(0.0, 7.0, 4.8, 4.8);
            bar(7.0, 7.0, 4.8, 4.8);
        }
        ABOUT => {
            ui.border(x, y, 12.0 * s, 12.0 * s, 6.0 * s, color);
            ui.rounded(x + 5.4 * s, y + 5.2 * s, 1.4 * s, 4.0 * s, 0.6 * s, color);
            ui.rounded(x + 5.4 * s, y + 2.4 * s, 1.4 * s, 1.4 * s, 0.7 * s, color);
        }
        _ => {
            bar(0.0, 3.2, 12.0, 5.6);
            bar(3.2, 0.0, 5.6, 12.0);
        }
    }
}

fn cover(ui: &mut Ui, name: &str, [x, y, w, h]: [f32; 4], gui_per_dp: f32) -> bool {
    let Some(mut sprite) = ui.atlas.sprites.get(name).copied() else {
        return false;
    };
    let (image_ratio, target_ratio) = (sprite.w as f32 / sprite.h as f32, w / h);
    if image_ratio > target_ratio {
        let keep = target_ratio / image_ratio;
        let trim = (sprite.u1 - sprite.u0) * (1.0 - keep) * 0.5;
        sprite.u0 += trim;
        sprite.u1 -= trim;
    } else {
        let keep = image_ratio / target_ratio;
        let trim = (sprite.v1 - sprite.v0) * (1.0 - keep) * 0.5;
        sprite.v0 += trim;
        sprite.v1 -= trim;
    }
    ui.batch.rect_uv(
        x * gui_per_dp,
        y * gui_per_dp,
        w * gui_per_dp,
        h * gui_per_dp,
        sprite,
        u32::MAX,
    );
    true
}

fn contain(ui: &mut Ui, name: &str, [x, y, w, h]: [f32; 4], gui_per_dp: f32) -> bool {
    let Some(sprite) = ui.atlas.sprites.get(name).copied() else {
        return false;
    };
    let scale = (w / sprite.w as f32).min(h / sprite.h as f32);
    let (iw, ih) = (sprite.w as f32 * scale, sprite.h as f32 * scale);
    ui.batch.rect_uv(
        (x + (w - iw) / 2.0) * gui_per_dp,
        (y + (h - ih) / 2.0) * gui_per_dp,
        iw * gui_per_dp,
        ih * gui_per_dp,
        sprite,
        u32::MAX,
    );
    true
}

pub(super) fn draw(title: &Title, atlas: &HudAtlas, batch: &mut HudBatch, cursor: (f32, f32)) {
    let (w, h) = (batch.width.ceil(), batch.height.ceil());
    let buttons = buttons(title, w, h);
    let layout = Layout::new(w, h, title.added_buttons().len());
    let mut ui = Ui::new(atlas, batch, cursor);
    let k = ui.w / w;
    let s = layout.scale * k;
    let (x, y) = (layout.x * k, layout.y * k);
    let deck = layout.deck * k;
    let white = rgba(240, 244, 255, 255);
    let muted = rgba(149, 164, 193, 255);
    let cyan = rgba(91, 223, 239, 255);
    let purple = rgba(177, 140, 252, 255);
    for row in 0..64 {
        let t = row as f32 / 63.0;
        let color = mix(rgba(7, 12, 25, 255), rgba(15, 11, 31, 255), t);
        ui.rounded(0.0, ui.h * t, ui.w, ui.h / 63.0 + 1.0, 0.0, color);
    }
    for star in 0..28 {
        let sx = ((star * 173 + 31) % 997) as f32 / 997.0 * ui.w;
        let sy = ((star * 251 + 17) % 991) as f32 / 991.0 * ui.h;
        ui.rounded(sx, sy, s.max(0.8), s.max(0.8), 0.0, rgba(163, 190, 232, 42));
    }
    if let Some(scene) = layout.scene {
        let (view_w, view_h) = (ui.w, ui.h);
        if let Some(sprite) = ui.atlas.sprites.get(HERO).copied() {
            // Fit the height and anchor right: ultrawide displays retain the entire island
            // instead of cutting its waterfall and mountain to fill a wider aspect ratio.
            let art_width = view_h * sprite.w as f32 / sprite.h as f32;
            ui.batch.rect_uv(
                (view_w - art_width) / k,
                0.0,
                art_width / k,
                view_h / k,
                sprite,
                u32::MAX,
            );
        }
        // Protect the command deck with a soft navy veil. The artwork remains a single
        // uninterrupted world across the screen rather than a framed promotional card.
        let veil_end = (layout.x + layout.deck + 115.0 * layout.scale) * k;
        for col in 0..72 {
            let t = col as f32 / 71.0;
            let alpha = if t < 0.69 {
                248.0
            } else {
                248.0 * (1.0 - (t - 0.69) / 0.31)
            };
            ui.rounded(
                veil_end * t,
                0.0,
                veil_end / 71.0 + 1.0,
                view_h,
                0.0,
                rgba(7, 12, 25, alpha.max(0.0) as u8),
            );
        }
        for row in 0..40 {
            let t = row as f32 / 39.0;
            ui.rounded(
                0.0,
                view_h - 72.0 * s + t * 72.0 * s,
                view_w,
                3.0 * s,
                0.0,
                rgba(7, 12, 25, (t * 242.0) as u8),
            );
        }
        let [hx, hy, hw, hh] = scene.map(|v| v * k);
        line(
            &mut ui,
            Face::Medium,
            7.3 * s,
            hx + 19.0 * s,
            hy + hh - 9.0 * s,
            hw - 38.0 * s,
            cyan,
            &lang::get("ugn.home.hero.eyebrow"),
        );
    }
    // The supplied emblem stays an image; all interface typography is native, sharp text.
    if !cover(
        &mut ui,
        LOGO,
        [x, y + 22.0 * s, 28.0 * s, 28.0 * s],
        1.0 / k,
    ) {
        ui.rounded(
            x,
            y + 22.0 * s,
            28.0 * s,
            28.0 * s,
            8.0 * s,
            rgba(120, 68, 202, 255),
        );
    }
    line(
        &mut ui,
        Face::Medium,
        9.0 * s,
        x + 37.0 * s,
        y + 30.0 * s,
        deck - 37.0 * s,
        muted,
        &lang::get("ugn.home.studio"),
    );
    if !contain(
        &mut ui,
        "ugn/home-wordmark",
        [x - 5.0 * s, y + 59.0 * s, deck + 10.0 * s, 77.0 * s],
        1.0 / k,
    ) {
        line(
            &mut ui,
            Face::Medium,
            18.0 * s,
            x,
            y + 66.0 * s,
            deck,
            purple,
            &lang::get("ugn.home.brand"),
        );
        line(
            &mut ui,
            Face::SemiBold,
            39.0 * s,
            x - 1.0 * s,
            y + 85.0 * s,
            deck,
            white,
            &lang::get("ugn.home.wordmark"),
        );
    }
    line(
        &mut ui,
        Face::Regular,
        10.0 * s,
        x,
        y + 140.0 * s,
        deck,
        muted,
        &lang::get(if title.local_single_player {
            "ugn.home.mode.local"
        } else {
            "ugn.home.subtitle"
        }),
    );
    let badge_w = 80.0 * s;
    let badge_x = (layout.x + layout.width) * k - badge_w;
    ui.rounded(
        badge_x,
        y + 3.0 * s,
        badge_w,
        17.0 * s,
        8.5 * s,
        rgba(123, 90, 204, 24),
    );
    ui.border(
        badge_x,
        y + 3.0 * s,
        badge_w,
        17.0 * s,
        8.5 * s,
        rgba(160, 127, 241, 53),
    );
    line(
        &mut ui,
        Face::Medium,
        7.5 * s,
        badge_x + 13.0 * s,
        y + 6.0 * s,
        badge_w - 20.0 * s,
        purple,
        &lang::get("ugn.home.preview"),
    );

    let now = std::time::Instant::now();
    let dt = now
        .saturating_duration_since(title.home_frame.replace(now))
        .as_secs_f32()
        .min(0.1);
    let transition = 1.0 - (-dt * 16.0).exp();
    let mut hover = title.home_hover.get();
    let mut tooltip = None;
    for b in buttons {
        let rect = [b.x, b.y, b.w, b.h];
        crate::widgets::record_with_id(
            b.agent_id,
            &b.label,
            rect,
            b.enabled,
            crate::widgets::Kind::Button,
        );
        if let Some(action) = b.action {
            crate::widgets::declare_action(action, rect, b.enabled);
        }
        let inside = (b.x..b.x + b.w).contains(&cursor.0) && (b.y..b.y + b.h).contains(&cursor.1);
        let focused = title.focused_button == Some(b.id);
        crate::widgets::narratable(|| title.button_narration(&b).hovered(inside));
        crate::widgets::widget_cursor(inside, b.enabled);
        if inside && let Some(key) = title.button_tooltip(b.id) {
            tooltip = Some((key, rect));
        }
        let target = if b.enabled && (inside || focused) {
            1.0
        } else {
            0.0
        };
        let anim = &mut hover[b.id as usize];
        *anim += (target - *anim) * transition;
        let [bx, by, bw, bh] = rect.map(|v| v * k);
        let ink = if b.enabled { white } else { muted };
        let glyph_room = if b.enabled && b.action.is_some() {
            crate::widgets::action_glyph_room()
        } else {
            0.0
        };
        let action_room = if glyph_room > 0.0 {
            (glyph_room + 2.0) * k
        } else {
            0.0
        };
        let utility = b.id == 2 || (5..=7).contains(&b.id);
        if b.id == ABOUT {
            title.credits_button.set(rect);
        }
        if utility {
            if *anim > 0.01 {
                ui.rounded(
                    bx,
                    by,
                    bw,
                    bh,
                    5.0 * s,
                    rgba(153, 173, 220, (18.0 * *anim) as u8),
                );
            }
            let pad = if b.id == 2 { 0.0 } else { 6.0 * s };
            let left = pad.max(action_room);
            line(
                &mut ui,
                Face::Medium,
                8.0 * s,
                bx + left,
                by + 4.0 * s,
                bw - left - pad,
                mix(muted, white, *anim),
                &b.label,
            );
        } else if b.id == 1 {
            ui.rounded(bx, by + 3.0 * s, bw, bh, 9.0 * s, rgba(3, 5, 15, 128));
            ui.rounded(
                bx,
                by,
                bw,
                bh,
                9.0 * s,
                mix(rgba(110, 62, 195, 255), rgba(138, 81, 229, 255), *anim),
            );
            ui.border(bx, by, bw, bh, 9.0 * s, rgba(206, 181, 255, 100));
            line(
                &mut ui,
                Face::Medium,
                7.0 * s,
                bx + 15.0 * s,
                by + 8.0 * s,
                bw - 52.0 * s,
                rgba(224, 210, 255, 255),
                &lang::get("ugn.home.singleplayer.eyebrow"),
            );
            line(
                &mut ui,
                Face::SemiBold,
                17.0 * s,
                bx + 15.0 * s,
                by + 21.0 * s,
                bw - 55.0 * s,
                white,
                &b.label,
            );
            ui.rounded(
                bx + bw - 37.0 * s,
                by + 13.0 * s,
                25.0 * s,
                25.0 * s,
                12.5 * s,
                rgba(242, 232, 255, 22),
            );
            ui.text(
                Face::Medium,
                18.0 * s,
                bx + bw - 31.0 * s,
                by + 11.5 * s,
                white,
                "→",
            );
        } else if b.id == 4 {
            ui.rounded(
                bx,
                by,
                bw,
                bh,
                8.0 * s,
                mix(rgba(18, 30, 50, 255), rgba(25, 48, 68, 255), *anim),
            );
            ui.border(
                bx,
                by,
                bw,
                bh,
                8.0 * s,
                mix(rgba(88, 133, 162, 65), rgba(93, 224, 238, 150), *anim),
            );
            line(
                &mut ui,
                Face::SemiBold,
                13.0 * s,
                bx + 15.0 * s,
                by + 7.0 * s,
                bw - 44.0 * s,
                ink,
                &b.label,
            );
            line(
                &mut ui,
                Face::Regular,
                7.0 * s,
                bx + 15.0 * s,
                by + 25.0 * s,
                bw - 44.0 * s,
                muted,
                &lang::get(if title.local_single_player {
                    "ugn.home.multiplayer.local"
                } else if !title.allows_multiplayer {
                    title.multiplayer_disabled
                } else {
                    "ugn.home.multiplayer.subtitle"
                }),
            );
            ui.text(
                Face::Regular,
                18.0 * s,
                bx + bw - 26.0 * s,
                by + 6.0 * s,
                if b.enabled { cyan } else { muted },
                "→",
            );
        } else {
            ui.rounded(
                bx,
                by,
                bw,
                bh,
                7.0 * s,
                mix(rgba(18, 23, 41, 255), rgba(31, 36, 58, 255), *anim),
            );
            ui.border(
                bx,
                by,
                bw,
                bh,
                7.0 * s,
                mix(rgba(122, 137, 178, 31), rgba(168, 141, 226, 95), *anim),
            );
            if action_room == 0.0 {
                icon(
                    &mut ui,
                    b.id,
                    bx + 10.0 * s,
                    by + 10.0 * s,
                    s,
                    mix(muted, cyan, *anim),
                );
            }
            let text_inset = (30.0 * s).max(action_room + 4.0 * s);
            line(
                &mut ui,
                Face::Medium,
                9.0 * s,
                bx + text_inset,
                by + 9.0 * s,
                bw - text_inset - 8.0 * s,
                ink,
                &b.label,
            );
        }
        if focused {
            ui.border(
                bx - 2.0 * s,
                by - 2.0 * s,
                bw + 4.0 * s,
                bh + 4.0 * s,
                10.0 * s,
                cyan,
            );
        }
    }
    title.home_hover.set(hover);
    let footer_y = ui.h - 17.0 * s;
    let margin = 28.0 * s;
    let version = lang::tr("ugn.home.version", &[&horizon_core::VANILLA_VERSION]);
    let legal = lang::get("ugn.title.legal");
    let room = (ui.w - margin * 2.0) * 0.5;
    line(
        &mut ui,
        Face::Regular,
        7.2 * s,
        margin,
        footer_y,
        room - 8.0 * s,
        muted,
        &version,
    );
    let legal_size = ui.fit(Face::Regular, 7.0 * s, &legal, room);
    let legal_w = ui.measure(Face::Regular, legal_size, &legal);
    ui.text(
        Face::Regular,
        legal_size,
        ui.w - margin - legal_w,
        footer_y,
        rgba(112, 126, 151, 255),
        &legal,
    );
    ui.finish();
    if let Some((key, rect)) = tooltip {
        let lines = atlas.font.split(&Text::translate(key, &[]), 170.0);
        crate::ui::tooltip_menu(batch, atlas, &lines, cursor, rect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_test_keeps_worlds_and_settings_available_without_online_actions() {
        let mut title = Title::new(
            PathBuf::new(),
            Path::new("/nonexistent/ugn-title-test-resources"),
            "",
        );
        title.set_local_single_player(true);
        let controls = buttons(&title, 427.0, 240.0);
        for id in [1, 2, 3, PACKS, ABOUT, 6, 7] {
            assert!(controls.iter().any(|b| b.id == id && b.enabled));
        }
        assert!(controls.iter().all(|b| b.id != 8 && b.id != 5));
        let online = controls.iter().find(|b| b.id == 4).unwrap();
        assert!(!online.enabled);
        assert_eq!(
            title.button_tooltip(4),
            Some("ugn.home.multiplayer.local.tooltip")
        );
        assert_eq!(
            title.click(
                online.x + online.w / 2.0,
                online.y + online.h / 2.0,
                (427.0, 240.0)
            ),
            (Action::None, false)
        );
        title.open_server_list();
        assert!(matches!(title.mode, Mode::Main));
        title.set_local_single_player(false);
        assert!(
            buttons(&title, 427.0, 240.0)
                .iter()
                .any(|b| b.id == 4 && b.enabled)
        );
        title.allows_multiplayer = false;
        assert!(
            buttons(&title, 427.0, 240.0)
                .iter()
                .any(|b| b.id == 4 && !b.enabled)
        );
        assert_eq!(title.button_tooltip(4), Some(title.multiplayer_disabled));
    }
}
