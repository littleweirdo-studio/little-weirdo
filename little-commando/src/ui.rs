//! Ratatui rendering for the synth panel.

use crate::audio::LIVE_SAMPLE_COUNT;
use crate::input::keyboard_note;
use crate::{Menu, SynthPanel};
use little_weirdo::effects::filter::shelf_gain_db;
use ratatui::style::Stylize;
use ratatui::widgets::Padding;
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Axis, Block, Borders, Chart, Dataset, GraphType, List, ListItem, Paragraph, Tabs},
};

fn on_off(enabled: bool) -> &'static str {
    if enabled { "[✔]" } else { "[ ]" }
}

fn on_off_select(select: i8) -> &'static str {
    if select == -1 {
        "🚫"
    } else {
        ["⌁ LFO 0", "⌁ LFO 1", "⌁ LFO 2", "⌁ LFO 3"][select as usize % 4]
    }
}

fn filter_kind_name(kind: u8) -> &'static str {
    [
        "Low-pass",
        "High-pass",
        "Band-pass",
        "Notch",
        "Low shelf",
        "High shelf",
    ][kind as usize % 6]
}

fn filter_slope_name(slope: u8) -> &'static str {
    ["12 dB/oct", "24 dB/oct"][slope as usize % 2]
}

fn distortion_kind_name(kind: u8) -> &'static str {
    ["Hard", "Soft", "Softer"][kind as usize % 3]
}

pub(crate) fn draw_panel(frame: &mut ratatui::Frame<'_>, panel: &SynthPanel) {
    const LOGO: &str = include_str!("logo.txt");

    let area = frame.area();
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(11), // Increased to fit the logo
            Constraint::Length(3),
            Constraint::Length(4),
            Constraint::Min(8),
            Constraint::Length(3),
        ])
        .split(area);

    // Split header horizontally for title and logo
    let header_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(80), Constraint::Percentage(20)])
        .split(layout[0]);

    let mut title_text = vec![
        Line::from("▐▀▀▀▀────────────────────────────────────────────────────────────────────┐"),
        Line::from("│ ⡇ ⡇⢹⠁⢹⠁⡇ ⣏⡉ ⡇⢸⣏⡉⡇⣏⡱⡏⢱⡎⢱                                                │"),
        Line::from("│ ⠧⠤⠇⠸ ⠸ ⠧⠤⠧⠤ ⠟⠻⠧⠤⠇⠇⠱⠧⠜⠣⠜ - Hi SQυεΛκY Things Cαη ħαρρεη α⊥ αηψ тıмε!    │"),
        Line::from("└────────────────────────────────────────────────────────────────────────┘"),
        Line::from(""),
    ];

    match panel.menu {
        Menu::Fm => title_text.push(Line::from(
            " 👉 🎛️ Change the parameters of the FM synthesizer part.",
        )),
        Menu::Voices => title_text.push(Line::from(
            " 👉 🎛️ Change the parameters of the additive synthesizer part.",
        )),
        Menu::Effects => title_text.push(Line::from(
            " 👉 🎛️ Change the parameters of effect rack part.",
        )),
        Menu::Envelope => title_text.push(Line::from(
            " 👉 🎛️ Change the parameters of the ADSR envelope.",
        )),
        Menu::Live => title_text.push(Line::from(" 🎧 Show the live output ot the synthesizer.")),
        Menu::Devices => title_text.push(Line::from(
            " Select the  🔊 audio output and 🎹 midi-in device(s).",
        )),
        Menu::SavePatch => title_text.push(Line::from(" ✨ Load and save patches.")),
        Menu::Mixer => title_text.push(Line::from(
            " 👉 🎛️ Change the parameters of the sound mixer.",
        )),
        Menu::Routing => {
            title_text.push(Line::from(" 👉 🎛️ Change the parameters of the routing."))
        }
    }

    title_text.push(Line::from(""));
    title_text.push(
        Line::from(" 🌈 SQUEAKINESS COMES IN WAVES! 🌊 ")
            .style(Style::new().white())
            .bg(Color::LightYellow),
    );

    let title = Paragraph::new(title_text)
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .block(Block::default().borders(Borders::BOTTOM));

    frame.render_widget(title, header_chunks[0]);

    let logo = Paragraph::new(LOGO)
        .style(Style::default().fg(Color::LightMagenta))
        .alignment(Alignment::Right)
        .block(Block::default().borders(Borders::BOTTOM));
    frame.render_widget(logo, header_chunks[1]);

    let selected_menu = match panel.menu {
        Menu::Fm => 0,
        Menu::Voices => 1,
        Menu::Effects => 2,
        Menu::Envelope => 3,
        Menu::Routing => 4,
        Menu::Mixer => 5,
        Menu::Live => 6,
        Menu::Devices => 7,
        Menu::SavePatch => 8,
    };
    let menus = Tabs::new([
        "FM VOICE",
        "ADD/SUB VOICE",
        "EFFECTS",
        "ENVELOPE",
        "ROUTING",
        "MIXER",
        "LIVE",
        "DEVICES",
        "PATCH",
    ])
    .select(selected_menu)
    .highlight_style(
        Style::default()
            .fg(Color::Black)
            .bg(Color::LightMagenta)
            .add_modifier(Modifier::BOLD),
    )
    .style(Style::default().fg(Color::DarkGray))
    .divider("  ")
    .block(Block::default().borders(Borders::BOTTOM));
    frame.render_widget(menus, layout[1]);

    let keyboard_block = Block::default()
        .title(format!(
            "▀▀▀▀ KEYBOARD C{}-C{}  (+/- octave) ",
            3 + panel.keyboard_octave_shift,
            4 + panel.keyboard_octave_shift
        ))
        .borders(Borders::ALL)
        .padding(Padding {
            left: 5,
            right: 5,
            top: 1,
            bottom: 0,
        });
    let keyboard_area = keyboard_block.inner(layout[2]);
    frame.render_widget(keyboard_block, layout[2]);
    let key_areas = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Ratio(1, 8); 8])
        .split(keyboard_area);
    for (index, key_area) in key_areas.iter().enumerate() {
        let note = keyboard_note(index as u8, panel.keyboard_octave_shift);
        let active = panel.held_keyboard_notes.contains(&note);
        let key = Paragraph::new(
            (if active {
                "██▓▒▒░  ░▒▒▓██"
            } else {
                "█▓▒░▒▓█"
            })
            .to_string(),
        )
        .alignment(Alignment::Center)
        .style(if active {
            Style::default().fg(Color::White).bg(Color::LightMagenta)
        } else {
            Style::default().bg(Color::White).fg(Color::LightCyan)
        });
        frame.render_widget(key, *key_area);
    }

    let values = match panel.menu {
        Menu::Fm => vec![
            format!("└──FM Synthesis           : {}", on_off(panel.fm_enabled)),
            format!("   ├─ Carrier waveform    : {:03}", panel.carrier_waveform),
            format!(
                "   ├─ Modulator waveform  : {:03}",
                panel.modulator_waveform
            ),
            format!("   ├─ Modulator ratio     : {} : 1", panel.modulator_ratio),
            format!(
                "   └─ Modulation depth    : {} Hz",
                panel.modulation_depth_hz
            ),
        ],
        Menu::Voices => vec![
            format!(
                "├─ Voice waveform ({:03})   : {:03}",
                panel.waveform_count, panel.selected_voice
            ),
            format!(
                "├─ Glide                  : {}",
                on_off(panel.glide_enabled)
            ),
            format!("├─ Glide time             : {:03} ms", panel.glide_rate_ms),
            format!("└─ Noise                  : {:?}", panel.selected_noise),
        ],
        Menu::Effects => vec![
            format!("├──Delay          : {}", on_off(panel.delay_enabled)),
            format!("│   ├─ Time       : {} ms", panel.delay_time_ms),
            format!("│   ├─ Mix        : {}%", panel.delay_mix),
            format!("│   └─ Feedback   : {}%", panel.delay_feedback),
            format!("├──Flanger        : {}", on_off(panel.flanger_enabled)),
            format!("│   ├─ Base delay : {} ms", panel.flanger_base_delay_ms),
            format!("│   ├─ Depth      : {} ms", panel.flanger_depth_ms),
            format!("│   ├─ Rate       : {} Hz", panel.flanger_rate_hz),
            format!("│   └─ Mix        : {}%", panel.flanger_mix),
            format!("├──Filter         : {}", on_off(panel.filter_enabled)),
            format!("│   ├─ Cutoff     : {}", panel.filter_cutoff),
            if matches!(panel.filter_kind, 4 | 5) {
                format!(
                    "│   ├─ Shelf gain : {:+} dB",
                    shelf_gain_db(panel.filter_resonance)
                )
            } else {
                format!("│   ├─ Resonance  : {}", panel.filter_resonance)
            },
            format!(
                "│   ├─ Type       : {}",
                filter_kind_name(panel.filter_kind)
            ),
            format!(
                "│   └─ Slope      : {}",
                filter_slope_name(panel.filter_slope)
            ),
            format!("└──Distortion     : {}", on_off(panel.distortion_enabled)),
            format!(
                "   ├─  Curve      : {}",
                distortion_kind_name(panel.distortion_kind)
            ),
            format!("   └─  Threshold  : {}", panel.distortion_threshold),
            format!(
                "└──Filter target  : {}",
                if panel.filter_external {
                    "External (no codec)"
                } else {
                    "Internal"
                }
            ),
        ],
        Menu::Envelope => vec![
            format!("├─ Attack     : {} ms", panel.attack_time_ms),
            format!("├─ Decay      : {} ms", panel.decay_time_ms),
            format!("├─ Sustain    : {}%", panel.sustain_level),
            format!("└─ Release    : {} ms", panel.release_time_ms),
        ],
        Menu::Live => Vec::new(),
        Menu::Devices => vec![
            format!(
                "├──Audio Output    : {}",
                panel
                    .audio_devices
                    .get(panel.selected_audio_device)
                    .unwrap_or(&"None".to_string())
            ),
            format!(
                "└──MIDI Input      : {}",
                panel
                    .midi_ports
                    .get(panel.selected_midi_port)
                    .unwrap_or(&"None".to_string())
            ),
        ],
        Menu::SavePatch => vec![format!("└──Patch Name   : {}", panel.patch_name)],
        Menu::Mixer => vec![
            format!("├──Main gain    : {}", panel.main_gain),
            format!("└──Voice gain   : {}", panel.voice_gain),
        ],
        Menu::Routing => vec![
            format!(
                "├──LFO to Filter      : {}",
                on_off_select(panel.lfo_to_filter)
            ),
            format!(
                "├──LFO to Freq        : {}",
                on_off_select(panel.lfo_to_freq)
            ),
            format!("├──LFO to Freq Amount : {}", panel.lfo_to_freq_amount),
            format!(
                "├──LFO to Balance     : {}",
                on_off_select(panel.lfo_to_balance)
            ),
            "└──LFO 0".to_string(),
            format!("│   ├─ LFO Waveform   : {}", panel.lfo_waveform[0]),
            format!("│   └─ LFO Time       : {}", panel.lfo_time[0]),
            "└──LFO 1".to_string(),
            format!("│   ├─ LFO Waveform   : {}", panel.lfo_waveform[1]),
            format!("│   └─ LFO Time       : {}", panel.lfo_time[1]),
            "└──LFO 2".to_string(),
            format!("│   ├─ LFO Waveform   : {}", panel.lfo_waveform[2]),
            format!("│   └─ LFO Time       : {}", panel.lfo_time[2]),
            "└──LFO 3".to_string(),
            format!("    ├─ LFO Waveform   : {}", panel.lfo_waveform[3]),
            format!("    └─ LFO Time       : {}", panel.lfo_time[3]),
        ],
    };
    let items = values
        .iter()
        .map(|value| ListItem::new(value.as_str()))
        .collect::<Vec<_>>();
    let settings = List::new(items)
        .block(
            Block::default()
                .title(match panel.menu {
                    Menu::Fm => "▀▀▀▀ FM PARAMETERS ",
                    Menu::Voices => "▀▀▀▀ VOICES ",
                    Menu::Effects => "▀▀▀▀ EFFECTS ",
                    Menu::Envelope => "▀▀▀▀ ENVELOPE ",
                    Menu::Live => "▀▀▀▀ LIVE AUDIO ",
                    Menu::Devices => "▀▀▀▀ DEVICES ",
                    Menu::SavePatch => "▀▀▀▀ PATCHES ",
                    Menu::Mixer => "▀▀▀▀ MIXER ",
                    Menu::Routing => "▀▀▀▀ ROUTING ",
                })
                .borders(Borders::ALL),
        )
        .highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol(" > ");
    let mut state = ratatui::widgets::ListState::default();
    state.select(Some(panel.selected));
    if panel.menu == Menu::Live {
        let live_samples = panel.live_audio.snapshot();
        let peak = live_samples
            .iter()
            .map(|(_, sample)| sample.abs())
            .fold(0.0f64, f64::max);
        let rms = (live_samples
            .iter()
            .map(|(_, sample)| sample * sample)
            .sum::<f64>()
            / LIVE_SAMPLE_COUNT as f64)
            .sqrt();
        let content = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(78), Constraint::Percentage(22)])
            .split(layout[3]);
        let chart = Chart::new(vec![
            Dataset::default()
                .name("Output")
                .graph_type(GraphType::Line)
                .style(Style::default().fg(Color::LightCyan))
                .data(&live_samples),
        ])
        .block(
            Block::default()
                .title(" LIVE AUDIO STREAM - RECENT SAMPLES ")
                .borders(Borders::ALL),
        )
        .x_axis(
            Axis::default()
                .bounds([0.0, (LIVE_SAMPLE_COUNT - 1) as f64])
                .labels(vec![Span::raw("OLD"), Span::raw("NOW")]),
        )
        .y_axis(Axis::default().bounds([-1.0, 1.0]).labels(vec![
            Span::raw("-1"),
            Span::raw("0"),
            Span::raw("1"),
        ]));
        frame.render_widget(chart, content[0]);

        let levels = Paragraph::new(format!("Peak\n{peak:.3}\n\nRMS\n{rms:.3}"))
            .alignment(Alignment::Center)
            .block(Block::default().title(" LEVEL ").borders(Borders::ALL));
        frame.render_widget(levels, content[1]);
    } else if panel.menu == Menu::Envelope {
        let content = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
            .split(layout[3]);
        let attack = panel.attack_time_ms as f64;
        let decay = panel.decay_time_ms as f64;
        let sustain = panel.sustain_level as f64 / 100.0;
        let release = panel.release_time_ms as f64;
        let sustain_duration = (attack + decay + release).max(100.0);
        let sustain_end = attack + decay + sustain_duration;
        let release_end = sustain_end + release;
        let envelope_points = vec![
            (0.0, 0.0),
            (attack, 1.0),
            (attack + decay, sustain),
            (sustain_end, sustain),
            (release_end, 0.0),
        ];
        let envelope_chart = Chart::new(vec![
            Dataset::default()
                .name("Amplitude")
                .graph_type(GraphType::Line)
                .style(Style::default().fg(Color::LightCyan))
                .data(&envelope_points),
        ])
        .block(
            Block::default()
                .title(" ADSR ENVELOPE ")
                .borders(Borders::ALL),
        )
        .x_axis(
            Axis::default()
                .bounds([0.0, release_end.max(1.0)])
                .labels(vec![
                    Span::raw("0 ms"),
                    Span::raw(format!("{release_end:.0} ms")),
                ]),
        )
        .y_axis(Axis::default().bounds([0.0, 1.0]).labels(vec![
            Span::raw("0%"),
            Span::raw("50%"),
            Span::raw("100%"),
        ]));
        frame.render_stateful_widget(settings, content[0], &mut state);
        frame.render_widget(envelope_chart, content[1]);
    } else if panel.menu == Menu::Fm && panel.selected < 3 && panel.selected > 0 {
        let content = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
            .split(layout[3]);
        frame.render_stateful_widget(settings, content[0], &mut state);

        let waveform_index = if panel.selected == 1 {
            panel.carrier_waveform
        } else {
            panel.modulator_waveform
        };
        let waveform_name = if panel.selected == 1 {
            "CARRIER".to_string()
        } else {
            "MODULATOR".to_string()
        };
        let chart = draw_waveform(panel, waveform_index, waveform_name);
        frame.render_widget(chart, content[1]);
    } else if panel.menu == Menu::Voices && panel.selected == 0 {
        let content = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
            .split(layout[3]);
        frame.render_stateful_widget(settings, content[0], &mut state);
        let chart = draw_waveform(panel, panel.selected_voice, String::new());
        frame.render_widget(chart, content[1]);
    } else if panel.menu == Menu::Routing
        && (panel.selected == 5
            || panel.selected == 8
            || panel.selected == 11
            || panel.selected == 14)
    {
        let content = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
            .split(layout[3]);
        frame.render_stateful_widget(settings, content[0], &mut state);

        let selected_waveform = if panel.selected == 5 {
            panel.lfo_waveform[0]
        } else if panel.selected == 8 {
            panel.lfo_waveform[1]
        } else if panel.selected == 11 {
            panel.lfo_waveform[2]
        } else {
            panel.lfo_waveform[3]
        };
        let chart = draw_waveform(panel, selected_waveform, String::new());
        frame.render_widget(chart, content[1]);
    } else {
        frame.render_stateful_widget(settings, layout[3], &mut state);
    }

    let footer = Paragraph::new(vec![
        Line::from(Span::styled("[ 1 - 8 ├────play note [ + / - ├────octave change [ ↑ / ↓ ├────select parameter [ ← / → ├────edit parameter [ Tab ├────change menu [ q  ├────quit", Style::default().fg(Color::White).bg(Color::LightCyan))),
        Line::from(Span::styled(
            format!("🎹: {} - 🔊: {}", panel.midi_status, panel.device_status),
            Style::default().fg(Color::DarkGray),
        ))
        ])
    .block(Block::default().borders(Borders::TOP));
    frame.render_widget(footer, layout[4]);
}

fn draw_waveform(panel: &SynthPanel, waveform_index: u8, waveform_name: String) -> Chart<'_> {
    let samples = &panel.waveform_plots[waveform_index as usize];

    Chart::new(vec![
        Dataset::default()
            .name(format!("Waveform {:03}", waveform_index))
            .graph_type(GraphType::Line)
            .style(Style::default().fg(Color::Rgb(100, 10, 50)))
            .data(samples),
    ])
    .block(
        Block::default()
            .title(format!(" {waveform_name} WAVEFORM "))
            .borders(Borders::ALL),
    )
    .x_axis(
        Axis::default()
            .bounds([0.0, samples.len().saturating_sub(1) as f64])
            .labels(vec![
                Span::raw("0"),
                Span::raw(format!("{}", samples.len() - 1)),
            ]),
    )
    .y_axis(Axis::default().bounds([-1.0, 1.0]).labels(vec![
        Span::raw("-1"),
        Span::raw("0"),
        Span::raw("1"),
    ]))
}
