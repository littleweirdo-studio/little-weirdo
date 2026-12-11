//! Terminal setup, event loop and application wiring.

use crate::input::{
    adjust_selected, apply_loaded_patch, computer_key_index, keyboard_note, menu_item_count,
    shift_keyboard_octave,
};
use crate::save::save_patch;
use crate::ui::draw_panel;
use crate::{AudioCommand, DeviceCommand, EditCommand, EditFeedback, Menu, SynthPanel};
use crossterm::{
    event::{
        self, Event, KeyCode, KeyEventKind, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
        PushKeyboardEnhancementFlags,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use little_weirdo::synth;
use ratatui::{Terminal, backend::CrosstermBackend};
use std::collections::HashSet;
use std::io::{self, Stdout};
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

pub(crate) fn run_terminal_ui(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    device_tx: &mpsc::Sender<DeviceCommand>,
    status_rx: &mpsc::Receiver<String>,
    edit_rx: &mpsc::Receiver<EditFeedback>,
    synth: &Arc<Mutex<synth::Synth>>,
    patch_dir: &Path,
) -> anyhow::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::REPORT_EVENT_TYPES)
    )?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let result = event_loop(
        &mut terminal,
        panel,
        audio_tx,
        device_tx,
        (status_rx, edit_rx),
        synth,
        patch_dir,
    );
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        PopKeyboardEnhancementFlags,
        LeaveAlternateScreen
    )?;
    terminal.show_cursor()?;
    result
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    device_tx: &mpsc::Sender<DeviceCommand>,
    receivers: (&mpsc::Receiver<String>, &mpsc::Receiver<EditFeedback>),
    synth: &Arc<Mutex<synth::Synth>>,
    patch_dir: &Path,
) -> anyhow::Result<()> {
    let (status_rx, edit_rx) = receivers;
    let mut held_notes = HashSet::new();
    loop {
        while let Ok(status) = status_rx.try_recv() {
            panel.device_status = status;
        }
        if let Ok(feedback) = edit_rx.try_recv() {
            panel.edit_pending = false;
            if feedback.accepted {
                let patch = {
                    let mut synth = synth
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    synth.control().get_current_patch()
                };
                let reset_layer = matches!(
                    feedback.command,
                    EditCommand::SetMode(_) | EditCommand::ToggleFm(_) | EditCommand::LoadPatch(_)
                );
                if let EditCommand::LoadPatch(index) = feedback.command {
                    panel.patch_id = index;
                    apply_loaded_patch(panel, &patch);
                }
                panel.fm_enabled = patch.fm_config.enabled;
                panel.editor.replace_patch(patch, reset_layer);
                if reset_layer {
                    for note in held_notes.drain() {
                        audio_tx.send(AudioCommand::NoteOff(note))?;
                    }
                    panel.held_keyboard_notes.clear();
                    panel.device_status = match feedback.command {
                        EditCommand::LoadPatch(_) => {
                            format!("Loaded {}; active notes stopped", panel.patch_name)
                        }
                        _ => "Mode changed; active notes stopped".into(),
                    };
                }
            } else {
                panel.device_status = match feedback.command {
                    EditCommand::LoadPatch(index) => {
                        format!("Patch {index} rejected; current patch unchanged")
                    }
                    _ => "Edit rejected; synth unchanged".into(),
                };
            }
        }
        terminal.draw(|frame| draw_panel(frame, panel))?;
        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if let Some(note_index) = computer_key_index(key.code) {
            let note = keyboard_note(note_index, panel.keyboard_octave_shift);
            match key.kind {
                KeyEventKind::Press if held_notes.insert(note) => {
                    audio_tx.send(AudioCommand::NoteOn(note, 127))?;
                    panel.held_keyboard_notes.insert(note);
                }
                KeyEventKind::Release if held_notes.remove(&note) => {
                    audio_tx.send(AudioCommand::NoteOff(note))?;
                    panel.held_keyboard_notes.remove(&note);
                }
                KeyEventKind::Press | KeyEventKind::Repeat | KeyEventKind::Release => {}
            }
            continue;
        }
        if key.kind == KeyEventKind::Release {
            continue;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => break,
            KeyCode::Char('+') | KeyCode::Char('=') => {
                shift_keyboard_octave(panel, &mut held_notes, audio_tx, 1)?;
            }
            KeyCode::Char('-') => {
                shift_keyboard_octave(panel, &mut held_notes, audio_tx, -1)?;
            }
            KeyCode::Tab => {
                panel.menu = match panel.menu {
                    Menu::Fm => Menu::Voices,
                    Menu::Voices => Menu::Effects,
                    Menu::Effects => Menu::Envelope,
                    Menu::Envelope => Menu::Routing,
                    Menu::Routing => Menu::Mixer,
                    Menu::Mixer => Menu::Live,
                    Menu::Live => Menu::Devices,
                    Menu::Devices => Menu::SavePatch,
                    Menu::SavePatch => Menu::Fm,
                };
                panel.selected = panel.selected.min(menu_item_count(panel.menu) - 1);
            }
            KeyCode::Up => panel.selected = panel.selected.saturating_sub(1),
            KeyCode::Down => {
                panel.selected = (panel.selected + 1).min(menu_item_count(panel.menu) - 1)
            }
            KeyCode::Left => adjust_selected(panel, audio_tx, device_tx, false)?,
            KeyCode::Right => adjust_selected(panel, audio_tx, device_tx, true)?,
            KeyCode::Char('s') if panel.edit_pending => {
                panel.device_status = "Wait for the current edit before saving".into();
            }
            KeyCode::Char('s') => {
                let patch = {
                    let mut synth = synth
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    synth.control().get_current_patch()
                };
                panel.device_status = match save_patch(patch_dir, &panel.patch_name, &patch) {
                    Ok(path) => format!("Saved {}", path.display()),
                    Err(error) => format!("Save failed: {error}"),
                };
            }
            _ => {}
        }
    }
    for note in held_notes {
        audio_tx.send(AudioCommand::NoteOff(note))?;
    }
    panel.held_keyboard_notes.clear();
    Ok(())
}
