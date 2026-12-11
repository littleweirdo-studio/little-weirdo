//! Ratatui rendering for the synth panel.

use crate::audio::LIVE_SAMPLE_COUNT;
use crate::editor::mode_name;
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

fn shown<T: std::fmt::Display>((value, mixed): (T, bool)) -> String {
    if mixed {
        "mixed".to_owned()
    } else {
        value.to_string()
    }
}

fn envelope_points(
    attack: f64,
    decay: f64,
    sustain: f64,
    sustain_end: f64,
    release_end: f64,
    reversed: bool,
) -> Vec<(f64, f64)> {
    if reversed {
        // The synth smooths both note edges; this graph shows the idealized shape.
        vec![
            (0.0, 0.0),
            (0.0, 1.0),
            (attack, 0.0),
            (attack + decay, 1.0 - sustain),
            (sustain_end, 1.0 - sustain),
            (release_end, 1.0),
            (release_end, 0.0),
        ]
    } else {
        vec![
            (0.0, 0.0),
            (attack, 1.0),
            (attack + decay, sustain),
            (sustain_end, sustain),
            (release_end, 0.0),
        ]
    }
}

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

    let editor = &panel.editor;
    let patch = &editor.patch;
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
        Menu::Voices => {
            let disabled = if editor.oscillator_controls_enabled() {
                ""
            } else {
                " (unavailable)"
            };
            let glide = editor.value(|i| patch.voices[i].glide);
            let noise = editor.value(|i| patch.voices[i].noise);
            vec![
                format!(
                    "├─ Synth mode             : {}{}",
                    mode_name(patch.synth_config.mode),
                    if patch.fm_config.enabled {
                        " (FM fixed)"
                    } else {
                        ""
                    }
                ),
                format!("├─ Edit layer             : {}", editor.layer_label()),
                format!(
                    "├─ Voice waveform ({:03})   : {}{}",
                    panel.waveform_count,
                    shown(editor.value(|i| patch.voices[i].soundbank_index)),
                    disabled
                ),
                format!(
                    "├─ Glide                  : {}{}",
                    if glide.1 { "mixed" } else { on_off(glide.0) },
                    disabled
                ),
                format!(
                    "├─ Glide time             : {} ms{}",
                    shown(editor.value(|i| patch.voices[i].glide_rate)),
                    disabled
                ),
                format!(
                    "├─ Noise                  : {}{}",
                    if noise.1 {
                        "mixed".to_owned()
                    } else {
                        format!("{:?}", noise.0)
                    },
                    disabled
                ),
                format!(
                    "├─ Detune                 : {} semitones{}",
                    shown(editor.value(|i| patch.voices[i].detune)),
                    disabled
                ),
                format!(
                    "├─ Frequency detune       : {} Hz{}",
                    shown(editor.value(|i| patch.voices[i].freq_detune)),
                    disabled
                ),
                format!(
                    "└─ Voice gain             : {}%",
                    shown(editor.value(|i| patch.mixer_config.gain_voices[i]))
                ),
            ]
        }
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
                "│   ├─ Slope      : {}",
                filter_slope_name(panel.filter_slope)
            ),
            format!(
                "│   └─ Target     : {}",
                if panel.filter_external {
                    "External (no codec)"
                } else {
                    "Internal"
                }
            ),
            format!("├──Distortion     : {}", on_off(panel.distortion_enabled)),
            format!(
                "│   ├─ Curve      : {}",
                distortion_kind_name(panel.distortion_kind)
            ),
            format!("│   └─ Threshold  : {}", panel.distortion_threshold),
            format!("└──Bitcrunch      : {}", on_off(panel.bitcrunch.enabled)),
            format!(
                "    ├─ Quantize step (×2/÷2): {}",
                panel.bitcrunch.quantize_step
            ),
            format!(
                "    └─ Sample hold          : {} samples",
                panel.bitcrunch.sample_hold_interval
            ),
        ],
        Menu::Envelope => vec![
            format!("├─ Edit layer : {}", editor.layer_label()),
            format!(
                "├─ Attack     : {} ms",
                shown(editor.envelope_value(|i| patch.envelops[i].attack_time))
            ),
            format!(
                "├─ Decay      : {} ms",
                shown(editor.envelope_value(|i| patch.envelops[i].decay_time))
            ),
            format!(
                "├─ Sustain    : {}%",
                shown(editor.envelope_value(|i| patch.envelops[i].sustain_level))
            ),
            format!(
                "├─ Release    : {} ms",
                shown(editor.envelope_value(|i| patch.envelops[i].release_time))
            ),
            format!(
                "└─ Reverse    : {}",
                match editor.reversed_envelope() {
                    (_, true) => "mixed",
                    (enabled, false) => on_off(enabled),
                }
            ),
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
        Menu::Mixer => vec![format!("└──Main gain    : {}", panel.main_gain)],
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
        .enumerate()
        .map(|(index, value)| {
            let disabled = match panel.menu {
                Menu::Voices => {
                    (index == 0 && patch.fm_config.enabled)
                        || (index == 1 && editor.layer_count() == 0)
                        || ((2..=7).contains(&index) && !editor.oscillator_controls_enabled())
                }
                Menu::Envelope => index == 0 && editor.layer_count() == 0,
                Menu::Fm => {
                    matches!(
                        patch.source,
                        little_weirdo::synth::patch::SoundSource::Samples(_)
                    ) || (index > 0 && !patch.fm_config.enabled)
                }
                _ => false,
            };
            let item = ListItem::new(value.as_str());
            if disabled {
                item.style(Style::default().fg(Color::DarkGray))
            } else {
                item
            }
        })
        .collect::<Vec<_>>();
    let settings = List::new(items)
        .block(
            Block::default()
                .title(match panel.menu {
                    Menu::Fm => "▀▀▀▀ FM PARAMETERS ".to_owned(),
                    Menu::Voices => "▀▀▀▀ VOICES ".to_owned(),
                    Menu::Effects => "▀▀▀▀ EFFECTS ".to_owned(),
                    Menu::Envelope => format!("▀▀▀▀ ENVELOPE — LAYER {} ", editor.layer_label()),
                    Menu::Live => "▀▀▀▀ LIVE AUDIO ".to_owned(),
                    Menu::Devices => "▀▀▀▀ DEVICES ".to_owned(),
                    Menu::SavePatch => "▀▀▀▀ PATCHES ".to_owned(),
                    Menu::Mixer => "▀▀▀▀ MIXER ".to_owned(),
                    Menu::Routing => "▀▀▀▀ ROUTING ".to_owned(),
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
        // When settings are mixed, the graph previews the first voice in the group.
        let attack = f64::from(editor.envelope_value(|i| patch.envelops[i].attack_time).0);
        let decay = f64::from(editor.envelope_value(|i| patch.envelops[i].decay_time).0);
        let sustain = f64::from(
            editor
                .envelope_value(|i| patch.envelops[i].sustain_level)
                .0
                .clamp(0, 100),
        ) / 100.0;
        let release = f64::from(editor.envelope_value(|i| patch.envelops[i].release_time).0);
        let sustain_duration = (attack + decay + release).max(100.0);
        let sustain_end = attack + decay + sustain_duration;
        let release_end = sustain_end + release;
        let envelope_points = envelope_points(
            attack,
            decay,
            sustain,
            sustain_end,
            release_end,
            editor.reversed_envelope().0,
        );
        let envelope_chart = Chart::new(vec![
            Dataset::default()
                .name("Amplitude")
                .graph_type(GraphType::Line)
                .style(Style::default().fg(Color::LightCyan))
                .data(&envelope_points),
        ])
        .block(
            Block::default()
                .title(" ADSR ENVELOPE — IDEAL, FIRST VOICE IF MIXED ")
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
    } else if panel.menu == Menu::Voices
        && panel.selected == 2
        && editor.oscillator_controls_enabled()
    {
        let content = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
            .split(layout[3]);
        frame.render_stateful_widget(settings, content[0], &mut state);
        let chart = draw_waveform(
            panel,
            editor.value(|i| patch.voices[i].soundbank_index).0,
            String::new(),
        );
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
    let samples = panel
        .waveform_plots
        .get(usize::from(waveform_index))
        .map_or(&[][..], Vec::as_slice);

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
                Span::raw(format!("{}", samples.len().saturating_sub(1))),
            ]),
    )
    .y_axis(Axis::default().bounds([-1.0, 1.0]).labels(vec![
        Span::raw("-1"),
        Span::raw("0"),
        Span::raw("1"),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support;
    use little_weirdo::synth::patch::{Patch, SynthMode};
    use ratatui::{Terminal, backend::TestBackend};

    fn render(panel: &SynthPanel, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw_panel(frame, panel)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    #[test]
    fn mode_layer_and_mixed_values_are_visible() {
        let mut patch = test_support::patch();
        patch.synth_config.mode = SynthMode::QuadPoly;
        patch.voices[0].detune = 1;
        patch.voices[2].detune = 2;
        let mut panel = test_support::panel(patch);
        panel.editor.step_layer(true);
        let screen = render(&panel, 140, 50);
        assert!(screen.contains("Quad"));
        assert!(screen.contains("1 / 2"));
        assert!(screen.contains("mixed"));
        assert!(screen.contains("Voice gain"));
        panel.menu = Menu::Envelope;
        let screen = render(&panel, 140, 50);
        assert!(screen.contains("ENVELOPE — LAYER 1 / 2"));
        assert!(screen.contains("Edit layer"));
        panel.menu = Menu::Mixer;
        let screen = render(&panel, 140, 50);
        assert!(screen.contains("Main gain"));
        assert!(!screen.contains("Voice gain"));
    }

    #[test]
    fn sample_controls_are_marked_unavailable_and_small_terminals_render() {
        let patch: Patch =
            serde_json::from_str(include_str!("../soundbank/synth/patches/sf_flute.json")).unwrap();
        let panel = test_support::panel(patch);
        let screen = render(&panel, 140, 50);
        assert!(screen.contains("Voice waveform"));
        assert!(screen.contains("unavailable"));
        render(&panel, 40, 18);
    }

    #[test]
    fn reverse_row_shows_mixed_and_graph_uses_inverted_shape() {
        let mut patch = test_support::patch();
        patch.synth_config.mode = SynthMode::QuadPoly;
        patch.routering_config.voices_to_envelop = [0, 1, 0, 1, 0, 1, 0, 1];
        patch.reversed_envelopes = 1;
        let mut panel = test_support::panel(patch);
        panel.menu = Menu::Envelope;
        let screen = render(&panel, 140, 50);
        assert!(screen.contains("Reverse"));
        assert!(screen.contains("mixed"));

        let normal = envelope_points(10.0, 20.0, 0.25, 60.0, 100.0, false);
        let reverse = envelope_points(10.0, 20.0, 0.25, 60.0, 100.0, true);
        assert_eq!(normal[1], (10.0, 1.0));
        assert_eq!(reverse[2], (10.0, 0.0));
        assert_eq!(reverse[3], (30.0, 0.75));
        assert_eq!(reverse[5], (100.0, 1.0));
        assert_eq!(reverse[6], (100.0, 0.0));
    }

    #[test]
    fn filter_target_is_nested_after_slope_and_before_distortion() {
        let mut panel = test_support::panel(test_support::patch());
        panel.menu = Menu::Effects;
        let screen = render(&panel, 140, 50);
        let slope = screen.find("Slope").unwrap();
        let target = screen.find("└─ Target").unwrap();
        let distortion = screen.find("Distortion").unwrap();
        assert!(slope < target && target < distortion);
    }

    #[test]
    fn bitcrunch_settings_are_visible_when_scrolling_effects() {
        let mut patch = test_support::patch();
        patch.bitcrunch_config.enabled = true;
        patch.bitcrunch_config.quantize_step = 512;
        patch.bitcrunch_config.sample_hold_interval = 7;
        let mut panel = test_support::panel(patch);
        panel.menu = Menu::Effects;
        panel.selected = 20;
        let screen = render(&panel, 140, 35);
        assert!(screen.contains("Bitcrunch"));
        assert!(screen.contains("Quantize step"));
        assert!(screen.contains("512"));
        assert!(screen.contains("7 samples"));
    }

    #[test]
    fn sentinel_waveforms_do_not_crash_the_graph() {
        let mut patch = test_support::patch();
        for voice in &mut patch.voices {
            voice.soundbank_index = 255;
        }
        let mut panel = test_support::panel(patch);
        panel.selected = 2;
        render(&panel, 140, 50);
    }
}
