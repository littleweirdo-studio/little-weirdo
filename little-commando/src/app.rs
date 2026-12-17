//! Terminal setup, event loop and application wiring.

use crate::input::{
    adjust_selected, apply_loaded_patch, computer_key_index, keyboard_note, menu_item_count,
    shift_keyboard_octave,
};
use crate::save::save_patch;
use crate::ui::draw_panel;
use crate::{
    AudioCommand, DeviceCommand, EditCommand, EditFeedback, Menu, NoteInputMode, SynthPanel,
};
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

#[cfg(unix)]
fn terminal_supports_keyboard_protocol() -> bool {
    if std::env::var("TERM_PROGRAM").is_ok_and(|program| program == "Apple_Terminal") {
        return false;
    }

    crossterm::terminal::supports_keyboard_enhancement().unwrap_or(false)
}

#[cfg(not(unix))]
fn terminal_supports_keyboard_protocol() -> bool {
    false
}

pub(crate) fn run_terminal_ui(
    panel: &mut SynthPanel,
    audio_tx: &mpsc::Sender<AudioCommand>,
    device_tx: &mpsc::Sender<DeviceCommand>,
    status_rx: &mpsc::Receiver<String>,
    edit_rx: &mpsc::Receiver<EditFeedback>,
    synth: &Arc<Mutex<synth::Synth>>,
    patch_dir: &Path,
) -> anyhow::Result<()> {
    let keyboard_protocol_supported = terminal_supports_keyboard_protocol();
    panel.key_release_supported = cfg!(windows) || keyboard_protocol_supported;
    panel.note_input_mode = if panel.key_release_supported {
        NoteInputMode::Hold
    } else {
        NoteInputMode::Toggle
    };

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    if keyboard_protocol_supported {
        // Printable note keys need CSI-u reports for their release events.
        execute!(
            stdout,
            PushKeyboardEnhancementFlags(
                KeyboardEnhancementFlags::REPORT_EVENT_TYPES
                    | KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES,
            )
        )?;
    }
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
    if keyboard_protocol_supported {
        execute!(terminal.backend_mut(), PopKeyboardEnhancementFlags)?;
    }
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    result
}

fn update_keyboard_note(
    mode: NoteInputMode,
    kind: KeyEventKind,
    note: u8,
    active_notes: &mut HashSet<u8>,
) -> Option<bool> {
    match mode {
        NoteInputMode::Hold => match kind {
            KeyEventKind::Press if active_notes.insert(note) => Some(true),
            KeyEventKind::Release if active_notes.remove(&note) => Some(false),
            KeyEventKind::Press | KeyEventKind::Repeat | KeyEventKind::Release => None,
        },
        NoteInputMode::Toggle if kind == KeyEventKind::Press => {
            if active_notes.remove(&note) {
                Some(false)
            } else {
                active_notes.insert(note);
                Some(true)
            }
        }
        NoteInputMode::Toggle => None,
    }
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
            if let Some(note_on) =
                update_keyboard_note(panel.note_input_mode, key.kind, note, &mut held_notes)
            {
                let command = if note_on {
                    panel.held_keyboard_notes.insert(note);
                    AudioCommand::NoteOn(note, 127)
                } else {
                    panel.held_keyboard_notes.remove(&note);
                    AudioCommand::NoteOff(note)
                };
                audio_tx.send(command)?;
            }
            continue;
        }
        if key.kind == KeyEventKind::Release {
            continue;
        }
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => break,
            KeyCode::Char('m')
                if key.kind == KeyEventKind::Press && panel.key_release_supported =>
            {
                for note in held_notes.drain() {
                    audio_tx.send(AudioCommand::NoteOff(note))?;
                }
                panel.held_keyboard_notes.clear();
                panel.note_input_mode = match panel.note_input_mode {
                    NoteInputMode::Hold => NoteInputMode::Toggle,
                    NoteInputMode::Toggle => NoteInputMode::Hold,
                };
            }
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

#[cfg(test)]
mod tests {
    use super::update_keyboard_note;
    use crate::NoteInputMode;
    use crossterm::event::KeyEventKind;
    use std::collections::HashSet;

    #[test]
    fn hold_mode_starts_on_press_and_stops_on_release() {
        // Arrange
        let mut active_notes = HashSet::new();

        // Act
        let pressed = update_keyboard_note(
            NoteInputMode::Hold,
            KeyEventKind::Press,
            60,
            &mut active_notes,
        );
        let repeated = update_keyboard_note(
            NoteInputMode::Hold,
            KeyEventKind::Repeat,
            60,
            &mut active_notes,
        );
        let released = update_keyboard_note(
            NoteInputMode::Hold,
            KeyEventKind::Release,
            60,
            &mut active_notes,
        );

        // Assert
        assert_eq!(pressed, Some(true));
        assert_eq!(repeated, None);
        assert_eq!(released, Some(false));
        assert!(active_notes.is_empty());
    }

    #[test]
    fn toggle_mode_starts_and_stops_on_successive_presses() {
        // Arrange
        let mut active_notes = HashSet::new();

        // Act
        let pressed = update_keyboard_note(
            NoteInputMode::Toggle,
            KeyEventKind::Press,
            60,
            &mut active_notes,
        );
        let released = update_keyboard_note(
            NoteInputMode::Toggle,
            KeyEventKind::Release,
            60,
            &mut active_notes,
        );
        let pressed_again = update_keyboard_note(
            NoteInputMode::Toggle,
            KeyEventKind::Press,
            60,
            &mut active_notes,
        );

        // Assert
        assert_eq!(pressed, Some(true));
        assert_eq!(released, None);
        assert_eq!(pressed_again, Some(false));
        assert!(active_notes.is_empty());
    }
}
