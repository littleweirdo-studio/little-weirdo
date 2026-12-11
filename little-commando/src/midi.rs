//! MIDI input discovery and connections.

use crate::AudioCommand;
use midi_control::MidiMessage;
use std::sync::mpsc;

pub(crate) fn midi_input_port_names() -> Vec<String> {
    let Ok(input) = midir::MidiInput::new("Little Weirdo FM List") else {
        return Vec::new();
    };
    input
        .ports()
        .iter()
        .filter_map(|port| input.port_name(port).ok())
        .collect()
}

pub(crate) fn connect_midi_port(
    port_index: Option<usize>,
    audio_tx: mpsc::Sender<AudioCommand>,
) -> (String, Option<midir::MidiInputConnection<()>>) {
    let input = match midir::MidiInput::new("Little Weirdo FM") {
        Ok(input) => input,
        Err(error) => return (format!("unavailable ({error})"), None),
    };
    let Some(port_index) = port_index else {
        return ("MIDI input: no input ports available".to_owned(), None);
    };
    let Some(port) = input.ports().into_iter().nth(port_index) else {
        return (
            "MIDI switch failed: input port is unavailable".to_owned(),
            None,
        );
    };
    let port_name = input
        .port_name(&port)
        .unwrap_or_else(|_| "MIDI input".to_owned());
    match input.connect(
        &port,
        "Little Weirdo",
        move |_timestamp, data, _| {
            let _ = audio_tx.send(AudioCommand::Midi(MidiMessage::from(data)));
        },
        (),
    ) {
        Ok(connection) => (port_name.to_string(), Some(connection)),
        Err(error) => (format!("MIDI switch failed: {error}"), None),
    }
}
